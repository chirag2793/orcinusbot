# Traceability Matrix: Desktop, Installers & Voice

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | The embedded server MUST bind UDS/named pipe where possible, else loopback with per-launch token and Origin ch | T005, T006 | `tests/006/…` (name when written) |
| FR-002 | Installers MUST be signed (Windows code-signing, macOS Developer ID + notarization, Linux signed repo/checksum | T012, T013 | `tests/006/…` (name when written) |
| FR-003 | Updater MUST use signed manifests with monotonic versions; rollback on failure. | T014 | `tests/006/…` (name when written) |
| FR-004 | Guest images MUST be signed, hash-verified and versioned independently of the app. | T008, T009 | `tests/006/…` (name when written) |
| FR-005 | Drivers MUST implement `SandboxDriver` for macOS VZ and Windows WSL2; Hyper-V/WHPX as options. | T010, T011 | `tests/006/…` (name when written) |
| FR-006 | `SttEngine` trait MUST support whisper-rs with pinned-SHA-256 model downloads; no automatic send. | T016–T018 | `tests/006/…` (name when written) |
| FR-007 | Password-manager imports MUST call external CLIs, never link GPL code, and never log values. | T019, T020 | `tests/006/…` (name when written) |
| FR-008 | Redactor MUST remove configured sensitive classes before hosted LLM egress. | T021 | `tests/006/…` (name when written) |
| FR-009 | `EnterprisePolicyLock` MUST be enforced client- and server-side. | T007, T022 | `tests/006/…` (name when written) |
| FR-010 | Constitution X: installer matrix on fresh VMs, update/rollback tests, signature-tamper tests, STT offline test | T005, T011, T014–T016, T024 | `tests/006/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | Install → working bot < 15 min on each OS (p90, 20 clean runs). | T015 | `tests/006/…` (name when written) |
| SC-002 | Tampered installer/update/image rejected 100%; rollback restores working state 100%. | T014 | `tests/006/…` (name when written) |
| SC-003 | Offline dictation works with no network on all 3 OSes; word error rate benchmark recorded. | T017 | `tests/006/…` (name when written) |
| SC-004 | Policy lock blocks all locked surfaces in 100% of attempts. | T022 | `tests/006/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T038–T048 apply cross-cutting to all rows: fuzz/property (T038), migrations (T039), performance (T040), failure injection (T041), nightly (T042), cross-platform (T043), leak canaries (T044), supply chain (T045), quality gates (T046), traceability (T047), deferred tracks (T048).
