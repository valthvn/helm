import { assert, it } from "@effect/vitest";
import {
  AuthOrchestrationOperateScope,
  AuthOrchestrationReadScope,
  ProjectId,
  RunId,
  ThreadId,
  type OrchestrationV2Run,
} from "@t3tools/contracts";
import {
  BOTS_RPC_METHODS,
  TaskAgentId,
  TaskError,
  type BotCallTurnInput,
} from "@t3tools/tasks-contracts/v1";
import * as DateTime from "effect/DateTime";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";
import { expect } from "vite-plus/test";

import {
  ThreadManagementService,
  VoiceBusyError,
  VoiceEngine,
  VoiceInvalidAudioError,
  VoiceModelMissingError,
  VoiceUnavailableError,
  type VoiceEngineStatus,
  type VoiceError,
} from "../../../../apps/server/src/extensionApi.ts";
import { BOTS_RPC_CONTRIBUTION } from "./contributions.ts";
import { BotService } from "./BotService.ts";
import { BotVoiceCalls, layer as BotVoiceCallsLayer } from "./BotVoiceCalls.ts";

const project = ProjectId.make("project-bot");
const botId = TaskAgentId.make("bot:voice");
const botThread = ThreadId.make("bot-chat:voice");
const runId = RunId.make("run-voice");
const at = DateTime.makeUnsafe("2026-11-22T10:00:00.000Z");

const completedRun = { id: runId, threadId: botThread, status: "completed" } as OrchestrationV2Run;
const spokenAudio = new Uint8Array([1, 2, 3, 4]);
const base64Audio = Buffer.from(new Uint8Array([0, 0, 0, 0])).toString("base64");
const wavHeader = Buffer.from("RIFF\0\0\0\0WAVE").toString("base64");

const input = (overrides: Partial<BotCallTurnInput> = {}): BotCallTurnInput => ({
  agentId: botId,
  audioBase64: base64Audio,
  ...overrides,
});

const readyStatus: VoiceEngineStatus = {
  stt: { state: "ready", provider: "whisper.cpp" },
  tts: { state: "ready", provider: "local" },
};

interface Chat {
  projectId: ProjectId;
  runs: Array<unknown>;
  messages: Array<{
    runId: RunId;
    role: string;
    text: string;
    createdAt: ReturnType<typeof DateTime.makeUnsafe>;
    updatedAt: ReturnType<typeof DateTime.makeUnsafe>;
  }>;
  turnItems: Array<{
    runId: RunId;
    type: "error";
    ordinal: number;
    failure: { message: string };
  }>;
  sends: Array<{
    projectId: ProjectId;
    threadId: ThreadId;
    commandId: string;
    messageId: string;
    text: string;
    attachments: ReadonlyArray<unknown>;
    mode: string;
    createdBy: string;
    creationSource: string;
  }>;
  waits: Array<{
    projectId: ProjectId;
    threadId: ThreadId;
    runId: RunId;
    timeoutMs: number;
  }>;
  waited: unknown;
  failRead: boolean;
  failSend: boolean;
  failWait: boolean;
  botMissing: boolean;
  voiceStatus: VoiceEngineStatus;
  stt: (audio: Uint8Array) => Effect.Effect<string, VoiceError>;
  tts: (
    text: string,
  ) => Effect.Effect<
    { readonly audio: Uint8Array; readonly mimeType: "audio/wav" | "audio/mpeg" },
    VoiceError
  >;
  sttCalls: Array<Uint8Array>;
  ttsCalls: Array<string>;
}

const harness = Effect.gen(function* () {
  const chat: Chat = {
    projectId: project,
    runs: [],
    messages: [],
    turnItems: [],
    sends: [],
    waits: [],
    waited: undefined,
    failRead: false,
    failSend: false,
    failWait: false,
    botMissing: false,
    voiceStatus: readyStatus,
    stt: () => Effect.succeed("Hello bot"),
    tts: (_text) => Effect.succeed({ audio: spokenAudio, mimeType: "audio/wav" as const }),
    sttCalls: [],
    ttsCalls: [],
  };
  const threads = Layer.mock(ThreadManagementService)({
    getThreadRecords: (threadId: ThreadId) =>
      chat.failRead
        ? Effect.fail(new Error(`Missing thread ${threadId}`) as never)
        : Effect.succeed({
            thread: {
              id: threadId,
              title: "Bot chat",
              projectId: chat.projectId,
              deletedAt: null,
            },
            runs: chat.runs,
            messages: chat.messages,
            turnItems: chat.turnItems,
          } as never),
    sendToThread: (session) =>
      Effect.gen(function* () {
        chat.sends.push({
          projectId: session.projectId,
          threadId: session.threadId,
          commandId: String(session.commandId),
          messageId: String(session.messageId),
          text: session.text,
          attachments: session.attachments,
          mode: session.mode,
          createdBy: session.createdBy,
          creationSource: session.creationSource,
        });
        if (chat.failSend) return yield* Effect.fail(new Error("send failed") as never);
        return { run: { id: runId }, delivery: "started" } as never;
      }),
    waitForThread: (input) =>
      Effect.gen(function* () {
        chat.waits.push({
          projectId: input.projectId,
          threadId: input.threadId,
          runId: input.runId!,
          timeoutMs: input.timeoutMs,
        });
        if (chat.failWait) return yield* Effect.fail(new Error("wait failed") as never);
        return yield* Effect.succeed(
          (chat.waited ?? {
            threadId: botThread,
            run: completedRun,
            timedOut: false,
          }) as never,
        );
      }),
  });
  const bots = Layer.mock(BotService)({
    get: (agentId: TaskAgentId) =>
      chat.botMissing || agentId !== botId
        ? Effect.fail(new TaskError({ message: "Bot was not found." }) as never)
        : Effect.succeed({
            agent: { id: botId, name: "Bea" },
            threadId: botThread,
            projectId: chat.projectId,
          } as never),
  });
  const voice = Layer.mock(VoiceEngine)({
    status: Effect.suspend(() => Effect.succeed(chat.voiceStatus)),
    stt: (audio: Uint8Array) =>
      Effect.gen(function* () {
        chat.sttCalls.push(audio);
        return yield* chat.stt(audio);
      }),
    tts: (text: string) =>
      Effect.gen(function* () {
        chat.ttsCalls.push(text);
        return yield* chat.tts(text);
      }),
  });
  const service = yield* BotVoiceCalls.pipe(
    Effect.provide(
      BotVoiceCallsLayer.pipe(Layer.provide(threads), Layer.provide(bots), Layer.provide(voice)),
    ),
  );
  return { chat, service };
});

it("gives the call RPC methods read and operate scopes", () => {
  expect(BOTS_RPC_CONTRIBUTION.requiredScopes[BOTS_RPC_METHODS.callStatus]).toBe(
    AuthOrchestrationReadScope,
  );
  expect(BOTS_RPC_CONTRIBUTION.requiredScopes[BOTS_RPC_METHODS.callTurn]).toBe(
    AuthOrchestrationOperateScope,
  );
});

it.effect("sends the transcript into the bot chat and returns the spoken reply", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.messages = [
      {
        runId,
        role: "assistant",
        text: "Older answer",
        createdAt: DateTime.makeUnsafe("2026-11-22T09:00:00.000Z"),
        updatedAt: DateTime.makeUnsafe("2026-11-22T09:00:00.000Z"),
      },
      { runId, role: "assistant", text: "  Here is my answer.  ", createdAt: at, updatedAt: at },
    ];
    chat.stt = () => Effect.succeed("  Plan my day  ");
    const result = yield* service.turn(input());
    expect(result).toEqual({
      userText: "Plan my day",
      replyText: "Here is my answer.",
      audioBase64: Buffer.from(spokenAudio).toString("base64"),
      audioMimeType: "audio/wav",
    });
    expect(chat.sttCalls).toHaveLength(1);
    expect([...chat.sttCalls[0]!]).toEqual([0, 0, 0, 0]);
    expect(chat.sends).toHaveLength(1);
    expect(chat.sends[0]).toMatchObject({
      projectId: project,
      threadId: botThread,
      text: "Plan my day",
      attachments: [],
      mode: "auto",
      createdBy: "user",
      creationSource: "web",
    });
    expect(chat.sends[0]!.commandId).toMatch(/^bot:voice:/);
    expect(chat.sends[0]!.messageId).toBe(chat.sends[0]!.commandId);
    expect(chat.waits).toEqual([
      { projectId: project, threadId: botThread, runId, timeoutMs: 120_000 },
    ]);
    expect(chat.ttsCalls).toEqual(["Here is my answer."]);

    expect(yield* service.status(botId)).toEqual(readyStatus);
  }),
);

it.effect("reports bot_not_found for unknown bots on turn and status", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.botMissing = true;
    const turnError = yield* service.turn(input()).pipe(Effect.flip);
    expect(turnError).toMatchObject({ code: "bot_not_found" });
    const invalidAudioError = yield* service.turn(input({ audioBase64: "" })).pipe(Effect.flip);
    expect(invalidAudioError).toMatchObject({ code: "bot_not_found" });
    const statusError = yield* service.status(botId).pipe(Effect.flip);
    expect(statusError).toMatchObject({ code: "bot_not_found" });
    expect(chat.sttCalls).toHaveLength(0);
    expect(chat.sends).toHaveLength(0);
  }),
);

it.effect("refuses a turn while the bot has an active or queued run", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    for (const status of ["preparing", "starting", "running", "waiting", "queued"]) {
      chat.runs = [{ id: RunId.make(`run-${status}`), threadId: botThread, status }];
      const error = yield* service.turn(input()).pipe(Effect.flip);
      expect(error).toMatchObject({ code: "harness_busy" });
    }
    expect(chat.sttCalls).toHaveLength(0);
    expect(chat.sends).toHaveLength(0);
    expect(chat.waits).toHaveLength(0);
  }),
);

it.effect("rejects empty, malformed and mismatched audio before transcribing", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    const cases: Array<BotCallTurnInput> = [
      input({ audioBase64: "" }),
      input({ audioBase64: "not base64!" }),
      input({
        audioBase64: Buffer.from([1, 2, 3]).toString("base64"),
        audioMimeType: "audio/pcm",
      }),
      input({ audioBase64: wavHeader, audioMimeType: "audio/pcm" }),
      input({ audioBase64: base64Audio, audioMimeType: "audio/wav" }),
    ];
    for (const audio of cases) {
      const error = yield* service.turn(audio).pipe(Effect.flip);
      expect(error).toMatchObject({ code: "voice_invalid_audio" });
    }
    expect(chat.sttCalls).toHaveLength(0);
    expect(chat.sends).toHaveLength(0);
  }),
);

it.effect("returns voice_no_speech when the transcript is empty", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.stt = () => Effect.succeed("   ");
    const error = yield* service.turn(input()).pipe(Effect.flip);
    expect(error).toMatchObject({ code: "voice_no_speech" });
    expect(chat.sends).toHaveLength(0);
  }),
);

it.effect("maps missing STT and TTS voices to voice_model_missing", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.stt = () =>
      Effect.fail(
        new VoiceModelMissingError({
          component: "stt",
          message: "Download a speech model in Settings → Voice before making a voice call.",
        }),
      );
    const sttError = yield* service.turn(input()).pipe(Effect.flip);
    expect(sttError).toMatchObject({
      code: "voice_model_missing",
      message: "Download a speech model in Settings → Voice before making a voice call.",
    });
    expect(chat.sends).toHaveLength(0);

    chat.stt = () => Effect.succeed("Hello bot");
    chat.messages = [{ runId, role: "assistant", text: "Reply", createdAt: at, updatedAt: at }];
    chat.tts = () =>
      Effect.fail(
        new VoiceModelMissingError({
          component: "tts",
          message:
            "Install Piper and add it to PATH, or set the Piper binary path in Settings → Voice.",
        }),
      );
    const ttsError = yield* service.turn(input()).pipe(Effect.flip);
    expect(ttsError).toMatchObject({ code: "voice_model_missing" });
    expect(chat.sends).toHaveLength(1);
  }),
);

it.effect("maps busy and unavailable voice errors to voice_unavailable", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.stt = () => Effect.fail(new VoiceBusyError({ operation: "transcription" }));
    expect(yield* service.turn(input()).pipe(Effect.flip)).toMatchObject({
      code: "voice_unavailable",
    });

    chat.stt = () => Effect.fail(invalidAudioForTest());
    expect(yield* service.turn(input()).pipe(Effect.flip)).toMatchObject({
      code: "voice_invalid_audio",
    });

    chat.stt = () =>
      Effect.fail(
        new VoiceUnavailableError({
          component: "stt",
          reason: "unavailable",
          message: "Speech recognition couldn't transcribe this recording. Try again.",
        }),
      );
    expect(yield* service.turn(input()).pipe(Effect.flip)).toMatchObject({
      code: "voice_unavailable",
    });
    expect(chat.sends).toHaveLength(0);
  }),
);

it.effect("times out clearly while keeping the user message in the bot chat", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.waited = {
      threadId: botThread,
      run: { id: runId, threadId: botThread, status: "running" },
      timedOut: true,
    };
    const error = yield* service.turn(input()).pipe(Effect.flip);
    expect(error).toMatchObject({
      code: "voice_timeout",
      message: "The bot took too long to reply.",
    });
    expect(chat.sends).toHaveLength(1);
    expect(chat.waits).toHaveLength(1);
  }),
);

it.effect("surfaces failed, stopped and empty bot replies as voice_unavailable", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.waited = {
      threadId: botThread,
      run: { id: runId, threadId: botThread, status: "failed" },
      timedOut: false,
    };
    chat.turnItems = [
      { runId, type: "error", ordinal: 1, failure: { message: "provider exploded" } },
    ];
    const failed = yield* service.turn(input()).pipe(Effect.flip);
    expect(failed).toMatchObject({ code: "voice_unavailable" });
    expect(failed.message).toContain("provider exploded");

    chat.turnItems = [];
    chat.waited = {
      threadId: botThread,
      run: { id: runId, threadId: botThread, status: "cancelled" },
      timedOut: false,
    };
    const stopped = yield* service.turn(input()).pipe(Effect.flip);
    expect(stopped).toMatchObject({ code: "voice_unavailable" });
    expect(stopped.message).toContain("stopped before it finished");

    chat.waited = { threadId: botThread, run: completedRun, timedOut: false };
    const missing = yield* service.turn(input()).pipe(Effect.flip);
    expect(missing).toMatchObject({ code: "voice_unavailable" });
    expect(missing.message).toContain("without a written reply");
    expect(chat.sends).toHaveLength(3);
  }),
);

it.effect("maps send and wait failures to voice_unavailable and keeps chat state", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.failSend = true;
    const sendError = yield* service.turn(input()).pipe(Effect.flip);
    expect(sendError).toMatchObject({ code: "voice_unavailable" });
    expect(chat.sends).toHaveLength(1);
    expect(chat.waits).toHaveLength(0);

    chat.failSend = false;
    chat.failWait = true;
    const waitError = yield* service.turn(input()).pipe(Effect.flip);
    expect(waitError).toMatchObject({ code: "voice_unavailable" });
    expect(chat.sends).toHaveLength(2);
    expect(chat.waits).toHaveLength(1);
  }),
);

it.effect("reports voice status without needing a conversation", () =>
  Effect.gen(function* () {
    const { chat, service } = yield* harness;
    chat.voiceStatus = {
      stt: {
        state: "missing-model",
        provider: "whisper.cpp",
        model: "test-model",
        reason: "missing-model",
        message: "Download a speech model in Settings → Voice before making a voice call.",
      },
      tts: {
        state: "unavailable",
        provider: "openai",
        reason: "missing-key",
        message: "Add your OpenAI API key in Settings → Voice to use OpenAI voices.",
      },
    };
    const status = yield* service.status(botId);
    assert.deepStrictEqual(status, chat.voiceStatus);
    expect(chat.sends).toHaveLength(0);
  }),
);

function invalidAudioForTest() {
  return new VoiceInvalidAudioError({ message: "The recording isn't valid audio." });
}
