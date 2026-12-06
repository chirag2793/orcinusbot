# Feature Specification: Desktop App, Installers & Voice

**Feature Branch**: `006-desktop-installers-voice` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 002, 003 (and 012 web UI for the shell content) | **README stage**: S4
**Input**: Tauri 2 shell with embedded server and UDS/named-pipe IPC; signed/notarized .exe/.dmg/.deb/.tar.gz; Tauri updater with signed manifests, channels, downgrade/replay protection, independently versioned signed guest images; macOS Virtualization.framework and Windows WSL2 drivers (Hyper-V/WHPX optional) with bundled Linux guest image pipeline; voice dictation; 1Password/Bitwarden import; hosted-brain redactor; EnterprisePolicyLock enforcement.

## User Scenarios & Testing *(mandatory)*

### US1 - Install and get a working bot in under 15 minutes (P1)
**Independent Test**: Clean Windows 11, macOS and Ubuntu VMs.
**Acceptance**:
1. **Given** a signed installer, **When** installed, **Then** OS trust prompts show a verified publisher (notarized on macOS).
2. **Given** first run, **Then** the guest image downloads, verifies by hash and signature, boots, and a bot completes a task.
3. **Given** offline install, **Then** a side-loaded image works.

### US2 - Safe updates (P1)
**Acceptance**: update verifies signed manifest; downgrade and replay are refused; failed update rolls back; guest image updates independently; stable and beta channels.

### US3 - Default isolation per OS (P1)
**Acceptance**: macOS uses a bundled Virtualization.framework VM; Windows uses a dedicated hardened WSL2 distro (honestly labelled weaker isolation); Linux uses rootless Podman/Docker; Hyper-V/WHPX optional; Docker Desktop/OrbStack/Colima detected, never bundled.

### US4 - Voice dictation (P2)
**Acceptance**: hold-to-talk and global hotkeys on all 3 OSes (Wayland compositor-shortcut fallback); local whisper-rs with VAD works offline; transcript lands in the chat box and is never auto-sent; cloud STT is off by default, visibly indicated, and blockable by policy lock; audio stays in memory.

### US5 - Import passwords without copying them (P2)
**Acceptance**: 1Password (`op`) and Bitwarden (`bw`, GPL — external process only) import, preferring reference mode.

### US6 - Hosted brain, local data (P2)
**Acceptance**: redactor keeps local data out of hosted LLM context; user can switch to a local model.

### US7 - Enterprise policy lock (P3)
**Acceptance**: a pushed lock disables Local-PC, Chrome extension, unverified marketplace and cloud STT in the UI and backend.

### Edge Cases
No virtualization support/BIOS disabled; WSL2 not installed (reboot); disk full during image download; corrupted update; clock skew breaking signature validity; Wayland without portal; antivirus quarantining binaries; multiple user accounts on one machine.

## Requirements *(mandatory)*
- **FR-001**: The embedded server MUST bind UDS/named pipe where possible, else loopback with per-launch token and Origin checks.
- **FR-002**: Installers MUST be signed (Windows code-signing, macOS Developer ID + notarization, Linux signed repo/checksums); unsigned builds MUST NOT reach the stable channel.
- **FR-003**: Updater MUST use signed manifests with monotonic versions; rollback on failure.
- **FR-004**: Guest images MUST be signed, hash-verified and versioned independently of the app.
- **FR-005**: Drivers MUST implement `SandboxDriver` for macOS VZ and Windows WSL2; Hyper-V/WHPX as options.
- **FR-006**: `SttEngine` trait MUST support whisper-rs with pinned-SHA-256 model downloads; no automatic send.
- **FR-007**: Password-manager imports MUST call external CLIs, never link GPL code, and never log values.
- **FR-008**: Redactor MUST remove configured sensitive classes before hosted LLM egress.
- **FR-009**: `EnterprisePolicyLock` MUST be enforced client- and server-side.
- **FR-010**: Constitution X: installer matrix on fresh VMs, update/rollback tests, signature-tamper tests, STT offline tests.

### Key Entities
Installer, UpdateManifest, GuestImage, HostDriver, SttModel, ImportSession, PolicyLock.

## Success Criteria
- **SC-001**: Install → working bot < 15 min on each OS (p90, 20 clean runs).
- **SC-002**: Tampered installer/update/image rejected 100%; rollback restores working state 100%.
- **SC-003**: Offline dictation works with no network on all 3 OSes; word error rate benchmark recorded.
- **SC-004**: Policy lock blocks all locked surfaces in 100% of attempts.

## Assumptions
- Signing certificates and Apple/Microsoft developer accounts exist (launch gate).
- First-run image is ~0.8–1.5 GB.
