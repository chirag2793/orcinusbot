# Tasks: Teammate Experience (Web UI)

Tests first. Depends on 004 (app), 013 (screen, help requests). T001 and T002 block all other tasks.

## Phase A — Agree the picture
- [ ] T001 Owner describes the original misunderstanding; update spec.md and remove the clarification marker
- [ ] T002 Mock-ups of first run, chat with screen, inbox, bot page, 360 px; owner approval recorded in `design.md`

## Phase B — First run (US1)
- [ ] T003 Journey tests against the shipped server (replace mock-server dependence for these journeys)
- [ ] T004 Provider model list; missing-setup detection
- [ ] T005 Onboarding flow
- **Gate B**: first result journey passes.

## Phase C — Chat with computer (US2)
- [ ] T006 Tests: panel opening rules, activity text from structured data, hostile strings
- [ ] T007 Conversation and screen layout, take-control entry
- [ ] T008 Activity steps with raw detail

## Phase D — Needs you and control (US3, US4)
- [ ] T009 Tests: decided-elsewhere, reconnect, several bots waiting
- [ ] T010 Inbox and in-context cards
- [ ] T011 Opt-in content-free notifications
- [ ] T012 Stop, queue and interrupt
- **Gate D**: approve and help-request journeys pass.

## Phase E — Results, bot page, small screens (US5–US7)
- [ ] T013 Result card and failure presentation
- [ ] T014 Bot page; move administration out of the main path
- [ ] T015 360 px layout; streaming performance with the screen open

## Phase F — Exit
- [ ] T016 Accessibility, security headers and canary tests
- [ ] T017 Three-browser run, visual regression
- [ ] T018 Five-person usability check (SC-001, SC-004)

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T019 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: stream event ordering, activity-line formatting of untrusted text, file names shown in chat. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T020 Migration tests (`tests/contract/migrations_014.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T021 Benchmarks (`criterion`/k6) for: first chat render, rendering during streaming with the screen open; baselines stored, CI fails on >20% regression
- [ ] T022 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T023 Nightly jobs (owners and notification route named in CI config): long-session soak with streaming and screen updates. Gate requires 3 consecutive clean nights
- [ ] T024 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T025 Secret/PII leak canaries (secret values in the DOM, notifications and browser storage) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T026 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T027 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T028 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T029 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T019–T029 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: moderated usability study beyond the five-person check.

## Traceability
FR-001 T006, T007 · FR-002 T006, T008 · FR-003 T009, T010 · FR-004 T011 · FR-005 T012 · FR-006 T004 · FR-007 T004, T005 · FR-008 T013 · FR-009 T003, T016 · FR-010 T003, T016, T017 · SC-001 T018 · SC-002 T016 · SC-003 T015 · SC-004 T018 · SC-005 T017
