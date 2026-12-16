import { requestMicrophone } from "../../../../../apps/web/src/speech/requestMicrophone.ts";
import workletUrl from "./worklet.ts?worker&url";
import {
  MicrophoneError,
  VOICE_CALL_SAMPLE_RATE,
  VoiceActivityCollector,
  type VoiceActivityOptions,
  type VoiceActivityStopReason,
} from "./audio.ts";

const WORKLET_NAME = "helm-voice-call-capture";
const STOP_FLUSH_TIMEOUT_MS = 300;

export type VoiceCallCaptureStopReason = VoiceActivityStopReason | "manual";

export interface VoiceCallCaptureResult {
  /** Raw 16 kHz mono PCM16 (little-endian) as base64, `audio/pcm` on the wire. */
  readonly audioBase64: string;
  readonly durationMs: number;
  readonly reason: VoiceCallCaptureStopReason;
}

export interface VoiceCallCaptureCallbacks {
  readonly onLevel?: (level: number) => void;
  readonly onSpeechChange?: (speaking: boolean) => void;
  readonly onComplete: (result: VoiceCallCaptureResult) => void;
  readonly onError: (error: unknown) => void;
}

export interface VoiceCallCaptureOptions {
  readonly vad?: VoiceActivityOptions;
}

export interface VoiceCallCaptureSession {
  /** Ends the turn now and delivers whatever was captured. Idempotent. */
  finish(): void;
  /** Releases the microphone and discards audio without calling `onComplete`. Idempotent. */
  cancel(): void;
}

/**
 * Captures one spoken turn from the default microphone: microphone stream → 16 kHz
 * mono worklet → energy VAD. The VAD or `finish()` ends the turn and calls
 * `onComplete`; `cancel()` releases everything silently for hang-up or unmount.
 */
export function startVoiceCallCapture(
  callbacks: VoiceCallCaptureCallbacks,
  options: VoiceCallCaptureOptions = {},
): VoiceCallCaptureSession {
  const abortController = new AbortController();
  const collector = new VoiceActivityCollector(options.vad);
  let stream: MediaStream | undefined;
  let context: AudioContext | undefined;
  let source: MediaStreamAudioSourceNode | undefined;
  let worklet: AudioWorkletNode | undefined;
  let cancelled = false;
  let completed = false;
  let stopRequested = false;
  let stopReason: VoiceCallCaptureStopReason = "manual";
  let stopTimer: ReturnType<typeof setTimeout> | undefined;
  let stopResolver: (() => void) | undefined;
  let lastSpeaking = false;

  const cleanupAudio = () => {
    if (stopTimer !== undefined) clearTimeout(stopTimer);
    stopTimer = undefined;
    stopResolver = undefined;
    abortController.abort();
    if (worklet) {
      worklet.port.onmessage = null;
      worklet.onprocessorerror = null;
      try {
        worklet.port.close();
      } catch {
        // The port may already be closed by the worklet teardown.
      }
      worklet.disconnect();
      worklet = undefined;
    }
    source?.disconnect();
    source = undefined;
    stream?.getTracks().forEach((track) => track.stop());
    stream = undefined;
    if (context) {
      void context.close().catch(() => undefined);
      context = undefined;
    }
  };

  const fail = (error: unknown) => {
    if (cancelled || completed) {
      cleanupAudio();
      return;
    }
    cancelled = true;
    cleanupAudio();
    callbacks.onLevel?.(0);
    callbacks.onError(error);
  };

  const finalize = () => {
    if (completed || cancelled) return;
    completed = true;
    const result: VoiceCallCaptureResult = {
      audioBase64: collector.toBase64(),
      durationMs: collector.durationMs,
      reason: stopReason,
    };
    cleanupAudio();
    callbacks.onLevel?.(0);
    callbacks.onComplete(result);
  };

  const requestStop = (reason: VoiceCallCaptureStopReason) => {
    if (completed || cancelled || stopRequested) return;
    stopRequested = true;
    stopReason = reason;
    if (!worklet) {
      finalize();
      return;
    }
    stopResolver = () => finalize();
    stopTimer = setTimeout(() => finalize(), STOP_FLUSH_TIMEOUT_MS);
    try {
      worklet.port.postMessage("stop", []);
    } catch {
      finalize();
    }
  };

  const handleMessage = (data: unknown) => {
    if (cancelled || completed) return;
    if (data === "stopped") {
      stopResolver?.();
      return;
    }
    if (!(data instanceof Float32Array)) return;
    const update = collector.push(data);
    callbacks.onLevel?.(update.level);
    const speaking = update.done ? false : update.speaking;
    if (speaking !== lastSpeaking) {
      lastSpeaking = speaking;
      callbacks.onSpeechChange?.(speaking);
    }
    if (!stopRequested && update.done && update.reason !== undefined) requestStop(update.reason);
  };

  const init = async () => {
    if (
      typeof navigator === "undefined" ||
      !navigator.mediaDevices?.getUserMedia ||
      typeof AudioContext === "undefined" ||
      typeof AudioWorkletNode === "undefined"
    ) {
      throw new MicrophoneError(
        "unsupported",
        "Voice calls need a browser with microphone and AudioWorklet support.",
      );
    }
    const media = await requestMicrophone("", abortController.signal);
    if (cancelled || completed) {
      media.getTracks().forEach((track) => track.stop());
      return;
    }
    stream = media;
    for (const track of media.getAudioTracks()) {
      track.addEventListener(
        "ended",
        () => fail(new MicrophoneError("disconnected", "The microphone disconnected.")),
        { once: true },
      );
    }
    let captureContext: AudioContext;
    try {
      captureContext = new AudioContext({ sampleRate: VOICE_CALL_SAMPLE_RATE });
    } catch {
      captureContext = new AudioContext();
    }
    context = captureContext;
    if (captureContext.sampleRate < VOICE_CALL_SAMPLE_RATE)
      throw new MicrophoneError("unsupported", "The microphone sample rate is too low.");
    await captureContext.audioWorklet.addModule(workletUrl);
    if (cancelled || completed) {
      cleanupAudio();
      return;
    }
    const node = new AudioWorkletNode(captureContext, WORKLET_NAME, { channelCount: 1 });
    worklet = node;
    node.port.onmessage = ({ data }: MessageEvent<unknown>) => handleMessage(data);
    node.onprocessorerror = () =>
      fail(new MicrophoneError("processing", "Microphone processing failed."));
    source = captureContext.createMediaStreamSource(media);
    source.connect(node);
    // Keeps the processor graph running without playing the microphone back.
    node.connect(captureContext.destination);
    await captureContext.resume();
    if (cancelled || completed) {
      cleanupAudio();
      return;
    }
    node.port.postMessage("start", []);
  };

  void init().catch((error: unknown) => {
    if (cancelled || completed) {
      cleanupAudio();
      return;
    }
    if (error instanceof DOMException && error.name === "AbortError") {
      cleanupAudio();
      return;
    }
    fail(error);
  });

  return {
    finish: () => requestStop("manual"),
    cancel: () => {
      if (cancelled || completed) return;
      cancelled = true;
      cleanupAudio();
      callbacks.onLevel?.(0);
    },
  };
}
