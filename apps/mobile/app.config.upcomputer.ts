import type { ExpoConfig } from "expo/config";
import { UPCOMPUTER_PROTOCOL_SCHEME } from "@t3tools/shared/upcomputerIdentity";

import { rebrandLine } from "../../scripts/lib/branding.ts";

/**
 * Helm's identity on top of upstream's finished Expo config, so
 * app.config.ts keeps upstream's text. See docs/branding.md.
 */

type AppVariant = "development" | "preview" | "production";

const UPSTREAM_BUNDLE_IDENTIFIER = "com.t3tools.t3code";
// Proposed, not confirmed: an App Store or TestFlight record fixes it for good.
// Kept in the desktop app's dev.valthvn.helm family, with a distinct mobile
// suffix so an iPhone app running on a Mac never shares the desktop's state.
export const UPCOMPUTER_MOBILE_BUNDLE_IDENTIFIER = "dev.valthvn.helm.mobile";

// Cut from the iOS icon (assets/prod/helm-ios-1024.png): the lighthouse mark is
// centred so round launcher masks keep it whole. Dev and preview builds use the
// blueprint-blue artwork so they stand apart on a phone.
const ANDROID_SHARED_ASSETS = {
  adaptiveForeground: "./assets/helm/android-icon-foreground.png",
  monochrome: "./assets/helm/android-icon-monochrome.png",
  notificationIcon: "./assets/helm/android-notification-icon.png",
  notificationColor: "#E9B24C",
} as const;

const ANDROID_VARIANT_ASSETS: Record<
  AppVariant,
  { readonly background: string; readonly backgroundColor: string; readonly splashIcon: string }
> = {
  development: {
    background: "./assets/helm/android-icon-background-dev.png",
    backgroundColor: "#2A67EE",
    splashIcon: "./assets/helm/android-splash-icon-dev.png",
  },
  preview: {
    background: "./assets/helm/android-icon-background-preview.png",
    backgroundColor: "#163DA6",
    splashIcon: "./assets/helm/android-splash-icon-preview.png",
  },
  production: {
    background: "./assets/helm/android-icon-background.png",
    backgroundColor: "#10263D",
    splashIcon: "./assets/helm/android-splash-icon.png",
  },
};

const SCHEMES: Record<AppVariant, string> = {
  development: `${UPCOMPUTER_PROTOCOL_SCHEME}-dev`,
  preview: `${UPCOMPUTER_PROTOCOL_SCHEME}-preview`,
  production: UPCOMPUTER_PROTOCOL_SCHEME,
};

function rebrand(value: unknown): unknown {
  if (typeof value === "string") {
    return rebrandLine(value).replaceAll(
      UPSTREAM_BUNDLE_IDENTIFIER,
      UPCOMPUTER_MOBILE_BUNDLE_IDENTIFIER,
    );
  }
  if (Array.isArray(value)) return value.map(rebrand);
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, rebrand(item)]));
  }
  return value;
}

type Plugin = NonNullable<ExpoConfig["plugins"]>[number];

// Our Clerk instance has no Apple sign-in.
// Secure store's default Face ID text names the Xcode target, so override it.
// The Android notification, shortcut and splash artwork replaces upstream's.
function pluginOptions(variant: AppVariant): Record<string, Record<string, unknown>> {
  const android = ANDROID_VARIANT_ASSETS[variant];
  return {
    "@clerk/expo": { appleSignIn: false },
    "expo-notifications": {
      icon: ANDROID_SHARED_ASSETS.notificationIcon,
      color: ANDROID_SHARED_ASSETS.notificationColor,
    },
    "expo-quick-actions": {
      androidIcons: {
        shortcut_icon: {
          foregroundImage: ANDROID_SHARED_ASSETS.adaptiveForeground,
          backgroundImage: android.background,
          backgroundColor: android.backgroundColor,
        },
      },
    },
    "expo-secure-store": {
      faceIDPermission: "Allow Helm to access your Face ID biometric data.",
    },
    // Android 12+ masks the middle two thirds of the 288dp canvas, like a launcher icon.
    "expo-splash-screen": {
      android: {
        image: android.splashIcon,
        imageWidth: 288,
        dark: { image: android.splashIcon },
      },
    },
  };
}

function withPluginOptions(
  plugin: Plugin,
  options: Record<string, Record<string, unknown>>,
): Plugin {
  const [name, upstream] = (Array.isArray(plugin) ? plugin : [plugin]) as [
    string,
    Record<string, unknown> | undefined,
  ];
  const overrides = options[name];
  return overrides ? [name, { ...upstream, ...overrides }] : plugin;
}

export function applyUpcomputerAppConfig(
  config: ExpoConfig,
  variant: AppVariant,
  env: Readonly<Record<string, string | undefined>>,
): ExpoConfig {
  const { owner: _owner, ...upstream } = config;
  const branded = rebrand(upstream) as Omit<ExpoConfig, "owner">;
  // Universal links and passkeys need our domains' association files (later phase).
  // The upstream Icon Composer projects carry the T3 mark; the PNG icon applies.
  const {
    associatedDomains: _associatedDomains,
    appleTeamId: _appleTeamId,
    icon: _icon,
    ...ios
  } = branded.ios ?? {};
  // App links need our domain's assetlinks.json for our package and signing key (later phase).
  // A Firebase file (T3CODE_ANDROID_GOOGLE_SERVICES_FILE) is ours: only upstream's EAS
  // workflows set it to theirs, and they do not run here.
  const {
    intentFilters: _intentFilters,
    adaptiveIcon: _adaptiveIcon,
    ...android
  } = branded.android ?? {};
  // The EAS project and its update channel belong to upstream.
  const { projectId: _projectId, ...eas } = (branded.extra?.eas ?? {}) as Record<string, unknown>;
  const appleTeamId = env.T3CODE_IOS_TEAM_ID?.trim();
  // Release workflows pass one increasing number for both stores (.github/scripts/mobile-build-version.cjs).
  const buildNumber = env.T3CODE_MOBILE_BUILD_NUMBER?.trim();
  if (buildNumber && !/^[1-9][0-9]*$/.test(buildNumber)) {
    throw new Error("T3CODE_MOBILE_BUILD_NUMBER must be a positive integer.");
  }
  const options = pluginOptions(variant);

  return {
    ...branded,
    slug: "helm",
    scheme: SCHEMES[variant],
    updates: { enabled: false },
    ios: {
      ...ios,
      ...(appleTeamId ? { appleTeamId } : {}),
      ...(buildNumber ? { buildNumber } : {}),
    },
    android: {
      ...android,
      ...(buildNumber ? { versionCode: Number(buildNumber) } : {}),
      adaptiveIcon: {
        foregroundImage: ANDROID_SHARED_ASSETS.adaptiveForeground,
        backgroundImage: ANDROID_VARIANT_ASSETS[variant].background,
        backgroundColor: ANDROID_VARIANT_ASSETS[variant].backgroundColor,
        monochromeImage: ANDROID_SHARED_ASSETS.monochrome,
      },
    },
    plugins: branded.plugins?.map((plugin) => withPluginOptions(plugin, options)),
    extra: { ...branded.extra, eas },
  };
}
