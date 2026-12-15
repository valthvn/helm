#!/usr/bin/env node

// @effect-diagnostics globalErrorInEffectCatch:off globalErrorInEffectFailure:off effectFnOpportunity:off - Icon export failures are plain script errors.

// Renders the Helm icon SVG sources into every desktop, mobile and web size.
// The SVG source is the single artwork source; upstream's Icon Composer files
// stay in the tree untouched.

import * as NodeRuntime from "@effect/platform-node/NodeRuntime";
import * as NodeServices from "@effect/platform-node/NodeServices";
import * as Console from "effect/Console";
import * as Effect from "effect/Effect";
import * as FileSystem from "effect/FileSystem";
import * as Path from "effect/Path";
import { Command, Flag } from "effect/cli";
import sharp from "sharp";

import { BRAND_ASSET_PATHS, DEVELOPMENT_PUBLIC_ICON_OVERRIDES } from "./lib/brand-assets.ts";
import { encodePngIco, WINDOWS_ICON_SIZES } from "./lib/icon-export.ts";

interface VariantOutputs {
  readonly ios: string;
  readonly macos: string;
  readonly universal: string;
  readonly appleTouch: string;
  readonly webIcon192: string;
  readonly webIcon512: string;
  readonly favicon16: string;
  readonly favicon32: string;
  readonly faviconIco: string;
  readonly windowsIco: string;
}

interface IconVariant {
  readonly label: string;
  readonly source: string;
  readonly outputs: VariantOutputs;
}

const ICON_VARIANTS = [
  {
    label: "development",
    source: BRAND_ASSET_PATHS.developmentIconSvg,
    outputs: {
      ios: BRAND_ASSET_PATHS.developmentIosIconPng,
      macos: BRAND_ASSET_PATHS.developmentDesktopIconPng,
      universal: BRAND_ASSET_PATHS.developmentUniversalIconPng,
      appleTouch: BRAND_ASSET_PATHS.developmentWebAppleTouchIconPng,
      webIcon192: BRAND_ASSET_PATHS.developmentWebIcon192Png,
      webIcon512: BRAND_ASSET_PATHS.developmentWebIcon512Png,
      favicon16: BRAND_ASSET_PATHS.developmentWebFavicon16Png,
      favicon32: BRAND_ASSET_PATHS.developmentWebFavicon32Png,
      faviconIco: BRAND_ASSET_PATHS.developmentWebFaviconIco,
      windowsIco: BRAND_ASSET_PATHS.developmentWindowsIconIco,
    },
  },
  {
    label: "preview",
    source: BRAND_ASSET_PATHS.nightlyIconSvg,
    outputs: {
      ios: BRAND_ASSET_PATHS.nightlyIosIconPng,
      macos: BRAND_ASSET_PATHS.nightlyMacIconPng,
      universal: BRAND_ASSET_PATHS.nightlyLinuxIconPng,
      appleTouch: BRAND_ASSET_PATHS.nightlyWebAppleTouchIconPng,
      webIcon192: BRAND_ASSET_PATHS.nightlyWebIcon192Png,
      webIcon512: BRAND_ASSET_PATHS.nightlyWebIcon512Png,
      favicon16: BRAND_ASSET_PATHS.nightlyWebFavicon16Png,
      favicon32: BRAND_ASSET_PATHS.nightlyWebFavicon32Png,
      faviconIco: BRAND_ASSET_PATHS.nightlyWebFaviconIco,
      windowsIco: BRAND_ASSET_PATHS.nightlyWindowsIconIco,
    },
  },
  {
    label: "production",
    source: BRAND_ASSET_PATHS.productionIconSvg,
    outputs: {
      ios: BRAND_ASSET_PATHS.productionIosIconPng,
      macos: BRAND_ASSET_PATHS.productionMacIconPng,
      universal: BRAND_ASSET_PATHS.productionLinuxIconPng,
      appleTouch: BRAND_ASSET_PATHS.productionWebAppleTouchIconPng,
      webIcon192: BRAND_ASSET_PATHS.productionWebIcon192Png,
      webIcon512: BRAND_ASSET_PATHS.productionWebIcon512Png,
      favicon16: BRAND_ASSET_PATHS.productionWebFavicon16Png,
      favicon32: BRAND_ASSET_PATHS.productionWebFavicon32Png,
      faviconIco: BRAND_ASSET_PATHS.productionWebFaviconIco,
      windowsIco: BRAND_ASSET_PATHS.productionWindowsIconIco,
    },
  },
] as const satisfies ReadonlyArray<IconVariant>;

const renderPng = (svg: string, size: number) =>
  Effect.tryPromise({
    try: () =>
      sharp(Buffer.from(svg), { density: 384 })
        .resize(size, size, { fit: "fill" })
        .png()
        .toBuffer(),
    catch: (cause) => new Error(`Failed to render the Helm icon at ${size}x${size}.`, { cause }),
  });

export const exportBrandIcons = Effect.fn("exportBrandIcons")(function* (checkOnly: boolean) {
  const fs = yield* FileSystem.FileSystem;
  const path = yield* Path.Path;
  const repositoryRoot = path.resolve(import.meta.dirname, "..");

  const generated = new Map<string, Buffer>();
  for (const variant of ICON_VARIANTS) {
    const sourcePath = path.join(repositoryRoot, variant.source);
    if (!(yield* fs.exists(sourcePath))) {
      return yield* Effect.fail(new Error(`Missing Helm icon source: ${variant.source}`));
    }
    const svg = yield* fs.readFileString(sourcePath);
    const cache = new Map<number, Buffer>();
    const render = Effect.fn("exportBrandIcons.render")(function* (size: number) {
      const cached = cache.get(size);
      if (cached) return cached;
      const contents = yield* renderPng(svg, size);
      cache.set(size, contents);
      return contents;
    });

    const ios = yield* render(1024);
    const icoRenditions = yield* Effect.forEach(
      WINDOWS_ICON_SIZES,
      (size) => render(size).pipe(Effect.map((contents) => ({ size, contents }))),
      { concurrency: 1 },
    );
    const ico = yield* Effect.try({
      try: () => encodePngIco(icoRenditions),
      catch: (cause) =>
        new Error(`Failed to encode ICO renditions for ${variant.label}.`, { cause }),
    });
    generated.set(variant.outputs.ios, ios);
    generated.set(variant.outputs.macos, ios);
    generated.set(variant.outputs.universal, ios);
    generated.set(variant.outputs.appleTouch, yield* render(180));
    generated.set(variant.outputs.webIcon192, yield* render(192));
    generated.set(variant.outputs.webIcon512, yield* render(512));
    generated.set(variant.outputs.favicon16, yield* render(16));
    generated.set(variant.outputs.favicon32, yield* render(32));
    generated.set(variant.outputs.faviconIco, ico);
    generated.set(variant.outputs.windowsIco, ico);
  }

  for (const override of DEVELOPMENT_PUBLIC_ICON_OVERRIDES) {
    const sourceContents = generated.get(override.sourceRelativePath);
    if (sourceContents === undefined) {
      return yield* Effect.fail(
        new Error(`Generated development web icon is missing: ${override.sourceRelativePath}`),
      );
    }
    generated.set(override.targetRelativePath, sourceContents);
  }

  if (checkOnly) {
    const stale = yield* Effect.filter(
      [...generated.entries()],
      ([relativePath, contents]) =>
        fs.exists(path.join(repositoryRoot, relativePath)).pipe(
          Effect.flatMap((exists) =>
            exists
              ? fs.readFile(path.join(repositoryRoot, relativePath)).pipe(
                  Effect.map((actual) => !Buffer.from(actual).equals(contents)),
                  Effect.orElseSucceed(() => true),
                )
              : Effect.succeed(true),
          ),
        ),
      { concurrency: "unbounded" },
    );
    if (stale.length > 0) {
      return yield* Effect.fail(
        new Error(
          `Generated icon assets are stale:\n${stale.map(([file]) => `- ${file}`).join("\n")}`,
        ),
      );
    }
    yield* Console.log(`All ${generated.size} generated icon assets are current.`);
    return;
  }

  yield* Effect.forEach(
    [...generated.entries()],
    ([relativePath, contents]) =>
      Effect.gen(function* () {
        const targetPath = path.join(repositoryRoot, relativePath);
        yield* fs.makeDirectory(path.dirname(targetPath), { recursive: true });
        yield* fs.writeFile(targetPath, contents);
      }),
    { concurrency: 1, discard: true },
  );
  yield* Console.log(`Updated ${generated.size} generated icon assets.`);
});

export const exportBrandIconsCommand = Command.make(
  "export-brand-icons",
  {
    check: Flag.Boolean("check").pipe(
      Flag.withDescription("Verify generated icon assets without modifying files."),
      Flag.withDefault(false),
    ),
  },
  ({ check }) => exportBrandIcons(check),
).pipe(
  Command.withDescription(
    "Export development, preview, and production assets from Helm icon SVGs.",
  ),
);

if (import.meta.main) {
  Command.run(exportBrandIconsCommand, { version: "0.0.0" }).pipe(
    Effect.provide(NodeServices.layer),
    NodeRuntime.runMain,
  );
}
