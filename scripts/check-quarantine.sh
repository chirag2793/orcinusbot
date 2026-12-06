#!/usr/bin/env bash
set -euo pipefail

# Enforces the 3-day flaky-test quarantine SLA (002 Phase Z T079 / testing CHK010)
# and prints a nextest exclude filter (`not (...)`) or runs quarantined tests.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
QUAR_FILE="$ROOT_DIR/.config/quarantine.txt"

if [[ ! -f "$QUAR_FILE" ]]; then
  echo "ERROR: missing $QUAR_FILE" >&2
  exit 1
fi

today="$(date -u +%Y-%m-%d)"
filters=()
expired=0

while IFS= read -r line || [[ -n "$line" ]]; do
  line="${line%%$'\r'}"
  [[ -z "${line// }" || "$line" =~ ^[[:space:]]*# ]] && continue

  IFS='|' read -r expr owner expiry issue <<< "$line"
  expr="$(echo "$expr" | xargs)"
  owner="$(echo "${owner:-}" | xargs)"
  expiry="$(echo "${expiry:-}" | xargs)"
  issue="$(echo "${issue:-}" | xargs)"

  if [[ -z "$expr" || -z "$owner" || -z "$expiry" || -z "$issue" ]]; then
    echo "ERROR: Malformed quarantine line (need: expr | owner | YYYY-MM-DD | issue): $line" >&2
    exit 1
  fi

  if [[ "$expiry" < "$today" ]]; then
    echo "ERROR: Quarantined test expired on $expiry (today $today, SLA 3 days): $expr (owner: $owner, issue: $issue)" >&2
    expired=1
  fi
  filters+=("($expr)")
done < "$QUAR_FILE"

if [[ "$expired" -ne 0 ]]; then
  exit 1
fi

case "${1:-check}" in
  check)
    echo "OK: Quarantine SLA clean (${#filters[@]} quarantined test filters)."
    ;;
  exclude-filter)
    if [[ ${#filters[@]} -eq 0 ]]; then
      echo "all()"
    else
      joined="$(IFS=' | '; echo "${filters[*]}")"
      echo "not ($joined)"
    fi
    ;;
  include-filter)
    if [[ ${#filters[@]} -eq 0 ]]; then
      echo "none()"
    else
      IFS=' | '; echo "${filters[*]}"
    fi
    ;;
  *)
    echo "Usage: $0 [check|exclude-filter|include-filter]" >&2
    exit 2
    ;;
esac
