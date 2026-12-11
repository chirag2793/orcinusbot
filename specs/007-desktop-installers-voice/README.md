# 007 — Desktop Shell, Installers, OS Sandbox Drivers, Voice, Importer & Redactor (`007-desktop-installers-voice`)

Status: **libraries and a database migration only. There is no desktop app, installer, VM driver or speech engine yet.** Nothing in the running product calls these crates. Per-task status is in [tasks.md](tasks.md).

## What does not exist yet

- **Desktop app**: `apps/desktop/src-tauri` has no Tauri dependency, window or embedded server. `tauri.conf.json` points at a `../dist` that is not built and has no updater section: the updater key and endpoint are added when real signing keys and a release host exist (the earlier placeholder key was removed so it cannot ship by mistake). The Linux beta ships the headless server and web app instead (`uggla` `.deb` and tarball).
- **Sandbox drivers**: VZ, WSL2, Hyper-V and WHPX run on `SimulatedBackend`.
- **Speech-to-text**: no Whisper engine. `ScriptedSttEngine` is a test double, so word error rate and real-time factor are unmeasured (SC-003 is not met).
- **Installers and signing**: the `desktop-installers` release job builds no NSIS/MSI/dmg and uploads nothing; it runs only on a manual dispatch. SC-001 is not met for Windows and macOS. Linux ships as the signed `uggla` `.deb` and tarball from the `linux-packages` release job.
- **Wiring**: redactor, importer, policy lock and updater are not connected to the server or UI.
- **Windows named pipe**: the access list is validated, then binding returns "not implemented".

## Implemented Components

- **Migration 007 (`007_desktop.sql` / `crates/uggla-store/` / `uggla-store-pg` / `uggla-store-sqlite`)**: Added schema version `6` (`guest_images`, `app_settings`, `policy_lock_state`, `stt_models`, `import_sessions`, `update_state`) with forced PG tenant RLS on `app_settings`, `policy_lock_state`, and `import_sessions`, immutable fixtures (`tests/fixtures/schema/v007_{pg,sqlite}.sql`), `DesktopRepo`, and SQLite/Postgres contract suite (`tests/contract/migrations_007.rs`).
- **Desktop Shell (`apps/desktop/src-tauri/` — crate `uggla-desktop`)**:
  - Tauri 2 config & capabilities files, not yet used by a build (`tauri.conf.json`, `capabilities/default.json`).
  - Authenticated IPC guard (`src/ipc.rs`): `0o600` UDS listener, Windows Named Pipe owner-only SDDL validator, constant-time bearer token check, `Origin`/`Host` allowlisting, and explicit block on secret-bearing commands.
  - Signed `EnterprisePolicyLock` client (`src/policy_lock.rs`): Ed25519 verification, SQLite/PG persistence (`policy_lock_state`), microsecond-normalized timestamp signing, and fail-closed grace-window expiry.
  - Signed Anti-Rollback Updater & Codesign Gate (`src/updater.rs`, `src/codesign.rs`): Ed25519 manifest verification, SemVer + `pub_date` monotonic checks, SHA-256 payload digest check, `stable`/`beta` channel separation, automatic boot-failure rollback to `previous_bundle_path`, and fail-closed `stable` signing enforcement.
  - Global Hotkey Router & Tray (`src/hotkeys.rs`, `src/tray.rs`): Wayland portal/manual-fallback instructions and tray status transitions.
- **Guest Image Verifier & OS Drivers (`crates/uggla-sandbox/`, `images/guest/`)**:
  - Guest build & signing pipeline scripts (`images/guest/{Dockerfile,wsl.conf,uggla-vz-helper.entitlements,build-rootfs.sh,build-vm-disk.sh,sign.sh}`).
  - Ed25519 catalog & SHA-256 artifact verifier + offline side-loader (`crates/uggla-sandbox/src/guest_catalog.rs`).
  - `SandboxDriver` adapters (`crates/uggla-sandbox/src/drivers/{vz,wsl2,hyperv,whpx_qemu,detect_docker}.rs`) sharing `ManagedDriverCore`, hardened `wsl.conf` validation + `WSL2_WEAKER_ISOLATION_LABEL`, and read-only Docker/OrbStack/Colima detection.
- **Offline Speech-to-Text (`crates/uggla-stt/`)**: `SttEngine` trait, `ScriptedSttEngine` test double, RMS energy VAD (`vad.rs`), `ZeroizeOnDrop` in-memory `PcmCaptureBuffer` (no audio disk writes), SHA-256 pinned `ModelCatalog`, draft-only `DraftTranscriptEvent` (`auto_send == false`), `EnterprisePolicyLock::disable_cloud_stt` enforcement, and WER helper.
- **Password-Manager CLI Importer (`crates/uggla-import/`)**: External CLI subprocess wrappers (`op` / `bw`) with `env_clear()`, stderr secret scrubbing (`scrub_cli_stderr`), default `ImportMode::Reference`, zero GPL linkage, and counts-only `import_sessions` auditability.
- **Privacy Redactor (`crates/uggla-redactor/`)**: Pre-hosted-LLM scrubbing across Names, Emails, Phones, IDs/SSNs/Cards/IBANs, Secrets, and File Paths (reusing `uggla_tools::tokenize`), plus loopback-verified local OpenAI-compatible model switching (`switch_to_local_model`).
- **Hardening, Bench & CI (`tests/`, `apps/desktop/fuzz/`, `.github/workflows/`)**: Checked-in `cargo-fuzz` targets (`apps/desktop/fuzz/`), `fuzz_007`, `failure_injection_007`, `leak_canaries_007`, `desktop_007` property suite, `desktop_007_gates` supply-chain test, `desktop_policy_lock_007` integration test, Criterion `desktop_007_bench` baselines (`tests/bench/baselines.json`), traceability (`scripts/check-traceability.sh`), and CI/nightly/release workflow jobs.

## Open work

| Needs | Tasks |
| --- | --- |
| More code, doable on Linux | T006, T008, T009, T018, T020, T040 |
| A speech engine and reference hardware | T003, T017 |
| Real drivers, macOS and Windows machines | T010, T011 |
| Signing accounts, installers, clean VMs | T012, T013, T015, T024 |
| CI runs after merge | T038, T042, T043 |
| Remaining quality gates | T046 |

Deferred test tracks are issues #8, #9 and #10.
