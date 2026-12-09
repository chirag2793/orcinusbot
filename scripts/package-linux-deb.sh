#!/usr/bin/env bash
set -euo pipefail

# Builds an Ubuntu/Debian `.deb` bundle for orcinus-desktop / server-local.
BIN_PATH="${1:-target/release/orcinus-desktop}"
VERSION="${2:-0.7.0}"
OUT_DIR="${3:-dist/linux}"
ARCH="${4:-amd64}"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

mkdir -p "${WORK}/DEBIAN" "${WORK}/usr/bin" "${WORK}/usr/share/applications" "$OUT_DIR"

cat > "${WORK}/DEBIAN/control" <<EOF
Package: orcinus-desktop
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Maintainer: Orcinus Authors <security@orcinus.io>
Description: Orcinus Desktop local agent shell and sandbox controller
EOF

if [[ -f "$BIN_PATH" ]]; then
  install -m 0755 "$BIN_PATH" "${WORK}/usr/bin/orcinus-desktop"
else
  echo "ERROR: missing binary $BIN_PATH" >&2
  exit 1
fi

OUT_DEB="${OUT_DIR}/orcinus-desktop_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$WORK" "$OUT_DEB"
sha256sum "$OUT_DEB" > "${OUT_DEB}.sha256"
echo "Built Debian package: $OUT_DEB"
