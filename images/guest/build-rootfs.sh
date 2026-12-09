#!/usr/bin/env bash
set -euo pipefail

# Packages the hardened rootfs tarball (`wsl2_rootfs`) from the built OCI image.
IMAGE_TAG="${1:-orcinus-guest:0.7.0}"
OUT_TAR="${2:-dist/guest/orcinus-guest-wsl2-rootfs.tar.gz}"

mkdir -p "$(dirname "$OUT_TAR")"
CID="$(docker create "$IMAGE_TAG")"
trap 'docker rm -f "$CID" >/dev/null 2>&1 || true' EXIT

docker export "$CID" | gzip -n > "$OUT_TAR"
sha256sum "$OUT_TAR" > "${OUT_TAR}.sha256"
echo "Built hardened WSL2 rootfs: $OUT_TAR"
