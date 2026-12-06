# Tasks: Mobile Apps

Tests first. Depends on 012 (UI), 006 (desktop pairing UI/host), 003 (approvals), 002 (lease/stream), 007 (hosting). Mobile is slippable to v0.1.x (README).

## Phase A — Spike & decision (week 1–2)
- [ ] T001 Spike on real devices: actionable push, biometric-bound signing, WebRTC in WebView, background limits
- [ ] T002 Decide Tauri vs Expo fallback (R1) with measured results; record
- [ ] T003 Apple 4.2.7 pre-review/legal read; record ordered fallbacks (R11); IAP/Play Billing decision
- **Gate A**: go/no-go recorded.

## Phase B — Client core
- [ ] T004 Tests: offline queue, expiry-reject on sync, signing envelope, replay window
- [ ] T005 `orcinus-client` shared crate (API, WS, signer, queue, encrypted cache)
- [ ] T006 Migration 011 + contract/RLS tests

## Phase C — Pairing & devices (US2)
- [ ] T007 Tests: one-time secret reuse, expiry, wrong host, unconfirmed host, QR carries no licence semantics
- [ ] T008 `orcinus-pairing` + REST; QR/phrase UI in desktop/web
- [ ] T009 Native key plugins (Secure Enclave/Keystore) with attestation; software-key flagging
- [ ] T010 Device list + instant revoke across API/stream/relay (≤ 5 s, SC-003)
- **Gate C**: SC-003.

## Phase D — Approvals & push (US1)
- [ ] T011 Tests: forged/replayed/expired decisions rejected; `app_only` never actionable from shade; push payload schema; traffic-capture PII audit
- [ ] T012 Push outbox + APNs/FCM senders; notification service extension / data handler
- [ ] T013 Biometric-gated approve/deny with signed requests; compromised-device refusal (R10)
- **Gate D**: SC-001, SC-002.

## Phase E — App features (US3, US4, US6)
- [ ] T014 Chat, routines/run history, usage panel, vault handles (no values), dictation (platform)
- [ ] T015 Live view (WebRTC + fallback), touch-to-mouse mapping, lease integration
- [ ] T016 Offline/poor-network behaviour; banners; queued send
- [ ] T017 SPKI pinning with backup + signed short-lived override + TLS-inspection toggle; rotation drill

## Phase F — Relay (US5)
- [ ] T018 Tests: relay cannot decrypt (crypto test), metadata minimisation, TTL reaping, rate limits, host-offline behaviour
- [ ] T019 `orcinus-relay` + Terraform module (eu-central-1) + E2E session establishment (R6)
- [ ] T020 Tailscale/WireGuard alternative path docs/tests; LAN discovery bonus
- **Gate F**: SC-004 (0 inbound ports).

## Phase G — Store & release (US7)
- [ ] T021 Store checklist pass: 4.2, 4.2.7 decision applied, 3.1.1/3.1.3(b), 2.5.2 (no code download), 4.7 AI disclosures, Play payments/agentic-purchase policy
- [ ] T022 TestFlight + Play internal rollout; privacy labels/data safety forms
- [ ] T023 StoreKit/Play Billing implementation if hosted plans sold in app (decision from T003)
- [ ] T024 Failure injection: push outage, relay outage, clock skew, token rotation, jailbreak flip mid-session
- [ ] T025 Coverage/mutation thresholds; device-farm CI; traceability

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T026 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: pairing payload, signed-decision envelope, relay frames, push payload builder. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T027 Migration tests (`tests/contract/migrations_011.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T028 Benchmarks (`criterion`/k6) for: approval push-to-decision round trip, live-view frame rate; baselines stored, CI fails on >20% regression
- [ ] T029 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T030 Nightly jobs (owners and notification route named in CI config): device-farm run on reference iOS/Android devices; forgery/replay suite; pin-rotation drill. Gate requires 3 consecutive clean nights
- [ ] T031 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T032 Secret/PII leak canaries (PII/secrets in push payloads; secrets in screenshots and app-switcher snapshots) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T033 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T034 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T035 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T036 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T026–T036 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: App Store/Play review cycles; 4.2.7 pre-review; on-device accessibility audit; battery/thermal tests.

## Traceability
FR-001 T007–T010 · FR-002 T011, T012 · FR-003 T018, T019 · FR-004 T017 · FR-005 T009 · FR-006 T021 · FR-007 T004, T016 · FR-008 T004, T011, T018, T025 · SC-001 T011, T013 · SC-002 T011, T012 · SC-003 T010 · SC-004 T018–T020 · SC-005 T021, T022
