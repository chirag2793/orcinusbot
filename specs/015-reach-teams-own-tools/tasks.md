# Tasks: Reach: Chat Apps, Group Chats & Your Own Tools

Tests first. Depends on 005 (MCP, vault tokens), 006 (events), 014 (inbox, bot page).

## Phase A — Slack (US1)
- [ ] T001 Tests: forged signature, replay, duplicate, unlinked sender, other-people text as data
- [ ] T002 Migration + contract/RLS tests
- [ ] T003 Adapter trait; Slack Socket Mode and Events API
- [ ] T004 Account linking
- [ ] T005 Messages to runs, threaded replies, redaction, residency disclosure
- [ ] T006 Approvals in Slack with class limits and server re-check
- [ ] T007 Audit events
- **Gate A**: SC-001, SC-002.

## Phase B — Your own MCP servers (US2)
- [ ] T008 Tests: hostile server (huge output, schema change, injection in descriptions, egress)
- [ ] T009 Add-server API and screen; sandboxed stdio; unverified read-only
- [ ] T010 Tool pinning and re-acceptance
- [ ] T011 Owner decision on FR-012
- **Gate B**: SC-003.

## Phase C — Group chats (US3)
- [ ] T012 Tests: loop and budget limits, grants not shared, taint between bots
- [ ] T013 Participants, addressing, limits
- [ ] T014 Group chat in the web app
- **Gate C**: SC-004.

## Phase D — Sharing and Teams (US4, US5)
- [ ] T015 Tests: cross-member leaks, removal during pending approval
- [ ] T016 Roles, sharing, approval routing
- [ ] T017 Resolve the Teams clarification; implement if approved

## Phase E — Exit
- [ ] T018 Real-workspace walk-through on hosted and self-host
- [ ] T019 Failure injection: Slack outage, token revoked, server crash
- [ ] T020 Threat model `docs/threat-models/015-reach-teams-own-tools.md`

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T021 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: inbound chat-app events, account-link codes, MCP server responses and tool descriptions, group-chat routing. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T022 Migration tests (`tests/contract/migrations_015.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T023 Benchmarks (`criterion`/k6) for: chat-app reply latency, group-chat routing; baselines stored, CI fails on >20% regression
- [ ] T024 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T025 Nightly jobs (owners and notification route named in CI config): chat-app reconnect soak; group-chat loop and budget stress. Gate requires 3 consecutive clean nights
- [ ] T026 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T027 Secret/PII leak canaries (chat-app tokens, MCP server credentials, message content in logs) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T028 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T029 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T030 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T031 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T021–T031 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: Microsoft Teams live-tenant test; other chat apps.

## Traceability
FR-001 T001, T003 · FR-002 T001, T004 · FR-003 T001, T005 · FR-004 T006 · FR-005 T003 · FR-006 T005 · FR-007 T008, T009 · FR-008 T010 · FR-009 T012, T013 · FR-010 T015, T016 · FR-011 T007 · FR-012 T011 · FR-013 T001, T008, T012, T019 · SC-001 T001 · SC-002 T005 · SC-003 T009 · SC-004 T012 · SC-005 T015
