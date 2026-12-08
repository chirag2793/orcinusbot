# Traceability Matrix: Desktop Shell, Installers, OS Sandbox Drivers, Voice, Importer & Redactor

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and a concrete test/policy file.

## Functional requirements

A row naming a file shows where a requirement is partly exercised, not that it is met. FR-001, FR-002, FR-005, FR-006, SC-001 and SC-003 are **not met**; see [README.md](README.md).

| Req | Summary | Tasks | Test / policy location |
| --- | --- | --- | --- |
| FR-001 | The embedded server MUST bind UDS/named pipe where possible, else loopback with per-launch token and Origin checks. | T005, T006 | `apps/desktop/src-tauri/tests/desktop_contract.rs`, `apps/desktop/src-tauri/src/ipc.rs` |
| FR-002 | Installers MUST be signed (Windows code-signing, macOS Developer ID + notarization, Linux signed repo/checksums); unsigned builds MUST NOT reach the stable channel. | T012, T013, T015 | `apps/desktop/src-tauri/src/codesign.rs`, `scripts/codesign-windows.sh`, `scripts/package-linux-deb.sh`, `.github/workflows/release.yml`, `tests/integration/desktop_policy_lock_007.rs` |
| FR-003 | Updater MUST use signed manifests with monotonic versions; rollback on failure. | T014 | `apps/desktop/src-tauri/tests/desktop_contract.rs`, `apps/desktop/src-tauri/src/updater.rs`, `tests/security/failure_injection_007.rs` |
| FR-004 | Guest images MUST be signed, hash-verified and versioned independently of the app. | T008, T009 | `crates/orcinus-sandbox/tests/drivers_007_contract.rs`, `crates/orcinus-sandbox/src/guest_catalog.rs`, `images/guest/sign.sh` |
| FR-005 | Drivers MUST implement `SandboxDriver` for macOS VZ and Windows WSL2; Hyper-V/WHPX as options. | T010, T011 | `crates/orcinus-sandbox/tests/drivers_007_contract.rs`, `crates/orcinus-sandbox/src/drivers/vz.rs`, `crates/orcinus-sandbox/src/drivers/wsl2.rs`, `crates/orcinus-sandbox/src/drivers/hyperv.rs`, `crates/orcinus-sandbox/src/drivers/whpx_qemu.rs`, `crates/orcinus-sandbox/src/drivers/detect_docker.rs` |
| FR-006 | `SttEngine` trait MUST support whisper-rs with pinned-SHA-256 model downloads; no automatic send. | T016, T017, T018 | `crates/orcinus-stt/tests/stt_contract.rs`, `crates/orcinus-stt/src/models.rs`, `crates/orcinus-stt/src/capture.rs`, `crates/orcinus-stt/src/engine.rs` |
| FR-007 | Password-manager imports MUST call external CLIs, never link GPL code, and never log values. | T019 | `crates/orcinus-import/tests/import_contract.rs`, `crates/orcinus-import/src/onepassword.rs`, `crates/orcinus-import/src/bitwarden.rs`, `tests/security/leak_canaries_007.rs` |
| FR-008 | Redactor MUST remove configured sensitive classes before hosted LLM egress. | T020, T021 | `crates/orcinus-redactor/tests/redactor_contract.rs`, `crates/orcinus-redactor/src/redact.rs`, `crates/orcinus-redactor/src/local_switch.rs` |
| FR-009 | `EnterprisePolicyLock` MUST be enforced client- and server-side. | T007, T022 | `apps/desktop/src-tauri/tests/desktop_contract.rs`, `apps/desktop/src-tauri/src/policy_lock.rs`, `tests/integration/desktop_policy_lock_007.rs` |
| FR-010 | Constitution X: installer matrix on fresh VMs, update/rollback tests, signature-tamper tests, STT offline tests. | T015, T023, T024 | `scripts/vm-matrix.sh`, `tests/security/failure_injection_007.rs`, `tests/props/desktop_007.rs`, `crates/orcinus-stt/tests/stt_contract.rs` |

## Success criteria

| Req | Summary | Tasks | Test / policy location |
| --- | --- | --- | --- |
| SC-001 | Install → working bot < 15 min on each OS (p90, 20 clean runs). | T015 | `scripts/vm-matrix.sh`, `.github/workflows/release.yml`, `specs/007-desktop-installers-voice/README.md` |
| SC-002 | Tampered installer/update/image rejected 100%; rollback restores working state 100%. | T009, T013, T014 | `apps/desktop/src-tauri/tests/desktop_contract.rs`, `crates/orcinus-sandbox/tests/drivers_007_contract.rs`, `tests/security/failure_injection_007.rs`, `tests/integration/desktop_policy_lock_007.rs` |
| SC-003 | Offline dictation works with no network on all 3 OSes; word error rate benchmark recorded. | T017, T018 | `crates/orcinus-stt/tests/stt_contract.rs`, `crates/orcinus-stt/src/wer.rs`, `crates/orcinus-agent/benches/desktop_007_bench.rs` |
| SC-004 | Policy lock blocks all locked surfaces in 100% of attempts. | T007, T022 | `apps/desktop/src-tauri/tests/desktop_contract.rs`, `tests/integration/desktop_policy_lock_007.rs` |

## Added by Phase Z (test hardening)
Tasks T038–T048 apply cross-cutting across all rows: checked-in cargo-fuzz targets (`apps/desktop/fuzz/Cargo.toml`, `tests/security/fuzz_007.rs`), Migration 007 + PG/SQLite contract (`tests/contract/migrations_007.rs`), Criterion bench (`crates/orcinus-agent/benches/desktop_007_bench.rs`, `tests/bench/baselines.json`), failure injection (`tests/security/failure_injection_007.rs`), nightly & cross-platform CI (`.github/workflows/nightly.yml`, `.github/workflows/ci.yml`), leak canaries (`tests/security/leak_canaries_007.rs`), supply chain (`tests/supplychain/desktop_007_gates.rs`), quality & mutation gates (`.github/workflows/nightly.yml`), traceability (`scripts/check-traceability.sh`), deferred tracks (`deferred-007-tracks` in `.github/workflows/nightly.yml`, `specs/007-desktop-installers-voice/README.md`).
