import * as NodeCrypto from "node:crypto";
import { CommandId, MessageId, ThreadId, type OrchestrationV2Run } from "@t3tools/contracts";
import {
  TaskAgentId,
  TaskError,
  type BotCallTurnInput,
  type BotCallTurnResult,
  type BotVoiceCallStatus,
} from "@t3tools/tasks-contracts/v1";
import * as Context from "effect/Context";
import * as DateTime from "effect/DateTime";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";
import {
  isActiveRun,
  ThreadManagementService,
  VoiceEngine,
  type VoiceError,
} from "../../../../apps/server/src/extensionApi.ts";
import { BotService } from "./BotService.ts";

const CALL_TURN_TIMEOUT_MS = 120_000;
const BASE64_PATTERN = /^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$/;

const asError = (cause: unknown) =>
  cause instanceof TaskError
    ? cause
    : new TaskError({ message: "Helm couldn't complete the voice call.", cause });

const mapVoiceError = (cause: VoiceError): TaskError => {
  switch (cause._tag) {
    case "VoiceModelMissingError":
      return new TaskError({ message: cause.message, code: "voice_model_missing" });
    case "VoiceInvalidAudioError":
      return new TaskError({ message: cause.message, code: "voice_invalid_audio" });
    case "VoiceBusyError":
      return new TaskError({ message: cause.message, code: "voice_unavailable" });
    case "VoiceUnavailableError":
      return new TaskError({ message: cause.message, code: "voice_unavailable" });
  }
};

const fail = (message: string, code: string, cause?: unknown) =>
  new TaskError({ message, code, ...(cause === undefined ? {} : { cause }) });

function decodeAudio(input: BotCallTurnInput): Uint8Array {
  const raw = input.audioBase64;
  if (raw.length === 0 || !BASE64_PATTERN.test(raw)) {
    throw fail("The recording isn't valid audio.", "voice_invalid_audio");
  }
  const bytes = new Uint8Array(Buffer.from(raw, "base64"));
  if (bytes.byteLength === 0) {
    throw fail("The recording is empty.", "voice_invalid_audio");
  }
  if (input.audioMimeType === "audio/wav") {
    const isWav =
      bytes.byteLength >= 12 &&
      String.fromCharCode(bytes[0]!, bytes[1]!, bytes[2]!, bytes[3]!) === "RIFF" &&
      String.fromCharCode(bytes[8]!, bytes[9]!, bytes[10]!, bytes[11]!) === "WAVE";
    if (!isWav) throw fail("The recording isn't a WAV file.", "voice_invalid_audio");
  } else if (input.audioMimeType === "audio/pcm") {
    const isWav =
      bytes.byteLength >= 12 &&
      String.fromCharCode(bytes[0]!, bytes[1]!, bytes[2]!, bytes[3]!) === "RIFF" &&
      String.fromCharCode(bytes[8]!, bytes[9]!, bytes[10]!, bytes[11]!) === "WAVE";
    if (isWav) throw fail("The recording is WAV, not raw PCM.", "voice_invalid_audio");
    if (bytes.byteLength % 2 !== 0) {
      throw fail("The PCM audio has an incomplete 16-bit sample.", "voice_invalid_audio");
    }
  }
  return bytes;
}

export class BotVoiceCalls extends Context.Service<
  BotVoiceCalls,
  {
    readonly status: (agentId: TaskAgentId) => Effect.Effect<BotVoiceCallStatus, TaskError>;
    readonly turn: (input: BotCallTurnInput) => Effect.Effect<BotCallTurnResult, TaskError>;
  }
>()("upcomputer/BotVoiceCalls") {}

const make = Effect.gen(function* () {
  const bots = yield* BotService;
  const threads = yield* ThreadManagementService;
  const voice = yield* VoiceEngine;

  const botFor = Effect.fn("BotVoiceCalls.botFor")(function* (agentId: TaskAgentId) {
    return yield* bots
      .get(agentId)
      .pipe(
        Effect.catch((cause) =>
          cause instanceof TaskError && cause.message === "Bot was not found."
            ? Effect.fail(fail("Bot was not found.", "bot_not_found", cause))
            : Effect.fail(fail("Helm couldn't read the bot.", "voice_unavailable", cause)),
        ),
      );
  });

  const status = Effect.fn("BotVoiceCalls.status")(function* (agentId: TaskAgentId) {
    yield* botFor(agentId);
    return yield* voice.status;
  });

  /** The run's final assistant text and failure detail, as BotMentions reads them. */
  const replyText = Effect.fn("BotVoiceCalls.replyText")(function* (
    botThreadId: ThreadId,
    run: OrchestrationV2Run,
  ) {
    const records = yield* threads.getThreadRecords(botThreadId, ["messages", "turnItems"], {
      messageRoles: ["assistant"],
      messageRunIds: [run.id],
      turnItemRunId: run.id,
      turnItemTypes: ["error"],
    });
    const reply = records.messages
      .filter((message) => message.runId === run.id && message.text.trim().length > 0)
      .toSorted(
        (a, b) =>
          DateTime.toEpochMillis(b.createdAt) - DateTime.toEpochMillis(a.createdAt) ||
          DateTime.toEpochMillis(b.updatedAt) - DateTime.toEpochMillis(a.updatedAt),
      )[0]?.text;
    const failure = records.turnItems
      .filter((item) => item.runId === run.id && item.type === "error")
      .toSorted((a, b) => b.ordinal - a.ordinal)[0];
    return {
      reply: reply?.trim(),
      failure: failure?.type === "error" ? failure.failure.message : undefined,
    };
  });

  const turn = Effect.fn("BotVoiceCalls.turn")(function* (input: BotCallTurnInput) {
    const bot = yield* botFor(input.agentId);
    const audio = yield* Effect.try({
      try: () => decodeAudio(input),
      catch: (cause) => asError(cause),
    });
    const chat = yield* threads
      .getThreadRecords(bot.threadId, ["runs"])
      .pipe(
        Effect.mapError(() =>
          fail("Helm couldn't read the bot's chat. Try again.", "voice_unavailable"),
        ),
      );
    if (chat.runs.some((run) => isActiveRun(run) || run.status === "queued")) {
      return yield* fail(
        "This bot is busy with another turn. Wait for it to finish and try the call again.",
        "harness_busy",
      );
    }
    const userText = (yield* voice.stt(audio).pipe(Effect.mapError(mapVoiceError))).trim();
    if (userText.length === 0) {
      return yield* fail(
        "Helm didn't hear any speech in the recording. Try again.",
        "voice_no_speech",
      );
    }
    const id = NodeCrypto.randomUUID();
    const sent = yield* threads
      .sendToThread({
        projectId: chat.thread.projectId,
        commandId: CommandId.make(`bot:voice:${id}`),
        threadId: bot.threadId,
        messageId: MessageId.make(`bot:voice:${id}`),
        text: userText,
        attachments: [],
        mode: "auto",
        createdBy: "user",
        creationSource: "web",
      })
      .pipe(
        Effect.mapError((cause) =>
          fail("Helm couldn't send the message to the bot.", "voice_unavailable", cause),
        ),
      );
    const waited = yield* threads
      .waitForThread({
        projectId: chat.thread.projectId,
        threadId: bot.threadId,
        runId: sent.run.id,
        timeoutMs: CALL_TURN_TIMEOUT_MS,
      })
      .pipe(
        Effect.mapError((cause) =>
          fail("Helm couldn't wait for the bot's reply.", "voice_unavailable", cause),
        ),
      );
    if (waited.timedOut) {
      return yield* fail("The bot took too long to reply.", "voice_timeout");
    }
    const run = waited.resultRun ?? waited.run;
    if (run === null) {
      return yield* fail(
        "The bot finished without a reply. Your message is in its chat.",
        "voice_unavailable",
      );
    }
    if (run.status === "failed") {
      const { failure } = yield* replyText(bot.threadId, run).pipe(
        Effect.orElseSucceed(() => ({ reply: undefined, failure: undefined })),
      );
      return yield* fail(
        failure
          ? `The bot's reply failed: ${failure}`
          : "The bot's reply failed. Your message is in its chat.",
        "voice_unavailable",
      );
    }
    if (run.status !== "completed") {
      return yield* fail(
        "The bot's reply stopped before it finished. Your message is in its chat.",
        "voice_unavailable",
      );
    }
    const { reply } = yield* replyText(bot.threadId, run).pipe(
      Effect.mapError(() =>
        fail(
          "Helm couldn't read the bot's reply. Your message is in its chat.",
          "voice_unavailable",
        ),
      ),
    );
    if (reply === undefined) {
      return yield* fail(
        "The bot finished without a written reply. Your message is in its chat.",
        "voice_unavailable",
      );
    }
    const spoken = yield* voice.tts(reply).pipe(Effect.mapError(mapVoiceError));
    if (spoken.audio.byteLength === 0) {
      return yield* fail("The spoken reply was empty.", "voice_unavailable");
    }
    return {
      userText,
      replyText: reply,
      audioBase64: Buffer.from(spoken.audio).toString("base64"),
      audioMimeType: spoken.mimeType,
    };
  });

  return BotVoiceCalls.of({ status, turn });
});

export const layer = Layer.effect(BotVoiceCalls, make);
