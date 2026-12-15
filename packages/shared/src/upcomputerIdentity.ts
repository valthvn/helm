/**
 * The Helm product identity.
 *
 * These values name the app for users and the OS, and identify its state,
 * protocols and release feed. `scripts/check-branding.ts` fails when one of
 * them, or a place that should read them, regresses to an upstream value after
 * a merge. See `docs/branding.md`.
 */

/** User-visible product name. Window titles append a stage label. */
export const UPCOMPUTER_PRODUCT_NAME = "Helm";

/** macOS bundle id, Windows AppUserModelID and electron-builder `appId`. */
export const UPCOMPUTER_APP_ID = "dev.valthvn.helm";

/** Packaged stable product name; also the macOS keychain and app bundle name. */
export const UPCOMPUTER_DESKTOP_PRODUCT_NAME = "Helm (Alpha)";
export const UPCOMPUTER_NIGHTLY_DESKTOP_PRODUCT_NAME = "Helm (Nightly)";

/** Electron profile folders under the OS app-data directory. */
export const UPCOMPUTER_USER_DATA_DIR_NAME = "Helm";
export const UPCOMPUTER_DEVELOPMENT_USER_DATA_DIR_NAME = "Helm (Dev)";

export const UPCOMPUTER_PROTOCOL_SCHEME = "helm";
export const UPCOMPUTER_DEVELOPMENT_PROTOCOL_SCHEME = "helm-dev";

/** Packaged executable, npm-style package name and electron-updater cache name. */
export const UPCOMPUTER_EXECUTABLE_NAME = "helm";
export const UPCOMPUTER_PUBLISHER_NAME = "Helm";

/** Base data directory under the user's home; worktrees use the same name locally. */
export const UPCOMPUTER_HOME_DIRECTORY_NAME = ".helm";

/** GitHub repository whose releases carry the desktop update feed. */
export const UPCOMPUTER_UPDATE_REPOSITORY = "valthvn/helm";
export const UPCOMPUTER_SITE_URL = "https://github.com/valthvn/helm";
/** The hosted web app; prompt links point here so any browser can open them. */
export const UPCOMPUTER_HOSTED_APP_URL = "https://github.com/valthvn/helm";
export const UPCOMPUTER_SUPPORT_EMAIL = "support@valthvn.dev";

/**
 * A packaged, opt-in local QA build (`X.Y.Z-localtest.N`). It never shares
 * the Alpha app's state, bundle id or update feed.
 */
export const UPCOMPUTER_LOCAL_TEST_APP_NAME = "Helm Local Test";
export const UPCOMPUTER_LOCAL_TEST_APP_ID = "dev.valthvn.helm.localtest";
export const UPCOMPUTER_LOCAL_TEST_HOME_DIRECTORY_NAME = ".helm-local-test";

function isUpcomputerLocalTestVersion(version: string): boolean {
  return /^\d+\.\d+\.\d+-localtest\.\d+$/.test(version);
}

/**
 * A packaged demo build (`X.Y.Z-demo.N`) for showing the app with made-up
 * data. Like the local test build it has its own state, bundle id and no
 * update feed, so it can run next to Alpha and Local Test.
 */
const UPCOMPUTER_DEMO_APP_NAME = "Helm Demo";
const UPCOMPUTER_DEMO_APP_ID = "dev.valthvn.helm.demo";
const UPCOMPUTER_DEMO_HOME_DIRECTORY_NAME = ".helm-demo";

function isUpcomputerDemoVersion(version: string): boolean {
  return /^\d+\.\d+\.\d+-demo\.\d+$/.test(version);
}

/**
 * The separate identity of a local build (local test or demo): app and
 * Electron profile name, bundle id and home directory. `undefined` for
 * Alpha, nightly and dev builds, which use the main identity.
 */
export interface UpcomputerLocalBuildIdentity {
  readonly appName: string;
  /** macOS menu bar and app menu name; only the demo drops its suffix, for recordings. */
  readonly menuBarName: string;
  readonly appId: string;
  readonly homeDirectoryName: string;
}

export function resolveUpcomputerLocalBuildIdentity(
  version: string,
): UpcomputerLocalBuildIdentity | undefined {
  if (isUpcomputerLocalTestVersion(version)) {
    return {
      appName: UPCOMPUTER_LOCAL_TEST_APP_NAME,
      menuBarName: UPCOMPUTER_LOCAL_TEST_APP_NAME,
      appId: UPCOMPUTER_LOCAL_TEST_APP_ID,
      homeDirectoryName: UPCOMPUTER_LOCAL_TEST_HOME_DIRECTORY_NAME,
    };
  }
  if (isUpcomputerDemoVersion(version)) {
    return {
      appName: UPCOMPUTER_DEMO_APP_NAME,
      menuBarName: UPCOMPUTER_PRODUCT_NAME,
      appId: UPCOMPUTER_DEMO_APP_ID,
      homeDirectoryName: UPCOMPUTER_DEMO_HOME_DIRECTORY_NAME,
    };
  }
  return undefined;
}

/** What kind of build reports product telemetry, so test traffic can be told from users. */
export type UpcomputerBuildKind = "dev" | "localtest" | "rc" | "nightly" | "stable";

/**
 * Derived from the packaged app version alone. Unpackaged runs are dev builds
 * whatever version their package.json carries; demo builds count as local
 * builds, preview builds as nightly ones, and any other prerelease as an rc.
 */
export function resolveUpcomputerBuildKind(input: {
  readonly packaged: boolean;
  readonly version: string;
}): UpcomputerBuildKind {
  if (!input.packaged) return "dev";
  if (resolveUpcomputerLocalBuildIdentity(input.version)) return "localtest";
  if (/^[^-+]+-(?:nightly|preview)\.\d{8}\.\d+$/.test(input.version)) return "nightly";
  if (/^\d+\.\d+\.\d+$/.test(input.version)) return "stable";
  return "rc";
}
