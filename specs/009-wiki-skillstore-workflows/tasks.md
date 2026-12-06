# Tasks: Wiki, Skill Store & Workflow Builder

Tests first. Depends on 005 (signing scheme, connectors' risk classes), 006 (routine IR, skills), 003 (DEKs, approvals).

## Phase A — Wiki (US1)
- [ ] T001 Tests: planted-instruction corpus; quarantine release flow; no-auto-apply invariant; delimiting of retrieved text
- [ ] T002 Migration 009 (pg/sqlite) + contract/RLS tests; immutability triggers
- [ ] T003 Wiki spaces/pages/revisions, proposals and approval flow; app-written changelog
- [ ] T004 Ingest/query/lint/retro; instruction-pattern linter
- [ ] T005 Space-key model (R3) + erasure tests (subject areas shredded, shared pages queued for review)
- [ ] T006 Resolve R3 with owner
- **Gate A**: SC-001.

## Phase B — Skill store (US2)
- [ ] T007 Tests: signature tamper, downgrade, replay, digest mismatch, no-grant-escalation, permission-diff on update
- [ ] T008 Listings, publish, install (immutable copy), update proposals, workspace vs public visibility
- [ ] T009 Countersign/review tooling (reuse 005)
- **Gate B**: SC-002.

## Phase C — Workflow builder (US3)
- [ ] T010 Tests: validator vs oracle (property), graph fuzzing (approval bypass impossible), size limits
- [ ] T011 `orcinus-workflow` types, validator, risk annotation from connectors
- [ ] T012 Compiler to routine IR; differential equivalence test harness (SC-003)
- [ ] T013 Versioning/migration of graph schema; save-time validation API
- [ ] T014 Canvas integration in web UI (with 004) + accessibility review of the editor
- [ ] T015 Usability test: 5-node workflow in < 10 min (SC-005)
- **Gate C**: SC-003, SC-005.

## Phase D — Reviewer (US4)
- [ ] T016 Property test: `compose` is max-restrictive over 10,000 generated cases (SC-004)
- [ ] T017 `orcinus-review` implementation; integrate after rules; audit entries

## Phase E — Exit
- [ ] T018 Failure injection: embedding/FTS outage, concurrent wiki edits, huge sources, malformed graphs
- [ ] T019 Coverage/mutation thresholds; traceability

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T020 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: wiki markdown ingest, workflow graph JSON, listing signature envelope, proposal diffs. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T021 Migration tests (`tests/contract/migrations_009.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T022 Benchmarks (`criterion`/k6) for: workflow validate/compile at 200 nodes, wiki FTS query; baselines stored, CI fails on >20% regression
- [ ] T023 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T024 Nightly jobs (owners and notification route named in CI config): planted-instruction corpus regression; 1 h graph fuzz; compile-equivalence differential run. Gate requires 3 consecutive clean nights
- [ ] T025 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T026 Secret/PII leak canaries (subject-attributed personal data in shared wiki spaces) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T027 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T028 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T029 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T030 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T020–T030 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: builder usability study; public skill-store poisoning red-team once public.

## Traceability
FR-001 T001–T004 · FR-002 T001, T004 · FR-003 T005, T006 · FR-004 T007–T009 · FR-005 T007, T008 · FR-006 T010–T013 · FR-007 T016, T017 · FR-008 T001, T007, T010, T012, T016, T019 · SC-001 T001 · SC-002 T007 · SC-003 T012 · SC-004 T016 · SC-005 T015
