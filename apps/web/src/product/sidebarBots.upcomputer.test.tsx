import type { ComponentProps } from "react";
import { afterEach, describe, expect, it, vi } from "vite-plus/test";

// The jsdom test environment cannot load this repo's test setup (it imports
// `node:sea`), so the DOM is installed by hand before React and Base UI load.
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
  window.Element.prototype.getAnimations ??= () => [];
  window.matchMedia ??= (query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
  });
  return {};
});
void dom;

const { act } = await import("react");
const { createElement } = await import("react");
const { createRoot } = await import("react-dom/client");
type Root = import("react-dom/client").Root;

// Helm's product, with a marker in place of the real lazy Bots section.
vi.mock(import("./productEntry"), async () => {
  const { composeExperimentalWebFeatures } = await import("./WebProduct");
  const { HELM_PRODUCT_FLAGS, HELM_PRODUCT_SURFACES } =
    await import("@t3tools/shared/productFlags");
  const feature = {
    id: "upcomputer.tasks.web",
    version: 1,
    sidebarSection: () => createElement("div", { "data-testid": "helm-bots-section" }, "Bots"),
  };
  return {
    WEB_PRODUCT: composeExperimentalWebFeatures([feature], {
      flags: HELM_PRODUCT_FLAGS,
      surfaces: HELM_PRODUCT_SURFACES,
    }),
  };
});

vi.mock(import("../state/olderSettledShelf"), async (original) => {
  const actual = await original();
  return { ...actual, useOlderSettledShelf: vi.fn(actual.useOlderSettledShelf) };
});
vi.mock("../state/entities", { spy: true });
vi.mock("../state/environments", { spy: true });
vi.mock("../hooks/useHandleNewThread", { spy: true });
vi.mock("../hooks/useNowMinute", { spy: true });
vi.mock("../hooks/useThreadRouteTarget", { spy: true });
vi.mock("../hooks/useShownThreadRouteTarget", () => ({
  useShownThreadRouteTarget: () => ({ shownTarget: null, modalOpen: false }),
}));
vi.mock("../components/sidebar/SidebarThreadRow", { spy: true });
vi.mock("../state/session", { spy: true });
vi.mock("../state/use-orchestration-command", { spy: true });
vi.mock("../localApi", { spy: true });
vi.mock("../state/terminalSessions", { spy: true });
vi.mock(import("../state/server"), async (original) => {
  const { Atom } = await import("effect/reactivity");
  const { compileResolvedKeybindingsConfig } = await import("@t3tools/shared/keybindings");
  const keybindings = compileResolvedKeybindingsConfig([]);
  return { ...(await original()), primaryServerKeybindingsAtom: Atom.make(keybindings) };
});
vi.mock("../commandPaletteBus", () => ({
  openCommandPalette: vi.fn(),
  isCommandPaletteOpen: () => false,
}));
vi.mock("../components/sidebar/SidebarChrome", () => ({
  SidebarChromeHeader: () => null,
  SidebarChromeFooter: () => null,
}));
vi.mock("@tanstack/react-router", async () => {
  const React = await import("react");
  const router = {
    state: { location: { pathname: "/" }, matches: [] },
    navigate: async () => {},
    buildLocation: () => ({ pathname: "/" }),
  };
  return {
    useRouter: () => router,
    useNavigate: () => async () => {},
    useLocation: () => "/",
    useMatches: () => [],
    useParams: () => ({}),
    Link: (props: ComponentProps<"a"> & { readonly to?: unknown }) => {
      const rest = { ...props };
      delete rest.to;
      return React.createElement("a", rest);
    },
  };
});

const { SidebarProvider } = await import("../components/ui/sidebar");
const { default: Sidebar } = await import("../components/Sidebar");

let root: Root | null = null;
let container: HTMLElement | null = null;

afterEach(async () => {
  if (root !== null) {
    await act(async () => root!.unmount());
    root = null;
  }
  container?.remove();
  container = null;
});

describe("Helm sidebar", () => {
  it("shows the product's Bots section when the projects surface is upstream", async () => {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root!.render(
        createElement(
          SidebarProvider,
          null,
          createElement(Sidebar, { routeReveal: { observedKey: null, pendingKey: null } }),
        ),
      );
    });
    expect(container.querySelector('[data-testid="helm-bots-section"]')?.textContent).toBe("Bots");
  });
});
