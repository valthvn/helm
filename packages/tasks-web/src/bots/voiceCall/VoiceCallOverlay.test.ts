import type { Bot, BotCallTurnResult, BotVoiceCallStatus } from "@t3tools/tasks-contracts/v1";
import { TaskAgentId } from "@t3tools/tasks-contracts/v1";
import { EnvironmentId } from "@t3tools/contracts";
import { act, createElement, type ReactNode } from "react";
import { create, type ReactTestInstance, type ReactTestRenderer } from "react-test-renderer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test";

import type { VoiceCallCaptureCallbacks, VoiceCallCaptureResult } from "./capture.ts";

interface FakeCapture {
  readonly callbacks: VoiceCallCaptureCallbacks;
  readonly finish: ReturnType<typeof vi.fn>;
  readonly cancel: ReturnType<typeof vi.fn>;
}

interface FakePlayback {
  readonly result: { readonly audioBase64: string; readonly audioMimeType: string };
  readonly resolve: () => void;
  readonly reject: (error: unknown) => void;
  readonly play: ReturnType<typeof vi.fn>;
  readonly stop: ReturnType<typeof vi.fn>;
  readonly dispose: ReturnType<typeof vi.fn>;
}

const state = vi.hoisted(() => ({
  callStatus: vi.fn(),
  callTurn: vi.fn(),
  captures: [] as FakeCapture[],
  playbacks: [] as FakePlayback[],
  keydown: new Set<(event: { key: string; preventDefault(): void }) => void>(),
}));

const readyStatus: BotVoiceCallStatus = {
  stt: { state: "ready", provider: "whisper.cpp", model: "small" },
  tts: { state: "ready", provider: "local", model: "en_US-amy" },
};

const captureResult: VoiceCallCaptureResult = {
  audioBase64: "AAAA",
  durationMs: 1_500,
  reason: "silence",
};

const reply: BotCallTurnResult = {
  userText: "How is the build?",
  replyText: "All green.",
  audioBase64: "BBBB",
  audioMimeType: "audio/wav",
};

const bot = {
  agent: { id: TaskAgentId.make("bot-1"), name: "Nova" },
  appearance: null,
} as unknown as Bot;

vi.mock("react-dom", () => ({
  createPortal: (node: ReactNode) => node,
}));
vi.mock("gt-react", async (importOriginal) => {
  const actual = await importOriginal<typeof import("gt-react")>();
  return {
    ...actual,
    useGT: () => (message: string, values?: Record<string, unknown>) =>
      Object.entries(values ?? {}).reduce(
        (text, [key, value]) => text.replace(`{${key}}`, String(value)),
        message,
      ),
  };
});
vi.mock("../botData.tsx", () => ({
  BotAvatar: () => null,
}));
vi.mock("../../../../../apps/web/src/components/errors/ErrorDetails.tsx", () => ({
  ErrorDetails: ({ detail }: { readonly detail?: string | null }) =>
    detail ? createElement("span", null, detail) : null,
}));
vi.mock("../../../../../apps/web/src/components/ui/button.tsx", () => ({
  Button: ({
    children,
    variant: _variant,
    size: _size,
    ...props
  }: {
    readonly children?: ReactNode;
    readonly variant?: string;
    readonly size?: string;
    readonly [key: string]: unknown;
  }) => createElement("button", props, children),
}));
vi.mock("../../environmentApi.ts", () => ({
  readTasksWebClient: () => ({
    bots: {
      callStatus: state.callStatus,
      callTurn: state.callTurn,
    },
  }),
}));
vi.mock("./capture.ts", () => ({
  startVoiceCallCapture: (callbacks: VoiceCallCaptureCallbacks) => {
    const finish = vi.fn(() => callbacks.onComplete(captureResult));
    const cancel = vi.fn();
    state.captures.push({ callbacks, finish, cancel });
    return { finish, cancel };
  },
}));
vi.mock("./playback.ts", () => ({
  createAudioPlayback: (result: {
    readonly audioBase64: string;
    readonly audioMimeType: string;
  }) => {
    let resolve!: () => void;
    let reject!: (error: unknown) => void;
    const promise = new Promise<void>((res, rej) => {
      resolve = res;
      reject = rej;
    });
    const play = vi.fn(() => promise);
    const stop = vi.fn();
    const dispose = vi.fn(() => resolve());
    state.playbacks.push({ result, resolve, reject, play, stop, dispose });
    return { play, stop, dispose };
  },
}));

import { VoiceCallOverlay } from "./VoiceCallOverlay.tsx";

let renderer: ReactTestRenderer | undefined;

const flush = async () => {
  await act(async () => {
    for (let index = 0; index < 6; index++) await Promise.resolve();
  });
};

function textContent(node: ReactTestInstance | string): string {
  if (typeof node === "string") return node;
  return node.children.map((child) => textContent(child)).join("");
}

function renderedText(): string {
  return textContent(renderer!.root);
}

function findButton(label: string): ReactTestInstance {
  const button = renderer!.root
    .findAll((node) => node.type === "button")
    .find((node) => textContent(node).trim() === label);
  if (!button) throw new Error(`No button named ${label}`);
  return button;
}

function findPanel(): ReactTestInstance {
  const panel = renderer!.root.find(
    (node) => typeof node.type === "string" && node.props["data-voice-call-panel"] !== undefined,
  );
  return panel;
}

async function click(label: string) {
  const button = findButton(label);
  await act(async () => {
    button.props.onClick({ preventDefault() {} });
  });
  await flush();
}

async function mount() {
  const onClose = vi.fn();
  const onOpenSettings = vi.fn();
  await act(async () => {
    renderer = create(
      createElement(VoiceCallOverlay, {
        environmentId: EnvironmentId.make("env-1"),
        bot,
        onClose,
        onOpenSettings,
      }),
    );
  });
  await flush();
  return { onClose, onOpenSettings };
}

function completeCapture(result: VoiceCallCaptureResult = captureResult) {
  const capture = state.captures.at(-1);
  if (!capture) throw new Error("No active capture");
  act(() => capture.callbacks.onComplete(result));
}

function pressKeyOnPanel(key: string, insidePanel = true) {
  const panel = findPanel();
  const event = {
    key,
    preventDefault: vi.fn(),
    defaultPrevented: false,
    currentTarget: { contains: () => insidePanel },
    target: {},
  };
  act(() => {
    panel.props.onKeyDown(event);
  });
  return event;
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("document", {});
  vi.stubGlobal("window", {
    addEventListener: (
      type: string,
      listener: (event: { key: string; preventDefault(): void }) => void,
    ) => {
      if (type === "keydown") state.keydown.add(listener);
    },
    removeEventListener: (
      type: string,
      listener: (event: { key: string; preventDefault(): void }) => void,
    ) => {
      if (type === "keydown") state.keydown.delete(listener);
    },
  });
  state.callStatus.mockReset();
  state.callTurn.mockReset();
  state.captures = [];
  state.playbacks = [];
  state.keydown.clear();
  state.callStatus.mockResolvedValue(readyStatus);
  state.callTurn.mockResolvedValue(reply);
});

afterEach(() => {
  if (renderer) act(() => renderer!.unmount());
  renderer = undefined;
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("VoiceCallOverlay", () => {
  it("renders a compact non-modal floating panel with a scrollable transcript", async () => {
    await mount();
    const panel = findPanel();
    expect(panel.props.role).toBe("dialog");
    expect(panel.props["aria-modal"]).toBe("false");
    expect(panel.props.tabIndex).toBe(-1);
    expect(panel.props["data-voice-call-panel"]).toBeTruthy();
    const className = String(panel.props.className);
    expect(className).toContain("dialog-glass");
    expect(className).toContain("fixed");
    expect(className).toContain("z-40");
    expect(className).toContain("[-webkit-app-region:no-drag]");
    expect(className).not.toContain("inset-0");
    expect(panel.props.style).toBeUndefined();

    const title = renderer!.root.findByType("h2");
    expect(panel.props["aria-labelledby"]).toBe(title.props.id);
    expect(textContent(title)).toBe("Nova");
    expect(panel.findAll((node) => node.props?.role === "status")).toHaveLength(1);

    const backdrop = renderer!.root.findAll(
      (node) =>
        node.props?.style?.backgroundColor === "var(--helm-backdrop)" ||
        (typeof node.props?.className === "string" &&
          node.props.className.includes("dialog-backdrop")),
    );
    expect(backdrop).toHaveLength(0);

    const transcript = panel.findAll(
      (node) =>
        typeof node.type === "string" &&
        typeof node.props.className === "string" &&
        node.props.className.includes("overflow-y-auto"),
    );
    expect(transcript).toHaveLength(1);
    expect(transcript[0]!.props.className).toContain("max-h-");
    expect(state.keydown.size).toBe(0);
  });

  it("shows a full turn with the user text, reply text and playback, then listens again", async () => {
    await mount();
    expect(state.captures).toHaveLength(1);
    expect(renderedText()).toContain("Listening…");
    expect(renderedText()).toContain("Speak now");

    completeCapture();
    await flush();

    expect(state.callTurn).toHaveBeenCalledWith({
      agentId: "bot-1",
      audioBase64: "AAAA",
      audioMimeType: "audio/pcm",
    });
    expect(state.playbacks).toHaveLength(1);
    expect(state.playbacks[0]!.result).toEqual({
      audioBase64: "BBBB",
      audioMimeType: "audio/wav",
    });
    expect(renderedText()).toContain("How is the build?");
    expect(renderedText()).toContain("All green.");
    expect(renderedText()).toContain("Speaking…");
    expect(renderedText()).not.toContain("How is the build?How is the build?");

    act(() => state.playbacks[0]!.resolve());
    await flush();
    expect(state.captures).toHaveLength(2);
    expect(renderedText()).toContain("Listening…");
  });

  it("shows the status issues and settings action when speech or voice is not ready", async () => {
    state.callStatus.mockResolvedValue({
      stt: { state: "missing-model", provider: "whisper.cpp", message: "Download a model." },
      tts: { state: "ready", provider: "local" },
    } satisfies BotVoiceCallStatus);
    const { onOpenSettings } = await mount();
    expect(state.captures).toHaveLength(0);
    expect(renderedText()).toContain("Speech recognition isn't ready");
    expect(renderedText()).toContain(
      "Download a speech recognition model in Voice settings before calling.",
    );
    await click("Check again");
    expect(state.callStatus).toHaveBeenCalledTimes(2);
    await click("Voice settings");
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
  });

  it("surfaces harness_busy without adding a turn and allows speaking again", async () => {
    state.callTurn.mockRejectedValue({ code: "harness_busy", message: "This bot is busy." });
    await mount();
    completeCapture();
    await flush();

    expect(renderedText()).toContain("The bot is busy");
    expect(renderedText()).toContain(
      "This bot is already working on another turn. Wait for it to finish, or keep talking in the chat.",
    );
    expect(renderedText()).not.toContain("All green.");
    expect(state.playbacks).toHaveLength(0);
    await click("Speak again");
    expect(state.captures).toHaveLength(2);
  });

  it("guides to Voice settings when voice_model_missing is returned", async () => {
    state.callTurn.mockRejectedValue({ code: "voice_model_missing", message: "Install Piper." });
    const { onOpenSettings } = await mount();
    completeCapture();
    await flush();

    expect(renderedText()).toContain("A voice is missing");
    expect(renderedText()).toContain(
      "Install Piper and a voice model, or add an OpenAI API key in Voice settings.",
    );
    await click("Voice settings");
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
  });

  it("surfaces voice_no_speech for an empty recording without calling the bot", async () => {
    await mount();
    completeCapture({ audioBase64: "", durationMs: 0, reason: "manual" });
    await flush();

    expect(state.callTurn).not.toHaveBeenCalled();
    expect(renderedText()).toContain("No speech detected");
    expect(renderedText()).toContain("Try again and speak a little closer to the microphone.");
    await click("Speak again");
    expect(state.captures).toHaveLength(2);
  });

  it("reports a refused microphone and retries from the button", async () => {
    await mount();
    act(() => state.captures[0]!.callbacks.onError({ name: "NotAllowedError" }));
    await flush();

    expect(renderedText()).toContain("Microphone access is blocked");
    expect(renderedText()).toContain(
      "Allow the microphone for Helm in your system or browser settings, then try again.",
    );
    await click("Try microphone again");
    expect(state.captures).toHaveLength(2);
  });

  it("cancels the microphone when hanging up while listening", async () => {
    const { onClose } = await mount();
    const capture = state.captures[0]!;
    await click("Hang up");
    expect(capture.cancel).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("disposes playback on hang up and ignores its late completion", async () => {
    const { onClose } = await mount();
    completeCapture();
    await flush();
    const playback = state.playbacks[0]!;
    await click("Hang up");
    expect(playback.dispose).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
    act(() => playback.resolve());
    await flush();
    expect(state.captures).toHaveLength(1);
  });

  it("closes on Escape only from inside the panel and when no turn is active", async () => {
    const { onClose } = await mount();
    expect(state.keydown.size).toBe(0);

    const outsideEscape = pressKeyOnPanel("Escape", false);
    expect(outsideEscape.preventDefault).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    const listeningEscape = pressKeyOnPanel("Escape");
    expect(listeningEscape.preventDefault).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(state.captures[0]!.cancel).toHaveBeenCalledTimes(1);
  });

  it("does not close on panel Escape while processing, thinking or playing", async () => {
    vi.useFakeTimers();
    let pendingResolve!: (value: BotCallTurnResult) => void;
    state.callTurn.mockReturnValue(
      new Promise<BotCallTurnResult>((resolve) => {
        pendingResolve = resolve;
      }),
    );
    const { onClose } = await mount();
    completeCapture();
    await flush();
    expect(renderedText()).toContain("Sending your recording");

    const processingEscape = pressKeyOnPanel("Escape");
    expect(processingEscape.preventDefault).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    act(() => vi.advanceTimersByTime(800));
    await flush();
    expect(renderedText()).toContain("Thinking…");
    const thinkingEscape = pressKeyOnPanel("Escape");
    expect(thinkingEscape.preventDefault).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    pendingResolve(reply);
    await flush();
    expect(renderedText()).toContain("Speaking…");
    expect(renderedText()).toContain("All green.");
    const playingEscape = pressKeyOnPanel("Escape");
    expect(playingEscape.preventDefault).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    act(() => state.playbacks[0]!.resolve());
    await flush();
    expect(renderedText()).toContain("Listening…");
    const listeningEscape = pressKeyOnPanel("Escape");
    expect(listeningEscape.preventDefault).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
