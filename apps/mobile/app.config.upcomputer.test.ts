import { afterEach, expect, it, vi } from "vite-plus/test";

// Keep config parsing independent of local env files and build credentials.
vi.mock("../../scripts/lib/public-config.ts", () => ({
  loadRepoEnv: () => ({
    APP_VARIANT: process.env.APP_VARIANT,
    // app.config.ts copies this into process.env, where undefined would become "undefined".
    ...(process.env.T3CODE_IOS_TEAM_ID
      ? { T3CODE_IOS_TEAM_ID: process.env.T3CODE_IOS_TEAM_ID }
      : {}),
    ...(process.env.T3CODE_MOBILE_BUILD_NUMBER
      ? { T3CODE_MOBILE_BUILD_NUMBER: process.env.T3CODE_MOBILE_BUILD_NUMBER }
      : {}),
    ...(process.env.T3CODE_ANDROID_GOOGLE_SERVICES_FILE
      ? { T3CODE_ANDROID_GOOGLE_SERVICES_FILE: process.env.T3CODE_ANDROID_GOOGLE_SERVICES_FILE }
      : {}),
  }),
}));

afterEach(() => {
  vi.unstubAllEnvs();
});

async function loadConfig(variant: string | undefined) {
  vi.resetModules();
  vi.stubEnv("APP_VARIANT", variant);
  return (await import("./app.config.ts")).default;
}

// iOS and Android both carry Helm's identity; the Android package matches the iOS bundle id.
// Dev and preview builds keep the disc on their own background, so they stand apart on a phone.
it.each([
  [undefined, "dev.valthvn.helm.mobile", "helm", "Helm", ""],
  ["development", "dev.valthvn.helm.mobile.dev", "helm-dev", "Helm Dev", "-dev"],
  ["preview", "dev.valthvn.helm.mobile.preview", "helm-preview", "Helm Preview", "-preview"],
  ["production", "dev.valthvn.helm.mobile", "helm", "Helm", ""],
])("uses the Helm identity for APP_VARIANT=%j", async (value, identifier, scheme, name, art) => {
  const config = await loadConfig(value);
  expect(config.ios?.bundleIdentifier).toBe(identifier);
  expect(config.scheme).toBe(scheme);
  expect(config.name).toBe(name);
  expect(config.ios?.entitlements?.["keychain-access-groups"]).toEqual([
    `$(AppIdentifierPrefix)${identifier}`,
  ]);
  const pluginOptions = (name: string) =>
    (
      config.plugins?.find((plugin) => Array.isArray(plugin) && plugin[0] === name) as
        | [string, Record<string, unknown>]
        | undefined
    )?.[1];
  expect(pluginOptions("expo-widgets")).toMatchObject({
    bundleIdentifier: `${identifier}.widgets`,
    groupIdentifier: `group.${identifier}`,
    enablePushNotifications: true,
  });
  expect(pluginOptions("expo-sharing")?.ios).toMatchObject({
    extensionBundleIdentifier: `${identifier}.sharing`,
    appGroupId: `group.${identifier}`,
  });
  expect(pluginOptions("@clerk/expo")).toMatchObject({ appleSignIn: false });
  expect(pluginOptions("expo-secure-store")?.faceIDPermission).toMatch(/^Allow Helm /);
  // Universal links and passkeys wait for our domains' association files.
  expect(config.ios?.associatedDomains).toBeUndefined();
  expect(config.updates).toEqual({ enabled: false });
  // Helm Connect delivers APNs pushes and Live Activities.
  expect(config.extra?.agentAwarenessPushEnabled).toBeUndefined();
  expect(config.extra?.eas?.projectId).toBeUndefined();
  expect(config.android?.package).toBe(identifier);
  // App links wait for our domain's assetlinks.json.
  expect(config.android?.intentFilters).toBeUndefined();
  expect(config.android?.adaptiveIcon).toMatchObject({
    foregroundImage: "./assets/helm/android-icon-foreground.png",
    backgroundImage: `./assets/helm/android-icon-background${art}.png`,
    monochromeImage: "./assets/helm/android-icon-monochrome.png",
  });
  expect(pluginOptions("expo-notifications")?.icon).toBe(
    "./assets/helm/android-notification-icon.png",
  );
  expect(pluginOptions("expo-splash-screen")?.android).toMatchObject({
    image: `./assets/helm/android-splash-icon${art}.png`,
  });
  expect(config.slug).toBe("helm");
  // Upstream's artwork lives in assets/android-*; Helm's lives in assets/helm/.
  expect(JSON.stringify(config)).not.toMatch(
    /t3\.codes|t3tools|pingdotgg|u\.expo\.dev|ARK85ZXQ4Z|T3 Code|Up\.computer|upcomputer|\.icon"|assets\/android-/,
  );
});

it("uses the Firebase file from T3CODE_ANDROID_GOOGLE_SERVICES_FILE and none otherwise", async () => {
  expect((await loadConfig("production")).android?.googleServicesFile).toBeUndefined();
  vi.stubEnv("T3CODE_ANDROID_GOOGLE_SERVICES_FILE", "./google-services.json");
  expect((await loadConfig("production")).android?.googleServicesFile).toBe(
    "./google-services.json",
  );
});

it("signs with the team from T3CODE_IOS_TEAM_ID and with no team otherwise", async () => {
  expect((await loadConfig("development")).ios?.appleTeamId).toBeUndefined();
  vi.stubEnv("T3CODE_IOS_TEAM_ID", "ABCDE12345");
  expect((await loadConfig("development")).ios?.appleTeamId).toBe("ABCDE12345");
});

it("numbers iPhone and Android builds from T3CODE_MOBILE_BUILD_NUMBER", async () => {
  const unnumbered = await loadConfig("production");
  expect([unnumbered.ios?.buildNumber, unnumbered.android?.versionCode]).toEqual([
    undefined,
    undefined,
  ]);
  vi.stubEnv("T3CODE_MOBILE_BUILD_NUMBER", "482970");
  const numbered = await loadConfig("production");
  expect([numbered.ios?.buildNumber, numbered.android?.versionCode]).toEqual(["482970", 482970]);
  vi.stubEnv("T3CODE_MOBILE_BUILD_NUMBER", "48.2");
  await expect(loadConfig("production")).rejects.toThrow(/positive integer/);
});
