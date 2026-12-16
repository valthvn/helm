import { PcmResampler } from "../../../../../apps/web/src/speech/pcmResampler.ts";

declare const sampleRate: number;
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
}
declare function registerProcessor(name: string, processor: typeof AudioWorkletProcessor): void;

// 80 ms at 16 kHz: small enough that the silence VAD stops within a frame or two, large
// enough to keep postMessage traffic light for a 60 second turn.
const FRAME_SAMPLES = 1_280;

class VoiceCallCaptureProcessor extends AudioWorkletProcessor {
  private readonly resampler = new PcmResampler(sampleRate);
  private frame = new Float32Array(FRAME_SAMPLES);
  private length = 0;
  private recording = false;
  private stopped = false;

  constructor() {
    super();
    this.port.onmessage = ({ data }) => {
      if (data === "start") this.recording = true;
      if (data === "stop" && !this.stopped) {
        this.stopped = true;
        this.recording = false;
        this.append(this.resampler.flush());
        this.publish();
        // oxlint-disable-next-line unicorn/require-post-message-target-origin -- AudioWorklet MessagePorts do not accept a target origin
        this.port.postMessage("stopped");
      }
    };
  }

  private publish() {
    if (this.length === 0) return;
    const chunk = this.frame.slice(0, this.length);
    this.length = 0;
    this.port.postMessage(chunk, [chunk.buffer]);
  }

  private append(samples: Float32Array) {
    for (const sample of samples) {
      this.frame[this.length++] = sample;
      if (this.length === this.frame.length) this.publish();
    }
  }

  process(inputs: Float32Array[][]): boolean {
    if (!this.recording || this.stopped) return true;
    const channels = inputs[0];
    if (!channels?.[0]) return true;
    const mono = new Float32Array(channels[0].length);
    for (const channel of channels) {
      for (let index = 0; index < mono.length; index++)
        mono[index]! += channel[index]! / channels.length;
    }
    this.append(this.resampler.push(mono));
    return true;
  }
}

registerProcessor("helm-voice-call-capture", VoiceCallCaptureProcessor);
