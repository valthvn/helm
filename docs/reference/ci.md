# CI

[`ci.yml`](../../.github/workflows/ci.yml) runs on every pull request and every push to `main`, on Linux:

- **Engine** runs the core Rust tests and the CLI, engine, sync and updater end-to-end tests ([`test-core.sh`](../../scripts/ci/test-core.sh)), then checks the whole workspace.
- **Desktop app** builds the app and runs its Rust tests ([`test-zgx.sh`](../../scripts/ci/test-zgx.sh)).
- **Interface flows** runs the Luau interface tests with the zgx test runner, built from the pinned revision ([`build-zgx-cli.sh`](../../scripts/ci/build-zgx-cli.sh)).

Tests known to fail go in [`zgx-known-failures.txt`](../../scripts/ci/zgx-known-failures.txt), each with its reason.

Nothing here deploys, publishes or runs on a schedule. Caches live in GitHub Actions only: Zeron's own CI cache server is never used.
