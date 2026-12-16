import { msg } from "gt-react";
import { DEFAULT_HELM_BACKDROP } from "@t3tools/contracts/settings";

/** The hand-drawn SVG chart Helm shipped before the ASCII Magic backdrops. */
export const HELM_CHART_BACKDROP_ID = "chart";
export const HELM_BACKDROP_ROOT = "/helm-backdrops";
export const DEFAULT_HELM_BACKDROP_ID = DEFAULT_HELM_BACKDROP;

export type HelmBackdropSourceId = "chart-delaware" | "chart-medieval" | "lighthouse";

export interface HelmBackdropSource {
  readonly id: HelmBackdropSourceId;
  readonly label: string;
}

export const HELM_BACKDROP_SOURCES: ReadonlyArray<HelmBackdropSource> = [
  { id: "chart-delaware", label: msg("Delaware chart") },
  { id: "chart-medieval", label: msg("Medieval chart") },
  { id: "lighthouse", label: msg("Lighthouse at night") },
];

export interface HelmBackdropStyle {
  readonly id: string;
  readonly label: string;
}

/** Free ASCII Magic styles, all rendered by the site with Helm's night-navy sources. */
export const HELM_BACKDROP_STYLES: ReadonlyArray<HelmBackdropStyle> = [
  { id: "characters", label: msg("Characters") },
  { id: "characters-blur", label: msg("Soft characters") },
  { id: "braille", label: msg("Braille") },
  { id: "mosaic", label: msg("Mosaic") },
  { id: "pixel", label: msg("Pixel art") },
  { id: "cross", label: msg("Cross") },
  { id: "diamond", label: msg("Diamonds") },
  { id: "lines", label: msg("Lines") },
  { id: "diagonal", label: msg("Diagonals") },
  { id: "block", label: msg("Blocks") },
  { id: "dots", label: msg("Dots") },
  { id: "mixed", label: msg("Mixed") },
  { id: "lego", label: msg("LEGO") },
  { id: "voxel", label: msg("Voxel") },
  { id: "disco", label: msg("Disco") },
  { id: "dither", label: msg("Dither") },
];

export interface HelmAnimatedPreset {
  readonly id: string;
  readonly label: string;
}

/** Animated Dither variants rendered by ASCII Magic: Signature and every Shimmer direction. */
export const HELM_ANIMATED_PRESETS: ReadonlyArray<HelmAnimatedPreset> = [
  { id: "signature", label: msg("Signature") },
  { id: "shimmer-right", label: msg("Shimmer right") },
  { id: "shimmer-left", label: msg("Shimmer left") },
  { id: "shimmer-down", label: msg("Shimmer down") },
  { id: "shimmer-up", label: msg("Shimmer up") },
  { id: "shimmer-downright", label: msg("Shimmer down-right") },
  { id: "shimmer-downleft", label: msg("Shimmer down-left") },
  { id: "shimmer-upright", label: msg("Shimmer up-right") },
  { id: "shimmer-upleft", label: msg("Shimmer up-left") },
  { id: "shimmer-scatter", label: msg("Shimmer scatter") },
];

export function helmStaticBackdropId(source: HelmBackdropSourceId, style: string): string {
  return `${source}--${style}`;
}

export function helmAnimatedBackdropId(source: HelmBackdropSourceId, preset: string): string {
  return `${source}--anim-${preset}`;
}

function parseHelmBackdropId(
  id: string,
):
  | { readonly kind: "chart" }
  | { readonly kind: "image"; readonly source: HelmBackdropSourceId; readonly style: string }
  | { readonly kind: "video"; readonly source: HelmBackdropSourceId; readonly preset: string }
  | null {
  if (id === HELM_CHART_BACKDROP_ID) return { kind: "chart" };
  const source = HELM_BACKDROP_SOURCES.find((entry) => id.startsWith(`${entry.id}--`));
  if (!source) return null;
  const rest = id.slice(source.id.length + 2);
  if (rest.startsWith("anim-")) {
    const preset = rest.slice("anim-".length);
    if (!HELM_ANIMATED_PRESETS.some((entry) => entry.id === preset)) return null;
    return { kind: "video", source: source.id, preset };
  }
  if (!HELM_BACKDROP_STYLES.some((entry) => entry.id === rest)) return null;
  return { kind: "image", source: source.id, style: rest };
}

export interface ResolvedHelmBackdrop {
  readonly id: string;
  readonly kind: "chart" | "image" | "video";
  readonly imageUrl?: string;
  readonly videoUrl?: string;
  readonly webmUrl?: string;
  readonly posterUrl?: string;
}

export function resolveHelmBackdrop(id: string): ResolvedHelmBackdrop {
  const parsed = parseHelmBackdropId(id);
  if (parsed?.kind === "image") {
    return {
      id,
      kind: "image",
      imageUrl: `${HELM_BACKDROP_ROOT}/${id}.webp`,
    };
  }
  if (parsed?.kind === "video") {
    return {
      id,
      kind: "video",
      videoUrl: `${HELM_BACKDROP_ROOT}/${id}.mp4`,
      webmUrl: `${HELM_BACKDROP_ROOT}/${id}.webm`,
      posterUrl: `${HELM_BACKDROP_ROOT}/${helmStaticBackdropId(parsed.source, "dither")}.webp`,
    };
  }
  if (parsed?.kind === "chart") {
    return { id, kind: "chart" };
  }
  return resolveHelmBackdrop(DEFAULT_HELM_BACKDROP_ID);
}
