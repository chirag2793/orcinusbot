#!/usr/bin/env bash
set -euo pipefail

# FR-032 / SC-012:
# Verify every FR-XXX and SC-XXX in spec.md is mapped in traceability.md
# and every local file path referenced in traceability.md exists in the repository.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SPEC="$ROOT_DIR/specs/001-core-platform-foundation/spec.md"
TRACE="$ROOT_DIR/specs/001-core-platform-foundation/traceability.md"

if [[ ! -f "$SPEC" || ! -f "$TRACE" ]]; then
  echo "ERROR: spec.md or traceability.md missing" >&2
  exit 1
fi

missing=0

# 1. Every FR-XXX and SC-XXX in spec.md must appear in traceability.md
while IFS= read -r id; do
  if ! grep -qE "\|\s*${id}\s*\|" "$TRACE"; then
    echo "ERROR: Orphan requirement/criterion in spec.md missing from traceability.md: $id" >&2
    missing=1
  fi
done < <(grep -oE '\*\*(FR|SC)-[0-9]{3}\*\*' "$SPEC" | tr -d '*' | sort -u)

# 2. Every concrete test/script/policy path referenced in traceability.md must exist
#    (expand simple globs and `crates/` shorthand like `orcinus-core/tests/policy_lock.rs`).
while IFS= read -r ref; do
  # Skip CI job / non-path tokens
  if [[ "$ref" != */* ]]; then
    continue
  fi
  if [[ "$ref" == *"{pg,sqlite}"* ]]; then
    ref="${ref/\{pg,sqlite\}/pg}"
  fi

  candidate="$ROOT_DIR/$ref"
  if [[ "$ref" == orcinus-* ]]; then
    candidate="$ROOT_DIR/crates/$ref"
  fi

  # Handle glob patterns or exact files/dirs
  shopt -s nullglob
  matches=($candidate)
  shopt -u nullglob
  if [[ ${#matches[@]} -eq 0 && ! -e "$candidate" ]]; then
    echo "ERROR: traceability.md references missing path: $ref (resolved: $candidate)" >&2
    missing=1
  fi
done < <(grep -oE '`[^`]+`' "$TRACE" | tr -d '`' | grep -E '(\.rs|\.sh|\.yml|\.rego|/)' | sort -u)

if [[ "$missing" -ne 0 ]]; then
  exit 1
fi

echo "OK: 100% of FR/SC entries trace to existing tests/policies."
