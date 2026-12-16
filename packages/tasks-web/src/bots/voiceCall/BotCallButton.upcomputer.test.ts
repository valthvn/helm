import { scopeThreadRef, scopedThreadKey } from "@t3tools/client-runtime/environment";
import { EnvironmentId, ThreadId } from "@t3tools/contracts";
import type { Bot } from "@t3tools/tasks-contracts/v1";
import { TaskAgentId } from "@t3tools/tasks-contracts/v1";
import { act, createElement, type ReactElement, type ReactNode } from "react";
import { create, type ReactTestRenderer } from "react-test-renderer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test";

const state = vi.hoisted(() => ({
  bots: [] as ReadonlyArray<{
    readonly agent: { readonly name: string };
    readonly threadId: string;
  }>,
  loaded: true,
  enabled: true,
  canCall: true,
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
  useBots: () => ({ bots: state.bots, loaded: state.loaded, enabled: state.enabled }),
}));
vi.mock("../../../../../apps/web/src/extensionApi.ts", () => ({
  useExperimentalFeatureRpcPermission: () => state.canCall,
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
vi.mock("../../../../../apps/web/src/components/ui/tooltip.tsx", () => ({
  Tooltip: ({ children }: { readonly children?: ReactNode }) =>
    createElement("span", null, children),
  TooltipTrigger: ({
    render,
    children,
  }: {
    readonly render?: ReactElement<Record<string, unknown>>;
    readonly children?: ReactNode;
  }) =>
    render
      ? createElement(render.type, render.props, children)
      : createElement("span", null, children),
  TooltipPopup: ({ children }: { readonly children?: ReactNode }) =>
    createElement("span", { "data-tooltip": true }, children),
}));

import { BotCallButton } from "./BotCallButton.tsx";
import { isVoiceCallOpen, setVoiceCallOpen, useVoiceCallOpen } from "./voiceCallStore.ts";

const env = EnvironmentId.make("env-1");
const botThread = ThreadId.make("thread-bot");
const otherThread = ThreadId.make("thread-other");
const botKey = scopedThreadKey(scopeThreadRef(env, botThread));
const otherKey = scopedThreadKey(scopeThreadRef(env, otherThread));

const nova = {
  agent: { id: TaskAgentId.make("bot-1"), name: "Nova" },
  threadId: botThread,
} as unknown as Bot;

let renderer: ReactTestRenderer | undefined;

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  setVoiceCallOpen(botKey, false);
  setVoiceCallOpen(otherKey, false);
  state.bots = [nova];
  state.loaded = true;
  state.enabled = true;
  state.canCall = true;
});

afterEach(() => {
  if (renderer) act(() => renderer!.unmount());
  renderer = undefined;
  setVoiceCallOpen(botKey, false);
  setVoiceCallOpen(otherKey, false);
  vi.unstubAllGlobals();
});

async function mountButton(threadId: ThreadId | null = botThread) {
  await act(async () => {
    renderer = create(createElement(BotCallButton, { environmentId: env, threadId }));
  });
}

function button(): ReactTestRenderer["root"] | undefined {
  return renderer!.root.findAll((node) => node.type === "button")[0];
}

describe("voiceCallStore", () => {
  it("tracks open calls per scoped thread key and notifies subscribers once per change", async () => {
    const renders: boolean[] = [];
    function Probe({ threadKey }: { readonly threadKey: string }) {
      renders.push(useVoiceCallOpen(threadKey));
      return null;
    }

    await act(async () => {
      renderer = create(createElement(Probe, { threadKey: botKey }));
    });
    expect(renders).toEqual([false]);
    expect(isVoiceCallOpen(botKey)).toBe(false);
    expect(isVoiceCallOpen(otherKey)).toBe(false);

    await act(async () => setVoiceCallOpen(botKey, true));
    expect(isVoiceCallOpen(botKey)).toBe(true);
    expect(isVoiceCallOpen(otherKey)).toBe(false);
    expect(renders).toEqual([false, true]);

    await act(async () => setVoiceCallOpen(botKey, true));
    expect(renders).toEqual([false, true]);

    await act(async () => setVoiceCallOpen(otherKey, true));
    expect(isVoiceCallOpen(otherKey)).toBe(true);
    expect(renders).toEqual([false, true]);

    await act(async () => setVoiceCallOpen(botKey, false));
    expect(isVoiceCallOpen(botKey)).toBe(false);
    expect(isVoiceCallOpen(otherKey)).toBe(true);
    expect(renders).toEqual([false, true, false]);

    await act(async () => setVoiceCallOpen(botKey, false));
    expect(renders).toEqual([false, true, false]);
  });
});

describe("BotCallButton", () => {
  it("renders nothing for a thread that is not a bot chat", async () => {
    await mountButton(otherThread);
    expect(button()).toBeUndefined();
    expect(renderer!.toJSON()).toBeNull();

    await act(async () => renderer!.unmount());
    renderer = undefined;
    await mountButton(null);
    expect(button()).toBeUndefined();
    expect(renderer!.toJSON()).toBeNull();
  });

  it("toggles the call for the bot's chat and reflects the store state", async () => {
    await mountButton(botThread);
    const findButton = () => button()!;
    expect(findButton().props["aria-label"]).toBe("Call Nova");
    expect(findButton().props["aria-pressed"]).toBe(false);

    await act(async () => findButton().props.onClick({ preventDefault() {} }));
    expect(isVoiceCallOpen(botKey)).toBe(true);
    expect(findButton().props["aria-pressed"]).toBe(true);

    await act(async () => findButton().props.onClick({ preventDefault() {} }));
    expect(isVoiceCallOpen(botKey)).toBe(false);
    expect(findButton().props["aria-pressed"]).toBe(false);

    await act(async () => setVoiceCallOpen(botKey, true));
    expect(findButton().props["aria-pressed"]).toBe(true);
  });

  it("renders nothing when the call permission is missing", async () => {
    state.canCall = false;
    await mountButton(botThread);
    expect(button()).toBeUndefined();
    expect(renderer!.toJSON()).toBeNull();
  });
});
