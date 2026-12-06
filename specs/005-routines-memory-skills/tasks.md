# Tasks: Routines, Memory, Skills & Receipts

Tests first. Depends on 002 (runs), 003 (budgets, approvals, vault/DEKs).

## Phase A — Scheduler (US1)
- [ ] T001 Tests: claim contract on both stores; cron/DST property tests vs reference model; webhook idempotency
- [ ] T002 Migration 005 (pg/sqlite) + contract/RLS tests
- [ ] T003 [P] Cron + tz handling (R2), `routine_fires` exactly-once insert (R1)
- [ ] T004 [P] Webhook trigger (HMAC, idempotency), event trigger hook
- [ ] T005 Retry/backoff, concurrency limits, catch-up policies (R3), autonomy plumbing (R4)
- [ ] T006 Stress: 10,000 fires × 8 workers, kill workers randomly (SC-001)
- **Gate A**: SC-001 met on both stores.

## Phase B — Receipts (US4)
- [ ] T007 Tests: chain tamper (modify/reorder/delete), signature wrong-key, offline verifier no-network test
- [ ] T008 Receipt builder from run steps/policy/approvals; immutable table trigger
- [ ] T009 Signing with KMS/keychain keys; key rotation; cosign-compatible export
- [ ] T010 `receipt-verify` static binary (musl/Windows/macOS), reproducible build
- **Gate B**: SC-002.

## Phase C — Memory (US2)
- [ ] T011 Tests: poisoning corpus (instructions in tool output → memory), taint quarantine, recall delimiting
- [ ] T012 Extract/consolidate/recall pipeline; `Embedder` trait + local model; hybrid search
- [ ] T013 Memory UI API (list/edit/delete/promote pending); subject-key wiring + erasure test with 003 reaper
- **Gate C**: SC-004.

## Phase D — Skills (US3)
- [ ] T014 Tests: bundle parser fuzz, digest immutability, allowlist enforcement, no-grant-escalation test
- [ ] T015 Skill store, versioning, loader, per-bot pins and allowlists
- **Gate D**: skills cannot expand tools/secrets (property test).

## Phase E — Forecast & packaging (US5, US6)
- [ ] T016 Forecast with uncertainty labels; accuracy test on recorded runs (SC-005)
- [ ] T017 `cargo-dist` tarball + hardened systemd unit + signed checksums + upgrade script
- [ ] T018 Clean-Ubuntu install/upgrade/rollback test in CI VM

## Phase F — Dogfood & exit
- [ ] T019 7-day run: daily routine with memory+skills on hosted Linux and headless self-host (SC-003)
- [ ] T020 Failure injection: DB failover mid-fire, clock jumps, embedder outage, SIEM unavailable
- [ ] T021 Coverage/mutation thresholds; traceability

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T022 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: webhook payloads, skill bundle parser, cron expressions, receipt JSON. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T023 Migration tests (`tests/contract/migrations_005.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T024 Benchmarks (`criterion`/k6) for: claim throughput, recall latency at 10k/100k memories, receipt verification; baselines stored, CI fails on >20% regression
- [ ] T025 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T026 Nightly jobs (owners and notification route named in CI config): exactly-once stress (10,000 fires x 8 workers); DST/clock-jump simulations; 7-day soak. Gate requires 3 consecutive clean nights
- [ ] T027 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T028 Secret/PII leak canaries (receipt signing keys, memory contents in logs) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T029 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T030 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T031 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T032 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T022–T032 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: 30-day routine reliability trial; cosign interoperability test with external verifiers.

## Traceability
FR-001 T001, T002, T006 · FR-002 T001, T003, T004 · FR-003 T003, T005 · FR-004 T011–T013 · FR-005 T011, T012 · FR-006 T014, T015 · FR-007 T007–T010 · FR-008 T016 · FR-009 T017, T018 · FR-010 T001, T006, T007, T011, T014 · SC-001 T006 · SC-002 T007, T010 · SC-003 T019 · SC-004 T011 · SC-005 T016
