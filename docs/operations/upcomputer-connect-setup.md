# Helm Connect setup

Helm Connect lets a phone or another device reach the backend of Helm Desktop. It is upstream's
T3 Connect, run as upstream ships it: the relay (a Cloudflare Worker in `infra/relay`) and Clerk
accounts. Only the user-visible name, the domains and the account settings are Helm's.

**Status:** nothing is deployed for Helm yet, and no Helm-owned relay, tunnel or hosted-app domain
exists. This page is a checklist for a later deploy under the fork maintainer's own accounts. Any
zone, account id or domain below is a placeholder from the Up.computer setup and must be replaced
before running anything.

Read upstream's guides first; this page lists only what differs for Helm:

- [Connect setup](./02_connect-setup.md): public build config, CLI OAuth, JWT template, desktop OAuth
  redirects, passkeys, sign-up restrictions.
- [Architecture and trust model](../internals/06_t3-connect.md).
- [Relay README](../../infra/relay/README.md#deployment) and
  [relay observability](./05_relay-observability.md).

## What stays upstream

Helm keeps upstream's protocol so upstream clients, such as the Swift iOS client, keep working
against the relay and environments:

| What                              | Value                                                                   |
| --------------------------------- | ----------------------------------------------------------------------- |
| Environment descriptor path       | `/.well-known/t3/environment`                                           |
| Bootstrap token type              | `urn:t3:params:oauth:token-type:environment-bootstrap`                  |
| Relay DPoP `client_id` for mobile | `t3-mobile`                                                             |
| Relay and environment JWT `typ`   | upstream's values, unchanged                                            |
| Relay stack and resource names    | `T3CodeRelay`, `t3-code-relay-*` (database excepted)                    |
| Runtime variable names            | `T3CODE_*` (internal; `HELM_*` aliases, legacy `UPCOMPUTER_*` fallback) |

## What is Helm's

| What                            | Value                                                            |
| ------------------------------- | ---------------------------------------------------------------- |
| Product name in the UI and CLI  | Helm Connect                                                     |
| Push and Live Activity title    | `Helm`                                                           |
| Desktop renderer origins        | `helm://app`, `helm-dev://app`                                   |
| macOS bundle ID (passkeys)      | `dev.valthvn.helm`                                               |
| Clerk JWT template and audience | `t3-relay` template, `t3-code-relay` audience (same as upstream) |
| API and tunnel zones            | Not registered yet; placeholders below                           |
| Hosted app URL                  | `https://github.com/valthvn/helm` (`DEFAULT_HOSTED_APP_URL`)     |

## 0. Decide names first

Helm has no Cloudflare, Clerk, Apple or Google accounts configured for Connect. Pick names under
the fork maintainer's accounts and write them down before creating resources.

| Decision                   | Placeholder               | Notes                                                                                |
| -------------------------- | ------------------------- | ------------------------------------------------------------------------------------ |
| API zone                   | `<helm-api-zone>`         | The relay is served at a hostname below this zone for the `prod` stage.              |
| Tunnel zone                | `<helm-tunnel-zone>`      | Each linked environment gets a hostname below it. Use a separate registrable domain. |
| Clerk JWT template name    | `t3-relay`                | Clients request Clerk tokens from this template.                                     |
| Clerk JWT audience (`aud`) | `t3-code-relay`           | The relay rejects Clerk tokens with any other audience.                              |
| iOS bundle ID              | `dev.valthvn.helm.mobile` | Also the APNs topic when a mobile build is published.                                |
| PlanetScale database       | `<relay-database>`        | Create under the maintainer's own organization.                                      |

Use a tunnel zone that serves nothing else. Tunnel hostnames route to code running on users'
machines, so they must not share cookies or an origin with the API zone, the website or Clerk.

## 1. Accounts

Create the Cloudflare, PlanetScale (Postgres), Axiom and Clerk production accounts as the
[relay README](../../infra/relay/README.md#deployment) describes. Helm specifics:

- **Cloudflare**: use the maintainer's own account and both zones. Replace every Up.computer
  account id, token and zone in the workflow variables with Helm's values. The relay starts on
  Workers Free; switch to Workers Paid if the Worker hits CPU limit errors (1102).
  - Activate **Zero Trust** once for the account. Without it the API still creates each
    environment's tunnel, but Cloudflare rejects `cloudflared`'s connection
    (`register_connection` returns `server_error`), the tunnel stays inactive and clients see error 1033.
  - The deploy token needs Workers, Queues, Hyperdrive, DNS and Tunnel access, plus Account
    **Secrets Store: Edit**, Account **Account API Tokens: Edit** and Account **Workers R2 Storage:
    Edit** for Alchemy's state store, relay-owned tunnel tokens, source maps and mobile source maps.
  - **Cloudflare Pages: Read** lets agents read site build logs.
- **PlanetScale**: create the organization and database under Helm's account.
- **Clerk JWT template**: name `t3-relay`, claims `{ "aud": "t3-code-relay" }`.
- **Clerk desktop redirects**: add `helm://app/` and `helm-dev://app/` to the SSO redirect
  allowlist, and `helm://app` (production) to the Backend API `allowed_origins`. Preserve existing
  entries.
- **Clerk CLI OAuth application**: as upstream describes. The release workflow requires its client
  ID, and the desktop backend enables Connect only when it is set.
- **Desktop passkeys** (optional): an explicit macOS App ID `dev.valthvn.helm` with Associated
  Domains, a provisioning profile for it, and the same Team ID and bundle ID under Clerk's Native
  API settings. Without the profile, release builds are signed with the configured signing identity
  and passkeys stay off.
- **APNs**: a team-scoped key (Sandbox & Production) from developer.apple.com, stored as the
  `APNS_KEY_P8` and `APNS_KEY_ID` repository secrets. The relay sends no APNs until
  `APNS_ENABLED=true`.
- **FCM** (Android push): a Firebase project with the Android app `dev.valthvn.helm.mobile`. Its
  service account key is the `FCM_SERVICE_ACCOUNT_JSON` repository secret (relay), and its
  `google-services.json` the `GOOGLE_SERVICES_JSON` repository secret (Android builds, through
  `HELM_ANDROID_GOOGLE_SERVICES_FILE`). The file covers only the production package, so dev and
  preview Android builds get FCM only once their packages are added to the Firebase project.
- **Web push** needs no account, only a VAPID key pair. See [section 7](#7-web-push).

## 2. GitHub configuration

The existing workflows still carry Up.computer's names and values because Helm intentionally left
`.github/workflows` untouched in the branding pass. `deploy-relay.yml` is named **Deploy
UpComputer Connect relay** and `release.yml` references upstream package filters; review both
before enabling any deploy. Both run in the `production` GitHub environment. The deploy and release
jobs start only when `RELAY_API_ZONE_NAME` or `RELAY_DOMAIN` is set, and a job-level condition
cannot read environment-scoped variables. Set that switch as a **repository** variable only after
every other value is Helm's.

| Name                         | Kind                          | Read by                           | Value                                       |
| ---------------------------- | ----------------------------- | --------------------------------- | ------------------------------------------- |
| `RELAY_API_ZONE_NAME`        | Repository variable           | `deploy-relay.yml`, `release.yml` | `<helm-api-zone>`                           |
| `RELAY_DOMAIN`               | Repository variable, optional | `deploy-relay.yml`, `release.yml` | Only to override the default relay hostname |
| `RELAY_TUNNEL_ZONE_NAME`     | `production` variable         | `deploy-relay.yml`                | `<helm-tunnel-zone>`                        |
| `RELAY_TUNNEL_CLEANUP_MODE`  | `production` variable         | `deploy-relay.yml`                | `off`, `dry-run` or `enabled`               |
| `CLOUDFLARE_ACCOUNT_ID`      | `production` variable         | `deploy-relay.yml`, `release.yml` | Maintainer's Cloudflare account id          |
| `PLANETSCALE_ORGANIZATION`   | `production` variable         | `deploy-relay.yml`                | Maintainer's PlanetScale organization       |
| `AXIOM_ORG_ID`               | `production` variable         | `deploy-relay.yml`                | Maintainer's Axiom organization id          |
| `CLERK_PUBLISHABLE_KEY`      | `production` variable         | `deploy-relay.yml`, `release.yml` | `pk_live_...`                               |
| `CLERK_JWT_AUDIENCE`         | `production` variable         | `deploy-relay.yml`                | `t3-code-relay`                             |
| `CLERK_JWT_TEMPLATE`         | `production` variable         | `release.yml`                     | `t3-relay`                                  |
| `CLERK_CLI_OAUTH_CLIENT_ID`  | `production` variable         | `release.yml`                     | Clerk OAuth application client ID           |
| `APNS_ENABLED`               | `production` variable         | `deploy-relay.yml`                | `true` once APNs keys exist                 |
| `APNS_*`                     | `production` variables, opt.  | `deploy-relay.yml`                | Default: Helm team and app                  |
| `WEB_PUSH_ENABLED`           | `production` variable, later  | `deploy-relay.yml`, `release.yml` | `true` once the VAPID keys are set          |
| `WEB_PUSH_VAPID_PUBLIC_KEY`  | `production` variable, later  | `deploy-relay.yml`, `release.yml` | See [section 7](#7-web-push)                |
| `WEB_PUSH_SUBJECT`           | `production` variable, later  | `deploy-relay.yml`                | `mailto:` or `https:` contact               |
| `CLOUDFLARE_API_TOKEN`       | `production` secret           | `deploy-relay.yml`, `release.yml` | Deploy token                                |
| `PLANETSCALE_API_TOKEN_ID`   | `production` secret           | `deploy-relay.yml`                | Service token ID                            |
| `PLANETSCALE_API_TOKEN`      | `production` secret           | `deploy-relay.yml`                | Service token value                         |
| `AXIOM_TOKEN`                | `production` secret           | `deploy-relay.yml`                | Axiom personal access token                 |
| `CLERK_SECRET_KEY`           | `production` secret           | `deploy-relay.yml`                | `sk_live_...`                               |
| `APNS_KEY_P8`, `APNS_KEY_ID` | Repository secrets            | `deploy-relay.yml`                | Full `.p8` text and its Key ID              |
| `WEB_PUSH_VAPID_PRIVATE_KEY` | `production` secret, later    | `deploy-relay.yml`                | See [section 7](#7-web-push)                |
| `FCM_SERVICE_ACCOUNT_JSON`   | Repository secret             | `deploy-relay.yml`                | Firebase service account JSON               |
| `GOOGLE_SERVICES_JSON`       | Repository secret             | Android release build             | Firebase `google-services.json`             |

`deploy-relay.yml` deploys the Alchemy `prod` stage on every push to `main` of `valthvn/helm` once
the switch is set, on GitHub-hosted runners. `release.yml` reads the relay's public client config
and the client tracing token from the deployed stack state, so deploy the relay before the first
release with Connect.

## 3. Build-time public config

These values are public identifiers, not secrets. Release builds inject them; source builds read
them from the process environment, then the repository-root `.env.local`, then `.env` (see
`.env.example`). Each name works with the user-facing `HELM_` prefix or internal `T3CODE_` prefix;
legacy `UPCOMPUTER_` names still fall back in `packages/shared/src/upcomputerEnv.ts`.

| Name                                    | Used by                   | Value                             |
| --------------------------------------- | ------------------------- | --------------------------------- |
| `HELM_RELAY_URL`                        | Desktop backend, CLI, web | Not set until a relay is deployed |
| `HELM_CLERK_PUBLISHABLE_KEY`            | Desktop backend, CLI, web | `pk_live_...`                     |
| `HELM_CLERK_JWT_TEMPLATE`               | Web and desktop renderer  | `t3-relay`                        |
| `HELM_CLERK_CLI_OAUTH_CLIENT_ID`        | Desktop backend, CLI      | Clerk OAuth client ID             |
| `HELM_RELAY_CLIENT_OTLP_TRACES_URL`     | Optional, client tracing  | From the relay stack output       |
| `HELM_RELAY_CLIENT_OTLP_TRACES_DATASET` | Optional, client tracing  | From the relay stack output       |
| `HELM_RELAY_CLIENT_OTLP_TRACES_TOKEN`   | Optional, client tracing  | From the relay stack output       |
| `HELM_WEB_PUSH_VAPID_PUBLIC_KEY`        | Optional, web push        | `WEB_PUSH_VAPID_PUBLIC_KEY`       |

The web UI shows Connect only when the relay URL, publishable key and JWT template are all set. The
desktop backend and CLI enable it only when the relay URL, publishable key and CLI OAuth client ID
are all set. A local `vp run --filter t3code-relay deploy` writes the relay URL back to the
repository-root `.env`.

## 4. First deploy

1. Create the accounts and tokens in section 1.
2. Set every value in section 2 except the switch (`RELAY_API_ZONE_NAME`).
3. Optional dry run from a trusted machine: copy `infra/relay/.env.example` to `infra/relay/.env`,
   set Helm's values (JWT audience `t3-code-relay`), and run
   `vp run --filter t3code-relay deploy -- --stage prod --dry-run`.
4. Set `RELAY_API_ZONE_NAME` as a repository variable and push to `main` (or re-run the workflow).
   Watch **Deploy UpComputer Connect relay**.
5. Verify: `curl -fsS https://<relay-host>/health` succeeds, the commit has the status **Relay
   deploy / production**, and requests appear in the Axiom view `t3-code-relay-recent-spans-prod`.
6. Build the desktop app with the public config from section 3 (or run a Core release), sign in,
   and enable Connect under **Settings** > **Connections**. A second signed-in device should
   connect to the environment through a hostname under `<helm-tunnel-zone>`.

## 5. Privacy

- **Remote traffic crosses Cloudflare.** TLS ends at Cloudflare's edge, so chats, terminal output
  and files sent to a remote device pass through Cloudflare. The relay does not carry this traffic.
- **The relay stores account and link data**: Clerk user IDs, environment IDs and labels,
  environment public keys, hashed environment credentials, endpoint hostnames, and registered
  devices (labels, OS version, push tokens).
- **Agent activity notifications send thread titles** when the user turns on agent activity
  publishing (off by default). The relay forwards them to Apple or Google for push notifications.
  Web push payloads are encrypted for the receiving browser, so its push service (Apple, Google or
  Mozilla) sees only the endpoint and timing.
- **Traces**: relay request spans in Axiom include request paths and user IDs.

## 6. What an iOS client needs

Upstream's iOS client speaks the same protocol. It needs the deployed relay URL, Clerk publishable
key and JWT template `t3-relay`, registration under Clerk **Native applications**, and an APNs
bundle ID equal to `APNS_BUNDLE_ID`. Helm's own mobile config uses `dev.valthvn.helm.mobile` but no
Helm mobile build is published yet.

## 7. Web push

Web push delivers the same agent alerts to the web app while it is closed: desktop browsers,
Android Chrome, and on iPhone or iPad (iOS 16.4 or newer) the web app added to the Home Screen. It
is off until `WEB_PUSH_ENABLED=true`; while off the relay reads no `WEB_PUSH_*` value and release
builds carry no web push key, so the web app shows no option for it.

1. Generate a key pair once: `vp run --filter t3code-relay web-push:vapid-keys`. It prints
   `WEB_PUSH_VAPID_PUBLIC_KEY` and `WEB_PUSH_VAPID_PRIVATE_KEY`. Keep the private key out of chats
   and files.
2. In the `production` environment set the variables `WEB_PUSH_VAPID_PUBLIC_KEY` and
   `WEB_PUSH_SUBJECT` (for example `mailto:` plus a monitored address), and the secret
   `WEB_PUSH_VAPID_PRIVATE_KEY`.
3. Set the `production` variable `WEB_PUSH_ENABLED=true` and redeploy the relay (run **Deploy
   UpComputer Connect relay** from `main`). A wrong key or subject fails the deploy with the variable
   name; the private key value is never printed.
4. Run a release. `release.yml` passes the public key into the desktop and hosted web builds as
   `HELM_WEB_PUSH_VAPID_PUBLIC_KEY` only while `WEB_PUSH_ENABLED=true`.

Keep the key pair. Replacing it invalidates every browser subscription: each device has to turn
notifications on again. To stop web push, set `WEB_PUSH_ENABLED=false`, redeploy the relay, and
release, so the web app stops offering it.

After the relay and the hosted app are live, check by hand:

- **iPhone**: open the hosted app in Safari. **Settings** > **General** asks to add it to the Home
  Screen. Add it, open it from the icon, sign in to Connect, choose **Enable on this device** and
  allow notifications. Lock the phone and let an agent finish or ask for input: the alert appears
  and tapping it opens the thread.
- **Desktop browser**: enable it the same way in Chrome or Firefox, close the tab, and trigger an
  alert. Clicking it opens the thread; with the app open in a tab, it routes that tab instead.
- **Turn off and sign out**: **Turn off on this device** stops alerts on that device only, and
  signing out of Connect turns it off there too.
- **Relay**: the Axiom view shows `relay.web_push.send` spans. A device whose subscription expired
  disappears after the push service answers 404 or 410.
