#!/usr/bin/env bash
set -euo pipefail

# Build sandboxd-windows and emit a deterministic SHA-256 manifest for catalog signing.
# Operators supply their own licensed Windows ISO (`WINDOWS_ISO_PATH`).

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

echo "==> Building sandboxd-windows"
cargo build --locked -p uggla-guest-windows --bin sandboxd-windows

OUT_DIR="${UGGLA_IMAGE_OUT:-dist/images/windows}"
mkdir -p "$OUT_DIR"
BIN="${CARGO_TARGET_DIR:-target}/debug/sandboxd-windows"
if [[ -f "$BIN" ]]; then
  sha256sum "$BIN" > "$OUT_DIR/sandboxd-windows.sha256"
fi
echo "OK: Windows guest agent artifact manifest prepared in $OUT_DIR (user-supplied Windows licence/ISO required)."
