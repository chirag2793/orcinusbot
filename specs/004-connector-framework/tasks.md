# Tasks: Connector Framework & Catalog

Tests first. Depends on 003 (vault, policy, approvals) and 001 egress proxy.

## Phase A — Foundations
- [ ] T001 Verify `rmcp` licence/maintenance; record in research; pin version (blocks T004)
- [ ] T002 Tests: manifest schema + signature verify (valid, tampered, wrong root, downgrade, replay)
- [ ] T003 [P] Manifest parser/canonicaliser/verifier (`orcinus-mcp/manifest`), fuzz target
- [ ] T004 `Connector` trait + rmcp adapter; mock MCP server in `orcinus-mcp-kit`
- [ ] T005 [P] Risk classification (R4) incl. annotation mismatch tests; tool-description sanitiser + injection corpus
- **Gate A**: manifest/fuzz/sig tests green.

## Phase B — Auth & policy integration
- [ ] T006 Tests with mock IdP: PKCE, state, redirect mismatch, refresh failure ⇒ needs_reauth
- [ ] T007 OAuth 2.1 flow, RFC 9728 discovery, CIMD; token storage in vault (003)
- [ ] T008 Per-bot grants; policy hook (reads allow, writes ask); audit entries
- [ ] T009 [P] Rate limiter + breaker; honour 429
- [ ] T010 Egress allow-lists per connector via proxy; stdio server sandbox runner
- [ ] T011 Migration 004 (pg/sqlite) + contract/RLS tests
- **Gate B**: no token outside vault (scan); undeclared egress blocked 100% (SC-002, SC-004).

## Phase C — First wave (US1, US2)
- [ ] T012 Conformance kit (`ConformanceCase`s) and CI wiring
- [ ] T013 [P] GitHub; [P] Slack; [P] Notion; [P] Linear (remote MCP)
- [ ] T014 [P] Gmail; [P] Google Calendar (OAuth app config; BYO app path)
- [ ] T015 `SearchProvider` trait + DuckDuckGo default + Tavily/Brave/Exa/Firecrawl/You.com; results labelled untrusted
- [ ] T016 Install-to-first-call usability test (SC-005)
- **Gate C**: all first-wave connectors pass conformance on mocks; weekly live job configured.

## Phase D — Marketplace & batch 2 (US3, US4, US5)
- [ ] T017 Listing store, install pinning, update-as-proposal, org-scoped install, `EnterprisePolicyLock` check
- [ ] T018 Countersignature review tooling (CLI) and trust-root rotation procedure
- [ ] T019 [P] Batch 2: Outlook (Graph/Work IQ), Calendly, Granola, Figma, Canva
- [ ] T020 [P] First-party: Discord, Meet, MediaGen (spend class + budget integration)
- [ ] T021 Adversarial marketplace suite: unsigned, tampered, downgrade, replay, malicious tool descriptions (SC-003)
- **Gate D**: SC-003 100%; batch 2 conformance green.

## Phase E — Launch gates & polish
- [ ] T022 OAuth app verification tracking (legal entity, Google/Slack/GitHub/Microsoft) with owners and dates
- [ ] T023 Failure injection: upstream outage, schema drift, token revoked upstream, giant outputs
- [ ] T024 Coverage/mutation thresholds; traceability

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T025 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: manifest parser, OAuth callback/redirect handler, tool-description sanitiser, MCP message decoder. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T026 Migration tests (`tests/contract/migrations_004.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T027 Benchmarks (`criterion`/k6) for: connector call overhead, rate limiter throughput; baselines stored, CI fails on >20% regression
- [ ] T028 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T029 Nightly jobs (owners and notification route named in CI config): weekly live-sandbox contract runs for first-wave services; upstream schema-drift detection; trust-root revocation drill. Gate requires 3 consecutive clean nights
- [ ] T030 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T031 Secret/PII leak canaries (OAuth access/refresh tokens, client secrets) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T032 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T033 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T034 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T035 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T025–T035 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: OAuth app verification evidence per provider; marketplace abuse red-team once public.

## Traceability
FR-001 T001, T004 · FR-002 T010 · FR-003 T006, T007 · FR-004 T002, T003 · FR-005 T008, T009 · FR-006 T004, T005 · FR-007 T017 · FR-008 T002, T017, T018 · FR-009 T010 · FR-010 T015 · FR-011 T020 · FR-012 T022 · FR-013 T005, T021 · FR-014 T003, T012, T021, T024 · SC-001 T013–T015 · SC-002 T007, T008 · SC-003 T021 · SC-004 T010 · SC-005 T016
