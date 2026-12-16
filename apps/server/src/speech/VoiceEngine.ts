import {
  CloudSpeechApiKey,
  DEFAULT_SPEECH_TRANSCRIPTION_OPTIONS,
  SettingsSecretValue,
  VOICE_CALL_MAX_AUDIO_BYTES,
  VOICE_CALL_MAX_PCM_BYTES,
  VOICE_CALL_MAX_SECONDS,
  VOICE_CALL_MAX_TTS_AUDIO_BYTES,
  VOICE_CALL_SAMPLE_RATE,
  isSecretReference,
  type ServerSettings as ServerSettingsValue,
  type SpeechTranscriptionOptions,
  type VoiceCallSettings,
} from "@t3tools/contracts";
import * as SecretResolver from "@t3tools/secret-provider-core/server/SecretResolver";
import * as HostProcess from "@t3tools/shared/HostProcess";
import * as Context from "effect/Context";
import * as Effect from "effect/Effect";
import * as FileSystem from "effect/FileSystem";
import * as Layer from "effect/Layer";
import * as Option from "effect/Option";
import * as Path from "effect/Path";
import { ChildProcess } from "effect/process";
import * as ChildProcessSpawner from "effect/process/ChildProcessSpawner";
import * as Redacted from "effect/Redacted";
import * as Schema from "effect/Schema";
import * as Semaphore from "effect/Semaphore";
import * as Stream from "effect/Stream";
import { FetchHttpClient, HttpClient, HttpClientRequest, HttpClientResponse } from "effect/http";

import * as ServerConfig from "../config.ts";
import { expandHomePath } from "../os-jank.ts";
import * as ServerSettings from "../serverSettings.ts";
import { requireSettingsSecret } from "../secrets/settingsSecretValue.ts";
import * as SpeechService from "./SpeechService.ts";

const OPENAI_TTS_URL = "https://api.openai.com/v1/audio/speech";
const MAX_TTS_TEXT_CHARS = 20_000;
const LOCAL_TTS_TIMEOUT = "30 seconds";
const OPENAI_TTS_TIMEOUT = "60 seconds";
const isApiKey = Schema.is(CloudSpeechApiKey);
const sameCredential = Schema.toEquivalence(SettingsSecretValue);

export class VoiceModelMissingError extends Schema.TaggedError<VoiceModelMissingError>()(
  "VoiceModelMissingError",
  {
    component: Schema.Literals(["stt", "tts"]),
    message: Schema.String,
  },
) {}

export class VoiceBusyError extends Schema.TaggedError<VoiceBusyError>()("VoiceBusyError", {
  operation: Schema.String,
}) {
  override get message(): string {
    return `Voice ${this.operation} is already running. Try again in a moment.`;
  }
}

export class VoiceInvalidAudioError extends Schema.TaggedError<VoiceInvalidAudioError>()(
  "VoiceInvalidAudioError",
  { message: Schema.String },
) {}

export class VoiceUnavailableError extends Schema.TaggedError<VoiceUnavailableError>()(
  "VoiceUnavailableError",
  {
    component: Schema.Literals(["stt", "tts"]),
    reason: Schema.String,
    message: Schema.String,
  },
) {}

export type VoiceError =
  | VoiceModelMissingError
  | VoiceBusyError
  | VoiceInvalidAudioError
  | VoiceUnavailableError;

const isInvalidAudioError = Schema.is(VoiceInvalidAudioError);

export type VoiceEngineState = "ready" | "missing-model" | "unsupported" | "unavailable";

export interface VoiceEngineSttStatus {
  readonly state: VoiceEngineState;
  readonly provider: string;
  readonly model?: string;
  readonly reason?: string;
  readonly message?: string;
}

export interface VoiceEngineTtsStatus {
  readonly state: VoiceEngineState;
  readonly provider: "local" | "openai";
  readonly model?: string;
  readonly voice?: string;
  readonly reason?: string;
  readonly message?: string;
}

export interface VoiceEngineStatus {
  readonly stt: VoiceEngineSttStatus;
  readonly tts: VoiceEngineTtsStatus;
}

export interface VoiceAudio {
  readonly audio: Uint8Array;
  readonly mimeType: "audio/wav" | "audio/mpeg";
}

export class VoiceEngine extends Context.Service<
  VoiceEngine,
  {
    readonly status: Effect.Effect<VoiceEngineStatus>;
    /** Transcribes raw 16-bit little-endian mono 16 kHz PCM or a 16-bit mono PCM WAV recording. */
    readonly stt: (audio: Uint8Array) => Effect.Effect<string, VoiceError>;
    readonly tts: (text: string) => Effect.Effect<VoiceAudio, VoiceError>;
  }
>()("t3/speech/VoiceEngine") {}

const invalidAudio = (message: string) => new VoiceInvalidAudioError({ message });

function fourcc(bytes: Uint8Array, offset: number) {
  return String.fromCharCode(
    bytes[offset]!,
    bytes[offset + 1]!,
    bytes[offset + 2]!,
    bytes[offset + 3]!,
  );
}

function isWav(bytes: Uint8Array) {
  return bytes.byteLength >= 12 && fourcc(bytes, 0) === "RIFF" && fourcc(bytes, 8) === "WAVE";
}

function pcm16ToFloat32(
  bytes: Uint8Array,
  offset: number,
  length: number,
  sampleRate: number,
): Float32Array {
  const view = new DataView(bytes.buffer, bytes.byteOffset + offset, length);
  const frames = Math.floor(length / Int16Array.BYTES_PER_ELEMENT);
  const samples = new Float32Array(frames);
  for (let index = 0; index < frames; index++) {
    samples[index] = view.getInt16(index * Int16Array.BYTES_PER_ELEMENT, true) / 32_768;
  }
  if (sampleRate === VOICE_CALL_SAMPLE_RATE) return samples;
  const ratio = sampleRate / VOICE_CALL_SAMPLE_RATE;
  const outputFrames = Math.max(1, Math.round(frames / ratio));
  const resampled = new Float32Array(outputFrames);
  for (let index = 0; index < outputFrames; index++) {
    const position = index * ratio;
    const left = Math.min(Math.floor(position), frames - 1);
    const right = Math.min(left + 1, frames - 1);
    const fraction = Math.min(position - left, 1);
    resampled[index] = samples[left]! * (1 - fraction) + samples[right]! * fraction;
  }
  return resampled;
}

/** Decodes the call audio into the Float32 16 kHz mono PCM SpeechService.transcribe expects. */
function decodeVoiceAudio(bytes: Uint8Array): Float32Array {
  if (bytes.byteLength === 0) throw invalidAudio("The recording is empty.");
  if (bytes.byteLength > VOICE_CALL_MAX_AUDIO_BYTES) {
    throw invalidAudio(`The recording is longer than the ${VOICE_CALL_MAX_SECONDS} second limit.`);
  }
  if (!isWav(bytes)) {
    if (bytes.byteLength % Int16Array.BYTES_PER_ELEMENT !== 0) {
      throw invalidAudio("The PCM audio has an incomplete 16-bit sample.");
    }
    if (bytes.byteLength > VOICE_CALL_MAX_PCM_BYTES) {
      throw invalidAudio(
        `The recording is longer than the ${VOICE_CALL_MAX_SECONDS} second limit.`,
      );
    }
    return pcm16ToFloat32(bytes, 0, bytes.byteLength, VOICE_CALL_SAMPLE_RATE);
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let format:
    | {
        readonly audioFormat: number;
        readonly channels: number;
        readonly sampleRate: number;
        readonly bits: number;
      }
    | undefined;
  let dataStart: number | undefined;
  let dataLength = 0;
  let offset = 12;
  while (offset + 8 <= bytes.byteLength) {
    const id = fourcc(bytes, offset);
    const size = view.getUint32(offset + 4, true);
    const start = offset + 8;
    const end = start + size;
    if (end > bytes.byteLength) throw invalidAudio("The WAV file is truncated.");
    if (id === "fmt ") {
      if (size < 16) throw invalidAudio("The WAV format header is too short.");
      format = {
        audioFormat: view.getUint16(start, true),
        channels: view.getUint16(start + 2, true),
        sampleRate: view.getUint32(start + 4, true),
        bits: view.getUint16(start + 14, true),
      };
    } else if (id === "data" && dataStart === undefined) {
      dataStart = start;
      dataLength = size;
    }
    offset = end + (size % 2);
  }
  if (format === undefined || dataStart === undefined) {
    throw invalidAudio("The WAV file is missing its format or audio data.");
  }
  if (format.audioFormat !== 1 || format.channels !== 1 || format.bits !== 16) {
    throw invalidAudio("Use a mono 16-bit PCM WAV recording.");
  }
  if (format.sampleRate < 8_000 || format.sampleRate > 96_000) {
    throw invalidAudio("The WAV sample rate is not supported.");
  }
  if (dataLength === 0) throw invalidAudio("The recording is empty.");
  if (dataLength % Int16Array.BYTES_PER_ELEMENT !== 0) {
    throw invalidAudio("The WAV audio has an incomplete 16-bit sample.");
  }
  const seconds = dataLength / Int16Array.BYTES_PER_ELEMENT / format.sampleRate;
  if (seconds > VOICE_CALL_MAX_SECONDS) {
    throw invalidAudio(`The recording is longer than the ${VOICE_CALL_MAX_SECONDS} second limit.`);
  }
  return pcm16ToFloat32(bytes, dataStart, dataLength, format.sampleRate);
}

const float32Bytes = (samples: Float32Array) => new Uint8Array(samples.buffer);

const mapSpeechError = (cause: SpeechService.SpeechError): VoiceError => {
  switch (cause._tag) {
    case "SpeechInvalidAudioError":
      return invalidAudio(cause.message);
    case "SpeechBusyError":
      return new VoiceBusyError({ operation: cause.operation });
    case "SpeechModelNotFoundError":
      return new VoiceModelMissingError({
        component: "stt",
        message: "Download a speech model in Settings → Voice before making a voice call.",
      });
    case "SpeechUnsupportedPlatformError":
      return new VoiceUnavailableError({
        component: "stt",
        reason: "unsupported",
        message: "Speech recognition is not supported on this platform.",
      });
    default:
      return new VoiceUnavailableError({
        component: "stt",
        reason: "unavailable",
        message: "Speech recognition couldn't transcribe this recording. Try again.",
      });
  }
};

interface LocalTtsProblem {
  readonly ok: false;
  readonly reason: string;
  readonly message: string;
}

type LocalTtsResolution<T> = ({ readonly ok: true } & T) | LocalTtsProblem;

const missingLocal = (reason: string, message: string): LocalTtsProblem => ({
  ok: false,
  reason,
  message,
});

const make = Effect.gen(function* () {
  const settings = yield* ServerSettings.ServerSettingsService;
  const speech = yield* SpeechService.SpeechService;
  const resolver = yield* SecretResolver.SecretResolver;
  const http = yield* HttpClient.HttpClient;
  const config = yield* ServerConfig.ServerConfig;
  const fs = yield* FileSystem.FileSystem;
  const path = yield* Path.Path;
  const spawner = yield* ChildProcessSpawner.ChildProcessSpawner;
  const ttsLock = yield* Semaphore.make(1);

  const settingsFor = (component: "stt" | "tts") =>
    settings.getSettings.pipe(
      Effect.mapError(
        () =>
          new VoiceUnavailableError({
            component,
            reason: "settings",
            message: "Couldn't read the voice call settings.",
          }),
      ),
    );

  const exists = (file: string) => fs.exists(file).pipe(Effect.orElseSucceed(() => false));

  const expand = (value: string) =>
    expandHomePath(value).pipe(Effect.provideService(Path.Path, path));

  const searchPath = Effect.fnUntraced(function* (name: string, platform: NodeJS.Platform) {
    const env = yield* HostProcess.Environment;
    const pathValue = env.PATH ?? env.Path ?? env.path ?? "";
    const delimiter = platform === "win32" ? ";" : ":";
    for (const directory of pathValue.split(delimiter)) {
      if (!directory) continue;
      const candidate = path.join(directory, name);
      if (yield* exists(candidate)) return candidate;
    }
    return undefined;
  });

  const resolveBinary = Effect.fnUntraced(function* (
    configured: string,
  ): Effect.fn.Return<LocalTtsResolution<{ readonly binary: string }>> {
    const platform = yield* HostProcess.Platform;
    const trimmed = configured.trim();
    if (trimmed !== "") {
      const expanded = yield* expand(trimmed);
      if (expanded.includes("/") || expanded.includes("\\")) {
        if (yield* exists(expanded)) return { ok: true, binary: expanded };
        return missingLocal(
          "missing-piper-binary",
          `Piper was not found at ${expanded}. Check the Piper binary path in Settings → Voice.`,
        );
      }
      const found = yield* searchPath(expanded, platform);
      if (found !== undefined) return { ok: true, binary: found };
      return missingLocal(
        "missing-piper-binary",
        `Piper was not found as ${expanded}. Check the Piper binary path in Settings → Voice.`,
      );
    }
    const fileName = platform === "win32" ? "piper.exe" : "piper";
    const inState = path.join(config.stateDir, "speech", "piper", fileName);
    if (yield* exists(inState)) return { ok: true, binary: inState };
    const onPath = yield* searchPath(fileName, platform);
    if (onPath !== undefined) return { ok: true, binary: onPath };
    return missingLocal(
      "missing-piper-binary",
      "Install Piper and add it to PATH, or set the Piper binary path in Settings → Voice.",
    );
  });

  const resolveModel = Effect.fnUntraced(function* (
    configured: string,
  ): Effect.fn.Return<LocalTtsResolution<{ readonly model: string }>> {
    const trimmed = configured.trim();
    const withConfig = Effect.fnUntraced(function* (model: string) {
      if (!(yield* exists(model))) {
        return missingLocal(
          "missing-piper-model",
          `The Piper voice model was not found at ${model}. Check the voice model path in Settings → Voice.`,
        );
      }
      if (!(yield* exists(`${model}.json`))) {
        return missingLocal(
          "missing-piper-config",
          `The Piper voice needs its configuration file beside it at ${model}.json.`,
        );
      }
      return { ok: true as const, model };
    });
    if (trimmed !== "") {
      return yield* withConfig(yield* expand(trimmed));
    }
    const root = path.join(config.stateDir, "speech", "piper");
    for (const directory of [path.join(root, "voices"), root]) {
      const names = yield* fs.readDirectory(directory).pipe(Effect.orElseSucceed(() => []));
      for (const name of [...names].filter((item) => item.endsWith(".onnx")).sort()) {
        const candidate = path.join(directory, name);
        if (yield* exists(`${candidate}.json`)) return { ok: true, model: candidate };
      }
    }
    const voices = path.join(root, "voices");
    return missingLocal(
      "missing-piper-model",
      `Add a Piper voice (.onnx and .onnx.json) to ${voices}, or set its path in Settings → Voice.`,
    );
  });

  const localAvailability = Effect.fn("VoiceEngine.localAvailability")(function* (
    voiceCall: VoiceCallSettings,
  ) {
    const binary = yield* resolveBinary(voiceCall.localBinaryPath);
    if (!binary.ok) return binary;
    const model = yield* resolveModel(voiceCall.localModelPath);
    if (!model.ok) return model;
    return { ok: true as const, binary: binary.binary, model: model.model };
  });

  const statusStt = Effect.gen(function* () {
    const result = yield* speech.status;
    if (!result.supported) {
      return {
        state: "unsupported" as const,
        provider: "whisper.cpp",
        reason: result.reason,
        message: result.reason,
      };
    }
    if (result.state === "missing-model") {
      return {
        state: "missing-model" as const,
        provider: "whisper.cpp",
        model: result.modelId,
        reason: "missing-model",
        message: "Download a speech model in Settings → Voice before making a voice call.",
      };
    }
    return {
      state: "ready" as const,
      provider: "whisper.cpp",
      model: result.modelId,
    };
  }).pipe(
    Effect.orElseSucceed(() => ({
      state: "unavailable" as const,
      provider: "whisper.cpp",
      reason: "error",
      message: "Speech recognition is unavailable right now.",
    })),
  );

  const statusTts = Effect.gen(function* () {
    const current = yield* settingsFor("tts");
    const voiceCall = current.voiceCall;
    if (voiceCall.ttsProvider === "openai") {
      if (!current.cloudSpeechCredentials.openai) {
        return {
          state: "unavailable" as const,
          provider: "openai" as const,
          model: voiceCall.openaiModel,
          voice: voiceCall.openaiVoice,
          reason: "missing-key",
          message: "Add your OpenAI API key in Settings → Voice to use OpenAI voices.",
        };
      }
      return {
        state: "ready" as const,
        provider: "openai" as const,
        model: voiceCall.openaiModel,
        voice: voiceCall.openaiVoice,
      };
    }
    const local = yield* localAvailability(voiceCall);
    if (!local.ok) {
      return {
        state: "missing-model" as const,
        provider: "local" as const,
        reason: local.reason,
        message: local.message,
      };
    }
    return {
      state: "ready" as const,
      provider: "local" as const,
      model: path.basename(local.model),
    };
  }).pipe(
    Effect.orElseSucceed(() => ({
      state: "unavailable" as const,
      provider: "local" as const,
      reason: "settings",
      message: "Couldn't read the voice call settings.",
    })),
  );

  const status: VoiceEngine["Service"]["status"] = Effect.all({
    stt: statusStt,
    tts: statusTts,
  });

  const stt: VoiceEngine["Service"]["stt"] = Effect.fn("VoiceEngine.stt")(function* (audio) {
    const samples = yield* Effect.try({
      try: () => decodeVoiceAudio(audio),
      catch: (cause) =>
        isInvalidAudioError(cause) ? cause : invalidAudio("The recording isn't valid audio."),
    });
    const current = yield* settingsFor("stt");
    const language = current.voiceCall.language.trim();
    const options: SpeechTranscriptionOptions = {
      ...DEFAULT_SPEECH_TRANSCRIPTION_OPTIONS,
      speechLanguage: language.length >= 2 ? language : "auto",
    };
    const text = yield* speech
      .transcribe(float32Bytes(samples), options)
      .pipe(Effect.mapError(mapSpeechError));
    return text.trim();
  });

  const synthesizeLocal = Effect.fn("VoiceEngine.synthesizeLocal")(function* (
    voiceCall: VoiceCallSettings,
    text: string,
  ) {
    const local = yield* localAvailability(voiceCall);
    if (!local.ok) {
      return yield* new VoiceModelMissingError({
        component: "tts",
        message: local.message,
      });
    }
    const audio = yield* Effect.scoped(
      Effect.gen(function* () {
        const directory = yield* fs.makeTempDirectoryScoped({ prefix: "helm-voice-" }).pipe(
          Effect.mapError(
            () =>
              new VoiceUnavailableError({
                component: "tts",
                reason: "temp-file",
                message: "Couldn't prepare a temporary file for Piper.",
              }),
          ),
        );
        const output = path.join(directory, "speech.wav");
        const command = ChildProcess.make(
          local.binary,
          ["--model", local.model, "--output_file", output],
          {
            stdin: Stream.make(new TextEncoder().encode(`${text}\n`)),
            stdout: "ignore",
            stderr: "pipe",
            forceKillAfter: "1 second",
          },
        );
        const handle = yield* spawner.spawn(command).pipe(
          Effect.mapError(
            () =>
              new VoiceUnavailableError({
                component: "tts",
                reason: "provider-error",
                message: "Piper couldn't start. Check the Piper binary path in Settings → Voice.",
              }),
          ),
        );
        const result = yield* Effect.all(
          {
            exitCode: handle.exitCode,
            stderr: handle.stderr.pipe(Stream.decodeText(), Stream.runCollect),
          },
          { concurrency: "unbounded" },
        ).pipe(
          Effect.mapError(
            () =>
              new VoiceUnavailableError({
                component: "tts",
                reason: "provider-error",
                message: "Piper stopped before it could synthesize the reply.",
              }),
          ),
        );
        if (Number(result.exitCode) !== 0) {
          const detail = result.stderr.join("").trim().slice(0, 400);
          return yield* new VoiceUnavailableError({
            component: "tts",
            reason: "provider-error",
            message: detail
              ? `Piper couldn't synthesize the reply: ${detail}`
              : "Piper couldn't synthesize the reply.",
          });
        }
        if (!(yield* exists(output))) {
          return yield* new VoiceUnavailableError({
            component: "tts",
            reason: "provider-error",
            message: "Piper finished without writing audio.",
          });
        }
        const bytes = yield* fs.readFile(output).pipe(
          Effect.mapError(
            () =>
              new VoiceUnavailableError({
                component: "tts",
                reason: "provider-error",
                message: "Couldn't read the audio Piper wrote.",
              }),
          ),
        );
        if (bytes.byteLength === 0 || !isWav(bytes)) {
          return yield* new VoiceUnavailableError({
            component: "tts",
            reason: "provider-error",
            message: "Piper returned an invalid audio file.",
          });
        }
        return bytes;
      }),
    ).pipe(
      Effect.timeoutOrElse({
        duration: LOCAL_TTS_TIMEOUT,
        orElse: () =>
          Effect.fail(
            new VoiceUnavailableError({
              component: "tts",
              reason: "timeout",
              message: "Piper took too long to synthesize the reply.",
            }),
          ),
      }),
    );
    return { audio, mimeType: "audio/wav" as const };
  });

  const synthesizeOpenAi = Effect.fn("VoiceEngine.synthesizeOpenAi")(function* (
    current: ServerSettingsValue,
    text: string,
  ) {
    const voiceCall = current.voiceCall;
    const source = current.cloudSpeechCredentials.openai;
    if (!source) {
      return yield* new VoiceUnavailableError({
        component: "tts",
        reason: "missing-key",
        message: "Add your OpenAI API key in Settings → Voice to use OpenAI voices.",
      });
    }
    if (isSecretReference(source)) yield* resolver.invalidate([source]);
    const unreadable = () =>
      new VoiceUnavailableError({
        component: "tts",
        reason: "unreadable-key",
        message:
          "Couldn't read the OpenAI API key. Update it in Settings → Voice. No reply was sent to OpenAI.",
      });
    const key = yield* requireSettingsSecret(resolver, source).pipe(Effect.mapError(unreadable));
    if (!isApiKey(key)) return yield* unreadable();
    const request = HttpClientRequest.post(OPENAI_TTS_URL).pipe(
      HttpClientRequest.bearerToken(Redacted.make(key)),
      HttpClientRequest.bodyJsonUnsafe({
        model: voiceCall.openaiModel,
        voice: voiceCall.openaiVoice,
        input: text,
        response_format: "wav",
      }),
    );
    const latest = yield* settingsFor("tts");
    const currentCredential = latest.cloudSpeechCredentials.openai;
    if (latest.voiceCall.ttsProvider !== "openai") {
      return yield* new VoiceUnavailableError({
        component: "tts",
        reason: "provider-changed",
        message: "The voice provider changed before the reply was spoken. Try again.",
      });
    }
    if (!currentCredential || !sameCredential(source, currentCredential)) {
      return yield* new VoiceUnavailableError({
        component: "tts",
        reason: "key-changed",
        message: "The OpenAI key changed before the reply was spoken. Try again.",
      });
    }
    const unavailable = (message: string) =>
      new VoiceUnavailableError({ component: "tts", reason: "unavailable", message });
    const response = yield* http.execute(request).pipe(
      Effect.provideService(FetchHttpClient.RequestInit, { redirect: "error" }),
      Effect.provideService(HttpClient.TracerPropagationEnabled, false),
      Effect.mapError(() => unavailable("OpenAI couldn't synthesize the reply. Try again later.")),
    );
    if (response.status < 200 || response.status >= 300) {
      if (response.status === 429) {
        return yield* new VoiceUnavailableError({
          component: "tts",
          reason: "rate-limit",
          message: "OpenAI reached a usage limit. Check the account's quota or try again later.",
        });
      }
      if ([401, 402, 403].includes(response.status)) {
        return yield* new VoiceUnavailableError({
          component: "tts",
          reason: "rejected-key",
          message:
            "OpenAI rejected this API key. Check its permissions and billing in Settings → Voice.",
        });
      }
      if (response.status === 404) {
        return yield* new VoiceUnavailableError({
          component: "tts",
          reason: "model-unavailable",
          message: "The chosen voice or model isn't available on OpenAI. Check Settings → Voice.",
        });
      }
      return yield* unavailable("OpenAI couldn't synthesize the reply. Try again later.");
    }
    const chunks = yield* Stream.runCollect(
      HttpClientResponse.stream(Effect.succeed(response)),
    ).pipe(Effect.mapError(() => unavailable("OpenAI couldn't send the spoken reply.")));
    const total = chunks.reduce((sum, chunk) => sum + chunk.byteLength, 0);
    if (total === 0 || total > VOICE_CALL_MAX_TTS_AUDIO_BYTES) {
      return yield* unavailable(
        total === 0 ? "OpenAI returned no audio." : "OpenAI returned too much audio to play.",
      );
    }
    const bytes = new Uint8Array(total);
    let offset = 0;
    for (const chunk of chunks) {
      bytes.set(chunk, offset);
      offset += chunk.byteLength;
    }
    if (!isWav(bytes)) {
      return yield* unavailable("OpenAI returned an invalid audio file.");
    }
    return { audio: bytes, mimeType: "audio/wav" as const };
  });

  const tts: VoiceEngine["Service"]["tts"] = Effect.fn("VoiceEngine.tts")(function* (text) {
    const trimmed = text.trim();
    if (trimmed.length === 0) {
      return yield* new VoiceUnavailableError({
        component: "tts",
        reason: "empty-text",
        message: "There is no text to speak.",
      });
    }
    if (trimmed.length > MAX_TTS_TEXT_CHARS) {
      return yield* new VoiceUnavailableError({
        component: "tts",
        reason: "text-too-long",
        message: "The reply is too long to speak.",
      });
    }
    const result = yield* Effect.gen(function* () {
      const current = yield* settingsFor("tts");
      if (current.voiceCall.ttsProvider === "openai") {
        return yield* synthesizeOpenAi(current, trimmed).pipe(
          Effect.timeoutOrElse({
            duration: OPENAI_TTS_TIMEOUT,
            orElse: () =>
              Effect.fail(
                new VoiceUnavailableError({
                  component: "tts",
                  reason: "timeout",
                  message: "OpenAI took too long to synthesize the reply.",
                }),
              ),
          }),
        );
      }
      return yield* synthesizeLocal(current.voiceCall, trimmed);
    }).pipe(ttsLock.withPermitsIfAvailable(1));
    if (Option.isNone(result)) {
      return yield* new VoiceBusyError({ operation: "synthesis" });
    }
    return result.value;
  });

  return VoiceEngine.of({ status, stt, tts });
});

export const layer = Layer.effect(VoiceEngine, make);
