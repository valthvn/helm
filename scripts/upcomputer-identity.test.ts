import { assert, it } from "@effect/vitest";
import * as NodeServices from "@effect/platform-node/NodeServices";
import * as ConfigProvider from "effect/ConfigProvider";
import * as Effect from "effect/Effect";
import * as Layer from "effect/Layer";

import * as Identity from "@t3tools/shared/upcomputerIdentity";

import {
  createBuildConfig,
  resolveDesktopProductName,
  resolveMacMenuBarInfoPlistStrings,
} from "./build-desktop-artifact.ts";

// Helm's release and packaging identity. The literals live here on purpose so
// an accidental edit to the identity module fails a test instead of shipping.
const HELM = {
  appId: "dev.valthvn.helm",
  localTestAppId: "dev.valthvn.helm.localtest",
  productName: "Helm (Alpha)",
  nightlyProductName: "Helm (Nightly)",
  localTestProductName: "Helm Local Test",
  demoProductName: "Helm Demo",
  demoAppId: "dev.valthvn.helm.demo",
  schemes: ["helm", "helm-dev"],
  homeDirectory: ".helm",
  localTestHomeDirectory: ".helm-local-test",
  executableName: "helm",
  userDataDirectory: "Helm",
  developmentUserDataDirectory: "Helm (Dev)",
  updateRepository: "valthvn/helm",
} as const;

// macOS also registers http and https so the app can be the default web
// browser (product flag `defaultBrowser`). Local builds keep this entry; only
// the app's own schemes stay off them.
const MAC_WEB_BROWSER_PROTOCOL = {
  name: "Web site URL",
  schemes: ["http", "https"],
  role: "Viewer",
} as const;

const releaseEnvironment = Layer.mergeAll(
  NodeServices.layer,
  ConfigProvider.layer(
    ConfigProvider.fromEnv({ env: { GITHUB_REPOSITORY: HELM.updateRepository } }),
  ),
);

it("keeps the Helm identity constants", () => {
  assert.equal(Identity.UPCOMPUTER_APP_ID, HELM.appId);
  assert.equal(Identity.UPCOMPUTER_LOCAL_TEST_APP_ID, HELM.localTestAppId);
  assert.equal(Identity.UPCOMPUTER_DESKTOP_PRODUCT_NAME, HELM.productName);
  assert.equal(Identity.UPCOMPUTER_NIGHTLY_DESKTOP_PRODUCT_NAME, HELM.nightlyProductName);
  assert.equal(Identity.UPCOMPUTER_LOCAL_TEST_APP_NAME, HELM.localTestProductName);
  assert.deepStrictEqual(
    [Identity.UPCOMPUTER_PROTOCOL_SCHEME, Identity.UPCOMPUTER_DEVELOPMENT_PROTOCOL_SCHEME],
    HELM.schemes,
  );
  assert.equal(Identity.UPCOMPUTER_HOME_DIRECTORY_NAME, HELM.homeDirectory);
  assert.equal(Identity.UPCOMPUTER_LOCAL_TEST_HOME_DIRECTORY_NAME, HELM.localTestHomeDirectory);
  assert.equal(Identity.UPCOMPUTER_EXECUTABLE_NAME, HELM.executableName);
  assert.equal(Identity.UPCOMPUTER_USER_DATA_DIR_NAME, HELM.userDataDirectory);
  assert.equal(
    Identity.UPCOMPUTER_DEVELOPMENT_USER_DATA_DIR_NAME,
    HELM.developmentUserDataDirectory,
  );
  assert.equal(Identity.UPCOMPUTER_UPDATE_REPOSITORY, HELM.updateRepository);
});

it("names packaged builds for Helm", () => {
  assert.equal(resolveDesktopProductName("0.0.46"), HELM.productName);
  assert.equal(resolveDesktopProductName("0.0.46-nightly.20261005.1"), HELM.nightlyProductName);
  assert.equal(resolveDesktopProductName("0.0.46-localtest.1"), HELM.localTestProductName);
  assert.equal(resolveDesktopProductName("0.0.46-demo.1"), HELM.demoProductName);
});

it.effect("packages releases with the Helm app id, schemes and update feed", () =>
  Effect.gen(function* () {
    for (const [platform, target] of [
      ["mac", "dmg"],
      ["linux", "AppImage"],
      ["win", "nsis"],
    ] as const) {
      const config = yield* createBuildConfig(
        platform,
        target,
        "0.0.46",
        false,
        false,
        undefined,
        undefined,
      );
      assert.equal(config.appId, HELM.appId);
      assert.equal(config.productName, HELM.productName);
      assert.deepStrictEqual(config.publish, [
        { provider: "github", owner: "valthvn", repo: "helm", releaseType: "release" },
      ]);
    }

    const mac = yield* createBuildConfig(
      "mac",
      "dmg",
      "0.0.46",
      false,
      false,
      undefined,
      undefined,
    );
    assert.deepStrictEqual((mac.mac as Record<string, unknown>).protocols, [
      { name: "Helm", schemes: HELM.schemes },
      MAC_WEB_BROWSER_PROTOCOL,
    ]);
    const linux = yield* createBuildConfig(
      "linux",
      "AppImage",
      "0.0.46",
      false,
      false,
      undefined,
      undefined,
    );
    const linuxConfig = linux.linux as Record<string, unknown>;
    assert.equal(linuxConfig.executableName, HELM.executableName);
    assert.deepStrictEqual(linuxConfig.protocols, [{ name: "Helm", schemes: HELM.schemes }]);

    const nightly = yield* createBuildConfig(
      "mac",
      "dmg",
      "0.0.46-nightly.20261005.1",
      false,
      false,
      undefined,
      undefined,
    );
    assert.equal(nightly.appId, HELM.appId);
    assert.deepStrictEqual(nightly.publish, [
      {
        provider: "github",
        owner: "valthvn",
        repo: "helm",
        releaseType: "prerelease",
        channel: "nightly",
      },
    ]);
  }).pipe(Effect.provide(releaseEnvironment)),
);

it.effect("keeps local test and demo builds off the Alpha bundle id, schemes and update feed", () =>
  Effect.gen(function* () {
    for (const [version, appId, productName, menuBarStrings] of [
      ["0.0.46-localtest.1", HELM.localTestAppId, HELM.localTestProductName, undefined],
      // Only the localized name changes: Electron finds its helpers by the raw CFBundleName.
      ["0.0.46-demo.1", HELM.demoAppId, HELM.demoProductName, '"CFBundleName" = "Helm";\n'],
    ] as const) {
      const config = yield* createBuildConfig(
        "mac",
        "dmg",
        version,
        false,
        false,
        undefined,
        undefined,
      );
      assert.equal(config.appId, appId);
      assert.equal(config.productName, productName);
      // Null, not absent: electron-builder would infer a GitHub feed from a token otherwise.
      assert.isNull(config.publish);
      assert.deepStrictEqual((config.mac as Record<string, unknown>).protocols, [
        MAC_WEB_BROWSER_PROTOCOL,
      ]);
      assert.equal(resolveMacMenuBarInfoPlistStrings(version), menuBarStrings);
      assert.equal(
        (config.extraResources as ReadonlyArray<{ to: string }>).some(
          (resource) => resource.to === "en.lproj",
        ),
        menuBarStrings !== undefined,
      );
    }
    assert.isUndefined(resolveMacMenuBarInfoPlistStrings("0.0.46"));
    assert.isUndefined(resolveMacMenuBarInfoPlistStrings("0.0.46-nightly.20261005.1"));
  }).pipe(Effect.provide(releaseEnvironment)),
);
