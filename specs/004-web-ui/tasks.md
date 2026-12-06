# Tasks: Web UI

Tests first. Backend dependencies: 002 (chat/lease APIs), 003 (approvals/vault handles/usage). Stub servers (fake API) allow early UI work.

## Phase A — Scaffold & CI
- [ ] T001 `apps/web` scaffold (Vite, TS strict, ESLint, Prettier), pnpm lockfile, OSV/audit + licence check in CI
- [ ] T002 [P] Design tokens, theme (light/dark/high-contrast), primitives on Radix, Storybook, axe-in-storybook
- [ ] T003 [P] OpenAPI client generation + typed WS client with reconnect-and-replay; unit tests for event reducer idempotency
- [ ] T004 [P] CSP/security headers config + header tests; i18n scaffolding
- **Gate A**: CI green; a11y lint clean; contract-drift check between OpenAPI and client.

## Phase B — Auth (US1)
- [ ] T005 E2E (write first): hosted OIDC login (mock IdP), local owner login, sign-out revokes, session expiry mid-use
- [ ] T006 BFF cookie session UI flows; device-bound session indicators; org/role gating UI

## Phase C — Bots & chat (US2)
- [ ] T007 E2E: create bot, send message, streamed reply, tool trace with redaction, cancel, reconnect mid-stream
- [ ] T008 Bot list/create/configure; chat view with virtualised timeline; markdown rendering with sanitisation (fuzz XSS corpus)
- [ ] T009 Voice transcript insertion hook (no auto-send) via `platform.ts`

## Phase D — Live view & control (US3)
- [ ] T010 E2E: take control, banner, agent pauses, hand back, contested lease, lease expiry
- [ ] T011 Live view component (noVNC/WebRTC adapter), terminal view, input capture only under lease

## Phase E — Approvals (US4)
- [ ] T012 E2E: approve once/this run/always/deny, expiry, resolved-elsewhere, tainted badge, keyboard-only flow
- [ ] T013 Approvals inbox + detail; notifications in-app; decision signing hook

## Phase F — Routines, usage, vault, connectors (US5–US7)
- [ ] T014 E2E per screen: routines (enable/trigger/stop/receipt verify), usage (labels, budgets, fallback chain), vault handles/grants/fill approval, connector catalog/grants, policy-lock disabled controls with explanations
- [ ] T015 [P] Routines + run history + receipt download/verify
- [ ] T016 [P] Usage/limits UI with labelled figures
- [ ] T017 [P] Vault handles & grants (never values); connector catalog with verified/unverified badges
- [ ] T018 Policy-lock indicators across all screens

## Phase G — Quality (US8)
- [ ] T019 Accessibility: axe on every route, keyboard-only walkthroughs, NVDA/VoiceOver manual pass, reduced-motion
- [ ] T020 Responsive layouts 360 px → desktop; visual regression baselines
- [ ] T021 Playwright matrix on Chromium/Firefox/WebKit in CI (SC-001)
- [ ] T022 Canary-secret scans of DOM, network responses, storage (SC-004)
- [ ] T023 Performance budgets (Lighthouse CI); WS chaos test (kill server mid-stream)
- [ ] T024 Onboarding usability test: new user first result < 5 min (SC-005)
- [ ] T025 Tauri/mobile embedding hooks (`platform.ts`) contract tests with 007/011
- [ ] T026 Coverage thresholds; traceability

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T027 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: markdown/HTML sanitiser (XSS corpus), WS event decoder, route parameter parser. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [ ] T028 Migration tests (`tests/contract/migrations_004.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour (N/A: no new tables — mark skipped in traceability)
- [ ] T029 Benchmarks (`criterion`/k6) for: Lighthouse budgets, streaming render frame times; baselines stored, CI fails on >20% regression
- [ ] T030 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T031 Nightly jobs (owners and notification route named in CI config): full Playwright matrix; visual regression; accessibility sweep; WS chaos. Gate requires 3 consecutive clean nights
- [ ] T032 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows (browser matrix Chromium/Firefox/WebKit for UI); MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [ ] T033 Secret/PII leak canaries (secret canaries in DOM, network responses and browser storage) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [ ] T034 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T035 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); Stryker mutation score ≥ 70% on reducers/sanitisers; strict `tsc`, ESLint security rules, `pnpm audit`/OSV clean; Lighthouse CI budgets; flaky-test policy (fix or quarantine with owner within 3 days)
- [ ] T036 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T037 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T027–T037 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: external WCAG 2.2 AA accessibility audit; localisation QA when locales are added.

## Traceability
FR-001 T017, T022 · FR-002 T012–T014 · FR-003 T003, T007, T023 · FR-004 T014, T018 · FR-005 T004, T006 · FR-006 T004 · FR-007 T005, T007, T010, T012, T014, T019, T021–T023, T026 · SC-001 T021 · SC-002 T019 · SC-003 T023 · SC-004 T022 · SC-005 T024
