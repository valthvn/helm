# Phone app beta builds

Helm's phone app has no published beta yet. The mobile config carries Helm's identity
(`dev.valthvn.helm.mobile` and variants), and the upstream workflows are kept for a later release.
Because the branding pass intentionally left `.github/workflows` untouched, the existing workflows
still contain Up.computer names, bundle ids and downstream release links until the fork maintainer
updates them for Helm.

Upstream's EAS and Play workflows (`mobile-eas-*`, `mobile-android-apk.yml`) run only in
`pingdotgg/t3code`, not in this fork.

| Workflow                     | Runner         | Result                                                        |
| ---------------------------- | -------------- | ------------------------------------------------------------- |
| `mobile-ios-testflight.yml`  | `macos-26`     | An iOS build; configure Helm's TestFlight app before enabling |
| `mobile-android-release.yml` | `ubuntu-24.04` | An Android APK from the workflow, to be renamed for Helm      |

Helm has no site link for an APK yet. If builds are published, use Helm's GitHub releases URL
(`https://github.com/valthvn/helm/releases/latest/download/...`) after updating the workflow's
artifact name.

## Versions

The app version is the release's core version (`apps/desktop`'s version when dispatched without
one). iOS gets its `X.Y.Z` part. The build number, used as both the iOS build number and the
Android `versionCode`, counts minutes since 2026-01-01 UTC
(`.github/scripts/mobile-build-version.cjs`), so every build is newer than the last without a
stored counter.

Both builds read Helm Connect's public config from the `production` environment, as the desktop
release does. Until a Helm relay is deployed, the app has no sign-in.

## Credentials

| Secret                                            | Used for                                                                                                                                     |
| ------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `ANDROID_KEYSTORE_BASE64`                         | The APK signing key. Installed APKs update only from APKs signed with it, so keep the key for Helm's builds.                                 |
| `ANDROID_KEYSTORE_PASSWORD`                       | Its store and key password                                                                                                                   |
| `IOS_DISTRIBUTION_PRIVATE_KEY`                    | Private key of the Apple Distribution certificate. The workflow creates the certificate once through the API and reuses it until it expires. |
| `ASC_API_KEY`, `ASC_API_KEY_ID`, `ASC_API_ISSUER` | App Store Connect API key (`.p8` text), Admin role. Without them the workflow uses `APPLE_API_KEY*`, the notarization key.                   |

The maintainer keeps backups of the Android keystore and the iOS private key outside the
repository. Apple's side needs, registered by hand under Helm's own Apple team: the App Group
`group.dev.valthvn.helm.mobile`, App IDs `dev.valthvn.helm.mobile` (App Groups, Push
Notifications), `.sharing` and `.widgets` (App Groups), and an App Store Connect app for
`dev.valthvn.helm.mobile`. The iPhone workflow checks these first. When one is missing it still
builds the app unsigned, then fails with the missing pieces in the run summary.

Each run recreates the App Store profiles named `Helm CI <bundle id>` once the workflow is updated
for Helm, so a capability added on Apple's side reaches the next build without manual steps.
