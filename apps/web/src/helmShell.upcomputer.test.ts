// @effect-diagnostics nodeBuiltinImport:off - a plain test that reads the stylesheets.
import * as NodeFS from "node:fs";
import * as NodePath from "node:path";

import { describe, expect, it } from "vite-plus/test";

const webSource = import.meta.dirname;
const indexCss = NodeFS.readFileSync(NodePath.join(webSource, "index.css"), "utf8");
const shellCss = NodeFS.readFileSync(NodePath.join(webSource, "helmShell.css"), "utf8");

describe("Helm shell sheet", () => {
  it("loads after the theme sheet", () => {
    expect(indexCss).toContain('@import "./theme.upcomputer.css";\n@import "./helmShell.css";');
  });

  it("keeps the capsule and rail rules under the Helm theme id", () => {
    expect(shellCss).not.toMatch(/:root\[data-theme-id="(?!upcomputer")/);
    for (const selector of [
      "header[data-chat-header]",
      "header[data-workspace-page-header]",
      '[data-testid="timeline-minimap"]',
    ]) {
      expect(shellCss, selector).toContain(selector);
    }
    expect(shellCss).toContain("backdrop-filter: var(--helm-glass-filter);");
    expect(shellCss).toContain("background-color: var(--helm-header-glass);");
    expect(shellCss).toContain("@supports not");
    expect(shellCss).toContain("background-color: var(--toolbar-background);");
  });

  it("adds no motion to the shell", () => {
    expect(shellCss).not.toContain("@keyframes");
    expect(shellCss).not.toMatch(/\banimation\s*:/);
    expect(shellCss).not.toMatch(/\btransition\s*:/);
  });
});
