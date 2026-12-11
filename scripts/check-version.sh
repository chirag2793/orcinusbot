#!/usr/bin/env bash
# One release version everywhere: the Cargo workspace (binaries, /healthz), the web app, the
# desktop config, CHANGELOG.md, and the git tag when one is given.
#
#   scripts/check-version.sh               # checks the files, prints the version
#   scripts/check-version.sh v0.1.0-beta.1 # also checks a tag (refs/tags/ prefix allowed)
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

fail() {
  echo "ERROR: $*" >&2
  exit 1
}

cargo_v="$(awk '
  /^\[workspace\.package\]/ { inside = 1; next }
  /^\[/ { inside = 0 }
  inside && /^version[[:space:]]*=/ { gsub(/.*=[[:space:]]*"|".*/, ""); print; exit }
' Cargo.toml)"
[[ -n "$cargo_v" ]] || fail "no version under [workspace.package] in Cargo.toml"

json_version() {
  sed -n 's/^  "version": "\([^"]*\)",\{0,1\}[[:space:]]*$/\1/p' "$1" | head -n 1
}
web_v="$(json_version apps/web/package.json)"
tauri_v="$(json_version apps/desktop/src-tauri/tauri.conf.json)"

[[ "$web_v" == "$cargo_v" ]] || fail "apps/web/package.json is $web_v, Cargo.toml is $cargo_v"
[[ "$tauri_v" == "$cargo_v" ]] || fail "tauri.conf.json is $tauri_v, Cargo.toml is $cargo_v"
grep -q "^## \[${cargo_v}\]" CHANGELOG.md || fail "CHANGELOG.md has no '## [${cargo_v}]' section"

if [[ $# -gt 0 ]]; then
  tag="${1#refs/tags/}"
  [[ "${tag#v}" == "$cargo_v" ]] || fail "tag $tag does not match version $cargo_v"
fi

echo "$cargo_v"
