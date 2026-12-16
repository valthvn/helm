// @effect-diagnostics nodeBuiltinImport:off - a plain test that reads the stylesheets.
import * as NodeFS from "node:fs";
import * as NodePath from "node:path";

import { converter } from "culori/fn";
import { describe, expect, it } from "vite-plus/test";

import {
  getThemeColorsForMode,
  themeColorToHex,
  UPCOMPUTER_THEME,
  type ThemeColorRole,
} from "./themePalette";

const webSource = import.meta.dirname;
const indexCss = NodeFS.readFileSync(NodePath.join(webSource, "index.css"), "utf8");
const helmCss = NodeFS.readFileSync(NodePath.join(webSource, "theme.upcomputer.css"), "utf8");

/** The `{ ... }` block that follows `marker` once its selector/at-rule is found. */
function blockAfter(css: string, marker: string): string {
  const start = css.indexOf(marker);
  if (start === -1) throw new Error(`Could not find "${marker}"`);
  const open = css.indexOf("{", start);
  if (open === -1) throw new Error(`No block opens after "${marker}"`);
  let depth = 0;
  for (let index = open; index < css.length; index += 1) {
    if (css[index] === "{") depth += 1;
    else if (css[index] === "}") {
      depth -= 1;
      if (depth === 0) return css.slice(open + 1, index);
    }
  }
  throw new Error(`Unclosed block for "${marker}"`);
}

function everyBlock(css: string, marker: string): string[] {
  const blocks: string[] = [];
  for (let from = 0; ;) {
    const start = css.indexOf(marker, from);
    if (start === -1) return blocks;
    const open = css.indexOf("{", start + marker.length);
    if (open === -1) return blocks;
    let depth = 0;
    let end = css.length;
    for (let index = open; index < css.length; index += 1) {
      if (css[index] === "{") depth += 1;
      else if (css[index] === "}") {
        depth -= 1;
        if (depth === 0) {
          end = index;
          break;
        }
      }
    }
    blocks.push(css.slice(open + 1, end));
    from = end + 1;
  }
}

type Rgb = readonly [number, number, number];

function rgbOf(value: string): Rgb {
  const hex = themeColorToHex(value);
  if (!hex) throw new Error(`Expected a theme color, received ${value}`);
  return [
    Number.parseInt(hex.slice(1, 3), 16),
    Number.parseInt(hex.slice(3, 5), 16),
    Number.parseInt(hex.slice(5, 7), 16),
  ];
}

function over(top: Rgb, alpha: number, bottom: Rgb): Rgb {
  return [
    Math.round(top[0] * alpha + bottom[0] * (1 - alpha)),
    Math.round(top[1] * alpha + bottom[1] * (1 - alpha)),
    Math.round(top[2] * alpha + bottom[2] * (1 - alpha)),
  ];
}

function luminance([red, green, blue]: readonly [number, number, number]): number {
  return [red, green, blue]
    .map((channel) => channel / 255)
    .map((channel) => (channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4))
    .reduce((sum, channel, index) => sum + channel * [0.2126, 0.7152, 0.0722][index]!, 0);
}

function contrastRatio(first: readonly [number, number, number], second: typeof first): number {
  const [lighter, darker] = [luminance(first), luminance(second)].toSorted((a, b) => b - a);
  return (lighter! + 0.05) / (darker! + 0.05);
}

describe("Helm glass material", () => {
  it("imports the theme sheet after Tailwind and keeps upstream theme hooks", () => {
    expect(indexCss).toMatch(/@import "tailwindcss";\s*\n@import "\.\/theme\.[a-z0-9]+\.css";/);
  });

  it("derives every frost surface from the glass user settings", () => {
    expect(helmCss).toMatch(
      /--helm-glass-filter:\s*blur\(calc\(var\(--glass-blur\) \+ 4px\)\)\s*saturate\(calc\(var\(--glass-saturation\) \+ 0\.42\)\);/,
    );
    expect(helmCss).toContain("--composer-surface: var(--helm-composer-glass);");
    expect(helmCss).toMatch(
      /var\(--composer-surface-opaque\)\s+34%,\s*transparent\)\s+var\(--glass-opacity\)/,
    );
    for (const token of [
      "--helm-canvas-glass",
      "--helm-sidebar-glass",
      "--helm-header-glass",
      "--helm-panel-glass",
      "--helm-overlay-glass",
      "--helm-modal-glass",
      "--helm-control-glass",
      "--helm-message-glass",
      "--helm-composer-glass",
    ]) {
      expect(helmCss, token).toContain(`${token}:`);
    }
    // Each surface lowers its tint through a nested color-mix over the user opacity.
    for (const tint of [
      "var(--background) 10%",
      "var(--sidebar) 28%",
      "var(--toolbar-background) 24%",
      "var(--card) 30%",
      "var(--popover) 36%",
      "var(--toolbar-control) 26%",
      "var(--message-surface) 32%",
      "var(--composer-surface-opaque) 34%",
    ]) {
      expect(helmCss, tint).toContain(tint);
    }
    // User settings stay upstream's; the theme only reads them.
    expect(helmCss).not.toMatch(/--glass-(?:blur|opacity|saturation)\s*:/);
    // No calc() multiplied opacity inside color-mix, which older engines reject.
    expect(helmCss).not.toContain("calc(var(--glass-opacity)");
  });

  it.each(["surface-glass", "alert-glass", "dialog-glass", "dropdown-glass", "dialog-backdrop"])(
    "gives %s a backdrop blur and an opaque @supports fallback",
    (utility) => {
      const block = blockAfter(indexCss, `@utility ${utility} {`);
      expect(block, utility).toContain("backdrop-filter:");
      expect(block, utility).toContain("@supports not");
      expect(block, utility).toMatch(/background[^;]*var\(--(?:background|popover)\)\s*!important/);
    },
  );

  it("gives Helm's own glass rules opaque fallbacks without backdrop-filter", () => {
    const fallbacks = everyBlock(helmCss, "@supports not ((-webkit-backdrop-filter:");
    expect(fallbacks.length).toBeGreaterThanOrEqual(1);
    const fallback = fallbacks.join("\n");
    expect(fallback).toContain("--composer-surface: var(--composer-surface-opaque);");
    expect(fallback).toContain("background-color: var(--sidebar) !important;");
    expect(fallback).toContain("background-color: var(--background) !important;");
    expect(fallback).toContain("background-color: var(--toolbar-background) !important;");
    expect(fallback).toContain("background-color: var(--card) !important;");
    expect(fallback).toContain("background: var(--popover) !important;");
    expect(fallback).toContain("background-color: var(--toolbar-control) !important;");
    expect(fallback).toContain("background-color: var(--toolbar-background) !important;");
  });

  it("keeps an opaque body behind the static app-owned nautical backdrop", () => {
    const body = blockAfter(helmCss, ':root[data-theme-id="upcomputer"] body {');
    expect(body).toContain("background-color: var(--app-chrome-background);");
    expect(body).toContain("background-image: none;");
    expect(body).not.toContain("radial-gradient(");
    expect(body).not.toMatch(/\banimation\b/);
    expect(body).not.toMatch(/\btransition\b/);
    expect(helmCss).not.toContain("--helm-aurora");

    // The chart colors vary by appearance through variables on the backdrop.
    expect(helmCss).toContain(':root[data-theme-id="upcomputer"] .helm-backdrop {');
    for (const variable of [
      "--helm-backdrop-top",
      "--helm-backdrop-halo",
      "--helm-backdrop-copper",
      "--helm-backdrop-glow",
      "--helm-backdrop-line",
      "--helm-backdrop-grid",
    ]) {
      expect(helmCss, variable).toContain(`${variable}:`);
    }

    // The Helm sheet adds no keyframes or motion; vibrancy only turns motion off.
    expect(helmCss).not.toContain("@keyframes");
    const motion = helmCss
      .replace(/animation\s*:\s*none\s*;/g, "")
      .replace(/animation-play-state\s*:[^;]+;/g, "")
      .replace(/transition\s*:\s*none\s*;/g, "");
    expect(motion).not.toMatch(/\banimation\s*:/);
    expect(motion).not.toMatch(/\btransition\s*:/);
  });

  it("renders backdrop media edge to edge with a readable scrim and reduced-motion fallback", () => {
    expect(helmCss).toContain(':root[data-theme-id="upcomputer"] .helm-backdrop img,');
    expect(helmCss).toContain(':root[data-theme-id="upcomputer"] .helm-backdrop video {');
    expect(helmCss).toContain("object-fit: cover;");
    expect(helmCss).toContain(':root[data-theme-id="upcomputer"] .helm-backdrop::after {');
    expect(helmCss).toContain(':root.dark[data-theme-id="upcomputer"] .helm-backdrop::after {');
    expect(helmCss).toContain("filter: brightness(1.55) saturate(1.2);");
    // The sheet is imported before Tailwind's `@custom-variant dark` declaration,
    // so it must key dark rules off `.dark` directly instead of `@variant dark`.
    expect(helmCss).not.toContain("@variant");
    expect(helmCss).toMatch(
      /@media \(prefers-reduced-motion: reduce\) \{[\s\S]*?\.helm-backdrop video \{[^}]*display: none;/,
    );
  });

  it("keeps the Helm palette off the green hue band in both appearances", () => {
    const toOklch = converter("oklch");
    for (const mode of ["light", "dark"] as const) {
      const colors = getThemeColorsForMode(UPCOMPUTER_THEME, mode)!;
      for (const [role, value] of Object.entries(colors)) {
        const parsed = toOklch(value);
        expect(parsed, `${mode} ${role}`).toBeDefined();
        if ((parsed?.c ?? 0) < 0.03) continue;
        const hue = parsed?.h ?? 0;
        expect(hue < 150 || hue > 190, `${mode} ${role} hue ${hue.toFixed(1)}`).toBe(true);
      }
    }
  });

  it("keeps the workspace, sidebar, headers and overlays on the frost rules", () => {
    for (const surface of [
      '[data-slot="sidebar-inner"]',
      '[data-slot="sidebar-inset"]',
      "[data-preview-panel-mode]",
      "[data-app-modal]",
      '[data-slot="sheet-popup"]',
      '[data-slot="autocomplete-positioner"] > span',
    ]) {
      expect(helmCss, surface).toContain(surface);
    }
    const helmGlassRuleCount = helmCss.match(/var\(--helm-glass-filter\)/g)?.length ?? 0;
    expect(helmGlassRuleCount).toBeGreaterThanOrEqual(6);
    // Small chips and controls keep their opaque backgrounds: no blanket rule.
    expect(helmCss).not.toMatch(/\n\s*\.bg-background\s*\{/);
    expect(helmCss).toContain("header:not(:has([data-chat-header-hidden]))");
  });

  it("keeps main-surface text at WCAG AA over the composited glass in both modes", () => {
    // Conservative effective tints at the default 80% glass opacity, above the
    // real Katana-like values (sidebar ~22%, panel ~24%, overlay ~29%,
    // header ~19%, control ~21%, message ~26%).
    const glass = {
      sidebar: 0.5,
      panel: 0.65,
      overlay: 0.7,
      toolbar: 0.55,
      control: 0.55,
      message: 0.65,
    } as const;
    const checks: ReadonlyArray<{
      readonly name: string;
      readonly foreground: ThemeColorRole;
      /** Bottom-to-top colors; each alpha composites over the one before. */
      readonly background: ReadonlyArray<readonly [ThemeColorRole, number]>;
      readonly minimum?: number;
    }> = [
      { name: "text on canvas", foreground: "text", background: [["canvas", 1]], minimum: 7 },
      { name: "muted text on canvas", foreground: "mutedForeground", background: [["canvas", 1]] },
      {
        name: "text on frosted panel",
        foreground: "text",
        background: [
          ["canvas", 1],
          ["surface", glass.panel],
        ],
      },
      {
        name: "muted text on frosted panel",
        foreground: "mutedForeground",
        background: [
          ["canvas", 1],
          ["surface", glass.panel],
        ],
      },
      {
        name: "text on frosted overlay",
        foreground: "text",
        background: [
          ["canvas", 1],
          ["surfaceOverlay", glass.overlay],
        ],
      },
      {
        name: "text on frosted sidebar",
        foreground: "sidebarForeground",
        background: [
          ["canvas", 1],
          ["sidebar", glass.sidebar],
        ],
      },
      {
        name: "muted text on frosted sidebar",
        foreground: "sidebarMutedForeground",
        background: [
          ["canvas", 1],
          ["sidebar", glass.sidebar],
        ],
      },
      {
        name: "muted text on a selected row",
        foreground: "sidebarMutedForeground",
        background: [
          ["canvas", 1],
          ["sidebar", glass.sidebar],
          ["sidebarRowSelected", 1],
        ],
      },
      {
        name: "header text on the frosted toolbar",
        foreground: "toolbarForeground",
        background: [
          ["canvas", 1],
          ["toolbar", glass.toolbar],
        ],
      },
      {
        name: "control text on a frosted header control",
        foreground: "toolbarControlForeground",
        background: [
          ["canvas", 1],
          ["toolbar", glass.toolbar],
          ["toolbarControl", glass.control],
        ],
      },
      {
        name: "message text on a frosted message",
        foreground: "messageForeground",
        background: [
          ["canvas", 1],
          ["messageSurface", glass.message],
        ],
      },
      {
        name: "send button ink",
        foreground: "messageActionForeground",
        background: [
          ["canvas", 1],
          ["messageAction", 1],
        ],
      },
    ];

    for (const mode of ["light", "dark"] as const) {
      const colors = getThemeColorsForMode(UPCOMPUTER_THEME, mode)!;
      for (const check of checks) {
        let background: readonly [number, number, number] = [0, 0, 0];
        for (const [role, alpha] of check.background) {
          background = over(rgbOf(colors[role]), alpha, background);
        }
        const minimum = check.minimum ?? 4.5;
        expect(
          contrastRatio(rgbOf(colors[check.foreground]), background),
          `${mode} ${check.name}`,
        ).toBeGreaterThanOrEqual(minimum);
      }
    }
  });
});
