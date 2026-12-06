#!/usr/bin/env bash
set -euo pipefail

# Constitution IV / FR-002:
# Domain crates under crates/ MUST NOT use conditional compilation on edition features.
# Only binary crates under bins/ may select dependencies by edition feature.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PATTERN='cfg\([^)]*edition-'

if grep -rnE "$PATTERN" crates/; then
  echo "ERROR: Found forbidden edition-based cfg(...) inside crates/." >&2
  exit 1
fi

echo "OK: No edition-based cfg(...) found in crates/."
