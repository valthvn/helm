import { describe, expect, it } from "vite-plus/test";

import "~/index.css";

import { render } from "../test/render";
import { applyThemePalette } from "./themePalette";

function setTheme(themeId: string | undefined): Disposable {
  const root = document.documentElement;
  const previous = {
    themeId: root.dataset.themeId,
    dark: root.classList.contains("dark"),
    style: root.getAttribute("style"),
  };
  if (themeId === undefined) delete root.dataset.themeId;
  else applyThemePalette(themeId, "light");
  return {
    [Symbol.dispose]() {
      if (previous.themeId === undefined) delete root.dataset.themeId;
      else root.dataset.themeId = previous.themeId;
      root.classList.toggle("dark", previous.dark);
      if (previous.style === null) root.removeAttribute("style");
      else root.setAttribute("style", previous.style);
    },
  };
}

describe("Helm shell", () => {
  it("floats chat and workspace topbars in a glass capsule only under Helm", async () => {
    using _theme = setTheme("upcomputer");
    await using screen = await render(
      <div data-slot="sidebar-inset">
        <header data-chat-header data-testid="chat">
          <span>Thread</span>
        </header>
        <header data-chat-header data-testid="hidden">
          <span hidden data-chat-header-hidden />
        </header>
        <header data-workspace-page-header data-testid="page">
          <span>Issues</span>
        </header>
        <header data-workspace-page-header data-testid="empty" />
      </div>,
    );

    const chat = screen.getByTestId("chat").element();
    expect(getComputedStyle(chat).paddingTop).toBe("4px");
    const surface = getComputedStyle(chat, "::before");
    expect(surface.content).toBe('""');
    expect(surface.borderTopWidth).toBe("1px");
    expect(surface.borderTopLeftRadius).toBe("16px");
    expect(surface.backdropFilter).not.toBe("none");

    const hidden = screen.getByTestId("hidden").element();
    expect(getComputedStyle(hidden).paddingTop).toBe("0px");
    expect(getComputedStyle(hidden, "::before").content).toBe("none");

    const page = screen.getByTestId("page").element();
    expect(getComputedStyle(page, "::before").content).toBe('""');
    expect(getComputedStyle(page).backgroundColor).toBe("rgba(0, 0, 0, 0)");

    const empty = screen.getByTestId("empty").element();
    expect(getComputedStyle(empty, "::before").content).toBe("none");
    expect(getComputedStyle(empty).backgroundColor).toBe("rgba(0, 0, 0, 0)");
  });

  it("leaves other themes on the stock topbar", async () => {
    using _theme = setTheme(undefined);
    await using screen = await render(
      <div data-slot="sidebar-inset">
        <header data-chat-header data-testid="chat">
          <span>Thread</span>
        </header>
      </div>,
    );

    const chat = screen.getByTestId("chat").element();
    expect(getComputedStyle(chat).paddingTop).toBe("0px");
    expect(getComputedStyle(chat, "::before").content).toBe("none");
  });
});
