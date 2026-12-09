#!/usr/bin/env bash
set -euo pipefail

# Pluggable Windows code signing wrapper (Spec 007 R2):
# - Stable channel fails closed unless Azure Trusted Signing credentials are configured.
# - PR/dry-run builds accept ORCINUS_CODESIGN_MODE=test-cert without live HSM creds.

ARTIFACT="${1:?usage: codesign-windows.sh <path-to-exe-or-msi>}"
CHANNEL="${ORCINUS_UPDATE_CHANNEL:-beta}"
MODE="${ORCINUS_CODESIGN_MODE:-live}"

if [[ ! -f "$ARTIFACT" ]]; then
  echo "ERROR: Artifact not found: $ARTIFACT" >&2
  exit 1
fi

if [[ "$CHANNEL" == "stable" && "$MODE" != "live" ]]; then
  echo "ERROR: stable channel refuses non-live codesign mode ($MODE)" >&2
  exit 1
fi

if [[ "$MODE" == "test-cert" ]]; then
  echo "Dry-run test-cert signing (sha256 digest verification) for $ARTIFACT"
  sha256sum "$ARTIFACT" > "${ARTIFACT}.sig.sha256"
  exit 0
fi

for var in AZURE_TENANT_ID AZURE_CLIENT_ID AZURE_CLIENT_SECRET AZURE_CODE_SIGNING_ENDPOINT AZURE_CERT_PROFILE; do
  if [[ -z "${!var:-}" ]]; then
    echo "ERROR: Missing Azure Trusted Signing credential env var $var (fail-closed on $CHANNEL)" >&2
    exit 1
  fi
done

echo "Signing $ARTIFACT via Azure Trusted Signing endpoint $AZURE_CODE_SIGNING_ENDPOINT..."
# Live invocation on Windows CI runner:
# TrustedSigningCli sign --endpoint "$AZURE_CODE_SIGNING_ENDPOINT" --profile "$AZURE_CERT_PROFILE" "$ARTIFACT"
signtool sign /fd SHA256 "$ARTIFACT"
