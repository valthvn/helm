import {
  VOICE_CALL_MAX_AUDIO_BASE64_CHARS,
  VOICE_CALL_MAX_TTS_AUDIO_BASE64_CHARS,
} from "@t3tools/contracts";
import * as Schema from "effect/Schema";
import { assert, test } from "vite-plus/test";

import { TaskAgentId } from "./agents.ts";
import {
  BOTS_RPC_METHODS,
  BotAppearance,
  BotCallTurnInput,
  BotCallTurnResult,
  BotVoiceCallStatus,
  botPortraitIds,
  defaultBotPortrait,
} from "./bots.ts";

const decodeAppearance = Schema.decodeUnknownSync(BotAppearance);
const decodeCallTurnInput = Schema.decodeUnknownSync(BotCallTurnInput);
const decodeCallTurnResult = Schema.decodeUnknownSync(BotCallTurnResult);
const decodeVoiceCallStatus = Schema.decodeUnknownSync(BotVoiceCallStatus);

test("a bot without a picked portrait keeps the one its id derives", () => {
  // Pinned so a reordered catalog cannot change the faces of existing bots.
  assert.equal(defaultBotPortrait("bot:alpha"), "rembrandt");
  assert.equal(defaultBotPortrait("bot:3f2a9c1e-7d4b-4e8a-9c2f-1a2b3c4d5e6f"), "son-of-man");
  const derived = new Set(
    Array.from({ length: 400 }, (_, index) => defaultBotPortrait(`bot:${index}`)),
  );
  assert.equal(derived.size, botPortraitIds.length);
});

test("appearance decodes with or without a portrait, but not an unknown one", () => {
  const character = { shape: "capsule", color: "blue", accessory: "none" } as const;
  assert.deepStrictEqual(decodeAppearance(character), character);
  assert.deepStrictEqual(decodeAppearance({ ...character, portrait: "frida" }), {
    ...character,
    portrait: "frida",
  });
  assert.throws(() => decodeAppearance({ ...character, portrait: "unknown" }));
});

test("appearance decodes with or without a style, but not an unknown one", () => {
  const character = { shape: "capsule", color: "blue", accessory: "none" } as const;
  assert.deepStrictEqual(decodeAppearance({ ...character, style: "character" }), {
    ...character,
    style: "character",
  });
  assert.throws(() => decodeAppearance({ ...character, style: "unknown" }));
});

test("voice call schemas validate audio, reply and readiness shapes", () => {
  const agentId = TaskAgentId.make("bot:alpha");
  const input = {
    agentId,
    audioBase64: "AAAA",
    audioMimeType: "audio/pcm" as const,
  };
  assert.deepStrictEqual(decodeCallTurnInput(input), input);
  // Empty audio passes the wire shape so the service can return voice_invalid_audio.
  assert.deepStrictEqual(decodeCallTurnInput({ agentId, audioBase64: "" }), {
    agentId,
    audioBase64: "",
  });
  assert.throws(() => decodeCallTurnInput({ ...input, audioMimeType: "audio/mpeg" }));
  assert.throws(() =>
    decodeCallTurnInput({
      ...input,
      audioBase64: "A".repeat(VOICE_CALL_MAX_AUDIO_BASE64_CHARS + 1),
    }),
  );

  const result = {
    userText: "Hi",
    replyText: "Hello there.",
    audioBase64: "AAAA",
    audioMimeType: "audio/wav" as const,
  };
  assert.deepStrictEqual(decodeCallTurnResult(result), result);
  assert.deepStrictEqual(
    decodeCallTurnResult({ ...result, audioMimeType: "audio/mpeg" }).audioMimeType,
    "audio/mpeg",
  );
  assert.throws(() => decodeCallTurnResult({ ...result, userText: "   " }));
  assert.throws(() => decodeCallTurnResult({ ...result, replyText: "" }));
  assert.throws(() => decodeCallTurnResult({ ...result, audioBase64: "" }));
  assert.throws(() => decodeCallTurnResult({ ...result, audioMimeType: "audio/pcm" }));
  assert.throws(() =>
    decodeCallTurnResult({
      ...result,
      audioBase64: "A".repeat(VOICE_CALL_MAX_TTS_AUDIO_BASE64_CHARS + 1),
    }),
  );

  const status = {
    stt: { state: "ready" as const, provider: "whisper.cpp", model: "test-model" },
    tts: {
      state: "missing-model" as const,
      provider: "local" as const,
      reason: "missing-piper-binary",
      message: "Install Piper.",
    },
  };
  assert.deepStrictEqual(decodeVoiceCallStatus(status), status);
  assert.throws(() =>
    decodeVoiceCallStatus({
      ...status,
      tts: { ...status.tts, provider: "xai" },
    }),
  );
  assert.throws(() =>
    decodeVoiceCallStatus({
      ...status,
      stt: { ...status.stt, state: "broken" },
    }),
  );

  assert.equal(BOTS_RPC_METHODS.callStatus, "upcomputer.bots.v1.callStatus");
  assert.equal(BOTS_RPC_METHODS.callTurn, "upcomputer.bots.v1.callTurn");
});
