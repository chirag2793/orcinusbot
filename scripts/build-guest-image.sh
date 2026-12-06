#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> Building static musl sandboxd binary"
cargo build --release -p orcinus-guest --target x86_64-unknown-linux-musl

if command -v docker >/dev/null 2>&1; then
  IMAGE_TAG="${ORCINUS_GUEST_IMAGE:-orcinusbot/guest:s1}"
  echo "==> Building guest OCI image $IMAGE_TAG"
  docker build -f infra/docker/guest/Dockerfile -t "$IMAGE_TAG" .
else
  echo "WARN: docker not found; skipped OCI image build."
fi
