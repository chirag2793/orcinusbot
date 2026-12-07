# 003-vault-policy-approvals — Feature Status & Open Items

## Wiring update 2026-12-07

- **Item 1 fixed.** The local vault key is persisted; hosted wraps secrets with AWS KMS. Decrypting a stored secret after a restart was not exercised.
- **Item 2 fixed in code**, not run against AWS. Static credentials only, not instance roles.
- **Item 3 fixed.** The signing key is stable (unit test). Hosted takes it from `ORCINUS_APPROVAL_SEED_HEX`.
- **Item 4 fixed.** Local erasure records go to a file beside the database, hosted to S3 when `ORCINUS_TOMBSTONE_BUCKET` is set, and both are replayed at startup. The S3 path was not run.
- **Item 5 fixed in code.** The retention job runs hourly; it was not observed deleting data, and no object storage is purged.
- **Item 6:** approvals are shown in the app (chat card and badge, by polling). There is no push or email notification.
- **Items 7 to 9 open.** Fallback chains, policy lock and trust roots need storage that does not exist yet.

The validation table below describes commit `9b7e685`, before this work. Setup: [docs/running-the-server.md](../../docs/running-the-server.md).

## Validation 2026-12-07 (commit `9b7e685`)

**Not safe to hold real secrets.** Vault, policy and approval logic pass their tests, but the server wiring uses throwaway keys.

"Ran" means observed by running the code. "Code" means read in the source and not exercised.

| # | Severity | Missing or broken | Evidence |
| --- | --- | --- | --- |
| 1 | Blocker | **The vault key is random on every server start**, in both editions. Secrets stored before a restart cannot be decrypted afterwards (FR-001). On the local edition the database bug in 001 hits first. | Code: `GovernanceHandles::new` |
| 2 | Blocker | **KMS is never used** by the hosted server (FR-001). `AwsKmsBackend` is not constructed anywhere in shipped code. | Code |
| 3 | High | The approval signing key is also generated per process, so decisions cannot be verified across restarts or between instances (FR-007). | Code: `GovernanceHandles::new` |
| 4 | High | **Erasure is not wired** (FR-012, SC-003). Hosted returns 503 because no tombstone store is set; local uses an in-memory one that does not survive the request. Tombstone replay is never run. | Code: `request_erasure` |
| 5 | High | **Retention purge never runs** (FR-013). Only the test package depends on `orcinus-scheduler`. | Code: workspace manifests |
| 6 | Medium | No approval notifications found (FR-007). | Code search of approvals and agent crates |
| 7 | Medium | Fallback chains, policy lock and trust roots are held in memory and reset on restart. | Code: `GovernanceHandles` |
| 8 | Medium | FR-015 (chain-key rotation) is still `NEEDS CLARIFICATION` (T027). Staging DR drill (T025) not done. | `spec.md`, `tasks.md` |
| 9 | Low | `zeroize_and_debug_redaction_on_vault_types` is flaky: it asserts the debug text lacks `205`, which random IDs or timestamps can contain. | Ran: failed in the full run, passed 3 of 3 alone |

---

## Earlier status notes

Implementation status: Pre-Phase, Phases **A–F** (`T001–T020`), Phase **G** (`T021–T024`), Phase **H** (`T026`, `T028`), and Phase **Z** (`T029–T032`, `T034–T039`) are implemented and verified.

The items below remain open and must be resolved to close `003-vault-policy-approvals` exit gates completely:

## 1. `T025` (`RR-003-02`) — Live AWS Staging DR Drill (`SC-003`)

- **Current behavior**:
  - Locally and in CI without live AWS staging credentials, the R2 GDPR erasure order (`ErasureService`), S3 Object Lock tombstone writer (`S3TombstoneStore` using `aws-sdk-s3`), and PITR-simulated tombstone replay (`TombstoneReplayer::replay`) are verified against PostgreSQL 16 + in-process mock S3 Object Lock endpoints (`crates/orcinus-vault/tests/gdpr_erasure.rs`, `tests/integration/gdpr.rs`).
  - A live S3 Object Lock DR test (`live_s3_object_lock_tombstone_and_replay_dr_drill` in `crates/orcinus-vault/tests/gdpr_erasure.rs`) is present and gated with `#[ignore]` pending `ORCINUS_S3_TOMBSTONE_BUCKET` / `ORCINUS_S3_ENDPOINT`.
- **Action needed to close**:
  1. Provision staging AWS environment via `infra/terraform` (`kms`, `siem_worm`, `rds`, `iam_jit`), run RDS PITR restore on staging, and execute `TombstoneReplayer` + `cargo test -p orcinus-vault --test gdpr_erasure -- --ignored` against the live staging `shredded-key-tombstones` bucket.
  2. Confirm 0 recoverable subject DEKs/bytes in the restored staging DB (`SC-003`) and tick `T025` `[X]` in `specs/003-vault-policy-approvals/tasks.md`.

## 2. `T027` / `CHK009` (`RR-003-01`) — R3 Audit Chain-Key Rotation Cadence Decision (`FR-015`)

- **Current behavior**:
  - `AuditRow.chain_key_version`, `org_audit_keys(org_id, version)`, `ChainKeyRotationPolicy` (365-day default), monotonic `rotate_chain_key()`, and `verify_chain_multi_epoch` are implemented across `orcinus-store`, `orcinus-store-pg`, and `orcinus-store-sqlite`, retaining historical wrapped verification keys read-only while preserving continuous `prev_hash` linkage across epochs (`crates/orcinus-store/tests/audit_props.rs`, `tests/contract/migrations_003.rs`).
- **Action needed to close**:
  1. Owner sign-off (`@chirag2793`, target review date `2027-01-15`) confirming the proposed R3 annual rotation cadence and old-key retention/re-wrap policy.
  2. Update `specs/003-vault-policy-approvals/plan.md` (`R3` / `RR-003-01`), tick `T027` in `specs/003-vault-policy-approvals/tasks.md`, tick `CHK009` in `specs/003-vault-policy-approvals/checklists/security.md`, and tick `CHK008` in `specs/001-core-platform-foundation/checklists/security.md`.

## 3. `T033` — Nightly CI 3-Consecutive-Clean-Nights Gate

- **Current behavior**:
  - Nightly jobs `fuzz-003` (`origin_match`, `pii_detect`, `policy_rule`, `approval_env` over a 1h total budget), `erasure-and-soak-003` (erasure crash matrix, KMS/S3 fault injection, reaper idempotency, tombstone replay), `coverage-and-mutation` (including `orcinus-vault`, `orcinus-approvals`, `orcinus-tools/tokenize.rs`), and `deferred-003-tracks` are configured in `.github/workflows/nightly.yml` with owner `@chirag2793` and failure issue route `nightly-failure`.
- **Action needed to close**:
  1. Observe **3 consecutive clean scheduled runs** of `.github/workflows/nightly.yml` in GitHub Actions with zero `nightly-failure` issues.
  2. Tick `T033` `[X]` in `specs/003-vault-policy-approvals/tasks.md` once the 3-night streak is recorded.

## 4. `T039` — Deferred Pre-GA Tracks (Non-Blocking for Implementation Exit)

- **Track 1** (`Owner: @chirag2793`, pre-GA security): External cryptography review of vault envelope hierarchy and R2 GDPR erasure design (stubbed in `.github/workflows/nightly.yml` `deferred-003-tracks`).
- **Track 2** (`Owner: @chirag2793`, pre-GA compliance): GDPR Art. 17 DSAR end-to-end audit with counsel (stubbed in `.github/workflows/nightly.yml` `deferred-003-tracks`).
