# Tasks: Vault, Policy & Approvals

Tests first (Constitution X). Depends on 001 (store, audit, infra) and 002 (runs, sandboxd channel, provider layer).

## Pre-Phase — Threat Model & Checklists
- [x] Pre-Phase: STRIDE threat model written (`docs/threat-models/003-vault-policy-approvals.md`), §7 Residual Risk Register added to `plan.md`, and pre-implementation security/testing checklists verified (`CHK007`, `CHK008`, `testing CHK009–CHK010`).

## Phase A — Crypto core
- [x] T001 Tests: envelope round-trip, wrong-key, nonce uniqueness, zeroize probe, `Debug` redaction
- [x] T002 [P] `orcinus-vault` envelope + `DekEnvelope`; `SecretsBackend` trait; keychain+Argon2id backend
- [x] T003 [P] KMS backend (`aws-sdk-kms`) with localstack tests; KMS-outage ⇒ fail closed
- **Gate A**: crypto tests + canary scan clean.

## Phase B — Schema & stores
- [x] T004 Contract suite additions + migration 003 (pg/sqlite) incl. chain-key versioning; migration tests
- [x] T005 Repos; RLS tests for each new table; `secrets.value_enc` accessible only via vault API (test)
- [x] T006 Audit: key-version-aware verifier + rotation test (R3), property test for chain across epochs
- **Gate B**: dual-store contract green.

## Phase C — Policy & approvals (US2)
- [x] T007 Tests: property (deny wins, error⇒deny, unknown tool⇒deny), dry-run no-effect test
- [x] T008 Policy engine + rule store; default risk-class table
- [x] T009 Taint propagation in `orcinus-tools` (structural labels on tool output, run taint flag)
- [x] T010 Approvals queue, signed decisions, expiry sweeper, request-hash binding
- [x] T011 Run suspend/resume without holding a worker (integration with 002 checkpoints); ≤ 2 s resume
- **Gate C**: SC-002, SC-007.

## Phase D — Fill & secrets (US1)
- [x] T012 Tests: origin matcher fuzz (10,000 variants incl. punycode, redirects, subdomains)
- [x] T013 Vault put/grant/revoke; handle API (no values)
- [x] T014 Fill protocol vault→sandboxd `FillSecret`, guest-side origin re-check, zeroize both sides
- [x] T015 Canary scan across prompts, logs, traces, errors, notifications (SC-001)
- **Gate D**: SC-001, SC-005.

## Phase E — Tokenization & routing (US4, US5)
- [x] T016 Detectors + golden files; fuzz detectors; token map store (encrypted, TTL)
- [x] T017 Tokenize before non-local egress; rehydrate only at approved execution (tests incl. tainted run)
- [x] T018 ZDR/residency enforcement from `provider_zdr_policies` + signed waivers + revocation; audit
- **Gate E**: no raw PII canary in any provider-bound payload.

## Phase F — Budgets & usage API (US6)
- [X] T019 Reserve-then-settle with concurrency test (100 runs, overshoot ≤ 1 reservation) both stores
- [X] T020 [P] Fallback chain (user-approved), limit states; usage/limits REST API with labels
- **Gate F**: SC-006.

## Phase G — Erasure & reaper (US3)
- [X] T021 Tests: crash at each of 4 erasure steps, idempotency, mid-run shredding, audit chain verifies after
- [X] T022 Erasure service (R2 order), S3 tombstone writer (put-only role), tombstone replay tool
- [X] T023 Reaper: compaction (pgvector/FTS/S3 prefixes), media TTL purge (default 7 d), retention policies
- [X] T024 Terraform: tombstone bucket policy (app put-only, restore read), erasure IAM, KMS key policies; policy-as-code tests
- [ ] T025 Staging DR drill: PITR restore + replay; assert shredded DEKs unrecoverable (SC-003)
- **Gate G**: SC-003, SC-004.

## Phase H — Exit
- [X] T026 Differential tests SQLite vs Postgres for erasure/budgets; failure-injection suite (KMS, S3, DB)
- [ ] T027 Resolve R3 with owner; update 001 security checklist CHK008
- [X] T028 Coverage/mutation thresholds; traceability check

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [X] T029 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: origin matcher, PII detectors, policy rule parser, approval decision envelope. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [X] T030 Migration tests (`tests/contract/migrations_003.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [X] T031 Benchmarks (`criterion`/k6) for: policy evaluation, tokenization throughput, budget reserve contention, erasure latency; baselines stored, CI fails on >20% regression
- [X] T032 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T033 Nightly jobs (owners and notification route named in CI config): erasure crash-at-each-step matrix; KMS fault injection; reaper idempotency soak; tombstone-replay drill on staging. Gate requires 3 consecutive clean nights
- [X] T034 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [X] T035 Secret/PII leak canaries (secret values, PII canaries, DEK material) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [X] T036 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [X] T037 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [X] T038 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [X] T039 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T029–T039 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: external cryptography review of vault and erasure design; GDPR DSAR end-to-end audit with counsel.

## Traceability
FR-001 T001–T003 · FR-002 T013–T015 · FR-003 T013, T015 · FR-004 T007, T008 · FR-005 T008 · FR-006 T009 · FR-007 T010, T011 · FR-008 T016, T017 · FR-009 T018 · FR-010 T019 · FR-011 T006, T010, T014 · FR-012 T021–T025 · FR-013 T023 · FR-014 T020 · FR-015 T006, T027 · FR-016 T007, T012, T016, T028 · SC-001 T015 · SC-002 T007–T010 · SC-003 T025 · SC-004 T022 · SC-005 T012 · SC-006 T019 · SC-007 T011
