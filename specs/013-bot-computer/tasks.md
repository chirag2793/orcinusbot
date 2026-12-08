# Tasks: Bot Computer (Browser, Live Screen, Take-Control)

Tests first. Depends on 002 (runs, lease), 003 (approvals, vault), 004 (computer panel). Each phase ends with the capability working in the shipped server.

## Phase A — Browser and network (US1, US4)
- [ ] T001 Spike R3: Chromium sandbox under the current container hardening; write the result in plan.md before continuing
- [ ] T002 Guest image with browser, pinned and licence-recorded; build script
- [ ] T003 Tests: egress escape suite (private ranges, metadata, rebinding, redirects, direct sockets)
- [ ] T004 Proxy tunnel over the host channel; per-bot allow and block lists; destination log
- [ ] T005 Caps and idle suspend for browser computers
- **Gate A**: SC-002.

## Phase B — The bot uses the browser (US1)
- [ ] T006 Tests: stale and foreign refs, write classification, injection pages, taint propagation
- [ ] T007 Launch, snapshot and action commands in the guest; connect `cdp.rs`
- [ ] T008 Browser tools with risk classes in the agent loop
- [ ] T009 Resolve FR-013 (vision) with owner
- **Gate B**: a bot completes a browsing task in the shipped server.

## Phase C — Watch and take over (US2, US3)
- [ ] T010 Tests: input only from lease holder, pause on take-control, disconnect and expiry
- [ ] T011 Screencast frames, input forwarding, computer panel screen; no frame storage
- [ ] T012 `ask_human` help request as a durable run state
- [ ] T013 Audit events
- **Gate C**: SC-003, SC-004.

## Phase D — Profile, files, logins (US5–US7)
- [ ] T014 Per-bot encrypted profile; clear and delete; erasure test
- [ ] T015 File upload, download and chat attachment with limits and path safety
- [ ] T016 Vault fill into the live page; leak canaries
- **Gate D**: SC-005.

## Phase E — Exit
- [ ] T017 Scripted 20-task suite (SC-001)
- [ ] T018 Walk-through in a real browser against `server-local` (SC-006); update `docs/running-the-server.md`
- [ ] T019 Failure injection: browser crash, guest kill, proxy loss
- [ ] T020 Threat model `docs/threat-models/013-bot-computer.md`
- [ ] T021 Coverage and mutation thresholds

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T022 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: host-guest frames, CDP messages, accessibility trees, proxy request lines, download file names. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T023 Migration tests (`tests/contract/migrations_013.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T024 Benchmarks (`criterion`/k6) for: page snapshot time, input-to-screen latency, memory per bot computer; baselines stored, CI fails on >20% regression
- [ ] T025 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T026 Nightly jobs (owners and notification route named in CI config): egress escape suite; 8-hour browsing soak with 4 computers; crash and restart loop. Gate requires 3 consecutive clean nights
- [ ] T027 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T028 Secret/PII leak canaries (saved-login values, site cookies, typed take-control input) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T029 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T030 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T031 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T032 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T022–T032 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: real-site compatibility study; full desktop apps (see 011).

## Traceability
FR-001 T001, T002 · FR-002 T006, T007 · FR-003 T006, T008 · FR-004 T006, T008 · FR-005 T010, T011 · FR-006 T012 · FR-007 T003, T004 · FR-008 T014 · FR-009 T011 · FR-010 T015 · FR-011 T005 · FR-012 T013 · FR-013 T009 · FR-014 T003, T006, T010, T016 · SC-001 T017 · SC-002 T003 · SC-003 T011 · SC-004 T010 · SC-005 T016 · SC-006 T018
