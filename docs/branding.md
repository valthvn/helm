# Helm branding

Helm is an unofficial fork of Up.computer, which itself is a fork of T3 Code. Only what users see,
plus the identifiers that cannot change after release, says Helm. Everything internal stays
upstream's, so merges from upstream stay cheap and upstream clients (such as the Swift iOS client)
stay compatible.

**Stays upstream:** the `@t3tools/*` package scope, `T3CODE_*` variable names, type, file and
function names, the `t3` npm package and runtime file names, the pairing and Connect protocol
(`/.well-known/t3/environment`, `urn:t3:...`, JWT `typ` values, the `t3-code` MCP server key, the
Codex `clientInfo`, relay stack and resource names), and the `upcomputer` name in internal symbols,
`*.upcomputer.ts` file names and product flag values. The `upcomputer` home directory field in
older docs is `helm` for users now.

## After every upstream merge

```sh
node scripts/apply-branding.ts   # rewrites T3 and Up.computer copy that came back in
node scripts/check-branding.ts   # fails on any other regression; fix those by hand
```

Resolve merge conflicts in rebranded lines by taking upstream's side, then run the codemod. CI and
the release preflight run the check. The brand checker uses only Node built-ins and works with
`node --experimental-strip-types`.

## Identity

The single source is `packages/shared/src/upcomputerIdentity.ts`. The file and export names stay
upstream's for a cheap sync; their values are Helm's.

| Identity                | Value                                                                                         | Set in                                                                                                                                                                                            |
| ----------------------- | --------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| App id, AppUserModelID  | `dev.valthvn.helm` (dev `.dev`)                                                               | `upcomputerIdentity.ts`, `apps/desktop/src/app/DesktopEnvironment.ts`, `scripts/build-desktop-artifact.ts`, `apps/desktop/scripts/electron-launcher.mjs`                                          |
| Product name            | `Helm (Alpha)`, nightly `Helm (Nightly)`, dev `Helm (Dev)`                                    | `apps/desktop/package.json`, `scripts/build-desktop-artifact.ts`, `DesktopEnvironment.ts` (`APP_BASE_NAME`)                                                                                       |
| URL schemes             | `helm`, `helm-dev`                                                                            | `apps/desktop/src/electron/ElectronProtocol.ts`, `apps/server/src/httpCors.ts`, `packages/shared/src/codexAuthHandoff.ts`, `packages/shared/src/providerAuthReturnUrl.ts`, build config, launcher |
| Home directory          | `~/.helm`, worktrees `.helm`                                                                  | `apps/desktop/src/app/DesktopStatePaths.ts`, `apps/server/src/os-jank.ts`, `packages/shared/src/devHome.ts`, `scripts/dev-runner.ts`, `.gitignore`                                                |
| Electron profile folder | `Helm`, dev `Helm (Dev)`                                                                      | `apps/desktop/src/app/DesktopUserData.ts`                                                                                                                                                         |
| Local test build        | `dev.valthvn.helm.localtest`, `Helm Local Test`, `~/.helm-local-test`                         | `apps/desktop/src/app/UpcomputerStartupEnvironment.ts`, `DesktopEnvironment.ts`, `DesktopUserData.ts`, build config                                                                               |
| Demo build (`-demo.N`)  | `dev.valthvn.helm.demo`, `Helm Demo` (menu bar `Helm`), `~/.helm-demo`                        | `apps/desktop/src/app/UpcomputerStartupEnvironment.ts`, `DesktopEnvironment.ts`, `DesktopUserData.ts`, build config                                                                               |
| Linux names             | executable and WM class `helm`, entry `dev.valthvn.helm.desktop`                              | `apps/desktop/src/app/DesktopEarlyElectronStartup.ts`, build config                                                                                                                               |
| Package name            | `helm` (NSIS name, updater cache)                                                             | `scripts/build-desktop-artifact.ts`                                                                                                                                                               |
| Update feed             | GitHub releases of `valthvn/helm`, stable tags `core-vX.Y.Z`, channels `latest` and `nightly` | `.github/workflows/release.yml`, `scripts/build-desktop-artifact.ts` (`GITHUB_REPOSITORY`), `scripts/resolve-previous-release-tag.ts`                                                             |
| Signing                 | Maintainer-provided Apple and Azure Trusted Signing secrets; passkey profile optional         | `.github/workflows/release.yml`, `scripts/build-desktop-artifact.ts`                                                                                                                              |
| Telemetry               | Off by default; Up.computer's PostHog key removed                                             | `apps/server/src/telemetry/AnalyticsService.ts` (empty key, key check pins removal)                                                                                                               |
| Hosted app URL          | `https://github.com/valthvn/helm`                                                             | `packages/shared/src/connectAuth.ts`                                                                                                                                                              |
| Prompt links            | `helm://new`, `https://github.com/valthvn/helm/new`                                           | `packages/shared/src/promptLinks.ts`, `apps/web/src/components/promptLinks/`                                                                                                                      |
| Worktree branch prefix  | `helm/` (matcher accepts legacy `upcomputer/` and `t3code/` temporary branches)               | `packages/shared/src/git.ts`, `packages/contracts/src/settings.ts`                                                                                                                                |
| Release links           | `valthvn/helm` releases, `core-v` tags                                                        | `apps/web/src/components/desktopUpdate.logic.ts`                                                                                                                                                  |
| CLI archives            | `valthvn/helm` (not published yet, fails closed)                                              | `packages/shared/src/cliRelease.ts`                                                                                                                                                               |

Support email is `support@valthvn.dev`. Website and hosted app links in the app and docs point at the
GitHub repository because Helm has no separate hosted domain yet. The marketing site in
`apps/marketing` is branded by hand for `https://helm.valthvn.dev`, which is also not deployed yet;
its identity files are pinned by check-branding.

## iPhone and Android app

`apps/mobile` is upstream's Expo app, renamed for Helm. iOS and Android both carry Helm's
identity. `apps/mobile/app.config.upcomputer.ts` applies it to upstream's finished Expo config
(`app.config.ts` calls it on its last line), and `apps/mobile/app.config.upcomputer.test.ts` fails
if a T3 id, Up.computer id, host or upstream artwork reaches the config. The file name and export
name are pinned internal identifiers.

| Identity                 | Value                                                                                           |
| ------------------------ | ----------------------------------------------------------------------------------------------- |
| Bundle id                | `dev.valthvn.helm.mobile`, `.dev`, `.preview`; not the desktop's id                             |
| Android package          | the same as the bundle id per variant                                                           |
| Android artwork          | `apps/mobile/assets/helm/`: the Helm wheel mark on variant backgrounds                          |
| Extensions and app group | `<bundle id>.widgets` (widgets and Live Activities), `<bundle id>.sharing`, `group.<bundle id>` |
| Display name             | `Helm`, `Helm Dev`, `Helm Preview`                                                              |
| URL schemes              | `helm`, `helm-dev`, `helm-preview`                                                              |
| Connect                  | relay and Clerk from the same public config as desktop (`T3CODE_RELAY_URL`, `T3CODE_CLERK_*`)   |
| Apple team               | `T3CODE_IOS_TEAM_ID`; unset builds have no team                                                 |

Bundle ids are fixed once an App Store or TestFlight record exists. Helm has no published mobile
app yet. Until Helm domains serve Apple association files, the iOS build has no associated domains
(universal links, passkeys), no Apple sign-in, no EAS project and no over-the-air updates. Android
likewise has no verified app links and no Play record; it gets FCM push only from a build given a
`google-services.json` through `T3CODE_ANDROID_GOOGLE_SERVICES_FILE`.

## User-visible copy and artwork

- **Copy:** `scripts/apply-branding.ts` rewrites "T3 Code", "T3 Connect", Up.computer names and
  related phrases to Helm in the web app, desktop shell, server, shared packages and the relay's
  push text, plus translation catalogs and native Kotlin and Swift strings. Rules, scope and the
  protocol lines it keeps are in `scripts/lib/branding.ts`. Comments are left as upstream wrote
  them, except local Helm notes where needed.
- **Translations:** the gt catalogs in `apps/{web,mobile,desktop}/src/i18n/translations` carry the
  translated copy. After source copy changes, regenerate catalogs and migrate locale entries before
  running `node --experimental-strip-types scripts/i18n-check.ts`. Legacy brand tokens in locales
  were scrubbed to Helm; `T3 Chat` and `t3.chat` stay because they name a different product.
- **User docs:** the same pass rewrites `docs/user`, plus `~/.t3` to `~/.helm`, app.t3.codes links
  to the GitHub repository, and the `t3` command to `helm`. Upstream install scripts, package
  managers and release links are edited by hand after a sync; check-branding does not catch them.
- **CLI command:** the desktop app installs the CLI as `helm`, so the CLI says `helm` too. The root
  command name (`apps/server/src/binCli.ts`) and the PATH lookup behind printed commands
  (`apps/server/src/cli/invocation.ts`) are set by hand and pinned by check-branding. The copy pass
  rewrites `t3` before a subcommand, `--help` or a path everywhere in its scope, and the program's
  name in the CLI's own prose (`apps/server/src/cli/`, not its tests). `npx t3`, `t3@channel`, the
  `t3` MCP server and file names stay. A WSL distro has no `helm` launcher, so its hint keeps
  Up.computer's `npx t3@latest`.
- **Remote access command:** upstream's `t3 up` is `remote` here (`helm remote` for the user). The
  subcommand name is set by hand in `apps/server/src/cli/up.ts` and pinned by check-branding; the
  copy pass rewrites `t3 up` in code and docs. Helm Connect is not deployed yet.
- **Names in code:** `APP_BASE_NAME` in `apps/web/src/branding.ts` and
  `apps/desktop/src/app/DesktopEnvironment.ts` (window titles, about panel, menus), the sidebar and
  Welcome page (`SidebarChrome.tsx`, `WelcomePage.tsx`), `apps/web/index.html`,
  `apps/web/public/manifest.webmanifest`.
- **Repository links:** the GitHub star prompt (`GitHubStarPrompt.tsx`), the startup error page's
  issue and reinstall links (`apps/web/src/lib/bootError.ts`), the Helm Connect troubleshooting
  link (`packages/contracts/src/environmentHttp.ts`) and that guide's report link point at
  `valthvn/helm` and are pinned by check-branding. Triage (`helm triage` and Triage an issue)
  clones `valthvn/helm` at our release tag (`core-v<version>`, or `v<version>` for nightlies and
  older releases, in `apps/server/src/triage/TriageService.ts`), and the playbook
  (`triagePrompt.ts`, kept byte-identical to `.github/triage/PLAYBOOK.md`) searches and files
  issues there with `.github/ISSUE_TEMPLATE/via-triage.yml`. The stale service launcher hint
  (`apps/server/src/cloud/servicePreflight.ts`) says to update the Helm desktop app. check-branding
  pins all of these.
- **Artwork:** `assets/helm/helm-icon.svg` (night blue and amber) and
  `assets/helm/helm-blueprint-icon.svg` (blueprint blue) are the single artwork source.
  `scripts/export-brand-icons.ts` renders them into every `assets/prod/helm-*`, `assets/dev/helm-*`
  and web public icon. `scripts/lib/brand-assets.ts`, `DesktopAssets.ts`, the dev launcher, mobile
  brand assets and the DMG backgrounds point at Helm's icons. Up.computer's old
  `assets/prod/upcomputer-*`, `assets/dev/upcomputer-*` and upstream's Icon Composer files stay in
  the tree untouched.
  `scripts/export-android-icons.ts` renders the Android artwork into `apps/mobile/assets/helm/`.
- **Marketing site:** `apps/marketing` uses the Helm name, GitHub repository and release assets
  (`Helm-<version>-<arch>.<ext>`, `Helm-x86_64.AppImage`), `helm.valthvn.dev` metadata, and Helm's
  icons and Open Graph card. The download page lists desktop builds only because Helm has no
  published mobile app. Its Astro pages sit outside the automated copy pass, so check-branding pins
  the main identity files and the rest is edited by hand after a sync.
- **Build workflow conflict:** `.github/workflows` was intentionally left untouched in the
  initial branding pass. `deploy-relay.yml` still has the Up.computer workflow name
  **Deploy UpComputer Connect relay**, and release jobs still reference upstream package filters.
  The mobile Android release workflow still attaches `Up.computer-android.apk`. Update those
  workflows together with the fork's release/relay setup; check-branding currently pins the
  existing workflow strings rather than editing them.

## Environment variables

Entry points copy every `HELM_<NAME>` variable to `T3CODE_<NAME>`, falling back to the legacy
`UPCOMPUTER_<NAME>` name for existing shells, and `HELM_` wins when both are set
(`packages/shared/src/upcomputerEnv.ts`). Internal code still reads `T3CODE_*`. They run in
`apps/server/src/bin.ts` and `runCli` in `binCli.ts` (so product entries get them too), the desktop
main process (`UpcomputerStartupEnvironment.ts`, which the backend inherits),
`scripts/dev-runner.ts`, `scripts/build-desktop-artifact.ts`, and the repository `.env` loader
(`scripts/lib/public-config.ts`) used by builds. Common ones:

| Set                                    | Same as                              |
| -------------------------------------- | ------------------------------------ |
| `HELM_HOME` (legacy `UPCOMPUTER_HOME`) | `T3CODE_HOME`                        |
| `HELM_PORT` (legacy `UPCOMPUTER_PORT`) | `T3CODE_PORT`                        |
| `HELM_TELEMETRY_ENABLED`               | `T3CODE_TELEMETRY_ENABLED`           |
| `HELM_DISABLE_AUTO_UPDATE`             | `T3CODE_DISABLE_AUTO_UPDATE`         |
| `HELM_DESKTOP_UPDATE_REPOSITORY`       | `T3CODE_DESKTOP_UPDATE_REPOSITORY`   |
| `HELM_RELAY_URL`, `HELM_CLERK_*`       | `T3CODE_RELAY_URL`, `T3CODE_CLERK_*` |
| `HELM_DEV_AUTH_TOKEN`                  | `T3CODE_DEV_AUTH_TOKEN`              |

## Release and Connect

- `.github/workflows/release.yml` is the standalone core release on the v2 tree; upstream's
  `release-desktop.yml` is unused. `deploy-relay.yml` runs only once `RELAY_DOMAIN` or
  `RELAY_API_ZONE_NAME` is set, and those values are not set for Helm yet.
- Helm Connect runs upstream's relay as is. No relay or hosted app is deployed for Helm; see
  [Helm Connect setup](./operations/upcomputer-connect-setup.md).
