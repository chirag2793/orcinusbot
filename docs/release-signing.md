# Release Signing & Provenance

This document describes how OrcinusBot release artifacts, container/guest images, and installers are signed and verified (Constitution Principle IX, Stage S0-b).

## Current S0–S1 Provenance Mechanism

- **CI Build Provenance**: `.github/workflows/release.yml` runs on ephemeral GitHub-hosted runners and generates SLSA build provenance attestations via `actions/attest-build-provenance` using OIDC (`id-token: write`, `attestations: write`).
- **Software Bills of Materials (SBOMs)**:
  - CycloneDX JSON (`sbom.cdx.json`) generated via `cargo-sbom`.
  - SPDX JSON (`sbom.spdx.json`) generated via Anchore Syft.
- **Gate Enforcement**: The `publish` job declares `needs: [verify-gates, build-and-attest]`; any failure in formatting, Clippy, tests, `cargo-deny`, `cargo-audit`, Trivy, or signed-commit verification blocks artifact attestation and publication.
- **Verification**:
  ```bash
  gh attestation verify <artifact-path> --owner <org-or-user>
  ```

## Keyless Signing (Cosign)

- OCI guest/server images and release checksum manifests use **Sigstore Cosign keyless signing** backed by GitHub OIDC (`cosign sign --yes <image-ref>@<digest>`).
- No long-lived signing private keys are stored in repository secrets for CI builds.
- Verification pins the OIDC issuer (`https://token.actions.githubusercontent.com`) and exact workflow identity (`--certificate-identity-regexp`).

## Deferred to Stage S4 (Desktop & Mobile Installers)

- **macOS**: Developer ID Application & Installer certificates + `notarytool` notarization (stored in dedicated hardware/HSM-backed release secrets).
- **Windows**: Authenticode EV / Azure Trusted Signing.
- **Linux**: GPG/Cosign-signed `.deb`/AppImage manifests with TUF/update-metadata verification.
