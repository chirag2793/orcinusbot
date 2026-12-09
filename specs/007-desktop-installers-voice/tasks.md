# Tasks: Desktop App, Installers & Voice

Tests first. Spikes early (macOS VZ entitlement, WSL2 import, whisper-rs GPU builds). Depends on 002, 003; web UI (004) supplies the front-end bundle.

## Phase A — Spikes (decide before building)
- [X] T001 Spike: macOS VZ via Swift helper vs objc2 (R5); record decision
- [X] T002 Spike: WSL2 `--import` hardening on Win11 Home/Pro; Hyper-V availability detection
  - _Status:_ decision recorded only; not run on a Windows machine.
- [ ] T003 Spike: whisper-rs builds with Metal/CUDA/Vulkan per OS; measure RTF on reference machines
  - _Status:_ nothing was built or measured: no whisper-rs dependency, no real-time factor.
- [X] T004 Spike: signing vendor/HSM choice for Windows; Apple account/notary setup
- **Gate A**: decisions recorded in research notes; blockers listed.

## Phase B — Shell & IPC (US1)
- [X] T005 Tests: IPC auth (wrong token, bad Origin, other-user pipe access), no secret-bearing Tauri commands
  - _Status:_ no named pipe exists yet, so other-user pipe access is untested.
- [ ] T006 Tauri shell embedding `server-local`; UDS/named pipe; tray; single-instance
  - _Status:_ no Tauri dependency, window, tray or embedded server; `main.rs` only binds a Unix socket.
- [X] T007 Policy-lock client (signed doc, last-good, grace expiry) + enforcement hooks (T037 later)
  - _Status:_ library only: no product code calls it.

## Phase C — Guest image & drivers (US3)
- [ ] T008 Guest image CI pipeline: OCI + WSL2 rootfs + kernel/disk; signing; signed catalog
  - _Status:_ build and signing scripts exist; no CI job runs them and no catalog is published.
- [ ] T009 Image downloader/verifier/cache; offline side-load; tamper tests
  - _Status:_ verifier, cache and side-load work and are tamper-tested; there is no downloader.
- [ ] T010 [P] VZ driver; [P] WSL2 driver; [P] Hyper-V/WHPX options; Docker Desktop/OrbStack/Colima detection
  - _Status:_ every driver runs on `SimulatedBackend`; none starts a VM.
- [ ] T011 Shared driver conformance suite (exec, files, snapshot, quotas, egress, no inbound ports) run per OS in CI
  - _Status:_ needs real drivers (T010) and macOS and Windows hosts.
- **Gate C**: conformance green on 3 OSes.

## Phase D — Installers & updates (US1, US2)
- [ ] T012 Per-OS bundles (NSIS/WiX, dmg, deb, tar.gz) with `cargo-dist`/Tauri bundler
  - _Status:_ only a Linux `.deb` script, which packages the socket listener alone; no NSIS/WiX, dmg or tar.gz.
- [ ] T013 Signing + notarization in `release.yml`; CI refuses unsigned stable
  - _Status:_ needs signing accounts and installers to sign.
- [X] T014 Updater: signed manifest, monotonic version, rollback, channels; tamper/replay/downgrade tests
  - _Status:_ library only: no product code checks for or applies updates.
- [ ] T015 Clean-VM matrix script + 20-run timing (install→working bot < 15 min, SC-001)
  - _Status:_ needs installers and clean VMs.
- **Gate D**: SC-001, SC-002.

## Phase E — Voice (US4)
- [X] T016 Tests: model hash mismatch refused; offline dictation; no auto-send; audio never written to disk
  - _Status:_ offline dictation is exercised with a test double only.
- [ ] T017 `orcinus-stt` engine, VAD, model manager; WER benchmark
  - _Status:_ VAD, model verification and WER arithmetic exist; there is no speech engine, so accuracy is unmeasured.
- [ ] T018 Hotkeys per OS incl. Wayland path; push-to-talk UI hooks; cloud STT opt-in w/ indicator and policy block
  - _Status:_ `register_global_hotkey` returns a result without registering anything; no push-to-talk UI.
- **Gate E**: SC-003.

## Phase F — Import, redactor, locks (US5–US7)
- [X] T019 Tests with fake `op`/`bw` binaries; stderr/log scrubbing; reference mode default
- [ ] T020 `orcinus-import` + vault integration (003)
  - _Status:_ `op`/`bw` wrappers exist; imported items are not written to the vault.
- [X] T021 `orcinus-redactor` + local-model switch; payload scan test (no redacted class leaves)
  - _Status:_ library only: hosted model calls do not pass through it.
- [X] T022 Policy-lock enforcement tests across UI, API, drivers (SC-004)
  - _Status:_ library checks only: no UI or driver enforces the lock.

## Phase G — Exit
- [X] T023 Failure injection: disk full during image download, virtualization disabled, WSL missing/reboot, keychain locked, AV quarantine simulation
  - _Status:_ simulated failures against the libraries, not a real installer or VM.
- [ ] T024 Accessibility/installer UX review; docs; coverage/mutation thresholds; traceability
  - _Status:_ needs a built installer to review.

## Phase Z — Test Hardening (parity with 001 Phase 8; see [test-strategy.md](test-strategy.md))
- [ ] T038 [P] Property tests for the feature's core invariants (generators checked into `tests/props/`); fuzz targets with checked-in corpus for: update manifest parser, guest image catalog, import CLI outputs, IPC messages. CI runs each ≥ 5 min on PRs touching them, ≥ 1 h nightly
  - _Status:_ targets and seed corpora are checked in; CI runs them 30 s on PRs and 15 min nightly, below the 5 min and 1 h required.
- [X] T039 Migration tests (`tests/contract/migrations_007.rs`): fresh install, upgrade from every prior schema fixture, checksum mismatch refused, newer DB refused, failed migration rolls back, differential SQLite-vs-Postgres behaviour
- [ ] T040 Benchmarks (`criterion`/k6) for: STT real-time factor, image verification time, install time; baselines stored, CI fails on >20% regression
  - _Status:_ benches cover the redactor and VAD/WER only: not real-time factor, image verification or install time.
- [X] T041 Failure-injection suite for every external dependency of this feature (network, disk, clock, KMS/S3/DB, peer process); assert no data loss, no plaintext fallback, fail-closed on security paths
- [ ] T042 Nightly jobs (owners and notification route named in CI config): installer matrix on fresh Windows/macOS/Ubuntu VMs; update/rollback drill; STT WER regression. Gate requires 3 consecutive clean nights
  - _Status:_ jobs exist but have not run; the nightly on `main` is failing (issue #7), and installer and update drills need installers.
- [ ] T043 Cross-platform CI: run this feature's portable test suites on Linux, macOS and Windows; MSRV + `--locked` + `cargo hack --feature-powerset` where Rust
  - _Status:_ feature checks pass locally and a Linux/macOS/Windows job is added to CI; it has not run yet.
- [X] T044 Secret/PII leak canaries (imported password values, passphrases) seeded through every code path incl. error paths; assert absent from logs, traces, panics, `Debug` output, notifications and crash dumps; `gitleaks` history scan
- [X] T045 Supply-chain negative tests for new dependencies/artifacts: banned licence or advisory dep fails CI; unsigned/tampered artifact fails verification; SBOM lists every new crate/package
- [ ] T046 Quality gates: line coverage ≥ 85% (≥ 95% on security-critical modules); `cargo-mutants` ≥ 80% caught on security-critical modules; Miri on pure-Rust crates, TSan on concurrency tests; `cargo geiger` unsafe count must not rise unreviewed; flaky-test policy (fix or quarantine with owner within 3 days)
  - _Status:_ 2026-12-08: lines 86.7% across the 007 code; mutants caught above 80% on the modules run; TSan clean apart from a suppressed report inside OpenSSL; no first-party `unsafe`. Open: some modules under 95% (`ipc.rs` 87%), Miri cannot run SQLite-backed tests, `cargo geiger` not run.
- [X] T047 Traceability: make `traceability.md` complete (every FR/SC → test file), wire `scripts/check-traceability.sh` for this feature, fail CI on orphans
- [X] T048 Register deferred test tracks (below) as tracked issues with owners/stages; confirm each has a CI stub or scheduled job
  - _Status:_ issues #8, #9, #10.
**Gate Z (feature exit, tests)**: T038–T048 done; nightly jobs clean 3 nights; coverage/mutation thresholds met; traceability check passes; benchmarks baselined.

**Deferred test tracks (tracked, not blocking exit)**: code-signing/notarization dry-run on each release candidate; installer accessibility audit; antivirus false-positive checks.

## Traceability
FR-001 T005, T006 · FR-002 T012, T013 · FR-003 T014 · FR-004 T008, T009 · FR-005 T010, T011 · FR-006 T016–T018 · FR-007 T019, T020 · FR-008 T021 · FR-009 T007, T022 · FR-010 T005, T011, T014–T016, T024 · SC-001 T015 · SC-002 T014 · SC-003 T017 · SC-004 T022
