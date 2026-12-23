#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE="helm-ade-linux-dev-build:1"
OUT="$ROOT/target/package-dev"
BASE="$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')"
VERSION="$BASE-dev.$(date +%Y%m%d%H%M%S)"
mkdir -p "$OUT"

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
  echo "building the $IMAGE image (once)"
  docker build --platform linux/amd64 -t "$IMAGE" - <<'DOCKERFILE'
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
# The release workflow's gpui system deps (.github/workflows/release.yml).
RUN apt-get update -qq && apt-get install -y -qq \
      build-essential curl git ca-certificates pkg-config cmake clang \
      libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
      libx11-dev libxcb1-dev libx11-xcb-dev \
      libfontconfig1-dev libfreetype-dev libasound2-dev \
      libvulkan-dev libwebkit2gtk-4.1-dev libjson-glib-dev libssl-dev \
    && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
DOCKERFILE
fi

echo "building helm-ade $VERSION for linux-x86_64"
docker run --rm --platform linux/amd64 \
  -v "$ROOT:/src" \
  -v helm-ade-linux-dev-target:/target \
  -v helm-ade-linux-dev-registry:/opt/cargo/registry \
  -v helm-ade-linux-dev-git:/opt/cargo/git \
  -e CARGO_TARGET_DIR=/target \
  -e CARGO_PROFILE_RELEASE_LTO=off \
  -e RUSTUP_TOOLCHAIN=stable \
  -w /src "$IMAGE" \
  sh -c "cargo build --release -p zeron && cp /target/release/helm-ade /src/target/package-dev/helm-ade.linux-x86_64 && cp /target/release/helm-ade-engine /src/target/package-dev/helm-ade-engine.linux-x86_64"

STAGE="$OUT/helm-ade-$VERSION-linux-x86_64"
rm -rf "$STAGE"
mkdir -p "$STAGE"
mv "$OUT/helm-ade.linux-x86_64" "$STAGE/helm-ade"
mv "$OUT/helm-ade-engine.linux-x86_64" "$STAGE/helm-ade-engine"
tar -czf "$STAGE.tar.gz" -C "$OUT" "$(basename "$STAGE")"
rm -rf "$STAGE"
echo "$VERSION" > "$OUT/latest.txt"
echo "built $STAGE.tar.gz ($(du -h "$STAGE.tar.gz" | cut -f1))"
