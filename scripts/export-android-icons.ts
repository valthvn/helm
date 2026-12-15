#!/usr/bin/env node

// @effect-diagnostics globalErrorInEffectCatch:off globalErrorInEffectFailure:off effectFnOpportunity:off - Icon export failures are plain script errors.

// Android masks a 72dp safe area inside 108dp; the mark is centered in the safe zone and the
// background is full-bleed so launcher masks never double-clip a rounded-square icon.

import * as NodeRuntime from "@effect/platform-node/NodeRuntime";
import * as NodeServices from "@effect/platform-node/NodeServices";
import * as Console from "effect/Console";
import * as Effect from "effect/Effect";
import * as FileSystem from "effect/FileSystem";
import * as Path from "effect/Path";
import sharp from "sharp";

const ADAPTIVE_CANVAS = 432;
const SPLASH_CANVAS = 1152;
const NOTIFICATION_CANVAS = 96;
const FOREGROUND_SCALE = 0.62;
const NOTIFICATION_SCALE = 0.86;
const OUTPUT_DIRECTORY = "apps/mobile/assets/helm";
const SVG_DENSITY = 384;

const canvasSvg = (size: number, inner: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 1024 1024" fill="none">${inner}</svg>`;

const centered = (scale: number, inner: string) =>
  `<g transform="translate(512 512) scale(${scale}) translate(-512 -512)">${inner}</g>`;

// Starship wheel mark shared by both Helm source SVGs (geometry in a 1024 viewBox).
const mark = (stroke: string, fill: string) => `
  <g transform="rotate(22.5 512 512)" stroke="${stroke}" stroke-width="44" stroke-linecap="round">
    <line x1="512" y1="94" x2="512" y2="204"/>
    <line x1="512" y1="820" x2="512" y2="930"/>
    <line x1="94" y1="512" x2="204" y2="512"/>
    <line x1="820" y1="512" x2="930" y2="512"/>
    <line x1="216.4" y1="216.4" x2="294.2" y2="294.2"/>
    <line x1="729.8" y1="729.8" x2="807.6" y2="807.6"/>
    <line x1="807.6" y1="216.4" x2="729.8" y2="294.2"/>
    <line x1="294.2" y1="729.8" x2="216.4" y2="807.6"/>
  </g>
  <circle cx="512" cy="512" r="278" fill="none" stroke="${stroke}" stroke-width="58"/>
  <path d="M356 356h84v156h144V356h84v312h-84V584H440v84h-84z" fill="${fill}"/>
`;

const backgroundInner = (svg: string): string => {
  const defs = svg.match(/<defs>[\s\S]*?<\/defs>/)?.[0] ?? "";
  const rects = (svg.match(/<rect[^>]*\/>/g) ?? [])
    .map((rect) => rect.replace(/\s+rx="[^"]*"/g, ""))
    .join("");
  return `${defs}${rects}`;
};

const rasterize = (layer: string, svg: string, size: number) =>
  Effect.tryPromise({
    try: () =>
      sharp(Buffer.from(svg), { density: SVG_DENSITY }).resize(size, size).png().toBuffer(),
    catch: (cause) => new Error(`Failed to render ${layer} at ${size}x${size}.`, { cause }),
  });

const composite = (layer: string, base: Buffer, overlays: ReadonlyArray<{ input: Buffer }>) =>
  Effect.tryPromise({
    try: () =>
      sharp(base)
        .composite([...overlays])
        .png()
        .toBuffer(),
    catch: (cause) => new Error(`Failed to composite ${layer}.`, { cause }),
  });

export const exportAndroidIcons = Effect.gen(function* () {
  const fs = yield* FileSystem.FileSystem;
  const path = yield* Path.Path;
  const repositoryRoot = path.resolve(import.meta.dirname, "..");
  const readSource = (name: string) =>
    fs.readFileString(path.join(repositoryRoot, "assets", "helm", name));
  const prodSvg = yield* readSource("helm-icon.svg");
  const blueprintSvg = yield* readSource("helm-blueprint-icon.svg");

  const foregroundSvg = canvasSvg(
    ADAPTIVE_CANVAS,
    centered(FOREGROUND_SCALE, mark("#e9b24c", "#f6f2e8")),
  );
  const monochromeSvg = canvasSvg(
    ADAPTIVE_CANVAS,
    centered(FOREGROUND_SCALE, mark("#ffffff", "#ffffff")),
  );
  const notificationSvg = canvasSvg(
    NOTIFICATION_CANVAS,
    centered(NOTIFICATION_SCALE, mark("#ffffff", "#ffffff")),
  );

  const foreground = yield* rasterize("foreground", foregroundSvg, ADAPTIVE_CANVAS);
  const monochrome = yield* rasterize("monochrome", monochromeSvg, ADAPTIVE_CANVAS);
  const notification = yield* rasterize("notification", notificationSvg, NOTIFICATION_CANVAS);
  const blueprintBackground = yield* rasterize(
    "blueprint-background",
    canvasSvg(ADAPTIVE_CANVAS, backgroundInner(blueprintSvg)),
    ADAPTIVE_CANVAS,
  );
  const prodBackground = yield* rasterize(
    "prod-background",
    canvasSvg(ADAPTIVE_CANVAS, backgroundInner(prodSvg)),
    ADAPTIVE_CANVAS,
  );

  const splash = Effect.fn("exportAndroidIcons.splash")(function* (
    label: string,
    background: Buffer,
  ) {
    const foregroundSplash = yield* rasterize(
      `${label}-splash-mark`,
      canvasSvg(SPLASH_CANVAS, centered(FOREGROUND_SCALE, mark("#e9b24c", "#f6f2e8"))),
      SPLASH_CANVAS,
    );
    return yield* composite(`${label}-splash`, background, [{ input: foregroundSplash }]);
  });

  const blueprintSplashBackground = yield* rasterize(
    "blueprint-splash-background",
    canvasSvg(SPLASH_CANVAS, backgroundInner(blueprintSvg)),
    SPLASH_CANVAS,
  );
  const prodSplashBackground = yield* rasterize(
    "prod-splash-background",
    canvasSvg(SPLASH_CANVAS, backgroundInner(prodSvg)),
    SPLASH_CANVAS,
  );
  const outputs = [
    ["android-icon-foreground.png", foreground],
    ["android-icon-monochrome.png", monochrome],
    ["android-notification-icon.png", notification],
    ["android-icon-background-dev.png", blueprintBackground],
    ["android-icon-background-preview.png", blueprintBackground],
    ["android-icon-background.png", prodBackground],
    ["android-splash-icon-dev.png", yield* splash("dev", blueprintSplashBackground)],
    ["android-splash-icon-preview.png", yield* splash("preview", blueprintSplashBackground)],
    ["android-splash-icon.png", yield* splash("prod", prodSplashBackground)],
  ] as const;

  for (const [name, contents] of outputs) {
    yield* fs.writeFile(path.join(repositoryRoot, OUTPUT_DIRECTORY, name), contents);
    yield* Console.log(`wrote ${OUTPUT_DIRECTORY}/${name}`);
  }
});

if (import.meta.main) {
  exportAndroidIcons.pipe(Effect.provide(NodeServices.layer), NodeRuntime.runMain);
}
