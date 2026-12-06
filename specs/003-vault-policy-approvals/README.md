# 003-vault-policy-approvals — Feature Status & Open Items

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
