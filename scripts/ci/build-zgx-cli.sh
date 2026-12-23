#!/usr/bin/env bash
# Build the zgx CLI (the interface test runner) from the revision pinned in
# apps/zgx/Cargo.toml. CI caches the result by revision.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
rev="$(sed -n 's/^zgx = .*rev = "\([0-9a-f]*\)".*/\1/p' "$root/apps/zgx/Cargo.toml")"
test -n "$rev" || { echo "could not read zgx rev from apps/zgx/Cargo.toml" >&2; exit 1; }
dest="${ZGX_CLI_ROOT:-$HOME/zgx-cli}"
[ -x "$dest/bin/zgx" ] && { echo "zgx CLI already at $dest"; exit 0; }
CARGO_TARGET_DIR="${RUNNER_TEMP:-/tmp}/zgx-cli-target" cargo install --locked \
  --git https://github.com/zeronsh/zgx --rev "$rev" \
  zgx-script --bin zgx --features inspect --root "$dest"
