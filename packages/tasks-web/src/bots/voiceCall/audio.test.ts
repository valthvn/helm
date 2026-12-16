import { describe, expect, it } from "vite-plus/test";
import {
  base64ToBytes,
  classifyMicrophoneError,
  encodePcm16Base64,
  MicrophoneError,
  VOICE_CALL_MAX_PCM_BYTES,
  VOICE_CALL_SAMPLE_RATE,
  VOICE_CALL_VAD_DEFAULTS,
  VoiceActivityCollector,
} from "./audio.ts";

const frameSamples = Math.round(
  (VOICE_CALL_SAMPLE_RATE * VOICE_CALL_VAD_DEFAULTS.frameDurationMs) / 1_000,
);

function tone(samples: number, amplitude: number, alternating = false): Float32Array {
  const output = new Float32Array(samples);
  for (let index = 0; index < samples; index++)
    output[index] = alternating ? (index % 2 === 0 ? amplitude : -amplitude) : amplitude;
  return output;
}

function speech(seconds: number): Float32Array {
  return tone(Math.round(seconds * VOICE_CALL_SAMPLE_RATE), 0.2, true);
}

function silence(seconds: number): Float32Array {
  return tone(Math.round(seconds * VOICE_CALL_SAMPLE_RATE), 0.001, true);
}

describe("PCM16 encoding", () => {
  it("encodes little-endian signed 16-bit mono samples and clamps out-of-range values", () => {
    const encoded = encodePcm16Base64(new Float32Array([0, 1, -1, 0.5, -0.5, 2, -2, Number.NaN]));
    const bytes = base64ToBytes(encoded);
    expect(bytes.byteLength).toBe(16);
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    expect(view.getInt16(0, true)).toBe(0);
    expect(view.getInt16(2, true)).toBe(32767);
    expect(view.getInt16(4, true)).toBe(-32768);
    expect(view.getInt16(6, true)).toBe(16384);
    expect(view.getInt16(8, true)).toBe(-16384);
    expect(view.getInt16(10, true)).toBe(32767);
    expect(view.getInt16(12, true)).toBe(-32768);
    expect(view.getInt16(14, true)).toBe(0);
  });

  it("round-trips arbitrary bytes through base64", () => {
    const bytes = new Uint8Array(70_000);
    for (let index = 0; index < bytes.length; index++) bytes[index] = index % 251;
    expect(base64ToBytes(encodePcm16Base64(new Float32Array(0)))).toHaveLength(0);
    const encoded = btoa(String.fromCharCode(...bytes.subarray(0, 12)));
    expect(base64ToBytes(encoded)).toEqual(bytes.subarray(0, 12));
  });
});

describe("voice activity collector", () => {
  it("stops after speech followed by the silence window, and not before", () => {
    const collector = new VoiceActivityCollector();
    let update = collector.push(silence(1));
    expect(update.done).toBe(false);
    expect(update.speaking).toBe(false);

    update = collector.push(speech(1));
    expect(update.done).toBe(false);
    expect(update.speaking).toBe(true);
    expect(update.level).toBeGreaterThan(0);

    // 0.9 s of quiet is short of the 1.2 s silence window.
    update = collector.push(silence(0.9));
    expect(update.done).toBe(false);
    expect(update.speaking).toBe(false);

    update = collector.push(silence(0.2));
    expect(update.done).toBe(false);

    update = collector.push(silence(0.1));
    expect(update.done).toBe(true);
    expect(update.reason).toBe("silence");
    expect(update.speaking).toBe(false);

    const collected = collector.finish();
    expect(collected.length).toBeGreaterThanOrEqual(
      Math.round(3.2 * VOICE_CALL_SAMPLE_RATE) - frameSamples,
    );
    expect(collector.stopped).toBe(true);
  });

  it("waits for the minimum duration before auto-stopping on a brief utterance", () => {
    const collector = new VoiceActivityCollector();
    collector.push(speech(0.2));
    let update = collector.push(silence(0.6));
    expect(update.done).toBe(false);
    update = collector.push(silence(0.6));
    expect(update.done).toBe(true);
    expect(update.reason).toBe("silence");
  });

  it("handles samples arriving in uneven chunks", () => {
    const collector = new VoiceActivityCollector();
    const oneSecondSpeech = speech(1);
    for (let offset = 0; offset < oneSecondSpeech.length; offset += 137)
      collector.push(oneSecondSpeech.subarray(offset, offset + 137));
    const quiet = silence(1.3);
    let update = collector.push(quiet.subarray(0, 700));
    expect(update.done).toBe(false);
    update = collector.push(quiet.subarray(700));
    expect(update.done).toBe(true);
    expect(update.reason).toBe("silence");
  });

  it("hard-stops at 60 seconds and stays within the decoded byte cap", () => {
    const collector = new VoiceActivityCollector();
    let update = collector.push(speech(30));
    expect(update.done).toBe(false);
    update = collector.push(speech(31));
    expect(update.done).toBe(true);
    expect(update.reason).toBe("max-duration");
    expect(collector.collectedSamples).toBe(60 * VOICE_CALL_SAMPLE_RATE);
    const base64 = collector.toBase64();
    const bytes = base64ToBytes(base64);
    expect(bytes.byteLength).toBe(VOICE_CALL_MAX_PCM_BYTES);
    expect(bytes.byteLength).toBeLessThanOrEqual(2_000_000);
    expect(bytes.byteLength % 2).toBe(0);
    expect(base64).toMatch(/^[A-Za-z0-9+/]+={0,2}$/);
  });

  it("truncates cleanly on a lower byte budget", () => {
    const collector = new VoiceActivityCollector({ maxBytes: 3_201 });
    collector.push(speech(0.05));
    const update = collector.push(speech(0.2));
    expect(update.done).toBe(true);
    expect(update.reason).toBe("max-bytes");
    // 3,200 bytes is an even 1,600 samples; the extra odd byte is dropped.
    expect(collector.finish().length).toBe(1_600);
    expect(base64ToBytes(collector.toBase64()).byteLength).toBe(3_200);
  });

  it("ignores samples after it stopped", () => {
    const collector = new VoiceActivityCollector({ maxBytes: 640 });
    collector.push(speech(0.1));
    expect(collector.stopped).toBe(true);
    const before = collector.collectedSamples;
    const update = collector.push(speech(0.1));
    expect(update.done).toBe(true);
    expect(collector.collectedSamples).toBe(before);
  });
});

describe("microphone error classification", () => {
  it("maps browser errors and internal kinds", () => {
    expect(classifyMicrophoneError(new MicrophoneError("unsupported"))).toBe("unsupported");
    expect(classifyMicrophoneError({ name: "NotAllowedError" })).toBe("permission");
    expect(classifyMicrophoneError({ name: "NotFoundError" })).toBe("not-found");
    expect(classifyMicrophoneError({ name: "NotReadableError" })).toBe("busy");
    expect(classifyMicrophoneError({ name: "SomethingElse" })).toBe("unknown");
    expect(classifyMicrophoneError("nope")).toBe("unknown");
  });
});
