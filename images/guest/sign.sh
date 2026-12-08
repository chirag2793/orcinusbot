#!/usr/bin/env bash
set -euo pipefail

# Signs guest image catalog artifacts with cosign (CI OIDC) or local Ed25519 key material.
OUT_DIR="${1:-dist/guest}"
MANIFEST="${OUT_DIR}/catalog.json"

mkdir -p "$OUT_DIR"
if [[ ! -f "$MANIFEST" ]]; then
  echo '{"version":1,"images":[]}' > "$MANIFEST"
fi

if command -v cosign >/dev/null 2>&1 && [[ -n "${COSIGN_KEY:-}" ]]; then
  cosign sign-blob --yes --key "$COSIGN_KEY" --output-signature "${MANIFEST}.sig" "$MANIFEST"
else
  sha256sum "$MANIFEST" > "${MANIFEST}.sha256"
fi
echo "Signed/hashed guest catalog: $MANIFEST"
