#!/usr/bin/env bash
# Builds the headless Linux tarball from release binaries and signs it (FR-009).
#
#   cargo build --release -p server-local -p uggla-receipts
#   UGGLA_SIGN_KEY=release.key dist/package.sh [OUT_DIR]
#
# The key is an RSA or EC private key kept outside the repository. `--unsigned` makes a
# test bundle, which the installer refuses unless told `--allow-unsigned`.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT_DIR/target/dist"
UNSIGNED=0
for arg in "$@"; do
  case "$arg" in
    --unsigned) UNSIGNED=1 ;;
    -*) echo "Unknown argument: $arg" >&2; exit 2 ;;
    *) OUT_DIR="$arg" ;;
  esac
done
VERSION="${UGGLA_VERSION:-$(bash "$ROOT_DIR/scripts/check-version.sh")}"
BIN_SOURCE="${UGGLA_BIN_SOURCE:-$ROOT_DIR/target/release}"
WEB_SOURCE="${UGGLA_WEB_DIST:-}"
SIGN_KEY="${UGGLA_SIGN_KEY:-}"

if [[ "$UNSIGNED" != "1" && ! -f "$SIGN_KEY" ]]; then
  echo "ERROR: set UGGLA_SIGN_KEY to the release signing key, or pass --unsigned" >&2
  exit 1
fi
for bin in server-local receipt-verify; do
  if [[ ! -x "$BIN_SOURCE/$bin" ]]; then
    echo "ERROR: $BIN_SOURCE/$bin not found; build the release binaries first" >&2
    exit 1
  fi
done

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
BUNDLE="$STAGE/uggla-${VERSION}"
mkdir -p "$OUT_DIR" "$BUNDLE"

install -m 0755 "$BIN_SOURCE/server-local" "$BUNDLE/uggla-server"
install -m 0755 "$BIN_SOURCE/receipt-verify" "$BUNDLE/receipt-verify"
install -m 0644 "$ROOT_DIR/dist/uggla.service" "$BUNDLE/uggla.service"
install -m 0755 "$ROOT_DIR/dist/install.sh" "$BUNDLE/install.sh"
# The web app is built here with sign-in on: a plain development build has it off, and
# nobody could sign in to the installed server.
if [[ -z "$WEB_SOURCE" ]] && command -v pnpm >/dev/null 2>&1; then
  WEB_SOURCE="$STAGE/web-build"
  VITE_LOGIN_ENABLED=1 pnpm --dir "$ROOT_DIR/apps/web" exec vite build --outDir "$WEB_SOURCE" >&2
fi
if [[ -f "$WEB_SOURCE/index.html" ]]; then
  cp -R "$WEB_SOURCE" "$BUNDLE/web"
else
  echo "NOTE: no web build (install pnpm or set UGGLA_WEB_DIST); the bundle serves the API only" >&2
fi

(
  cd "$BUNDLE"
  find . -type f ! -name SHA256SUMS ! -name SHA256SUMS.sig -printf '%P\0' |
    sort -z | xargs -0 sha256sum > "$STAGE/sums"
  mv "$STAGE/sums" SHA256SUMS
  if [[ "$UNSIGNED" != "1" ]]; then
    openssl dgst -sha256 -sign "$SIGN_KEY" -out SHA256SUMS.sig SHA256SUMS
  fi
)

TARBALL="$OUT_DIR/uggla-local-${VERSION}-linux-$(uname -m).tar.gz"
tar -C "$STAGE" -czf "$TARBALL" "uggla-${VERSION}"
(cd "$OUT_DIR" && sha256sum "$(basename "$TARBALL")" > "$(basename "$TARBALL").sha256")
if [[ "$UNSIGNED" != "1" ]]; then
  openssl dgst -sha256 -sign "$SIGN_KEY" -out "$TARBALL.sig" "$TARBALL"
fi
echo "Packaged: $TARBALL"
