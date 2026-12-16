import type { ReactNode } from "react";
import type { VoiceCallSettings } from "@t3tools/contracts";
import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test";

const dom = await vi.hoisted(async () => {
  // @ts-expect-error jsdom ships no type declarations and this repo has no @types/jsdom.
  const { JSDOM } = await import("jsdom");
  const { window } = new JSDOM("<!doctype html><html><body></body></html>", {
    url: "http://localhost/",
    pretendToBeVisual: true,
  });
  const source = window as unknown as Record<string, unknown>;
  const replaced = new Set(["navigator", "Event", "CustomEvent", "EventTarget", "KeyboardEvent"]);
  for (const key of Object.getOwnPropertyNames(window)) {
    if (replaced.has(key) || !(key in globalThis)) {
      Object.defineProperty(globalThis, key, { configurable: true, value: source[key] });
    }
  }
  Object.defineProperty(globalThis, "window", { configurable: true, value: window });
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
  return {};
});
void dom;

const defaultVoiceCall: VoiceCallSettings = {
  ttsProvider: "local",
  localBinaryPath: "",
  localModelPath: "",
  openaiModel: "gpt-4o-mini-tts",
  openaiVoice: "alloy",
  language: "",
};

const state = vi.hoisted(() => ({
  voiceCall: {
    ttsProvider: "local",
    localBinaryPath: "",
    localModelPath: "",
    openaiModel: "gpt-4o-mini-tts",
    openaiVoice: "alloy",
    language: "",
  } as VoiceCallSettings,
  update: vi.fn<(patch: { voiceCall: Partial<VoiceCallSettings> }) => void>(),
}));

vi.mock("gt-react", () => ({
  useGT: () => (message: string) => message,
}));
vi.mock("./useScopedSettings", () => ({
  useScopedSettings: (selector: (settings: { voiceCall: VoiceCallSettings }) => unknown) =>
    selector({ voiceCall: state.voiceCall }),
  useUpdateScopedSettings: () => state.update,
}));
vi.mock("./settingsSearch", () => ({
  useSearchableSetting: () => (id: string) => ({ id, title: id }),
}));
vi.mock("./settingsLayout", async () => {
  const { createElement } = await import("react");
  return {
    SettingsSection: ({
      id,
      title,
      children,
    }: {
      readonly id?: string;
      readonly title: ReactNode;
      readonly children?: ReactNode;
    }) => createElement("section", { id }, createElement("h2", null, title), children),
    SettingsRow: ({
      id,
      title,
      description,
      control,
      children,
    }: {
      readonly id?: string;
      readonly title: ReactNode;
      readonly description?: ReactNode;
      readonly control?: ReactNode;
      readonly children?: ReactNode;
      readonly [key: string]: unknown;
    }) =>
      createElement(
        "div",
        { id },
        createElement("h3", null, title),
        description ? createElement("p", null, description) : null,
        control,
        children,
      ),
  };
});
vi.mock("../ui/input", async () => {
  const { createElement } = await import("react");
  return {
    Input: (props: Record<string, unknown>) => createElement("input", props),
  };
});
vi.mock("../ui/select", async () => {
  const { createElement } = await import("react");
  return {
    Select: ({
      value,
      onValueChange,
    }: {
      readonly value: string;
      readonly onValueChange: (value: string) => void;
    }) =>
      createElement(
        "select",
        {
          value,
          onChange: (event: { currentTarget: { value: string } }) =>
            onValueChange(event.currentTarget.value),
        },
        createElement("option", { value: "local" }, "Local (Piper)"),
        createElement("option", { value: "openai" }, "OpenAI"),
      ),
    SelectItem: () => null,
    SelectPopup: () => null,
    SelectTrigger: () => null,
    SelectValue: () => null,
  };
});

const { act, createElement } = await import("react");
const { createRoot } = await import("react-dom/client");
type Root = import("react-dom/client").Root;
const { VoiceCallSettingsSection } = await import("./VoiceCallSettingsSection");

let root: Root;
let container: HTMLDivElement;

function renderSection() {
  act(() => {
    root.render(createElement(VoiceCallSettingsSection));
  });
}

function input(label: string): HTMLInputElement {
  const element = container.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`);
  if (!element) throw new Error(`No input labeled ${label}`);
  return element;
}

async function blur(element: HTMLInputElement, value: string) {
  await act(async () => {
    element.focus();
    element.value = value;
    element.blur();
  });
}

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  state.voiceCall = { ...defaultVoiceCall };
  state.update = vi.fn();
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

describe("VoiceCallSettingsSection", () => {
  it("shows local Piper instructions and saves partial voiceCall patches", async () => {
    renderSection();
    expect(container.textContent).toContain("Voice calls");
    expect(container.textContent).toContain("Voice for calls");
    expect(container.textContent).toContain("Install Piper manually");
    expect(container.textContent).toContain("Piper binary path");
    expect(container.textContent).toContain("Piper voice model");
    expect(container.textContent).not.toContain("OpenAI speech model");

    await blur(input("Recognition language"), "  fr ");
    await blur(input("Piper binary path"), "  /opt/piper/piper ");
    await blur(input("Piper voice model"), "/opt/piper/voice.onnx");

    expect(state.update.mock.calls).toEqual([
      [{ voiceCall: { language: "fr" } }],
      [{ voiceCall: { localBinaryPath: "/opt/piper/piper" } }],
      [{ voiceCall: { localModelPath: "/opt/piper/voice.onnx" } }],
    ]);
  });

  it("switches provider and saves OpenAI settings with default fallbacks", async () => {
    state.voiceCall = { ...defaultVoiceCall, ttsProvider: "local" };
    renderSection();
    const select = container.querySelector<HTMLSelectElement>("select");
    if (!select) throw new Error("No provider select");
    await act(async () => {
      select.value = "openai";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(state.update).toHaveBeenCalledWith({ voiceCall: { ttsProvider: "openai" } });

    state.voiceCall = { ...state.voiceCall, ttsProvider: "openai" };
    renderSection();
    expect(container.textContent).toContain("OpenAI speech model");
    expect(container.textContent).toContain("OpenAI voice");
    expect(container.textContent).toContain("OpenAI API key");
    expect(container.textContent).toContain(
      "Voice calls use the same OpenAI API key as OpenAI cloud voice. Set it from the Transcribe with control in Transcription.",
    );
    expect(container.textContent).not.toContain("Piper binary path");

    state.update.mockClear();
    await blur(input("OpenAI speech model"), "   ");
    await blur(input("OpenAI voice"), "");
    await blur(input("OpenAI speech model"), "gpt-4o-mini-tts");
    expect(state.update.mock.calls).toEqual([
      [{ voiceCall: { openaiModel: defaultVoiceCall.openaiModel } }],
      [{ voiceCall: { openaiVoice: defaultVoiceCall.openaiVoice } }],
    ]);
  });
});
