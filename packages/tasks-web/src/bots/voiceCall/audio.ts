/**
 * Pure audio helpers for bot voice calls: 16 kHz mono PCM16 encoding, base64, and the
 * energy VAD that decides when a spoken turn ends. Nothing here touches the DOM, so the
 * call loop's limits and thresholds are unit-testable in Node.
 */

export const VOICE_CALL_SAMPLE_RATE = 16_000;
export const VOICE_CALL_MAX_SECONDS = 60;
export const VOICE_CALL_MAX_DECODED_BYTES = 2_000_000;
/** 60 seconds of 16 kHz mono PCM16 is 1,920,000 bytes, inside the server's 2 MB cap. */
export const VOICE_CALL_MAX_PCM_BYTES = Math.min(
  VOICE_CALL_MAX_SECONDS * VOICE_CALL_SAMPLE_RATE * 2,
  Math.floor(VOICE_CALL_MAX_DECODED_BYTES / 2) * 2,
);
export const VOICE_CALL_MAX_SAMPLES = Math.floor(VOICE_CALL_MAX_PCM_BYTES / 2);

export const VOICE_CALL_VAD_DEFAULTS = {
  frameDurationMs: 20,
  speechThreshold: 0.02,
  minDurationMs: 800,
  silenceMs: 1_200,
} as const;

export function rms(samples: Float32Array): number {
  if (samples.length === 0) return 0;
  let energy = 0;
  for (const sample of samples) energy += sample * sample;
  return Math.sqrt(energy / samples.length);
}

export function levelFromRms(value: number): number {
  return Number.isFinite(value) ? Math.max(0, Math.min(1, value * 4)) : 0;
}

function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  if (value < -1) return -1;
  if (value > 1) return 1;
  return value;
}

export function bytesToBase64(bytes: Uint8Array): string {
  const chunkSize = 0x8000;
  let binary = "";
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    const chunk = bytes.subarray(offset, offset + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
}

export function base64ToBytes(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index++) bytes[index] = binary.charCodeAt(index);
  return bytes;
}

/** Raw 16-bit little-endian mono PCM at 16 kHz, base64 encoded (what `audio/pcm` expects). */
export function encodePcm16Base64(samples: Float32Array): string {
  const bytes = new Uint8Array(samples.length * 2);
  for (let index = 0; index < samples.length; index++) {
    const clamped = clampUnit(samples[index] ?? 0);
    const value = Math.round(clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff);
    const unsigned = value < 0 ? 0x10000 + value : value;
    bytes[index * 2] = unsigned & 0xff;
    bytes[index * 2 + 1] = (unsigned >> 8) & 0xff;
  }
  return bytesToBase64(bytes);
}

export type VoiceActivityStopReason = "silence" | "max-duration" | "max-bytes";

export interface VoiceActivityUpdate {
  readonly level: number;
  readonly speaking: boolean;
  readonly done: boolean;
  readonly reason?: VoiceActivityStopReason;
}

export interface VoiceActivityOptions {
  readonly frameDurationMs?: number;
  readonly speechThreshold?: number;
  readonly minDurationMs?: number;
  readonly silenceMs?: number;
  readonly maxDurationMs?: number;
  readonly maxBytes?: number;
}

/**
 * Collects 16 kHz mono samples for one turn. Energy over a short frame decides speech;
 * after speech, `silenceMs` of quiet ends the turn. It never keeps more than 60 seconds
 * or the decoded byte budget, truncating on a whole 16-bit sample.
 */
export class VoiceActivityCollector {
  private readonly frameSamples: number;
  private readonly speechThreshold: number;
  private readonly minDurationMs: number;
  private readonly silenceLimitMs: number;
  private readonly durationLimitSamples: number;
  private readonly byteLimitSamples: number;
  private readonly maxSamples: number;
  private readonly frameBuffer: Float32Array;
  private frameLength = 0;
  private analyzedSamples = 0;
  private chunks: Float32Array[] = [];
  private sampleCount = 0;
  private hasSpeech = false;
  private silenceMs = 0;
  private speaking = false;
  private level = 0;
  private reason: VoiceActivityStopReason | undefined;

  constructor(options: VoiceActivityOptions = {}) {
    const frameDurationMs = Math.max(
      1,
      options.frameDurationMs ?? VOICE_CALL_VAD_DEFAULTS.frameDurationMs,
    );
    this.frameSamples = Math.max(1, Math.round((VOICE_CALL_SAMPLE_RATE * frameDurationMs) / 1_000));
    this.speechThreshold = options.speechThreshold ?? VOICE_CALL_VAD_DEFAULTS.speechThreshold;
    this.minDurationMs = options.minDurationMs ?? VOICE_CALL_VAD_DEFAULTS.minDurationMs;
    this.silenceLimitMs = options.silenceMs ?? VOICE_CALL_VAD_DEFAULTS.silenceMs;
    const maxDurationMs = Math.min(
      options.maxDurationMs ?? VOICE_CALL_MAX_SECONDS * 1_000,
      VOICE_CALL_MAX_SECONDS * 1_000,
    );
    this.durationLimitSamples = Math.max(
      1,
      Math.floor((maxDurationMs * VOICE_CALL_SAMPLE_RATE) / 1_000),
    );
    const maxBytes = Math.min(
      options.maxBytes ?? VOICE_CALL_MAX_DECODED_BYTES,
      VOICE_CALL_MAX_PCM_BYTES,
    );
    this.byteLimitSamples = Math.max(1, Math.floor(maxBytes / 2));
    this.maxSamples = Math.min(this.durationLimitSamples, this.byteLimitSamples);
    this.frameBuffer = new Float32Array(this.frameSamples);
  }

  get stopped(): boolean {
    return this.reason !== undefined;
  }

  get durationMs(): number {
    return (this.sampleCount / VOICE_CALL_SAMPLE_RATE) * 1_000;
  }

  get collectedSamples(): number {
    return this.sampleCount;
  }

  push(samples: Float32Array): VoiceActivityUpdate {
    if (this.stopped || samples.length === 0) return this.snapshot();
    const allowed = Math.max(0, Math.min(samples.length, this.maxSamples - this.sampleCount));
    if (allowed > 0) {
      const slice = samples.slice(0, allowed);
      this.chunks.push(slice);
      this.sampleCount += allowed;
      this.consume(slice);
    }
    if (this.stopped) return this.snapshot();
    if (allowed < samples.length)
      this.stop(this.durationLimitSamples <= this.byteLimitSamples ? "max-duration" : "max-bytes");
    else if (
      this.sampleCount >= this.durationLimitSamples &&
      this.durationLimitSamples <= this.byteLimitSamples
    )
      this.stop("max-duration");
    else if (this.sampleCount >= this.byteLimitSamples) this.stop("max-bytes");
    return this.snapshot();
  }

  finish(): Float32Array {
    const samples = new Float32Array(this.sampleCount);
    let offset = 0;
    for (const chunk of this.chunks) {
      samples.set(chunk, offset);
      offset += chunk.length;
    }
    return samples;
  }

  toBase64(): string {
    return encodePcm16Base64(this.finish());
  }

  private consume(samples: Float32Array) {
    let offset = 0;
    while (offset < samples.length && !this.stopped) {
      const take = Math.min(this.frameSamples - this.frameLength, samples.length - offset);
      this.frameBuffer.set(samples.subarray(offset, offset + take), this.frameLength);
      this.frameLength += take;
      offset += take;
      if (this.frameLength === this.frameSamples) {
        this.frameLength = 0;
        this.analyzeFrame();
      }
    }
  }

  private analyzeFrame() {
    const frameRms = rms(this.frameBuffer);
    this.level = levelFromRms(frameRms);
    this.speaking = frameRms >= this.speechThreshold;
    const frameMs = (this.frameSamples / VOICE_CALL_SAMPLE_RATE) * 1_000;
    if (this.speaking) {
      this.hasSpeech = true;
      this.silenceMs = 0;
    } else if (this.hasSpeech) {
      this.silenceMs += frameMs;
    }
    this.analyzedSamples += this.frameSamples;
    const elapsedMs = (this.analyzedSamples / VOICE_CALL_SAMPLE_RATE) * 1_000;
    if (this.hasSpeech && elapsedMs >= this.minDurationMs && this.silenceMs >= this.silenceLimitMs)
      this.stop("silence");
  }

  private stop(reason: VoiceActivityStopReason) {
    if (this.reason !== undefined) return;
    this.reason = reason;
    this.speaking = false;
  }

  private snapshot(): VoiceActivityUpdate {
    const reason = this.reason;
    if (reason === undefined) return { level: this.level, speaking: this.speaking, done: false };
    return { level: this.level, speaking: false, done: true, reason };
  }
}

export type MicrophoneErrorKind =
  | "unsupported"
  | "permission"
  | "not-found"
  | "busy"
  | "disconnected"
  | "processing"
  | "unknown";

// @effect-diagnostics-next-line extendsNativeError:off - a browser capture throw sentinel, not an Effect failure channel.
export class MicrophoneError extends Error {
  readonly kind: MicrophoneErrorKind;

  constructor(kind: MicrophoneErrorKind, message?: string, options?: { readonly cause?: unknown }) {
    super(message ?? kind, options);
    this.name = "MicrophoneError";
    this.kind = kind;
  }
}

export function classifyMicrophoneError(error: unknown): MicrophoneErrorKind {
  if (error instanceof MicrophoneError) return error.kind;
  const name =
    typeof error === "object" && error !== null && "name" in error && typeof error.name === "string"
      ? error.name
      : "";
  switch (name) {
    case "NotAllowedError":
    case "PermissionDeniedError":
    case "SecurityError":
      return "permission";
    case "NotFoundError":
    case "DevicesNotFoundError":
    case "OverconstrainedError":
      return "not-found";
    case "NotReadableError":
    case "TrackStartError":
    case "AbortError":
      return "busy";
    case "NotSupportedError":
      return "unsupported";
    default:
      return "unknown";
  }
}
