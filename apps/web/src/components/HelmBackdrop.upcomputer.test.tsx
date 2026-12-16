import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vite-plus/test";

import { HelmBackdrop } from "./HelmBackdrop";

const markup = renderToStaticMarkup(<HelmBackdrop />);

describe("HelmBackdrop", () => {
  it("renders a decorative, non-interactive fixed chart behind the shell", () => {
    expect(markup).toContain('aria-hidden="true"');
    expect(markup).toContain('data-helm-backdrop=""');
    expect(markup).toContain("helm-backdrop");
    expect(markup).toContain("fixed inset-0 z-0");
    expect(markup).toContain("pointer-events-none");
    expect(markup).toContain('viewBox="0 0 1600 1000"');
    expect(markup).toContain('preserveAspectRatio="xMidYMid slice"');
  });

  it("draws the nautical chart layers and reads its colors from the theme variables", () => {
    for (const layer of [
      "linearGradient",
      "radialGradient",
      "pattern",
      "feTurbulence",
      "feColorMatrix",
      "circle",
      "polygon",
    ]) {
      expect(markup, layer).toContain(`<${layer}`);
    }
    for (const variable of [
      "var(--helm-backdrop-top)",
      "var(--helm-backdrop-halo)",
      "var(--helm-backdrop-glow)",
      "var(--helm-backdrop-copper)",
      "var(--helm-backdrop-coral)",
      "var(--helm-backdrop-line)",
      "var(--helm-backdrop-grid)",
      "var(--helm-backdrop-vignette)",
    ]) {
      expect(markup, variable).toContain(variable);
    }
  });

  it("is a static inline drawing with no scripts, animation or remote assets", () => {
    expect(markup).not.toContain("http://");
    expect(markup).not.toContain("https://");
    expect(markup).not.toMatch(/<(?:animate|animateTransform|animateMotion|set)\b/);
    expect(markup).not.toContain("<script");
  });
});
