#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

skip=" codex_availability windows_native managed_install muse_account_live pi_live omp_live real_acp_lifecycle real_quiet_survey "
tests=()
for f in crates/harness/tests/*.rs crates/preview/tests/*.rs crates/doc/tests/*.rs crates/store/tests/*.rs; do
  name="$(basename "$f" .rs)"
  [[ "$skip" == *" $name "* ]] || tests+=(--test "$name")
done
for t in misc geometry workspace_rows e2e restart_resume side_chats message_queue voice_runtime local_requests previews registry_login local_first restart_hook nemo bots; do
  tests+=(--test "$t")
done

exec cargo nextest run --config-file scripts/ci/nextest.toml --locked --no-fail-fast \
  -p zeron-harness -p zeron-engine -p zeron-store -p zeron-update -p zeron-doc -p zeron-preview \
  -p zeron-mcp -p zeron-proto -p zeron-rpc -p zeron-orb -p zeron-voice-session -p zeron-voice-media \
  -p zeron-cli -p zeron-launch -p zeron-notify -p zeron-voice \
  --features zeron-harness/native-fixture \
  --lib --bins "${tests[@]}" \
  -E 'not ((package(zeron-proto) & not test(voice)) | (package(zeron-rpc) & kind(lib)))' "$@"
