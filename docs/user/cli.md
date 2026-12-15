# CLI reference (`helm`)

The `helm` command runs and manages Helm servers, background services, remote access, threads, workflows, and diagnostics. Run `helm --help` or `helm <command> --help` for full flags.

See [Install Helm](./install.md#command-line). The desktop app provides the `helm` command; no standalone installer is published yet.

## Running and connecting

| Command                      | Description                                                                                                                        |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `helm [path]` / `helm start` | Start a foreground server and open the web app (optionally in a project directory).                                                |
| `helm serve`                 | Start the server without opening a browser (`--lan`, `--tailscale-serve`, `--host`, `--port`, `--base-dir`).                       |
| `helm app [path]`            | Open a directory as a project/thread in the running desktop app.                                                                   |
| `helm remote`                | Interactive setup for remote access (Helm Connect and/or LAN) plus background service (`--connect`, `--lan`, `--no-lan`, `--yes`). |
| `helm connect`               | Manage Helm Connect (`helm connect`, `status`, `login`, `logout`, `link`, `unlink`).                                               |
| `helm status`                | Show how other devices can reach this host (`--json`).                                                                             |
| `helm pair`                  | Generate a one-time pairing URL / QR code (`--tailscale`, `--scope <scope>`).                                                      |

## Background service and updates

| Command                           | Description                                                                                                                                         |
| --------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `helm service`                    | Manage the background service (`install`, `status`, `restart`, `uninstall`, `protect [--undo]`). See [Background service](./background-service.md). |
| `helm update [version]`           | Update `helm` and the service (`--channel nightly`, `--allow-downgrade`, `--yes`).                                                                  |
| `helm install` / `helm uninstall` | Install or remove the `helm` launcher and background service (keeps `~/.helm/userdata`).                                                            |

## Threads, projects, and workflows

| Command         | Description                                                                                                                                                                                                   |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `helm thread`   | Script threads on the host (`start`, `send`, `show`, `list`; supports `--wait`, `--json`, `--worktree`, `--provider`, `--model`, `--option`). See [Host scripts](./outside-agents.md#host-scripts-t3-thread). |
| `helm project`  | Manage projects on the host (e.g. `helm project add <path> --track <folder>`).                                                                                                                                |
| `helm workflow` | Start and steer durable workflows (`start`, `list`, `show`, `resume`, `cancel`, `questions`, `signal`, `withdraw`, `hooks`, `store`). See [Workflows](./workflows.md).                                        |

## Environments, auth, themes, and policy

| Command            | Description                                                                                                                                              |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `helm environment` | Link or manage peer environments (`helm environment link <addr> --pairing-code <code> --access <mode>`, `--from <file>`).                                |
| `helm auth`        | Manage pairing codes, sessions, and Helm Connect device approvals (`pairing create`, `session list/revoke/issue`, `connect-device list/approve/revoke`). |
| `helm theme`       | Manage server-published themes (`set <id>`, `clear`, `show`). See [Appearance](./appearance.md#environment-themes).                                      |
| `helm policy`      | Validate, inspect, and generate MDM/GPO templates for [managed policies](./managed-policy.md) (`check`, `show`, `settings`, `templates`).                |

## Diagnostics and maintenance

| Command              | Description                                                                                                |
| -------------------- | ---------------------------------------------------------------------------------------------------------- |
| `helm doctor`        | Inspect database size and reclaim disk space (`--dry-run`, `--fix`).                                       |
| `helm browser setup` | One-time Linux host setup (AppArmor sandbox profile, libraries, fonts) for the headless preview browser.   |
| `helm trace summary` | Summarize local server trace latency and errors (`--since 30m`, `--limit 50`).                             |
| `helm triage`        | Launch Claude Code, Codex, or Antigravity in your terminal with the Helm triage playbook.                  |
| `helm feedback`      | Send or inspect agent feedback reports (`list [--json]`, `--kind`, `--subject`, `--expected`, `--actual`). |
