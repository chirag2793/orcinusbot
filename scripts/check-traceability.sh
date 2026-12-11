#!/usr/bin/env bash
set -euo pipefail

# Verify every FR-XXX and SC-XXX across active feature specs is mapped in
# that feature's traceability.md, and every local file path referenced there exists.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
missing=0

check_feature() {
  local feature_dir="$1"
  local spec="$feature_dir/spec.md"
  local trace="$feature_dir/traceability.md"

  if [[ ! -f "$spec" || ! -f "$trace" ]]; then
    echo "ERROR: spec.md or traceability.md missing in $feature_dir" >&2
    missing=1
    return
  fi

  while IFS= read -r id; do
    if ! grep -qE "\|\s*${id}\s*\|" "$trace"; then
      echo "ERROR: Orphan requirement/criterion in $spec missing from $trace: $id" >&2
      missing=1
    fi
  done < <(grep -oE '\*\*(FR|SC)-[0-9]{3}\*\*' "$spec" | tr -d '*' | sort -u)

  while IFS= read -r ref; do
    if [[ "$ref" != */* ]]; then
      continue
    fi
    if [[ "$ref" == *"{pg,sqlite}"* ]]; then
      ref="${ref/\{pg,sqlite\}/pg}"
    fi

    local candidate="$ROOT_DIR/$ref"
    if [[ "$ref" == uggla-* ]]; then
      candidate="$ROOT_DIR/crates/$ref"
    fi

    shopt -s nullglob
    local matches=($candidate)
    shopt -u nullglob
    if [[ ${#matches[@]} -eq 0 && ! -e "$candidate" ]]; then
      echo "ERROR: $trace references missing path: $ref (resolved: $candidate)" >&2
      missing=1
    fi
  done < <(grep -oE '`[^`]+`' "$trace" | tr -d '`' | grep -E '(\.ts|\.tsx|\.mjs|\.json|\.rs|\.sh|\.yml|\.rego|\.md|/)' | sort -u)
}

for feat in "$ROOT_DIR/specs/001-core-platform-foundation" "$ROOT_DIR/specs/002-agent-core" "$ROOT_DIR/specs/003-vault-policy-approvals" "$ROOT_DIR/specs/004-web-ui" "$ROOT_DIR/specs/005-connector-framework" "$ROOT_DIR/specs/006-routines-memory-skills" "$ROOT_DIR/specs/007-desktop-installers-voice" "$ROOT_DIR/specs/011-extra-surfaces" "$ROOT_DIR/specs/013-bot-computer" "$ROOT_DIR/specs/016-local-browser"; do
  check_feature "$feat"
done

if [[ "$missing" -ne 0 ]]; then
  exit 1
fi

echo "OK: 100% of FR/SC entries across 001, 002, 003, 004, 005, 006, 007, 011, 013, and 016 trace to existing tests/policies."
