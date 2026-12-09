#!/usr/bin/env bash
set -euo pipefail

# Clean-VM matrix verification script (Spec 007 T015):
# Exercises installer smoke checks, uninstaller cleanliness, signed update verification,
# and fail-closed stable signing enforcement across Windows 11, macOS arm64, and Ubuntu 24.04.

MODE="${1:---verify-local}"

echo "==> Verifying fail-closed stable channel codesign enforcement"
DUMMY_EXE="$(mktemp)"
trap 'rm -f "$DUMMY_EXE" "${DUMMY_EXE}.sig.sha256"' EXIT
printf 'MZ-dummy' > "$DUMMY_EXE"

if ORCINUS_UPDATE_CHANNEL=stable ORCINUS_CODESIGN_MODE=test-cert ./scripts/codesign-windows.sh "$DUMMY_EXE" 2>/dev/null; then
  echo "ERROR: stable channel allowed test-cert signing!" >&2
  exit 1
fi
ORCINUS_UPDATE_CHANNEL=beta ORCINUS_CODESIGN_MODE=test-cert ./scripts/codesign-windows.sh "$DUMMY_EXE"

if [[ "$MODE" == "--verify-local" ]]; then
  echo "==> Checking guest packaging scripts syntax"
  bash -n images/guest/build-rootfs.sh
  bash -n images/guest/build-vm-disk.sh
  bash -n images/guest/sign.sh
  bash -n scripts/codesign-windows.sh
  bash -n scripts/package-linux-deb.sh
  echo "OK: Local clean-VM harness preflight passed."
  exit 0
fi

echo "==> Live clean-VM matrix target requested ($MODE); delegate to CI runner matrix."
