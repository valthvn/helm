import { describe, expect, it } from "vite-plus/test";

import { BRAND_ASSET_PATHS } from "./brand-assets.ts";

describe("brand-assets", () => {
  it("points every channel at the Helm icon families", () => {
    expect([
      BRAND_ASSET_PATHS.developmentIconSvg,
      BRAND_ASSET_PATHS.nightlyIconSvg,
      BRAND_ASSET_PATHS.productionIconSvg,
    ]).toEqual([
      "assets/helm/helm-blueprint-icon.svg",
      "assets/helm/helm-blueprint-icon.svg",
      "assets/helm/helm-icon.svg",
    ]);
    expect(BRAND_ASSET_PATHS.developmentDesktopIconPng).toMatch(/^assets\/dev\/helm-blueprint-/);
    // Like V1, nightly builds use the blueprint artwork.
    expect(BRAND_ASSET_PATHS.nightlyMacIconPng).toMatch(/^assets\/dev\/helm-blueprint-/);
    expect(BRAND_ASSET_PATHS.productionMacIconPng).toMatch(/^assets\/prod\/helm-/);
  });
});
