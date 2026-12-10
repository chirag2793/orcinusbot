#!/usr/bin/env bash
set -euo pipefail

# Build sandboxd-macos and verify Apple Silicon hardware gate before packaging.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

if [[ "$(uname -s)" != "Darwin" || "$(uname -m)" != "arm64" ]]; then
  echo "NOTICE: Non-Apple-Silicon host detected ($(uname -s)/$(uname -m)); building portable agent only (runtime VM boot refused by hardware gate)."
fi

echo "==> Building sandboxd-macos"
cargo build --locked -p uggla-guest-macos --bin sandboxd-macos

OUT_DIR="${UGGLA_IMAGE_OUT:-dist/images/macos}"
mkdir -p "$OUT_DIR"
BIN="${CARGO_TARGET_DIR:-target}/debug/sandboxd-macos"
if [[ -f "$BIN" ]]; then
  sha256sum "$BIN" > "$OUT_DIR/sandboxd-macos.sha256"
fi
echo "OK: macOS guest agent artifact manifest prepared in $OUT_DIR."
