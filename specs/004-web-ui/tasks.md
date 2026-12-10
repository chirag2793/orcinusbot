# Tasks: Web UI

Tests first. Backend dependencies: 002 (chat/lease APIs), 003 (approvals/vault handles/usage). Stub servers (fake API) allow early UI work.

## Phase A — Scaffold & CI
- [X] T001 `apps/web` scaffold (Vite, TS strict, ESLint, Prettier), pnpm lockfile, OSV/audit + licence check in CI
- [X] T002 [P] Design tokens, theme (light/dark/high-contrast), primitives on Radix, Storybook, axe-in-storybook
- [X] T003 [P] OpenAPI client generation + typed WS client with reconnect-and-replay; unit tests for event reducer idempotency
- [X] T004 [P] CSP/security headers config + header tests; i18n scaffolding
- **Gate A**: CI green; a11y lint clean; contract-drift check between OpenAPI and client.

## Phase B — Auth (US1)
- [X] T005 E2E (write first): hosted OIDC login (mock IdP), local owner login, sign-out revokes, session expiry mid-use
- [X] T006 BFF cookie session UI flows; device-bound session indicators; org/role gating UI

## Phase C — Bots & chat (US2)
- [X] T007 E2E: create bot, send message, streamed reply, tool trace with redaction, cancel, reconnect mid-stream
- [X] T008 Bot list/create/configure; chat view with virtualised timeline; markdown rendering with sanitisation (fuzz XSS corpus)
- [X] T009 Voice transcript insertion hook (no auto-send) via `platform.ts`

## Phase D — Live view & control (US3)
- [X] T010 E2E: take control, banner, agent pauses, hand back, contested lease, lease expiry
- [X] T011 Live view component (noVNC/WebRTC adapter), terminal view, input capture only under lease

## Phase E — Approvals (US4)
- [X] T012 E2E: approve once/this run/always/deny, expiry, resolved-elsewhere, tainted badge, keyboard-only flow
- [X] T013 Approvals inbox + detail; notifications in-app; decision signing hook

## Phase F — Routines, usage, vault, connectors (US5–US7)
- [X] T014 E2E per screen: routines (enable/trigger/stop/receipt verify), usage (labels, budgets, fallback chain), vault handles/grants/fill approval, connector catalog/grants, policy-lock disabled controls with explanations
- [X] T015 [P] Routines + run history + receipt download/verify
- [X] T016 [P] Usage/limits UI with labelled figures
- [X] T017 [P] Vault handles & grants (never values); connector catalog with verified/unverified badges
- [X] T018 Policy-lock indicators across all screens

## Phase G — Quality (US8)
- [X] T019 Accessibility: axe on every route, keyboard-only walkthroughs, NVDA/VoiceOver manual pass, reduced-motion
- [X] T020 Responsive layouts 360 px → desktop; visual regression baselines
- [X] T021 Playwright matrix on Chromium/Firefox/WebKit in CI (SC-001)
- [X] T022 Canary-secret scans of DOM, network responses, storage (SC-004)
- [X] T023 Performance budgets (Lighthouse CI); WS chaos test (kill server mid-stream)
- [X] T024 Onboarding usability test: new user first result < 5 min (SC-005)
- [X] T025 Tauri/mobile embedding hooks (`platform.ts`) contract tests with 007/011
- [X] T026 Coverage thresholds; traceability

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [X] T027 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: markdown/HTML sanitiser (XSS corpus), WS event decoder, route parameter parser. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [X] T028 Migration tests (`tests/contract/migrations_004.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour (N/A: no new tables — mark skipped in traceability)
- [X] T029 Benchmarks (`criterion`/k6) for: Lighthouse budgets, streaming render frame times; baselines stored, CI fails on >20% regression
- [X] T030 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [X] T031 Nightly jobs (owners and notification route named in CI config): full Playwright matrix; visual regression; accessibility sweep; WS chaos. Gate requires 3 consecutive clean nights
- [X] T032 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows (browser matrix Chromium/Firefox/WebKit for UI); MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [X] T033 Secret/PII leak canaries (secret canaries in DOM, network responses and browser storage) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [X] T034 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [X] T035 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); Stryker mutation score ≥ 70% on reducers/sanitisers; strict `tsc`, ESLint security rules, `pnpm audit`/OSV clean; Lighthouse CI budgets; flaky-test policy (fix or quarantine with owner within 3 days)
- [X] T036 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [X] T037 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T027–T037 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: external WCAG 2.2 AA accessibility audit; localisation QA when locales are added.

## Phase H — Redesign: chat-first, orca and ocean (US9, US10) *(added 2026-12-07)*
Tests first.
- [X] T038 Tests: token contrast per theme; nav grouping; mobile/desktop navigation CSS; inline approvals; computer panel toggle; Enter to send
- [X] T039 Orca and ocean tokens (light, dark; high-contrast unchanged) per [design.md](design.md)
- [X] T040 App shell: grouped sidebar with original mark, account footer, pending-approval count, working mobile menu
- [X] T041 Chat workspace: bot/session rail, full-height conversation, pinned composer, Enter to send
- [X] T042 Inline approvals in the conversation, reusing the signed decision path
- [X] T043 Computer panel beside chat, embedding the live view
- [X] T044 Update Playwright journeys for the new navigation; recheck axe and 360 px

- [X] T055 Rebuild the chat screen conversation-first after review of the first redesign (sidebar conversations, empty state, plain replies, rounded composer)
- [X] T056 Remove the login page for the testing stage

## Phase I — Open gaps found in review (2026-12-07)
These contradict items marked done above.
- [x] T045 Backend routes the UI calls but the Rust API lacks: `/auth/*`, `/v1/routines*`, `/v1/connectors*`, `/v1/policy/lock` (done 2026-12-10: all exist in `crates/uggla-agent/src/api.rs` and the OpenAPI drift check passes; `/auth/oidc/start` is hosted-edition only, by design)
- [ ] T046 Run the Playwright journeys against the real API, not `e2e/run-e2e-servers.ts` (FR-007)
- [ ] T047 Add visual regression baselines (T020 is marked done; no screenshot assertions exist)
- [x] T048 Show the bot name on approvals (US4); `ApprovalView` carries no bot field (done 2026-12-10: `ApprovalView` has `bot_id`/`bot_name`, looked up from the run; shown in list rows and details; test in `approvals.test.tsx`)
- [ ] T049 Record evidence for the manual screen-reader pass (T019) and new-user test (T024), or reopen them
- [X] T050 On phones the conversation comes first; conversations live in the menu
- [x] T051 The computer panel shows the default sandbox, not the selected bot's; there is no bot-to-sandbox mapping (done: Live View follows the selected bot)
- [X] T052 A stored reply no longer shows twice beside its replayed run (matched on text; matching by run id needs `run_id` on messages)
- [x] T053 The UI polls `/v1/approvals` (4 s in chat, 10 s elsewhere); the real auth service must not count these polls as activity for idle expiry, or the polls should become a WebSocket event (done: sessions have a fixed expiry that no request extends, so polls cannot keep a session alive)
- [ ] T054 Restore login before any non-testing use: set `LOGIN_ENABLED` (and `SSO_LOGIN_ENABLED` once `/auth/oidc/*` exists), un-skip the journeys in `e2e/auth.spec.ts`. Needs T045

## Phase J — Background work you can watch (US11, added 2026-12-08)
- [X] T057 Tests: store contract on both databases; task lifecycle, limit, taint and redaction through the real router; task views and chat order in the web app
- [X] T058 `background_tasks` table (schema 7), repositories, erasure
- [X] T059 `start_background_task` tool, outcome reporting, task and activity endpoints
- [X] T060 Pill, task list, task window with plain-language steps and Cancel; inline approvals for task runs
- [X] T061 Chat keeps what was said and done in order, and restores it from storage
- [X] T062 Show what the model asked for in live traces, not arguments with private values restored
- [X] T063 Fix SQLite "database is locked" between concurrent runs
- [X] T064 Playwright journey with axe (mock API, like the other journeys; see T046)

## Traceability
FR-001 T017, T022 · FR-002 T012–T014 · FR-003 T003, T007, T023 · FR-004 T014, T018 · FR-005 T004, T006 · FR-006 T004 · FR-007 T005, T007, T010, T012, T014, T019, T021–T023, T026 · SC-001 T021 · SC-002 T019 · SC-003 T023 · SC-004 T022 · SC-005 T024 · FR-008 T038, T040 · FR-009 T042 · FR-010 T038, T040 · FR-011 T038, T039 · SC-006 T041, T044 · SC-007 T040, T044 · FR-012 T057–T059 · FR-013 T057, T059 · FR-014 T059, T061 · FR-015 T060 · FR-016 T059, T062 · FR-017 T057, T059 · SC-008 T060, T064
