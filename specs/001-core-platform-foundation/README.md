# 001-core-platform-foundation — Feature Status & Open Items

## Wiring update 2026-12-07

- **Item 1 fixed.** Platform keychain backends are enabled and a passphrase works. Ran: data survived a restart with `ORCINUS_DB_PASSPHRASE`. The keychain path was not run against a real OS keychain.
- **Item 2 fixed.** `worker` takes over runs abandoned by a stopped server. It compiles; it was not run against a live hosted setup.
- **Item 5 fixed.** `sandboxd-host` refuses to start without a start token.
- **Items 3, 4, 6, 7 and 8 open** (CI runners, platforms, traceability depth, nightly, release and AWS checks).
- **Changed since:** required status checks were removed from the `main` ruleset during a GitHub Actions outage. Restore them afterwards.

The validation table below describes commit `9b7e685`, before this work. Setup: [docs/running-the-server.md](../../docs/running-the-server.md).

## Validation 2026-12-07 (commit `9b7e685`)

**Not complete.** The library layer is largely in place, but the local server cannot reopen its own database, and CI no longer meets two of this spec's requirements.

"Ran" means observed by running the code. "Code" means read in the source and not exercised.

| # | Severity | Missing or broken | Evidence |
| --- | --- | --- | --- |
| 1 | Blocker | **Local data is lost on every restart** (FR-022). `keyring` is built without a platform backend, so it uses an in-memory mock. The first start writes a random database key to memory only and ignores `ORCINUS_DB_PASSPHRASE`; the next start fails with `WrongKey`. | Ran: restarted `server-local` on the same database; no salt file was created. `Cargo.toml` `keyring = "3"`; `orcinus-store-sqlite/src/keying.rs` |
| 2 | High | **`worker` does no work.** It logs "ready" and exits; `claim_and_process_next` is never called (SC-008). | Code: `bins/worker/src/main.rs` |
| 3 | High | **CI is not on ephemeral runners** (FR-004). Jobs run on a persistent self-hosted machine, on a public repository. | Code: `.github/workflows/ci.yml` |
| 4 | High | **No macOS or Windows coverage** (FR-003, SC-001). The portable matrix is now a single Linux job, and the branch rules still require the three old check names. | Code: `ci.yml`; branch ruleset |
| 5 | Medium | `sandboxd-host` starts with an all-zero start token when `ORCINUS_START_TOKEN_HEX` is unset, instead of refusing to start. | Code: `bins/sandboxd-host/src/main.rs` |
| 6 | Medium | Traceability passes but only checks that referenced files exist, not that their tests compile, run or pass (FR-032). Six tests for 005 had never compiled. | Ran: `scripts/check-traceability.sh` |
| 7 | Medium | Nightly verification failed on `main` (fuzz, coverage/mutation, stress). Coverage and mutation thresholds (SC-012) are therefore unproven. | Ran: last scheduled run. Not re-run locally |
| 8 | Low | Release attestation and SBOM dry run (T013, SC-003) and live AWS tests (T065) have not been done. | `tasks.md` |

**Checked and passing:** workspace tests for both store backends (Postgres via Docker), edition-isolation lint, benchmark thresholds.

The older notes below are partly out of date: the GitHub remote and branch protection (T001) now exist.

---

## Earlier status notes

Implementation status: Core crates, store contracts, sandbox runtime/egress/telemetry, audit chain, Terraform/OPA scaffolding, supply-chain gates, and portability checks are implemented; local Linux verification passed.

The unchecked items below remain open in `specs/001-core-platform-foundation/tasks.md` and `specs/001-core-platform-foundation/checklists/` and must be closed cleanly later:

## 1. Open Remote CI / Cross-OS / Live-AWS Tasks (`tasks.md`)

- **`T001` — GitHub Remote & Branch Protection**: Remote repository setup and branch protection (`require signed commits` + required status checks) pending remote push.
- **`T008`, `T010`, `T013`, `T050`, `T061–T063` — Remote GitHub Actions Matrix & Multi-Night Gates**:
  - `.github/workflows/ci.yml`, `.github/workflows/release.yml`, and `.github/workflows/nightly.yml` are authored; Linux builds and checks pass locally.
  - Pending execution in GitHub Actions: macOS/Windows cross-OS `bundled-sqlcipher` + keychain + quickstart verification (`T010`, `T050`, `T062`, `T063`), PR CI run (`T008`), test-tag release attestation + seeded-CVE dry-run (`T013`), and 3 consecutive clean scheduled nightly TSan/soak runs (`T061`).
- **`T065` — Live Dev-Sandbox AWS Terratest Suite**: Pending a live AWS dev sandbox account for live-infra Terratest execution.
- **`T072–T083` — Deferred Post-S1 Tracks**: Tracked per `specs/001-core-platform-foundation/test-strategy.md` (Firecracker/Kata external pentest in S5, DAST, signed installers, mobile farm, chaos days; adversarial SSRF/prompt-injection loop & GDPR crypto-shredding subsequently delivered in `002`/`003`).

## 2. Unchecked Checklist Items (`checklists/`)

- **`checklists/security.md`**:
  - `CHK004`: Explicit timeline/enforcement bound ensuring container-driver isolation cannot reach untrusted tenants before S5 microVMs (addressed via `check_driver_admission` + `RR-002-02`; confirm final owner sign-off).
  - `CHK008`: Audit chain-key rotation cadence & re-wrap decision (implemented technically in `003` via `chain_key_version`/`org_audit_keys`; awaiting owner confirmation of R3 in `003` `T027`).
  - `CHK014`: Retention TTL defaults and enforcement point (implemented in `003` `ReaperService` / `retention_policies`; confirm S2+ checklist tick).
  - `CHK018`: Alerting/monitoring thresholds for failed gates and audit-buffer saturation (deferred S3+ observability milestone).
  - `CHK020`: Standalone channel/store threat model doc `docs/threat-model.md` (note: feature-specific STRIDE docs exist at `docs/threat-models/002-agent-core.md` and `docs/threat-models/003-vault-policy-approvals.md`; add 001 link/doc to close `CHK020`).
- **`checklists/testing.md`**:
  - `CHK009` / `CHK010` / `CHK012`: CI quarantine mechanics (`scripts/check-quarantine.sh`), nightly owner/notification route (`@chirag2793` / `nightly-failure`), and immutable versioned fixtures (`v001`, `v002`, `v003`) were implemented during `002`/`003`; review and tick in `001/checklists/testing.md` when closing `001` housekeeping.
- **`checklists/infrastructure.md`**:
  - `CHK007`: Confirm AWS RDS `ssl_min_protocol_version=TLSv1.3` support on target RDS engine version and document fallback.
  - `CHK008`: Specify cost ceilings per environment and for live-infra tests.
  - `CHK009`: Define break-glass access runbook when JIT IAM is unavailable.
  - `CHK010`: Complete Terraform remote-state encryption/locking/access policy specification per AWS account.
  - `CHK012`: Define resource tagging, naming, and scheduled drift-detection requirements.
