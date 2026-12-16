# Install Helm

Helm runs coding agents on your computer and lets you control them from its
desktop or web app. Set up the machine where the agents will work first.

## Requirements

You need at least one installed, authenticated coding agent (provider) before starting a thread.
You can launch Helm first and set up providers from **Settings → Providers**.

## Command line

The `helm` command comes with the desktop app (see [below](#the-helm-command)); a
standalone download is not published yet.

| Task                                             | Command                                                                   |
| ------------------------------------------------ | ------------------------------------------------------------------------- |
| Start the server and open the web app            | `helm` (or `helm ./my-project`)                                           |
| Start the server without a browser               | `helm serve`                                                              |
| Use it from your other devices                   | `helm remote` ([Remote access](./remote-access.md))                       |
| Keep it running in the background (macOS, Linux) | `helm service install` ([Background service](./background-service.md))    |
| Reclaim database space                           | `helm doctor` ([Details](./background-service.md#reclaim-database-space)) |

If `helm` reports a server is already running, connect with `helm pair` or pass a separate
`--base-dir`. Run `helm --help` for all commands.

## Desktop app

Download Helm for macOS, Windows or Linux from
[github.com/valthvn/helm](https://github.com/valthvn/helm/releases/latest) or from
[GitHub Releases](https://github.com/valthvn/helm/releases). On Debian and
Ubuntu, install the `.deb` with `sudo apt install ./Helm-*.deb`.

The desktop app updates itself. The `.deb` asks for your password to install
each update. If your desktop has no password prompt, the update fails. Download
the new `.deb` and install it the same way.

### The `helm` command

The desktop app includes the `helm` command-line tool. To run it from any
terminal, open **Settings → About** and choose **Install** next to
**helm command**. On macOS and Linux it adds an `helm` link to a folder on your
`PATH`; on Windows it adds the app's command folder to your `PATH`. Open a new
terminal afterwards. **Remove** takes it off again.

- **Open a folder in the running desktop app**: Run `helm app` (or `helm app ../my-project`) from a terminal, or drag folders from your file manager onto the desktop sidebar. Browsers do not share folder paths, so in the web app use **Add project** instead.

### Windows Subsystem for Linux

Select a WSL distro in **Settings → Sharing & access** to run agents and projects inside WSL (install provider CLIs inside that distro). Helm manages its own server runtime inside WSL automatically.

## Mobile app

Helm's mobile app is not published to the app stores yet. You can build it from source in
[`apps/mobile`](../../apps/mobile/README.md). Until then, the mobile app of the upstream
[pingdotgg/t3code](https://github.com/pingdotgg/t3code) project can connect to a Helm server
through a pairing URL; see [remote access](./remote-access.md).

## Providers

Open **Settings → Providers** (web or desktop), select the environment, and enable the providers you use. Installation and sign-in always happen on the **environment's machine**.

**First-class, tested harnesses:** Claude Code, Codex, OpenCode and ACP Registry agents. Cursor, Antigravity, Kiro, Pi, Muse Code and fx are inherited and untested. Grok Build is optional, off by default, and no Helm feature depends on it.

| Provider         | Install and authenticate                                                                                                 | Guide                                     |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------- |
| **Codex**        | Connect with ChatGPT in Settings, or install [Codex CLI](https://developers.openai.com/codex/cli) and run `codex login`. | [Codex](./providers-codex.md)             |
| **Claude**       | Install [Claude Code](https://claude.com/product/claude-code) and run `claude auth login`.                               | [Claude](./providers-claude.md)           |
| **OpenCode**     | Install [OpenCode](https://opencode.ai) and run `opencode auth login`.                                                   | [OpenCode](./providers-opencode.md)       |
| **ACP Registry** | Add GitHub Copilot and other agents in **Settings → Providers → Add provider**.                                          | [ACP](./providers-acp.md)                 |
| **Cursor**       | Sign in in Settings or install [Cursor CLI](https://cursor.com/cli) and run `agent login`.                               | [Cursor](./cursor.md)                     |
| **Antigravity**  | Install managed runtime and sign in with Google in Settings.                                                             | [Antigravity](./providers-antigravity.md) |
| **Kiro**         | Install [Kiro CLI](https://kiro.dev/docs/cli/) and run `kiro-cli login`.                                                 | [Kiro](./providers-kiro.md)               |
| **Pi**           | Install [Pi](./providers-pi.md) (Node.js 22.19+) and run `pi` → `/login`.                                                | [Pi](./providers-pi.md)                   |
| **Muse Code**    | Install [Muse Code](https://dev.meta.ai/docs/muse-code) and run `muse login`.                                            | [Muse Code](./providers-muse.md)          |
| **fx**           | Install [fx](https://fx.sh) and run `fx login`.                                                                          | [fx](./providers-fx.md)                   |
| **Grok Build**   | Optional and off by default. Install [Grok Build CLI](https://x.ai/cli) and run `grok login`.                            | [Grok](./providers-grok.md)               |

- **Inherited and optional providers**: In **Settings → Providers → Add provider**, Cursor, Antigravity, Kiro, Pi, Muse Code, fx and Grok Build (off by default) are under **Show more**.
- **Binary path**: If a CLI isn't on the server's `PATH` (common with version managers), set **Binary path** in the provider's settings.
- **Updates**: Click **Update now** on outdated provider cards (supports Homebrew, mise `latest`, npm/pnpm/Yarn/Bun/Volta/Vite+, or the CLI's own updater; update Nix, Chocolatey, or pinned mise installs manually).
- **Multiple instances**: Add extra provider instances for separate accounts, API keys, or custom endpoints (mark secret env vars as sensitive).

### Provider check timeouts

If a working CLI times out during Helm's readiness check, increase its probe deadline (in milliseconds) in the server's environment (or systemd override / `service.env`) and restart:

```bash
HELM_CODEX_PROBE_TIMEOUT_MS=60000 HELM_CLAUDE_PROBE_TIMEOUT_MS=60000 helm serve
```

| Provider     | Environment variable                 |
| ------------ | ------------------------------------ |
| Codex        | `HELM_CODEX_PROBE_TIMEOUT_MS`        |
| Claude       | `HELM_CLAUDE_PROBE_TIMEOUT_MS`       |
| Cursor       | `HELM_CURSOR_PROBE_TIMEOUT_MS`       |
| Antigravity  | `HELM_ANTIGRAVITY_PROBE_TIMEOUT_MS`  |
| Grok         | `HELM_GROK_PROBE_TIMEOUT_MS`         |
| Kiro         | `HELM_KIRO_PROBE_TIMEOUT_MS`         |
| fx           | `HELM_FX_PROBE_TIMEOUT_MS`           |
| Pi           | `HELM_PI_PROBE_TIMEOUT_MS`           |
| Muse Code    | `HELM_MUSE_PROBE_TIMEOUT_MS`         |
| OpenCode     | `HELM_OPENCODE_PROBE_TIMEOUT_MS`     |
| ACP Registry | `HELM_ACP_REGISTRY_PROBE_TIMEOUT_MS` |

## Next steps

- [Getting started](./getting-started.md): your first chat, task and worker.
- [User guide index](./README.md): overview of how Helm works.
- [Working with threads](./thread-sidebar.md): start tasks and organize parallel work.
- [Permission modes](./permission-modes.md): control when agents ask before acting.
- [Remote access](./remote-access.md): connect from another device.
- [Running in the background](./background-service.md): keep a host available.
- [Updating Helm](./updating.md): keep apps, servers, and providers up to date.
- [Managed policy](./managed-policy.md): configure Helm for everyone on a machine.
