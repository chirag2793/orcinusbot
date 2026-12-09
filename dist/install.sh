#!/usr/bin/env bash
# Headless Linux installer / upgrader / rollback (R10 / FR-009).
#
#   sudo ./install.sh install --pubkey /path/to/release.pub
#   sudo ./install.sh upgrade --pubkey /path/to/release.pub
#   sudo ./install.sh rollback
#
# Nothing is touched unless the checksum list is signed by the key you supply and lists
# every file in the bundle. Data and credentials are kept across upgrades.
set -euo pipefail

ACTION="install"
BUNDLE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${ORCINUS_PREFIX:-/usr/local}"
BIN_DIR="${ORCINUS_BIN_DIR:-}"
DATA_DIR="${ORCINUS_DATA_DIR:-/var/lib/orcinus}"
CONF_DIR="${ORCINUS_CONF_DIR:-/etc/orcinus}"
SYSTEMD_DIR="${ORCINUS_SYSTEMD_DIR:-/etc/systemd/system}"
PUBKEY_FILE="${ORCINUS_PUBKEY_FILE:-}"
ALLOW_UNSIGNED=0
DRY_RUN="${ORCINUS_DRY_RUN:-0}"
SERVICE_USER="orcinus"

while [[ $# -gt 0 ]]; do
  case "$1" in
    install|upgrade|rollback) ACTION="$1"; shift ;;
    --prefix) PREFIX="$2"; shift 2 ;;
    --bin-dir) BIN_DIR="$2"; shift 2 ;;
    --data-dir) DATA_DIR="$2"; shift 2 ;;
    --conf-dir) CONF_DIR="$2"; shift 2 ;;
    --systemd-dir) SYSTEMD_DIR="$2"; shift 2 ;;
    --pubkey) PUBKEY_FILE="$2"; shift 2 ;;
    --allow-unsigned) ALLOW_UNSIGNED=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    *) echo "Unknown argument: $1" >&2; exit 2 ;;
  esac
done
BIN_DIR="${BIN_DIR:-$PREFIX/bin}"
SHARE_DIR="$PREFIX/share/orcinus"
BINARIES=(orcinus-server receipt-verify)

die() {
  echo "ERROR: $*" >&2
  exit 1
}

verify_bundle() {
  cd "$BUNDLE_DIR"
  [[ -f SHA256SUMS ]] || die "missing SHA256SUMS"
  if [[ -n "$PUBKEY_FILE" ]]; then
    [[ -f "$PUBKEY_FILE" ]] || die "public key $PUBKEY_FILE not found"
    [[ -f SHA256SUMS.sig ]] || die "the bundle is not signed"
    openssl dgst -sha256 -verify "$PUBKEY_FILE" -signature SHA256SUMS.sig SHA256SUMS >/dev/null ||
      die "signature does not match; do not install this bundle"
  elif [[ "$ALLOW_UNSIGNED" != "1" ]]; then
    die "pass --pubkey with the release public key (or --allow-unsigned for a test bundle)"
  fi
  sha256sum --strict --quiet -c SHA256SUMS || die "checksum mismatch"
  local file
  while IFS= read -r -d '' file; do
    awk -v want="$file" '{ sub(/^[0-9a-f]+  /, ""); if ($0 == want) found = 1 }
      END { exit !found }' SHA256SUMS || die "$file is not listed in SHA256SUMS"
  done < <(find . \( -type f -o -type l \) ! -name SHA256SUMS ! -name SHA256SUMS.sig -printf '%P\0')
  for file in "${BINARIES[@]}" orcinus.service; do
    [[ -f "$file" ]] || die "the bundle has no $file"
  done
  cd - >/dev/null
}

# Creates a secret file once; an upgrade never replaces it.
credential() {
  local file="$CONF_DIR/credentials/$1" bytes="$2"
  [[ -e "$file" ]] && return 0
  if [[ "$bytes" -gt 0 ]]; then
    (umask 077 && openssl rand -hex "$bytes" > "$file")
  else
    (umask 077 && : > "$file")
  fi
}

configure() {
  mkdir -p "$CONF_DIR" "$DATA_DIR"
  (umask 077 && mkdir -p "$CONF_DIR/credentials")
  credential db-passphrase 32
  credential api-token 32
  credential llm-api-key 0
  if [[ ! -e "$CONF_DIR/orcinus.env" ]]; then
    {
      echo "# Settings only. Secrets go in the files under $CONF_DIR/credentials."
      echo "#ORCINUS_LLM_PROVIDER=openai-compat"
      echo "#ORCINUS_LLM_BASE_URL=http://127.0.0.1:11434/v1"
      echo "#ORCINUS_BIND_ADDR=127.0.0.1:8081"
      echo "# Residency is EU unless set to other; an EU organisation also needs the region."
      echo "#ORCINUS_ORG_RESIDENCY=eu"
      echo "#ORCINUS_LLM_REGION=eu-central-1"
      if [[ -d "$BUNDLE_DIR/web" ]]; then
        echo "ORCINUS_WEB_DIR=$SHARE_DIR/web"
      fi
    } > "$CONF_DIR/orcinus.env"
  fi
}

systemctl_if_live() {
  [[ "$DRY_RUN" == "1" ]] && return 0
  command -v systemctl >/dev/null 2>&1 && [[ -d /run/systemd/system ]] || {
    echo "NOTE: systemd is not running; start orcinus.service yourself" >&2
    return 0
  }
  systemctl daemon-reload
  systemctl enable orcinus.service
  systemctl restart orcinus.service ||
    die "installed, but the service did not start: journalctl -u orcinus"
}

if [[ "$DRY_RUN" != "1" && "$(id -u)" != "0" ]]; then
  die "run as root (or use --dry-run)"
fi

case "$ACTION" in
  install|upgrade)
    verify_bundle
    mkdir -p "$BIN_DIR" "$SYSTEMD_DIR" "$SHARE_DIR"
    if [[ "$DRY_RUN" != "1" ]] && ! id "$SERVICE_USER" >/dev/null 2>&1; then
      useradd --system --user-group --home-dir "$DATA_DIR" --shell /usr/sbin/nologin "$SERVICE_USER"
    fi
    configure
    for bin in "${BINARIES[@]}"; do
      if [[ -f "$BIN_DIR/$bin" ]]; then
        cp -f "$BIN_DIR/$bin" "$BIN_DIR/$bin.prev"
      fi
      install -m 0755 "$BUNDLE_DIR/$bin" "$BIN_DIR/$bin"
    done
    if [[ -d "$BUNDLE_DIR/web" ]]; then
      rm -rf "$SHARE_DIR/web.prev"
      if [[ -d "$SHARE_DIR/web" ]]; then
        mv "$SHARE_DIR/web" "$SHARE_DIR/web.prev"
      fi
      cp -R "$BUNDLE_DIR/web" "$SHARE_DIR/web"
      chmod -R u=rwX,go=rX "$SHARE_DIR/web"
    fi
    sed -e "s|/usr/local/bin/|$BIN_DIR/|g" \
      -e "s|/etc/orcinus/|$CONF_DIR/|g" \
      -e "s|/var/lib/orcinus|$DATA_DIR|g" \
      "$BUNDLE_DIR/orcinus.service" > "$SYSTEMD_DIR/orcinus.service"
    chmod 0644 "$SYSTEMD_DIR/orcinus.service"
    systemctl_if_live
    echo "OK: $ACTION completed (data in $DATA_DIR, settings in $CONF_DIR)"
    echo "Sign in with the token in $CONF_DIR/credentials/api-token"
    ;;
  rollback)
    restored=0
    for bin in "${BINARIES[@]}"; do
      if [[ -f "$BIN_DIR/$bin.prev" ]]; then
        mv -f "$BIN_DIR/$bin.prev" "$BIN_DIR/$bin"
        restored=$((restored + 1))
      fi
    done
    [[ "$restored" -gt 0 ]] || die "no previous binaries (*.prev) in $BIN_DIR"
    if [[ -d "$SHARE_DIR/web.prev" ]]; then
      rm -rf "$SHARE_DIR/web"
      mv "$SHARE_DIR/web.prev" "$SHARE_DIR/web"
    fi
    systemctl_if_live
    echo "OK: rollback restored $restored binaries (data kept in $DATA_DIR)"
    ;;
esac
