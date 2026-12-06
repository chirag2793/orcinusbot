#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> Checking edition-cfg isolation in crates/"
./scripts/check-no-edition-cfg.sh

echo "==> Building hosted edition (server-hosted, worker)"
cargo build --no-default-features --features edition-hosted -p server-hosted
cargo build --no-default-features --features edition-hosted -p worker

echo "==> Building local edition (server-local)"
cargo build --no-default-features --features edition-local -p server-local

echo "==> Checking full workspace"
cargo check --workspace

echo "OK: Both editions built independently and workspace check passed."
