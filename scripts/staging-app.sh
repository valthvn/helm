#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
unset HELM_ADE_APP HELM_ADE_ORIGIN HELM_ADE_MANAGED_ENGINE HELM_ADE_DATA_DIR HELM_ADE_IPC_PORT \
  HELM_ADE_EDGE_URL HELM_ADE_WORKOS_CLIENT_ID HELM_ADE_CALLBACK_PORT HELM_ADE_IPC_TOKEN HELM_ADE_IPC_TOKEN_FILE

(cd "$ROOT" && LUAU_CXXFLAGS=-DNDEBUG cargo build --release -p zeron --bin helm-ade-engine)
cd "$ROOT/apps/zgx"
HELM_ADE_ZGX_ENGINE_BIN="$ROOT/target/release/helm-ade-engine" exec cargo run --release -- "${@:-main}"
