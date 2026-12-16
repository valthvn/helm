import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vite-plus/test";

import { DEFAULT_HELM_BACKDROP_ID, HELM_BACKDROP_ROOT } from "../helmBackdrops";
import { HelmBackdrop } from "./HelmBackdrop";

const defaultMarkup = renderToStaticMarkup(<HelmBackdrop />);
const chartMarkup = renderToStaticMarkup(<HelmBackdrop backdropId="chart" />);
const videoMarkup = renderToStaticMarkup(
  <HelmBackdrop backdropId="lighthouse--anim-shimmer-right" />,
);

describe("HelmBackdrop", () => {
  it("renders a decorative, non-interactive full-viewport backdrop by default", () => {
    expect(defaultMarkup).toContain('aria-hidden="true"');
    expect(defaultMarkup).toContain('data-helm-backdrop=""');
    expect(defaultMarkup).toContain('data-helm-backdrop-kind="image"');
    expect(defaultMarkup).toContain(`data-helm-backdrop-id="${DEFAULT_HELM_BACKDROP_ID}"`);
    expect(defaultMarkup).toContain("helm-backdrop");
    expect(defaultMarkup).toContain("fixed inset-0 z-0");
    expect(defaultMarkup).toContain("pointer-events-none");
    expect(defaultMarkup).toContain(`${HELM_BACKDROP_ROOT}/${DEFAULT_HELM_BACKDROP_ID}.webp`);
    expect(defaultMarkup).not.toContain("<script");
  });

  it("falls back to the default app-owned image for an unknown backdrop id", () => {
    const unknown = renderToStaticMarkup(<HelmBackdrop backdropId="does-not-exist" />);
    expect(unknown).toContain(`data-helm-backdrop-id="${DEFAULT_HELM_BACKDROP_ID}"`);
    expect(unknown).toContain(`${HELM_BACKDROP_ROOT}/${DEFAULT_HELM_BACKDROP_ID}.webp`);
  });

  it("renders the animated Dither backdrop as a muted looping video over its poster", () => {
    expect(videoMarkup).toContain('data-helm-backdrop-kind="video"');
    expect(videoMarkup).toContain('data-helm-backdrop-id="lighthouse--anim-shimmer-right"');
    expect(videoMarkup).toContain("<video");
    expect(videoMarkup).toMatch(/autoplay/i);
    expect(videoMarkup).toContain("loop");
    expect(videoMarkup).toContain("muted");
    expect(videoMarkup).toMatch(/playsinline/i);
    expect(videoMarkup).toContain('type="video/webm"');
    expect(videoMarkup).toContain('type="video/mp4"');
    expect(videoMarkup).toContain(`${HELM_BACKDROP_ROOT}/lighthouse--anim-shimmer-right.webm`);
    expect(videoMarkup).toContain(`${HELM_BACKDROP_ROOT}/lighthouse--dither.webp`);
  });

  it("keeps the hand-drawn chart available as an inline SVG fallback", () => {
    expect(chartMarkup).toContain('viewBox="0 0 1600 1000"');
    expect(chartMarkup).toContain('preserveAspectRatio="xMidYMid slice"');
    for (const layer of [
      "linearGradient",
      "radialGradient",
      "pattern",
      "feTurbulence",
      "feColorMatrix",
      "circle",
      "polygon",
    ]) {
      expect(chartMarkup, layer).toContain(`<${layer}`);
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
      expect(chartMarkup, variable).toContain(variable);
    }
    expect(chartMarkup).not.toContain("http://");
    expect(chartMarkup).not.toContain("https://");
    expect(chartMarkup).not.toMatch(/<(?:animate|animateTransform|animateMotion|set)\b/);
  });
});
