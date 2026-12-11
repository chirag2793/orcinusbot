# Tasks: Agent Core

**Input**: spec.md, plan.md, data-model.md. **Tests first** (Constitution X). **Format**: `[ID] [P] [US] description`. Depends on 001 Gate S1 exit (and its T026–T036 store layer, T037–T046 sandbox).

## Phase A — Provider layer (US4)
- [X] T001 Tests: `uggla-llm/tests/provider_contract.rs` against `FakeProvider` (stream, tool call, cancel, usage)
- [X] T002 [P] `uggla-llm`: `LlmProvider` trait, `Delta` types, `FakeProvider`
- [X] T003 [P] Adapters: anthropic, openai, gemini, deepseek, openai_compat with recorded-fixture tests
- [X] T004 [P] Fuzz targets for each SSE/stream parser; property test for delta normalisation
- [X] T005 Price table (versioned file) + usage labelling (provider_reported/computed/estimated) + limits parsing
- [X] T006 Wire 001 `decide_provider` before every call; tests for blocked/waiver paths
- **Gate A**: provider contract passes for all adapters on fixtures; fuzz 5 min clean; labels 100%.

## Phase B — Stores (US1–US3)
- [X] T007 Tests first: contract suite additions for bots, sessions, messages, runs, steps, leases, usage (both stores)
- [X] T008 [P] Migration 002 (pg + sqlite) per data-model.md; migration tests (T056 of 001 pattern)
- [X] T009 Repos implementing traits; RLS tests for every new table
- [X] T010 [P] `provider_connections` interim key storage with encryption + canary leak test
- **Gate B**: contract suite identical on both stores; RLS tests green.

## Phase C — Agent loop & durability (US1, US2)
- [X] T011 Tests: checkpoint replay equivalence (property), duplicate-effect detection harness
- [X] T012 `uggla-agent`: context builder, loop, step intent/result transactions, idempotency keys
- [X] T013 Worker run claiming (reuse 001 claim pattern) and cancellation
- [X] T014 `needs_attention` path for non-idempotent in-flight steps
- [X] T015 Chaos test: kill worker at random points over 1,000 runs; assert ≥ 99% resume, 0 duplicate effects
- **Gate C**: SC-002 met.

## Phase D — API & chat (US1)
- [X] T016 Tests: REST + WS contract tests, reconnect-with-replay, auth/origin tests
- [X] T017 [P] REST handlers (bots, sessions, messages, runs, usage); OpenAPI generation
- [X] T018 [P] WS hub with `event_seq` replay; backpressure handling; fuzz WS frames
- [X] T019 Tool-call trace events with secret redaction
- **Gate D**: SC-001 on fake provider; reconnect replays exactly the missed events.

## Phase E — Lease, live view, terminal (US3)
- [X] T020 Tests: lease state machine property test (random interleavings), 100-contender exclusivity test
- [X] T021 `lease.rs` with heartbeat/expiry and audit entries; agent pause/resume on lease
- [X] T022 Stream gateway proxy (view-only vs control), auth, TLS 1.3
- [X] T023 [P] Guest PTY handler + terminal WS; typing requires lease
- **Gate E**: SC-003 met; human takes control and hands back in integration test.

## Phase F — Page understanding & resources (US5, US6)
- [X] T024 Tests: stale/foreign ref rejection corpus
- [X] T025 CDP bridge in guest; AX snapshot; ref validation `(frame, node, version)`
- [X] T026 [P] Idle-suspend timers; browser caps; host admission control; tests with fake clock
- [X] T027 [P] Derived credentials for platform services (scoped tokens, expiry)
- **Gate F**: SC-006 met.

## Phase G — Exit & hardening
- [X] T028 S1 exit scenario on hosted-fake and local-model (Docker) — SC-001
- [X] T029 Scan test: no provider keys in any sandbox filesystem/env (SC-007)
- [X] T030 Failure injection: provider drop mid-stream, malformed tool call, sandbox death, lease holder disconnect
- [X] T031 Resolve/record R6 (default model, vision) with owner decision — decided 2026-12-10: keep current behaviour (plan.md R6)
- [X] T032 Coverage/mutation thresholds per 001 T070; traceability check

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [X] T070 [P] Write STRIDE threat model in `docs/threat-models/002-agent-core.md` (WebSocket/API, ControlLease, provider layer, CDP bridge) and link with Residual Risk Register in `plan.md`
- [X] T071 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: provider SSE/stream parsers, WS frames, CDP message handling, element-ref resolver. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [X] T072 Migration tests (`tests/contract/migrations_002.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [X] T073 Benchmarks (`criterion`/k6) for: checkpoint write latency, stream relay overhead, lease acquisition under contention; baselines stored, CI fails on >20% regression
- [X] T074 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T075 Nightly jobs (owners and notification route named in CI config): 1 h soak of 50 concurrent runs on the fake provider (no fd/memory growth); 1 h parser fuzz; chaos kill-worker over 10,000 runs. Gate requires 3 consecutive clean nights
- [X] T076 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [X] T077 Secret/PII leak canaries (provider API keys, session tokens) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [X] T078 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [X] T079 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [X] T080 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [X] T081 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T071–T081 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: weekly real-model E2E against live providers (budget-capped); vision/screenshot accuracy evaluation once the default-model decision (R6) is made.

## Traceability
| Req | Tasks | | Req | Tasks |
| --- | --- | --- | --- | --- |
| FR-001 | T007–T009, T017 | | FR-010 | T024, T025 |
| FR-002 | T007–T009 | | FR-011 | T023 |
| FR-003 | T001–T003 | | FR-012 | T026 |
| FR-004 | T006 | | FR-013 | T027 |
| FR-005 | T005 | | FR-014 | T010, T029 |
| FR-006 | T011–T015 | | FR-015 | T019 |
| FR-007 | T016–T018 | | FR-016 | T031 |
| FR-008 | T020, T021 | | FR-017 | T004, T032 |
| FR-009 | T022 | | SC-001..007 | T028, T015, T020, T005, T004/T016, T024, T029 |
