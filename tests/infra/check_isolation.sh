#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TF_DIR="$ROOT_DIR/infra/terraform"

echo "==> Checking account ID, backend, and VPC CIDR isolation across dev/staging/prod"

accounts=$(grep -hE 'default\s*=\s*"[0-9]{12}"' "$TF_DIR"/envs/*/variables.tf | awk -F'"' '{print $2}' | sort)
unique_accounts=$(echo "$accounts" | uniq | wc -l)
total_accounts=$(echo "$accounts" | wc -l)
if [[ "$total_accounts" -ne 3 || "$unique_accounts" -ne 3 ]]; then
  echo "ERROR: Expected 3 distinct AWS account IDs across dev/staging/prod." >&2
  exit 1
fi

buckets=$(grep -hE 'bucket\s*=' "$TF_DIR"/envs/*/backend.tf | awk -F'"' '{print $2}' | sort)
if [[ "$(echo "$buckets" | uniq | wc -l)" -ne 3 ]]; then
  echo "ERROR: State buckets are not isolated across environments." >&2
  exit 1
fi

locks=$(grep -hE 'dynamodb_table\s*=' "$TF_DIR"/envs/*/backend.tf | awk -F'"' '{print $2}' | sort)
if [[ "$(echo "$locks" | uniq | wc -l)" -ne 3 ]]; then
  echo "ERROR: DynamoDB lock tables are not isolated across environments." >&2
  exit 1
fi

cidrs=$(grep -hE 'default\s*=\s*"10\.' "$TF_DIR"/envs/*/variables.tf | awk -F'"' '{print $2}' | sort)
if [[ "$(echo "$cidrs" | uniq | wc -l)" -ne 3 ]]; then
  echo "ERROR: VPC CIDRs overlap or are shared across environments." >&2
  exit 1
fi

echo "==> Checking eu-central-1 region pinning across all environments"
for env in dev staging prod; do
  if ! grep -q 'default = "eu-central-1"' "$TF_DIR/envs/$env/variables.tf"; then
    echo "ERROR: Environment $env is not pinned to eu-central-1" >&2
    exit 1
  fi
done

echo "==> Checking WORM Object Lock, Tombstone put-only/read-only separation, and RDS encryption"
grep -q 'object_lock_enabled = true' "$TF_DIR/modules/siem_worm/main.tf"
grep -q 'AllowAppWriteOnlyTombstones' "$TF_DIR/modules/siem_worm/main.tf"
grep -q 'DenyAppReadOrDeleteTombstones' "$TF_DIR/modules/siem_worm/main.tf"
grep -q 'AllowRestoreReadTombstones' "$TF_DIR/modules/siem_worm/main.tf"
grep -q 'storage_encrypted                   = true' "$TF_DIR/modules/rds/main.tf"
grep -q 'enable_key_rotation     = true' "$TF_DIR/modules/kms/main.tf"

if command -v conftest >/dev/null 2>&1; then
  conftest verify -p "$ROOT_DIR/infra/opa"
fi

# If rendered plan JSON path is passed via TF_PLAN_JSON, assert attributes in plan JSON too.
if [[ -n "${TF_PLAN_JSON:-}" && -f "${TF_PLAN_JSON}" ]]; then
  grep -q '"object_lock_enabled":true' "$TF_PLAN_JSON"
  grep -q '"storage_encrypted":true' "$TF_PLAN_JSON"
fi

echo "OK: Environment isolation and encryption/WORM invariants verified."
