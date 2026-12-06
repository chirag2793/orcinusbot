# Tasks: Differentiators

Tests first. Depends on 005 (receipts), 007 (snapshot encryption, Firecracker), 003 (budgets, approvals), 008 (proposals).

## Phase A — Rewind & replay (US1)
- [ ] T001 Tests: byte-identical restore (files+profile) on container driver; not-undone report correctness
- [ ] T002 Migration 009 + contract/RLS tests
- [ ] T003 `orcinus-snapshot` overlay checkpoints, driver capability flags, retention
- [ ] T004 Rewind API/UI hooks; audit entries; run-state reconciliation after rewind
- [ ] T005 Firecracker memory snapshots (007) as optional capability
- **Gate A**: SC-001.

## Phase B — Dry-run (US2)
- [ ] T006 Tests: adversarial suite — every write-class tool and raw network attempt yields zero real effects
- [ ] T007 Run mode plumbing; tool-layer capture; proxy `dryrun` mode; intent store
- [ ] T008 Intent review + promote (re-validation) flow
- **Gate B**: SC-002.

## Phase C — Receipt anchoring (US3)
- [ ] T009 Tests: anchor failure never blocks runs; proof verifies offline; hash-only payload test
- [ ] T010 `anchor.rs` (RFC 3161 / transparency log), retry queue, verifier extension

## Phase D — Hiring (US4)
- [ ] T011 Tests: policy-intersection properties (effective ⊆ each input, 10,000 generated contracts), recursion/fan-out limits, cross-org denial, budget carve-out, tainted deliverables
- [ ] T012 Contracts, mailbox, acceptance flow (R4), approval routing to callee owner
- [ ] T013 Deadline/expiry handling; cancellation propagation; audit
- [ ] T014 Resolve R4 with owner
- **Gate D**: SC-003.

## Phase E — Teach-once (US5)
- [ ] T015 Tests: replay on mutated pages (ref re-validation, pause-and-ask), coordinates-only recordings rejected
- [ ] T016 Recorder, AX-ref binding, proposal creation with evidence
- [ ] T017 Replay engine integration with skills (005/008)
- **Gate E**: SC-005 (≥ 90% replay).

## Phase F — Trust scores (US6)
- [ ] T018 Tests: ceiling property test (no ineligible class suggested or written), DB CHECK test
- [ ] T019 Feature extraction from approval history; suggestion generator; inbox proposals; never auto-apply
- **Gate F**: SC-004.

## Phase G — Exit
- [ ] T020 Failure injection: crash mid-rewind, mid-checkpoint, mid-contract; clock skew on deadlines
- [ ] T021 Coverage/mutation thresholds; traceability

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T022 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: contract JSON, mailbox messages, teach recordings, intent arguments. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T023 Migration tests (`tests/contract/migrations_009.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T024 Benchmarks (`criterion`/k6) for: rewind time vs diff size, dry-run overhead; baselines stored, CI fails on >20% regression
- [ ] T025 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T026 Nightly jobs (owners and notification route named in CI config): 10,000 generated contracts; rewind byte-identity on all drivers; dry-run no-leak suite. Gate requires 3 consecutive clean nights
- [ ] T027 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T028 Secret/PII leak canaries (secrets captured in checkpoints and recordings) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T029 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T030 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T031 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T032 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T022–T032 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: teach-once replay robustness study on real sites; anchoring-provider availability monitoring.

## Traceability
FR-001 T001, T003, T005 · FR-002 T006–T008 · FR-003 T009, T010 · FR-004 T011–T013 · FR-005 T015–T017 · FR-006 T018, T019 · FR-007 T001, T006, T011, T018, T021 · SC-001 T001 · SC-002 T006 · SC-003 T011 · SC-004 T018 · SC-005 T015
