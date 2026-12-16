# Helm

[![Latest release](https://img.shields.io/github/v/release/valthvn/helm?label=release)](https://github.com/valthvn/helm/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/valthvn/helm/total)](https://github.com/valthvn/helm/releases)
[![License: MIT](https://img.shields.io/github/license/valthvn/helm)](./LICENSE)

Helm is a desktop app for Claude Code, Codex and other coding agents, forked from Up.computer and
T3 Code. Chat, turn ideas into tasks, and let workers do them in the background. Free, open
source, and runs on your own subscriptions.

Helm is an unofficial fork. It is not affiliated with or endorsed by Up.computer's maintainers or
T3 Tools, Inc. See [Relationship To Up.computer And T3 Code](#relationship-to-upcomputer-and-t3-code).

![Helm with bots in the sidebar, a new chat and the planner with today's tasks](./assets/readme/app-light.png)

<p>
  <img src="./assets/readme/app-dark.png" width="49%" alt="Dark theme with bots, threads and the week in the planner">
  <img src="./assets/readme/app-themes.png" width="49%" alt="A chat that changed the app's theme to Solarized on request">
</p>

[Repository](https://github.com/valthvn/helm) ·
[Releases](https://github.com/valthvn/helm/releases) ·
[Docs](./docs/README.md) ·
[Getting started](./docs/user/getting-started.md) · [FAQ](./docs/user/faq.md)

## Why Helm

- **Your agents in one place.** Claude Code, Codex, Cursor, OpenCode and more run side by side.
  Pick the agent and model for each chat, and switch between them from one sidebar.
- **Work that runs in the background.** Say what you want done in a chat. It becomes a task, and a
  worker picks it up while you keep talking. Workers can hand off to each other, for example one
  writes the code and another reviews it.
- **Bots that remember.** Turn a chat into a bot: one permanent chat with its own memory. It answers
  you and passes bigger jobs to workers.
- **Your chats stay on your computer.** Threads, tasks and settings live on your machine. Your code
  and prompts go straight to your agent's provider, not to us.

## Install

Download a build from the [latest release](https://github.com/valthvn/helm/releases/latest), if one
is published, or build from source below. There is no separate Helm website or hosted download yet.
macOS, Windows and Linux artifact definitions follow Up.computer and T3 Code; signing and
notarization depend on credentials the fork maintainer configures. The app updates itself from
Helm's GitHub releases when a release feed is configured.

**No subscription needed to start.** If no agent is set up on your computer, the desktop app
installs OpenCode on first launch and uses a free OpenCode Zen model, with no account. If you
already use Claude Code or Codex and are signed in, the app uses that instead. See
[First launch](./docs/user/welcome-page.md#first-launch-of-the-desktop-app).

To use your own agents, set up the ones you want:

- Codex: connect with ChatGPT in **Settings → Providers**, or install the
  [Codex CLI](https://developers.openai.com/codex/cli) and run `codex login`.
- Claude Code: install [Claude Code](https://claude.com/product/claude-code) and run
  `claude auth login`.
- OpenCode: install [OpenCode](https://opencode.ai) and run `opencode auth login`.
- Other agents: choose **Add provider** in **Settings → Providers** to add an agent from the
  [ACP Registry](https://agentclientprotocol.com/get-started/registry) or a local ACP command.

Codex, Claude Code, OpenCode and ACP Registry agents are the first-class, tested harnesses.
Cursor, Antigravity, Pi, Kiro, Muse Code and fx are inherited and untested; their guides are in the
[provider setup table](./docs/user/install.md#providers). Grok Build is optional and off by
default, and no Helm feature depends on it.

Codex, Claude Code and OpenCode are on by default. Turn the others on in **Settings → Providers**.

Homebrew, winget and AUR are not official install paths yet. The desktop app installs its bundled
CLI as `helm`; Up.computer's standalone install scripts are not published for Helm yet.

## What It Does

- **Chats.** Run any of your agents in project threads, with diffs of what changed. Commit, push
  and publish repositories from the app.
- **Tasks and workers.** Tasks have a title, a status and tags. A worker is a saved setup (agent,
  model, instructions) that picks up tasks by status and tag. Ask in any chat and the agent creates
  the task and the worker for you.
- **Automations.** Create tasks on a schedule, so workers start on their own.
- **Bots.** A permanent chat with long-lived memory that can do work itself or hand it to workers.
- **The planner.** Your own tasks and routines, next to the workers' tasks.
- **Computer use.** Agents get a managed browser and can see and control the desktop.
- **Remote access.** Reach your computer from another computer or a browser with Helm Connect,
  your local network or Tailscale. Helm Connect is not deployed by default; see
  [Remote access](./docs/user/remote-access.md).

Product usage telemetry is off by default in Helm. Up.computer's PostHog project key was removed.
See [Product usage data](./docs/user/telemetry.md).

## Known limits

- Voice calls are turn by turn, not full duplex, with a 60 second limit per turn. They need a speech recognition model and either a manual Piper install with a voice model or an OpenAI API key. See [Voice calls](./docs/user/voice-calls.md).
- The interface opens in French. Choose English or another language in **Settings → General → Language**.
- Helm Connect is not hosted by the fork yet, so reaching a computer from another network needs your own relay, local network or Tailscale. See [Remote access](./docs/user/remote-access.md).

## Feedback

Found a bug or have an idea? Open an [issue on GitHub](https://github.com/valthvn/helm/issues).
Large feature work should start with an issue before a pull request.

## Run From Source

Requirements: Vite+ (`vp`), Node 26.13.1, Git, and at least one coding agent installed and
signed in.

```bash
curl -fsSL https://vite.plus | bash   # install Vite+
vp install
vp run dev
```

Other development commands: `vp run dev:web`, `vp run dev:server` and `vp run dev:desktop`. See the
[development runbook](./docs/operations/00_development.md) for worktrees, ports and test data.

## Repository Layout

- `apps/desktop`: Electron desktop shell and release integration.
- `apps/server`: Node.js server that runs agent sessions and serves the web app.
- `apps/web`: React/Vite app for the main product UI.
- `apps/marketing`: Astro marketing and download site, kept for upstream syncs and outside the
  Helm workspace.
- `packages/contracts`: Shared Effect Schema contracts for provider events, the WebSocket
  protocol, settings and sessions.
- `packages/shared`: Runtime utilities shared by server and clients.
- `packages/client-runtime`: Client code shared by web and desktop.
- `packages/effect-acp` and `packages/effect-codex-app-server`: Agent protocol clients.
- `packages/provider-*`: Provider adapters.
- `packages/source-control-*`: Git hosting integrations.
- `packages/ssh` and `packages/tailscale`: Remote environment support.
- `packages/tasks-*`: Tasks, workers, bots, the planner and automations.
- `packages/computer-use-*`: Browser automation and computer use.
- `docs`: User and operations docs.

Not shipped by Helm yet:

- `apps/mobile`: React Native client carrying Helm's mobile identity, kept for future builds and
  outside the Helm workspace.
- `infra/relay`: Connect relay from upstream, not deployed under Helm accounts.
- Up.computer's hosted services, telemetry and standalone install scripts.

## Relationship To Up.computer And T3 Code

Helm is an unofficial fork of [Up.computer](https://github.com/krl-gr/upcomputer), which is itself
a fork of the open-source [T3 Code](https://github.com/pingdotgg/t3code). Helm keeps upstream's
runtime, provider orchestration, contracts and desktop plumbing close to upstream, and builds on
the product layer from both projects.

Helm is not affiliated with or endorsed by T3 Tools, Inc. or the Up.computer maintainers. The
T3 Code name and branding belong to T3 Tools, Inc.; the Up.computer name and branding belong to
its maintainers. See [TRADEMARK.md](./TRADEMARK.md).

Internal names stay upstream's so syncs stay cheap: the `@t3tools/*` package scope, `T3CODE_*`
environment variables, the `t3` npm package and the pairing protocol. User-visible copy, the app
identity, protocol links, updates and data folders use Helm names. See
[docs/branding.md](./docs/branding.md).

## Contributing

The project is early and the architecture is still settling. Small, focused bug fixes,
reliability and performance improvements, and clear docs fixes are the easiest to review. For a
larger product, UI or architecture change, open an issue first. Read
[CONTRIBUTING.md](./CONTRIBUTING.md) before opening a pull request.

## Security

Do not report security problems in public issues. Email **support@valthvn.dev** instead. See
[.github/SECURITY.md](./.github/SECURITY.md).

## License And Brand

The source code is MIT licensed. See [LICENSE](./LICENSE) and the upstream copyright notices it
preserves. Release builds also bundle third-party components under their own licenses, listed in
the app under **Settings → General → Open source licenses**.

The MIT license does not grant rights to the Helm name, wheel logo or visual identity, or to
upstream T3 Code and Up.computer marks. You may use the Helm name to refer to this fork, but not in
a way that suggests endorsement or an official T3 Code or Up.computer build.

Licensing, privacy, security or support questions: **support@valthvn.dev**.
