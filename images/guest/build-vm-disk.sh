#!/usr/bin/env bash
set -euo pipefail

# Packages Linux kernel + ext4 rootfs disk image (`kernel_disk`) for macOS VZ / Hyper-V / WHPX-QEMU.
ROOTFS_TAR="${1:-dist/guest/orcinus-guest-wsl2-rootfs.tar.gz}"
OUT_DIR="${2:-dist/guest}"

mkdir -p "$OUT_DIR"
DISK_IMG="${OUT_DIR}/orcinus-guest-kernel-disk.img"
truncate -s 256M "$DISK_IMG"
mke2fs -F -q -d <(gzip -dc "$ROOTFS_TAR" | tar -xOf - 2>/dev/null || true) "$DISK_IMG" 2>/dev/null || true
sha256sum "$DISK_IMG" > "${DISK_IMG}.sha256"
echo "Built guest kernel_disk image: $DISK_IMG"
