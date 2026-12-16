import { describe, expect, it, vi } from "vite-plus/test";
import type {
  BotCallTurnResult,
  BotVoiceCallStatus,
  TaskAgentId,
} from "@t3tools/tasks-contracts/v1";
import {
  VoiceCallController,
  type CallAudioPlayback,
  type VoiceCallControllerDependencies,
} from "./callController.ts";
import type { VoiceCallCaptureResult, VoiceCallCaptureSession } from "./capture.ts";

const readyStatus: BotVoiceCallStatus = {
  stt: { state: "ready", provider: "whisper.cpp", model: "small" },
  tts: { state: "ready", provider: "local", model: "en_US-amy" },
};

const reply: BotCallTurnResult = {
  userText: "How is the build?",
  replyText: "All green.",
  audioBase64: "AAAA",
  audioMimeType: "audio/wav",
};

const captureResult: VoiceCallCaptureResult = {
  audioBase64: "AAAA",
  durationMs: 1_500,
  reason: "silence",
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

interface FakeCapture {
  readonly callbacks: {
    onLevel?: (level: number) => void;
    onSpeechChange?: (speaking: boolean) => void;
    onComplete: (result: VoiceCallCaptureResult) => void;
    onError: (error: unknown) => void;
  };
  readonly session: VoiceCallCaptureSession;
  finished: number;
  cancelled: number;
  complete(result?: VoiceCallCaptureResult): void;
  error(error: unknown): void;
}

function makeHarness(overrides: Partial<VoiceCallControllerDependencies> = {}) {
  const captures: Array<FakeCapture> = [];
  const playbacks: Array<{
    play: ReturnType<typeof vi.fn>;
    stop: ReturnType<typeof vi.fn>;
    dispose: ReturnType<typeof vi.fn>;
    playback: CallAudioPlayback;
    end(): void;
    refuse(error: unknown): void;
  }> = [];
  const callStatus = vi.fn(async () => readyStatus);
  const callTurn = vi.fn(async () => reply);
  const createdPlaybacks: Array<BotCallTurnResult> = [];
  let pendingPlay: {
    resolve: () => void;
    reject: (error: unknown) => void;
  } | null = null;

  const startCapture = vi.fn((callbacks: FakeCapture["callbacks"]) => {
    const entry: FakeCapture = {
      callbacks,
      finished: 0,
      cancelled: 0,
      complete: (result = captureResult) => callbacks.onComplete(result),
      error: (error) => callbacks.onError(error),
      session: {
        finish: () => {
          entry.finished += 1;
          callbacks.onComplete(captureResult);
        },
        cancel: () => {
          entry.cancelled += 1;
        },
      },
    };
    captures.push(entry);
    return entry.session;
  });

  const createPlayback = vi.fn((result: { audioBase64: string; audioMimeType: string }) => {
    createdPlaybacks.push(result as BotCallTurnResult);
    const play = vi.fn(() => {
      const attempt = deferred<void>();
      pendingPlay = { resolve: attempt.resolve, reject: attempt.reject };
      return attempt.promise;
    });
    const playback: CallAudioPlayback = {
      play,
      stop: vi.fn(),
      dispose: vi.fn(() => pendingPlay?.resolve()),
    };
    const entry = {
      play,
      stop: playback.stop as ReturnType<typeof vi.fn>,
      dispose: playback.dispose as ReturnType<typeof vi.fn>,
      playback,
      end: () => pendingPlay?.resolve(),
      refuse: (error: unknown) => pendingPlay?.reject(error),
    };
    playbacks.push(entry);
    return playback;
  });

  const deps: VoiceCallControllerDependencies = {
    agentId: "agent-1" as TaskAgentId,
    callStatus,
    callTurn,
    startCapture,
    createPlayback,
    thinkingDelayMs: 5,
    ...overrides,
  };
  const controller = new VoiceCallController(deps);
  const flush = () =>
    new Promise<void>((resolve) => {
      queueMicrotask(() => queueMicrotask(() => queueMicrotask(resolve)));
    });
  return {
    controller,
    captures,
    playbacks,
    createdPlaybacks,
    callStatus,
    callTurn,
    startCapture,
    createPlayback,
    flush,
  };
}

describe("voice call controller", () => {
  it("starts listening when both STT and TTS are ready", async () => {
    const h = makeHarness();
    h.controller.start();
    expect(h.controller.getState().phase).toBe("connecting");
    await h.flush();
    expect(h.controller.getState().phase).toBe("listening");
    expect(h.controller.getState().status).toEqual(readyStatus);
    expect(h.captures).toHaveLength(1);
  });

  it("stays unavailable with the status details when STT or TTS is not ready", async () => {
    const missing: BotVoiceCallStatus = {
      stt: { state: "missing-model", provider: "whisper.cpp", message: "Download a model." },
      tts: { state: "ready", provider: "local" },
    };
    const h = makeHarness({ callStatus: vi.fn(async () => missing) });
    h.controller.start();
    await h.flush();
    const state = h.controller.getState();
    expect(state.phase).toBe("unavailable");
    expect(state.status).toEqual(missing);
    expect(state.statusError).toBeNull();
    expect(h.captures).toHaveLength(0);
  });

  it("surfaces a failed status check and retries it", async () => {
    const callStatus = vi
      .fn()
      .mockRejectedValueOnce({ code: "bot_not_found", message: "Bot was not found." })
      .mockResolvedValueOnce(readyStatus);
    const h = makeHarness({ callStatus });
    h.controller.start();
    await h.flush();
    expect(h.controller.getState().phase).toBe("unavailable");
    expect(h.controller.getState().statusError).toEqual({
      code: "bot_not_found",
      detail: "Bot was not found.",
      source: "status",
    });
    h.controller.refreshStatus();
    await h.flush();
    expect(h.controller.getState().phase).toBe("listening");
  });

  it("runs a full turn: capture, callTurn, append texts, play, then listen again", async () => {
    const h = makeHarness();
    h.controller.start();
    await h.flush();
    const first = h.captures[0]!;
    first.complete();
    expect(h.callTurn).toHaveBeenCalledWith({
      agentId: "agent-1" as TaskAgentId,
      audioBase64: "AAAA",
      audioMimeType: "audio/pcm",
    });
    expect(h.controller.getState().phase).toBe("processing");
    await h.flush();
    const state = h.controller.getState();
    expect(state.phase).toBe("playing");
    expect(state.turns).toEqual([
      { id: 1, userText: "How is the build?", replyText: "All green." },
    ]);
    expect(h.createPlayback).toHaveBeenCalledWith({
      audioBase64: "AAAA",
      audioMimeType: "audio/wav",
    });
    const playback = h.playbacks[0]!;
    expect(playback.play).toHaveBeenCalledTimes(1);
    playback.end();
    await h.flush();
    expect(h.controller.getState().phase).toBe("listening");
    expect(h.captures).toHaveLength(2);
    expect(playback.dispose).toHaveBeenCalled();
    expect(h.controller.getState().turns).toHaveLength(1);
  });

  it("shows thinking after the delay while callTurn is pending", async () => {
    vi.useFakeTimers();
    try {
      const pending = deferred<BotCallTurnResult>();
      const h = makeHarness({ callTurn: vi.fn(() => pending.promise), thinkingDelayMs: 100 });
      h.controller.start();
      await vi.advanceTimersByTimeAsync(0);
      h.captures[0]!.complete();
      expect(h.controller.getState().phase).toBe("processing");
      await vi.advanceTimersByTimeAsync(100);
      expect(h.controller.getState().phase).toBe("thinking");
      pending.resolve(reply);
      await vi.advanceTimersByTimeAsync(0);
      expect(h.controller.getState().phase).toBe("playing");
    } finally {
      vi.useRealTimers();
    }
  });

  it("ends the turn manually and ignores repeated end/send clicks", async () => {
    const pending = deferred<BotCallTurnResult>();
    const callTurn = vi.fn(() => pending.promise);
    const h = makeHarness({ callTurn });
    h.controller.start();
    await h.flush();
    const capture = h.captures[0]!;
    h.controller.endTurn();
    h.controller.endTurn();
    expect(capture.finished).toBe(1);
    await h.flush();
    capture.complete();
    h.controller.endTurn();
    expect(callTurn).toHaveBeenCalledTimes(1);
  });

  it("does not send an empty recording", async () => {
    const h = makeHarness();
    h.controller.start();
    await h.flush();
    h.captures[0]!.complete({ audioBase64: "", durationMs: 0, reason: "manual" });
    await h.flush();
    expect(h.callTurn).not.toHaveBeenCalled();
    expect(h.controller.getState().phase).toBe("ready");
    expect(h.controller.getState().error?.code).toBe("voice_no_speech");
  });

  it.each([
    ["harness_busy", "This bot is busy."],
    ["voice_model_missing", "A voice model is missing."],
    ["voice_no_speech", "Helm didn't hear any speech."],
    ["voice_timeout", "The bot took too long to reply."],
    ["voice_unavailable", "Voice is unavailable."],
    ["voice_invalid_audio", "Invalid audio."],
    ["bot_not_found", "Bot was not found."],
  ])("surfaces %s as a recoverable turn error", async (code, message) => {
    const h = makeHarness({ callTurn: vi.fn(async () => Promise.reject({ code, message })) });
    h.controller.start();
    await h.flush();
    h.captures[0]!.complete();
    await h.flush();
    const state = h.controller.getState();
    expect(state.phase).toBe("ready");
    expect(state.error).toEqual({ code, detail: message, source: "turn" });
    expect(state.turns).toEqual([]);
    expect(h.createPlayback).not.toHaveBeenCalled();
    expect(h.captures).toHaveLength(1);
    h.controller.speakAgain();
    expect(h.captures).toHaveLength(2);
    expect(h.controller.getState().error).toBeNull();
  });

  it.each([
    ["NotAllowedError", "microphone_permission"],
    ["NotFoundError", "microphone_not_found"],
    ["NotReadableError", "microphone_busy"],
    ["NotSupportedError", "microphone_unsupported"],
  ])("reports microphone failure %s and allows retry", async (name, code) => {
    const h = makeHarness();
    h.controller.start();
    await h.flush();
    h.captures[0]!.error({ name });
    expect(h.controller.getState().phase).toBe("ready");
    expect(h.controller.getState().error).toMatchObject({ code, source: "microphone" });
    h.controller.speakAgain();
    expect(h.captures).toHaveLength(2);
  });

  it("handles autoplay refusal and resumes playback on user action", async () => {
    const h = makeHarness();
    h.controller.start();
    await h.flush();
    h.captures[0]!.complete();
    await h.flush();
    const playback = h.playbacks[0]!;
    playback.refuse({ name: "NotAllowedError" });
    await h.flush();
    expect(h.controller.getState().autoplayBlocked).toBe(true);
    expect(h.controller.getState().phase).toBe("playing");
    expect(h.captures).toHaveLength(1);
    h.controller.resumePlayback();
    expect(playback.play).toHaveBeenCalledTimes(2);
    expect(h.controller.getState().autoplayBlocked).toBe(false);
    playback.end();
    await h.flush();
    expect(h.controller.getState().phase).toBe("listening");
    expect(h.captures).toHaveLength(2);
  });

  it("stops playback without listening again", async () => {
    const h = makeHarness();
    h.controller.start();
    await h.flush();
    h.captures[0]!.complete();
    await h.flush();
    const playback = h.playbacks[0]!;
    h.controller.stopPlayback();
    expect(playback.dispose).toHaveBeenCalled();
    expect(h.controller.getState().phase).toBe("ready");
    expect(h.controller.getState().autoplayBlocked).toBe(false);
    await h.flush();
    expect(h.controller.getState().phase).toBe("ready");
    expect(h.captures).toHaveLength(1);
  });

  it("reports a playback failure without listening again", async () => {
    const h = makeHarness();
    h.controller.start();
    await h.flush();
    h.captures[0]!.complete();
    await h.flush();
    h.playbacks[0]!.refuse(new Error("The reply audio could not be played."));
    await h.flush();
    const state = h.controller.getState();
    expect(state.phase).toBe("ready");
    expect(state.error).toMatchObject({ code: "playback_failed", source: "turn" });
    expect(state.turns).toHaveLength(1);
  });

  it("cleans up the microphone, playback and late replies on dispose", async () => {
    const pendingTurn = deferred<BotCallTurnResult>();
    const h = makeHarness({ callTurn: vi.fn(() => pendingTurn.promise) });
    h.controller.start();
    await h.flush();
    h.controller.dispose();
    expect(h.captures[0]!.cancelled).toBe(1);
    h.controller.dispose();
    expect(h.captures[0]!.cancelled).toBe(1);
    pendingTurn.resolve(reply);
    await h.flush();
    expect(h.controller.getState().turns).toEqual([]);
    expect(h.createPlayback).not.toHaveBeenCalled();

    const playing = makeHarness();
    playing.controller.start();
    await playing.flush();
    playing.captures[0]!.complete();
    await playing.flush();
    playing.controller.dispose();
    expect(playing.playbacks[0]!.dispose).toHaveBeenCalled();
    await playing.flush();
    expect(playing.controller.getState().phase).toBe("playing");
    expect(playing.captures).toHaveLength(1);
  });

  it("restarts cleanly when mount effects are replayed", async () => {
    const h = makeHarness();
    h.controller.start();
    await h.flush();
    expect(h.controller.getState().phase).toBe("listening");
    h.controller.dispose();
    expect(h.captures[0]!.cancelled).toBe(1);
    h.controller.start();
    await h.flush();
    expect(h.controller.getState().phase).toBe("listening");
    expect(h.captures).toHaveLength(2);
  });
});
