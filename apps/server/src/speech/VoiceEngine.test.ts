import * as NodeFileSystem from "@effect/platform-node/NodeFileSystem";
import * as NodePath from "@effect/platform-node/NodePath";
import { it } from "@effect/vitest";
import {
  DEFAULT_SPEECH_TRANSCRIPTION_OPTIONS,
  SecretProviderId,
  type EnvironmentSpeechStatus,
  type SpeechTranscriptionOptions,
} from "@t3tools/contracts";
import * as HostProcess from "@t3tools/shared/HostProcess";
import * as SecretResolver from "@t3tools/secret-provider-core/server/SecretResolver";
import * as Deferred from "effect/Deferred";
import * as Effect from "effect/Effect";
import * as Fiber from "effect/Fiber";
import * as FileSystem from "effect/FileSystem";
import * as Layer from "effect/Layer";
import * as Path from "effect/Path";
import * as Scope from "effect/Scope";
import * as Stream from "effect/Stream";
import * as FetchHttpClient from "effect/http/FetchHttpClient";
import * as Sink from "effect/Sink";
import { ChildProcessSpawner } from "effect/process";
import { expect, vi } from "vite-plus/test";

import * as ServerConfig from "../config.ts";
import * as ServerSettings from "../serverSettings.ts";
import * as SpeechService from "./SpeechService.ts";
import * as VoiceEngine from "./VoiceEngine.ts";

const readySpeechStatus = {
  supported: true,
  state: "ready",
  modelId: "test-model",
} as unknown as EnvironmentSpeechStatus;

const makeWav = (samples: ReadonlyArray<number>, sampleRate = 16_000) => {
  const data = new Uint8Array(samples.length * 2);
  const dataView = new DataView(data.buffer);
  samples.forEach((sample, index) => dataView.setInt16(index * 2, sample, true));
  const bytes = new Uint8Array(44 + data.byteLength);
  const view = new DataView(bytes.buffer);
  const tag = (offset: number, value: string) => {
    for (let index = 0; index < 4; index++) bytes[offset + index] = value.charCodeAt(index);
  };
  tag(0, "RIFF");
  view.setUint32(4, 36 + data.byteLength, true);
  tag(8, "WAVE");
  tag(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  tag(36, "data");
  view.setUint32(40, data.byteLength, true);
  bytes.set(data, 44);
  return bytes;
};

const makePcm = (samples: ReadonlyArray<number>) => {
  const bytes = new Uint8Array(samples.length * 2);
  const view = new DataView(bytes.buffer);
  samples.forEach((sample, index) => view.setInt16(index * 2, sample, true));
  return bytes;
};

const sampleWav = makeWav([16_384, -16_384, 0]);

const handleOutput = (stderr: string) =>
  ChildProcessSpawner.makeHandle({
    pid: ChildProcessSpawner.ProcessId(1),
    exitCode: Effect.succeed(ChildProcessSpawner.ExitCode(0)),
    isRunning: Effect.succeed(false),
    kill: () => Effect.void,
    unref: Effect.succeed(Effect.void),
    stdin: Sink.drain,
    stdout: Stream.empty,
    stderr: stderr === "" ? Stream.empty : Stream.make(new TextEncoder().encode(stderr)),
    all: Stream.empty,
    getInputFd: () => Sink.drain,
    getOutputFd: () => Stream.empty,
  });

const defaultResolver = () =>
  Layer.mock(SecretResolver.SecretResolver)({
    read: (references) => Effect.succeed(references.map(() => undefined)),
    label: () => Effect.succeed("Test vault"),
    invalidate: () => Effect.void,
  });

interface EngineOptions {
  readonly root: string;
  readonly settings?: Parameters<typeof ServerSettings.ServerSettingsService.layerTest>[0];
  speechStatus?: EnvironmentSpeechStatus;
  readonly transcribe?: (
    bytes: Uint8Array,
    options: SpeechTranscriptionOptions,
  ) => Effect.Effect<string, SpeechService.SpeechError>;
  readonly spawner?: Layer.Layer<ChildProcessSpawner.ChildProcessSpawner>;
  readonly resolver?: Layer.Layer<SecretResolver.SecretResolver>;
}

const buildEngineLayer = (options: EngineOptions) => {
  const speechLayer = Layer.mock(SpeechService.SpeechService)({
    status: Effect.suspend(() => Effect.succeed(options.speechStatus ?? readySpeechStatus)),
    transcribe: options.transcribe ?? (() => Effect.succeed("")),
  });
  const spawnerLayer =
    options.spawner ??
    Layer.mock(ChildProcessSpawner.ChildProcessSpawner)({
      spawn: () => Effect.die("Unexpected process spawn."),
    });
  const base = Layer.mergeAll(NodeFileSystem.layer, NodePath.layer);
  return VoiceEngine.layer.pipe(
    Layer.provide(speechLayer),
    Layer.provide(ServerSettings.ServerSettingsService.layerTest(options.settings ?? {})),
    Layer.provide(options.resolver ?? defaultResolver()),
    Layer.provide(FetchHttpClient.layer),
    Layer.provide(ServerConfig.layerTest(process.cwd(), options.root)),
    Layer.provide(spawnerLayer),
    Layer.provide(base),
  );
};

const provideEngine = <A, E>(
  options: EngineOptions,
  use: (engine: VoiceEngine.VoiceEngine["Service"]) => Effect.Effect<A, E, never>,
) =>
  Effect.gen(function* () {
    const engine = yield* VoiceEngine.VoiceEngine.pipe(Effect.provide(buildEngineLayer(options)));
    return yield* use(engine);
  }).pipe(
    Effect.provide(Layer.mergeAll(NodeFileSystem.layer, NodePath.layer)),
    Effect.provideService(HostProcess.Platform, "linux"),
    Effect.provideService(HostProcess.Environment, { PATH: "" }),
  );

const testEffect = <A, E>(
  name: string,
  make: () => Effect.Effect<A, E, FileSystem.FileSystem | Path.Path | Scope.Scope>,
) =>
  it.effect(name, () =>
    make().pipe(Effect.provide(Layer.mergeAll(NodeFileSystem.layer, NodePath.layer))),
  );

const makeRoot = Effect.gen(function* () {
  const fs = yield* FileSystem.FileSystem;
  return yield* fs.makeTempDirectoryScoped({ prefix: "voice-engine-test-" });
});

testEffect("transcribes WAV and raw PCM through SpeechService", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const calls: Array<{
      readonly bytes: Uint8Array;
      readonly options: SpeechTranscriptionOptions;
    }> = [];
    const transcribe = (bytes: Uint8Array, options: SpeechTranscriptionOptions) =>
      Effect.sync(() => {
        calls.push({ bytes, options });
        return "  hello from speech  ";
      });
    yield* provideEngine(
      { root, transcribe, settings: { voiceCall: { language: "fr" } } },
      (engine) =>
        Effect.gen(function* () {
          const text = yield* engine.stt(sampleWav);
          expect(text).toBe("hello from speech");
          const pcmText = yield* engine.stt(makePcm([16_384, -16_384, 0]));
          expect(pcmText).toBe("hello from speech");
        }),
    );
    expect(calls).toHaveLength(2);
    const samples = new Float32Array(calls[0]!.bytes.slice().buffer);
    expect([...samples]).toEqual([0.5, -0.5, 0]);
    expect(calls[0]!.options.speechLanguage).toBe("fr");
    expect(calls[0]!.options.speechSilenceFiltering).toBe(
      DEFAULT_SPEECH_TRANSCRIPTION_OPTIONS.speechSilenceFiltering,
    );
    expect(calls[1]!.options.speechLanguage).toBe("fr");
  }),
);

testEffect("uses automatic language detection when no call language is configured", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const options: SpeechTranscriptionOptions[] = [];
    yield* provideEngine(
      {
        root,
        transcribe: (_bytes, opts) =>
          Effect.sync(() => {
            options.push(opts);
            return "hello";
          }),
      },
      (engine) => engine.stt(makePcm([0, 1])),
    );
    expect(options[0]?.speechLanguage).toBe("auto");
  }),
);

testEffect("maps invalid audio and SpeechService failures to typed voice errors", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    let failure: SpeechService.SpeechError | undefined;
    let calls = 0;
    yield* provideEngine(
      {
        root,
        transcribe: () =>
          Effect.gen(function* () {
            calls += 1;
            if (failure) return yield* failure;
            return "hello";
          }),
      },
      (engine) =>
        Effect.gen(function* () {
          const empty = yield* engine.stt(new Uint8Array()).pipe(Effect.flip);
          expect(empty._tag).toBe("VoiceInvalidAudioError");
          expect(empty.message).toBe("The recording is empty.");
          const oddPcm = yield* engine.stt(new Uint8Array([1, 2, 3])).pipe(Effect.flip);
          expect(oddPcm._tag).toBe("VoiceInvalidAudioError");
          const truncatedWav = yield* engine
            .stt(new Uint8Array(sampleWav.slice(0, 30)))
            .pipe(Effect.flip);
          expect(truncatedWav._tag).toBe("VoiceInvalidAudioError");
          expect(calls).toBe(0);

          failure = new SpeechService.SpeechInvalidAudioError({
            byteLength: 4,
            message: "bad samples",
          });
          const invalid = yield* engine.stt(sampleWav).pipe(Effect.flip);
          expect(invalid._tag).toBe("VoiceInvalidAudioError");
          expect(invalid.message).toBe("bad samples");

          failure = new SpeechService.SpeechBusyError({ operation: "transcription" });
          const busy = yield* engine.stt(sampleWav).pipe(Effect.flip);
          expect(busy._tag).toBe("VoiceBusyError");
          expect(busy.message).toContain("transcription");

          failure = new SpeechService.SpeechModelNotFoundError({ modelId: "test-model" });
          const missing = yield* engine.stt(sampleWav).pipe(Effect.flip);
          expect(missing._tag).toBe("VoiceModelMissingError");
          expect(missing.message).toContain("Settings → Voice");

          failure = new SpeechService.SpeechOperationError({
            operation: "inference",
            cause: new Error("native failure"),
          });
          const unavailable = yield* engine.stt(sampleWav).pipe(Effect.flip);
          expect(unavailable._tag).toBe("VoiceUnavailableError");
          if (unavailable._tag === "VoiceUnavailableError") {
            expect(unavailable.reason).toBe("unavailable");
          }
        }),
    );
  }),
);

testEffect("reports STT and local TTS readiness without crashing on missing files", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const fs = yield* FileSystem.FileSystem;
    const path = yield* Path.Path;
    const options: EngineOptions = { root, speechStatus: readySpeechStatus };
    const runStatus = () => provideEngine(options, (engine) => engine.status);

    const missingBinary = yield* runStatus();
    expect(missingBinary.stt).toMatchObject({
      state: "ready",
      provider: "whisper.cpp",
      model: "test-model",
    });
    expect(missingBinary.tts).toMatchObject({
      state: "missing-model",
      provider: "local",
      reason: "missing-piper-binary",
    });
    expect(missingBinary.tts.message).toContain("Settings → Voice");

    const piperDir = path.join(root, "userdata", "speech", "piper");
    yield* fs.makeDirectory(path.join(piperDir, "voices"), { recursive: true });
    yield* fs.writeFileString(path.join(piperDir, "piper"), "fake binary");
    const missingModel = yield* runStatus();
    expect(missingModel.tts).toMatchObject({
      state: "missing-model",
      provider: "local",
      reason: "missing-piper-model",
    });
    expect(missingModel.tts.message).toContain("Settings → Voice");

    const model = path.join(piperDir, "voices", "en_US-test.onnx");
    yield* fs.writeFileString(path.join(piperDir, "voices", "partial.onnx"), "no config");
    yield* fs.writeFileString(model, "voice");
    yield* fs.writeFileString(`${model}.json`, "{}");
    const ready = yield* runStatus();
    expect(ready.tts).toEqual({
      state: "ready",
      provider: "local",
      model: "en_US-test.onnx",
    });

    options.speechStatus = {
      supported: false,
      reason: "unsupported platform",
    };
    expect((yield* runStatus()).stt).toMatchObject({
      state: "unsupported",
      provider: "whisper.cpp",
      reason: "unsupported platform",
    });
    options.speechStatus = {
      supported: true,
      state: "missing-model",
      modelId: "test-model",
    } as unknown as EnvironmentSpeechStatus;
    expect((yield* runStatus()).stt).toMatchObject({
      state: "missing-model",
      provider: "whisper.cpp",
      model: "test-model",
    });
    const failingSpeechLayer = Layer.mock(SpeechService.SpeechService)({
      status: Effect.fail(
        new SpeechService.SpeechOperationError({
          operation: "status",
          cause: new Error("broken"),
        }),
      ),
      transcribe: () => Effect.succeed(""),
    });
    const failing = yield* Effect.gen(function* () {
      const engine = yield* VoiceEngine.VoiceEngine.pipe(
        Effect.provide(
          VoiceEngine.layer.pipe(
            Layer.provide(failingSpeechLayer),
            Layer.provide(ServerSettings.ServerSettingsService.layerTest({})),
            Layer.provide(defaultResolver()),
            Layer.provide(FetchHttpClient.layer),
            Layer.provide(ServerConfig.layerTest(process.cwd(), root)),
            Layer.provide(
              Layer.mock(ChildProcessSpawner.ChildProcessSpawner)({
                spawn: () => Effect.die("Unexpected process spawn."),
              }),
            ),
            Layer.provide(Layer.mergeAll(NodeFileSystem.layer, NodePath.layer)),
          ),
        ),
      );
      return yield* engine.status;
    }).pipe(
      Effect.provide(Layer.mergeAll(NodeFileSystem.layer, NodePath.layer)),
      Effect.provideService(HostProcess.Platform, "linux"),
      Effect.provideService(HostProcess.Environment, { PATH: "" }),
    );
    expect(failing.stt).toMatchObject({
      state: "unavailable",
      provider: "whisper.cpp",
      reason: "error",
    });
  }),
);

testEffect("runs Piper with the configured model, passes text on stdin and returns WAV", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const fs = yield* FileSystem.FileSystem;
    const path = yield* Path.Path;
    const piperDir = path.join(root, "userdata", "speech", "piper");
    const binary = path.join(piperDir, "piper");
    const model = path.join(piperDir, "voices", "fr_FR-test.onnx");
    yield* fs.makeDirectory(path.join(piperDir, "voices"), { recursive: true });
    yield* fs.writeFileString(binary, "fake binary");
    yield* fs.writeFileString(model, "voice");
    yield* fs.writeFileString(`${model}.json`, "{}");
    const output = makeWav([2048, -2048]);
    const runs: Array<{
      readonly command: string;
      readonly args: ReadonlyArray<string>;
      readonly stdin: string;
    }> = [];
    const spawner = ChildProcessSpawner.make((command) =>
      Effect.gen(function* () {
        if (command._tag !== "StandardCommand") {
          return yield* Effect.die("Expected a standard command.");
        }
        const args = command.args.map((arg) => String(arg));
        const input = command.options.stdin;
        let stdin = "";
        if (input !== undefined && typeof input === "object") {
          const chunks = yield* Stream.runCollect(input as Stream.Stream<Uint8Array>);
          const bytes = new Uint8Array(
            chunks.reduce((total, chunk) => total + chunk.byteLength, 0),
          );
          let offset = 0;
          for (const chunk of chunks) {
            bytes.set(chunk, offset);
            offset += chunk.byteLength;
          }
          stdin = new TextDecoder().decode(bytes);
        }
        runs.push({ command: command.command, args, stdin });
        const outputIndex = args.indexOf("--output_file");
        const outputPath = args[outputIndex + 1]!;
        yield* fs.writeFile(outputPath, output);
        return handleOutput("");
      }),
    );
    yield* provideEngine(
      { root, spawner: Layer.succeed(ChildProcessSpawner.ChildProcessSpawner, spawner) },
      (engine) =>
        Effect.gen(function* () {
          expect(yield* engine.status).toMatchObject({
            tts: { state: "ready", provider: "local", model: "fr_FR-test.onnx" },
          });
          const spoken = yield* engine.tts("  Bonjour le monde  ");
          expect(spoken.mimeType).toBe("audio/wav");
          expect([...spoken.audio]).toEqual([...output]);
        }),
    );
    expect(runs).toHaveLength(1);
    expect(runs[0]!.command).toBe(binary);
    expect(runs[0]!.args.slice(0, 2)).toEqual(["--model", model]);
    expect(runs[0]!.args[2]).toBe("--output_file");
    expect(runs[0]!.stdin).toBe("Bonjour le monde\n");
  }),
);

testEffect("returns an actionable model_missing error when Piper is not installed", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    yield* provideEngine({ root }, (engine) =>
      Effect.gen(function* () {
        const error = yield* engine.tts("Hello").pipe(Effect.flip);
        expect(error._tag).toBe("VoiceModelMissingError");
        expect(error.message).toContain("Settings → Voice");
      }),
    );
  }),
);

testEffect("surfaces Piper failures and rejects concurrent synthesis", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const fs = yield* FileSystem.FileSystem;
    const path = yield* Path.Path;
    const piperDir = path.join(root, "userdata", "speech", "piper");
    const binary = path.join(piperDir, "piper");
    const model = path.join(piperDir, "voices", "en_US-test.onnx");
    yield* fs.makeDirectory(path.join(piperDir, "voices"), { recursive: true });
    yield* fs.writeFileString(binary, "fake binary");
    yield* fs.writeFileString(model, "voice");
    yield* fs.writeFileString(`${model}.json`, "{}");
    const entered = yield* Deferred.make<void>();
    const release = yield* Deferred.make<void>();
    let shouldFail = false;
    const spawner = ChildProcessSpawner.make((command) =>
      Effect.gen(function* () {
        if (command._tag !== "StandardCommand") {
          return yield* Effect.die("Expected a standard command.");
        }
        const args = command.args.map((arg) => String(arg));
        yield* Deferred.succeed(entered, undefined);
        yield* Deferred.await(release);
        if (shouldFail) {
          return ChildProcessSpawner.makeHandle({
            pid: ChildProcessSpawner.ProcessId(1),
            exitCode: Effect.succeed(ChildProcessSpawner.ExitCode(1)),
            isRunning: Effect.succeed(false),
            kill: () => Effect.void,
            unref: Effect.succeed(Effect.void),
            stdin: Sink.drain,
            stdout: Stream.empty,
            stderr: Stream.make(new TextEncoder().encode("voice missing")),
            all: Stream.empty,
            getInputFd: () => Sink.drain,
            getOutputFd: () => Stream.empty,
          });
        }
        const outputPath = args[args.indexOf("--output_file") + 1]!;
        yield* fs.writeFile(outputPath, sampleWav);
        return handleOutput("");
      }),
    );
    yield* provideEngine(
      { root, spawner: Layer.succeed(ChildProcessSpawner.ChildProcessSpawner, spawner) },
      (engine) =>
        Effect.gen(function* () {
          const first = yield* engine.tts("First").pipe(Effect.forkChild);
          yield* Deferred.await(entered);
          const busy = yield* engine.tts("Second").pipe(Effect.flip);
          expect(busy._tag).toBe("VoiceBusyError");
          expect(busy.message).toContain("synthesis");
          yield* Deferred.succeed(release, undefined);
          const spoken = yield* Fiber.join(first);
          expect(spoken.mimeType).toBe("audio/wav");

          shouldFail = true;
          const attempt = yield* engine.tts("Third").pipe(Effect.flip);
          expect(attempt._tag).toBe("VoiceUnavailableError");
          if (attempt._tag === "VoiceUnavailableError") {
            expect(attempt.message).toContain("voice missing");
          }
        }),
    );
  }),
);

testEffect("speaks through OpenAI TTS with the saved key and WAV response format", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const upstream = vi.fn<typeof fetch>(async () => new Response(sampleWav, { status: 200 }));
    yield* provideEngine(
      {
        root,
        settings: {
          voiceCall: {
            ttsProvider: "openai",
            openaiModel: "tts-model",
            openaiVoice: "verse",
          },
          cloudSpeechCredentials: { openai: "sk-openai-test" },
        },
      },
      (engine) =>
        Effect.gen(function* () {
          expect(yield* engine.status).toMatchObject({
            tts: {
              state: "ready",
              provider: "openai",
              model: "tts-model",
              voice: "verse",
            },
          });
          const spoken = yield* engine
            .tts("Hello there")
            .pipe(Effect.provideService(FetchHttpClient.Fetch, upstream));
          expect(spoken.mimeType).toBe("audio/wav");
          expect([...spoken.audio]).toEqual([...sampleWav]);
        }),
    );
    expect(upstream).toHaveBeenCalledTimes(1);
    const [url, init] = upstream.mock.calls[0]!;
    expect(String(url)).toBe("https://api.openai.com/v1/audio/speech");
    expect(init?.redirect).toBe("error");
    expect(new Headers(init?.headers).get("authorization")).toBe("Bearer sk-openai-test");
    expect(new Headers(init?.headers).get("content-type")).toContain("application/json");
    const body = JSON.parse(yield* Effect.promise(() => new Response(init?.body).text()));
    expect(body).toEqual({
      model: "tts-model",
      voice: "verse",
      input: "Hello there",
      response_format: "wav",
    });
  }),
);

testEffect("maps OpenAI TTS failures to actionable errors", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const upstream = vi.fn<typeof fetch>(async () => new Response(sampleWav, { status: 200 }));
    yield* provideEngine(
      {
        root,
        settings: {
          voiceCall: { ttsProvider: "openai" },
          cloudSpeechCredentials: { openai: "sk-openai-test" },
        },
      },
      (engine) =>
        Effect.gen(function* () {
          upstream.mockResolvedValueOnce(new Response("nope", { status: 401 }));
          const rejected = yield* engine
            .tts("Hello")
            .pipe(Effect.provideService(FetchHttpClient.Fetch, upstream), Effect.flip);
          expect(rejected).toMatchObject({ _tag: "VoiceUnavailableError", reason: "rejected-key" });

          upstream.mockResolvedValueOnce(new Response(null, { status: 429 }));
          const limited = yield* engine
            .tts("Hello")
            .pipe(Effect.provideService(FetchHttpClient.Fetch, upstream), Effect.flip);
          expect(limited).toMatchObject({ _tag: "VoiceUnavailableError", reason: "rate-limit" });

          upstream.mockResolvedValueOnce(new Response(null, { status: 404 }));
          const model = yield* engine
            .tts("Hello")
            .pipe(Effect.provideService(FetchHttpClient.Fetch, upstream), Effect.flip);
          expect(model).toMatchObject({
            _tag: "VoiceUnavailableError",
            reason: "model-unavailable",
          });

          upstream.mockResolvedValueOnce(new Response("not a wav", { status: 200 }));
          const invalid = yield* engine
            .tts("Hello")
            .pipe(Effect.provideService(FetchHttpClient.Fetch, upstream), Effect.flip);
          expect(invalid).toMatchObject({ _tag: "VoiceUnavailableError", reason: "unavailable" });
        }),
    );
  }),
);

testEffect("requires an OpenAI key and resolves secret references before synthesis", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const missingKey = yield* provideEngine(
      { root, settings: { voiceCall: { ttsProvider: "openai" } } },
      (engine) =>
        Effect.gen(function* () {
          const status = yield* engine.status;
          const error = yield* engine.tts("Hello").pipe(Effect.flip);
          return { status, error };
        }),
    );
    expect(missingKey.status.tts).toMatchObject({
      state: "unavailable",
      provider: "openai",
      reason: "missing-key",
    });
    expect(missingKey.error).toMatchObject({
      _tag: "VoiceUnavailableError",
      reason: "missing-key",
    });

    const reference = {
      provider: SecretProviderId.make("work"),
      reference: "op://Work/Voice/key",
    };
    const read = vi.fn(() => Effect.succeed(["sk-resolved"]));
    const invalidate = vi.fn(() => Effect.void);
    const upstream = vi.fn<typeof fetch>(async () => new Response(sampleWav, { status: 200 }));
    yield* provideEngine(
      {
        root,
        settings: {
          voiceCall: { ttsProvider: "openai" },
          cloudSpeechCredentials: { openai: reference },
        },
        resolver: Layer.mock(SecretResolver.SecretResolver)({
          read,
          label: () => Effect.succeed("Work"),
          invalidate,
        }),
      },
      (engine) => engine.tts("Hello").pipe(Effect.provideService(FetchHttpClient.Fetch, upstream)),
    );
    expect(invalidate).toHaveBeenCalledWith([reference]);
    expect(read).toHaveBeenCalledWith([reference]);
    expect(new Headers(upstream.mock.calls[0]?.[1]?.headers).get("authorization")).toBe(
      "Bearer sk-resolved",
    );
  }),
);

testEffect("reports unreadable secret references without calling OpenAI", () =>
  Effect.gen(function* () {
    const root = yield* makeRoot;
    const read = vi.fn(() => Effect.succeed([undefined]));
    const upstream = vi.fn<typeof fetch>(async () => new Response(sampleWav, { status: 200 }));
    yield* provideEngine(
      {
        root,
        settings: {
          voiceCall: { ttsProvider: "openai" },
          cloudSpeechCredentials: {
            openai: { provider: SecretProviderId.make("work"), reference: "op://Work/Voice/key" },
          },
        },
        resolver: Layer.mock(SecretResolver.SecretResolver)({
          read,
          label: () => Effect.succeed("Work"),
          invalidate: () => Effect.void,
        }),
      },
      (engine) =>
        Effect.gen(function* () {
          const error = yield* engine
            .tts("Hello")
            .pipe(Effect.provideService(FetchHttpClient.Fetch, upstream), Effect.flip);
          expect(error).toMatchObject({
            _tag: "VoiceUnavailableError",
            reason: "unreadable-key",
          });
          expect(read).toHaveBeenCalledTimes(1);
        }),
    );
    expect(upstream).not.toHaveBeenCalled();
  }),
);
