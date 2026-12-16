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

// Helm lighthouse mark (geometry in a 1024 viewBox), monochrome via stroke and fill.
const mark = (stroke: string, fill: string) => `
  <g transform="translate(0 -52)" stroke="${stroke}" stroke-width="34" stroke-linecap="round" stroke-linejoin="round">
    <path d="M404 396 L236 334 M404 442 L236 494" fill="none"/>
    <path d="M620 396 L788 334 M620 442 L788 494" fill="none"/>
    <path d="M386 848 L436 486 H588 L638 848 Z" fill="${fill}" stroke="${stroke}"/>
    <path d="M407 676 H617 M400 758 H624" fill="none" stroke-width="26"/>
    <rect x="402" y="444" width="220" height="44" rx="18" fill="${stroke}" stroke="none"/>
    <rect x="448" y="330" width="128" height="114" rx="20" fill="${stroke}" stroke="none"/>
    <rect x="474" y="354" width="76" height="66" rx="12" fill="${fill}" stroke="none"/>
    <path d="M420 330 L512 208 L604 330 Z" fill="${stroke}" stroke="${stroke}" stroke-width="20"/>
    <circle cx="512" cy="190" r="18" fill="${stroke}" stroke="none"/>
    <path d="M286 880 Q364 838 446 866 Q512 834 578 866 Q660 838 738 880 L738 914 H286 Z" fill="${stroke}" stroke="none"/>
    <path d="M330 958 H694" fill="none" stroke-width="26"/>
  </g>
`;

// FigCraft Helm SVGs draw the full-bleed plot inside one wrapping <g>: base
// gradient, ambient glow, optional blueprint grid, ground and water, then the
// lighthouse. Keep the plot layers and drop the lighthouse and its light beams.
const backgroundInner = (svg: string): string => {
  const defs = svg.match(/<defs>[\s\S]*?<\/defs>/)?.[0] ?? "";
  const artworkStart = svg.indexOf("<g>");
  if (artworkStart === -1) return defs;
  let depth = 0;
  let cursor = artworkStart;
  let contentStart = -1;
  let contentEnd = -1;
  while (cursor < svg.length) {
    const nextOpen = svg.indexOf("<g", cursor);
    const nextClose = svg.indexOf("</g>", cursor);
    if (nextClose === -1) break;
    if (nextOpen !== -1 && nextOpen < nextClose) {
      depth += 1;
      if (depth === 1) contentStart = svg.indexOf(">", nextOpen) + 1;
      cursor = nextOpen + 2;
    } else {
      depth -= 1;
      if (depth === 0) {
        contentEnd = nextClose;
        break;
      }
      cursor = nextClose + 4;
    }
  }
  if (contentStart === -1 || contentEnd === -1) return defs;
  const content = svg.slice(contentStart, contentEnd);

  const children: string[] = [];
  let index = 0;
  while (index < content.length) {
    const start = content.indexOf("<", index);
    if (start === -1) break;
    if (content.startsWith("<path", start)) {
      const end = content.indexOf("/>", start);
      if (end === -1) break;
      children.push(content.slice(start, end + 2));
      index = end + 2;
    } else if (content.startsWith("<g", start)) {
      let groupDepth = 0;
      let scan = start;
      let end = -1;
      while (scan < content.length) {
        const open = content.indexOf("<g", scan);
        const close = content.indexOf("</g>", scan);
        if (close === -1) break;
        if (open !== -1 && open < close) {
          groupDepth += 1;
          scan = open + 2;
        } else {
          groupDepth -= 1;
          if (groupDepth === 0) {
            end = close + 4;
            break;
          }
          scan = close + 4;
        }
      }
      if (end === -1) break;
      children.push(content.slice(start, end));
      index = end;
    } else {
      index = start + 1;
    }
  }

  const gradientIds = (element: string) =>
    Array.from(element.matchAll(/url\(#paint(\d+)\)/g), (match) => Number(match[1]));
  const layers: string[] = [];
  for (const child of children) {
    const ids = gradientIds(child);
    if (ids.includes(1)) {
      layers.push('<rect width="1024" height="1024" fill="url(#paint1)"/>');
      continue;
    }
    if (ids.some((id) => id >= 8)) break;
    if (ids.some((id) => id >= 4 && id <= 6)) continue;
    layers.push(child.replace(/\s+clip-path="url\(#clip2\)"/g, ""));
  }
  return `${defs}${layers.join("")}`;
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
