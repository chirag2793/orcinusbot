# Tasks: Bot Computer (Browser, Live Screen, Take-Control)

Tests first. Depends on 002 (runs, lease), 003 (approvals, vault), 004 (computer panel). Each phase ends with the capability working in the shipped server.

## Phase A — Browser and network (US1, US4)
- [x] T001 Spike R3: Chromium sandbox under the current container hardening; write the result in plan.md before continuing
  - _Status (2026-12-09 audit):_ Re-run live. The original profile could not start the guest (no `bind`/`listen`); replaced by a derived profile. See plan.md R3.
- [x] T002 Guest image with browser, pinned and licence-recorded; build script
  - _Status (2026-12-09 audit):_ Image builds and runs Chromium 136 (`scripts/build-guest-image.sh`). It is **not pinned**: `alpine:3.21` is a tag and `apk add chromium` floats, so the Chromium version can change between builds. Pin by digest and record the version in `LICENSES.txt` before release.
- [x] T003 Tests: egress escape suite (private ranges, metadata, rebinding, redirects, direct sockets)
- [x] T004 Proxy tunnel over the host channel; per-bot allow and block lists; destination log
  - _Status (2026-12-09 audit):_ Real. The host serves guest proxy tunnels concurrently on the channel socket (`HostChannelListener::serve_proxy_tunnels`, bounded by `max_concurrent_conns`); before this, nothing serviced them and a browser in the `network=none` guest could reach nothing. The policy is read per connection, so a rule change applies live. Connect failures are logged as `Failed`, distinct from a policy `Denied`.
- [x] T005 Caps and idle suspend for browser computers
- **Gate A**: SC-002.

## Phase B — The bot uses the browser (US1)
- [x] T006 Tests: stale and foreign refs, write classification, injection pages, taint propagation
- [x] T007 Launch, snapshot and action commands in the guest; connect `cdp.rs`
  - _Status (2026-12-09 audit):_ Real. `crates/orcinus-guest/src/browser/chromium.rs` launches Chromium and drives it over DevTools (navigate, accessibility tree, screenshot, click/type/focus, key, scroll, fill). The earlier HTTP-fetch simulation remains only as `BrowserEngine::TestDouble` for in-process tests, and the `sandboxd` binary refuses to use it unless `ORCINUS_BROWSER_TEST_DOUBLE=1`.
- [x] T008 Browser tools with risk classes in the agent loop
- [x] T009 Resolve FR-013 (vision) with owner
- **Gate B**: a bot completes a browsing task in the shipped server.

## Phase C — Watch and take over (US2, US3)
- [x] T010 Tests: input only from lease holder, pause on take-control, disconnect and expiry
- [x] T011 Screencast frames, input forwarding, computer panel screen; no frame storage
  - _Status (2026-12-09 audit):_ Real. Frames are `Page.captureScreenshot` of a 1280×800 viewport, held in memory only. Measured live: input-to-screen p50 ≈ 105 ms, p95 ≈ 135 ms (budget 300 ms). The web panel's canvas-to-viewport coordinate scaling is not verified against a real browser.
- [x] T012 `ask_human` help request as a durable run state
- [x] T013 Audit events
- **Gate C**: SC-003, SC-004.

## Phase D — Profile, files, logins (US5–US7)
- [x] T014 Per-bot encrypted profile; clear and delete; erasure test
  - _Status (2026-12-09 audit):_ Real format. The profile is now a recursive archive of the real profile tree (`profile_archive.rs`; caches and lock files skipped, path-confined on restore, browser shut down cleanly first). **Limit: 3 MiB** of file data, because it travels in one channel frame; a larger profile is refused with an error. Seal/restore of a real profile is verified live; cookie persistence across computers is not.
- [x] T015 File upload, download and chat attachment with limits and path safety
- [x] T016 Vault fill into the live page; leak canaries
  - _Status (2026-12-09 audit):_ Real fill: `Input.insertText` into the validated node, with the origin re-read from the browser's own navigation history. Verified live against a public form: a fill bound to another origin is refused, a bound fill is typed. Live verification also found and fixed a leak: Chromium exposes a field's typed value as `StaticText` children, which reached the snapshot; they are now dropped (unit-tested).
- **Gate D**: SC-005.

## Phase E — Exit
- [x] T017 Scripted 20-task suite (SC-001)
  - _Status (2026-12-09 audit):_ The 20-task suite (SC-001) runs against `TestDouble` on a local site, so it measures the tool plumbing, not browsing. SC-001 on real pages is **not measured**; the live tests are two smoke scenarios, not 20 tasks.
- [ ] T018 Walk-through in a real browser against `server-local` (SC-006); update `docs/running-the-server.md`
  - _Status (2026-12-09):_ **Partly done.** Done: `server-local` now defaults to browser mode with the 013 image (`ORCINUS_SANDBOX_BROWSER`), egress rules load fail-closed, and the full chain (container, tunnel, Chromium, stream, input, fill, seal) is exercised live through `ContainerDriver` (`browser_live_013`). **Not done:** a person driving `server-local` through the web Live View with a model-driven bot (needs an LLM key and a sign-in page), and the web canvas scaling check.
- [x] T019 Failure injection: browser crash, guest kill, proxy loss
- [x] T020 Threat model `docs/threat-models/013-bot-computer.md`
- [ ] T021 Coverage and mutation thresholds

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [x] T022 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: host-guest frames, CDP messages, accessibility trees, proxy request lines, download file names. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
- [x] T023 Migration tests (`tests/contract/migrations_013.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [x] T024 Benchmarks (`criterion`/k6) for: page snapshot time, input-to-screen latency, memory per bot computer; baselines stored, CI fails on >20% regression
- [x] T025 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T026 Nightly jobs (owners and notification route named in CI config): egress escape suite; 8-hour browsing soak with 4 computers; crash and restart loop. Gate requires 3 consecutive clean nights
- [ ] T027 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
- [x] T028 Secret/PII leak canaries (saved-login values, site cookies, typed take-control input) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [x] T029 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T030 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
- [x] T031 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [ ] T032 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
**Gate Z (feature exit, tests)**: T022–T032 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: real-site compatibility study; full desktop apps (see 011).

## Traceability
FR-001 T001, T002 · FR-002 T006, T007 · FR-003 T006, T008 · FR-004 T006, T008 · FR-005 T010, T011 · FR-006 T012 · FR-007 T003, T004 · FR-008 T014 · FR-009 T011 · FR-010 T015 · FR-011 T005 · FR-012 T013 · FR-013 T009 · FR-014 T003, T006, T010, T016 · SC-001 T017 · SC-002 T003 · SC-003 T011 · SC-004 T010 · SC-005 T016 · SC-006 T018
