# Implementation Plan: Desktop App, Installers & Voice

**Branch**: `006-desktop-installers-voice` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 002, 003, 012 (UI content)
Research, contracts, quickstart, test strategy: §3–§6.

## Summary
Ship the self-host product: a Tauri 2 shell with the Rust server embedded, signed/notarized installers for three OSes, a secure updater, per-OS sandbox drivers using one bundled Linux guest image, local-first voice dictation, password-manager import, the hosted-brain redactor and policy-lock enforcement.

## Technical Context
**Deps**: `tauri` 2, `tauri-plugin-updater`, `tauri-plugin-global-shortcut`, `whisper-rs`, `cpal`, `rubato`, `ort` (Silero VAD), `objc2-virtualization` (or Swift helper), `cargo-dist`, NSIS/WiX, `create-dmg`, `cargo-deb`. **Perf**: install→working bot < 15 min (SC-001); STT real-time factor ≤ 0.5 on reference laptops with base.en.

## Constitution Check
I Pass (imports by reference; no value logging). II Pass. III Pass with documented weaker WSL2 isolation (user-facing label). IV Pass (drivers behind trait). V Pass (loopback token / UDS). VI Pass (SQLCipher, TLS 1.3 to hosted). VII Pass (audio in memory; cloud STT off). VIII Pass. IX Pass (signing, notarization, signed manifests, pinned model hashes). X Pass.

## Project Structure
```text
apps/desktop/src-tauri/      # main.rs (embed server), ipc.rs, updater.rs, hotkeys.rs, tray.rs, policy_lock.rs
crates/orcinus-sandbox/      # drivers/{vz.rs, wsl2.rs, hyperv.rs, whpx_qemu.rs, detect_docker.rs}
crates/orcinus-stt/          # engine.rs (SttEngine), whisper.rs, vad.rs, models.rs (pinned hashes), capture.rs
crates/orcinus-import/       # onepassword.rs (op), bitwarden.rs (bw), reference_mode.rs
crates/orcinus-redactor/     # classes.rs, redact.rs, local_switch.rs
images/guest/                # Dockerfile/rootfs build, kernel+disk build, sign.sh
.github/workflows/release.yml  # + per-OS bundle, sign, notarize, attest
```

## 3. Research Decisions
- **R1 IPC**: Unix domain socket (Linux/macOS, 0600 in app dir) and named pipe with ACL (Windows); loopback fallback only with random per-launch token + Origin/Host checks; Tauri commands never expose secrets.
- **R2 Signing**: Windows — Authenticode via cloud HSM/EV certificate (decide vendor); macOS — Developer ID + notarytool + stapling, hardened runtime, virtualization entitlement; Linux — signed apt repo (reprepro/aptly) + detached signatures for tarball. Stable channel requires all signatures; CI refuses otherwise.
- **R3 Updater**: Tauri updater with minisign-style signed manifest; manifest has monotonic `version` + `pub_date`; client rejects lower versions and manifests older than the last seen; staged rollout flag; automatic rollback via kept previous bundle if first-launch health check fails.
- **R4 Guest image pipeline**: one Linux build in CI → OCI image, WSL2 rootfs tarball, kernel+raw disk; each signed (cosign/minisign) with digest in a signed catalog; app downloads from CDN, verifies hash + signature, caches; side-load path for offline.
- **R5 macOS driver**: Virtualization.framework via Swift helper process (simplest entitlement/signing story) speaking the host-agent protocol; fallback `objc2-virtualization` if helper proves heavy. Needs signing with `com.apple.security.virtualization`.
- **R6 Windows driver**: dedicated WSL2 distro imported via `wsl --import` with hardened `wsl.conf` (no automount of host drives, interop disabled, no systemd units from user); Hyper-V/WHPX as options behind detection; Windows Home supported with WSL2 default.
- **R7 STT**: whisper-rs default (base.en) with GPU backends where available; Silero VAD via `ort`; models downloaded from pinned URLs with SHA-256; audio only in memory; transcript → chat box via event, never auto-send; mobile uses platform dictation (011).
- **R8 Hotkeys**: `global-shortcut` on Win/macOS/X11; Wayland → compositor-shortcut instructions + DBus `GlobalShortcuts` portal where available.
- **R9 Import**: spawn `op`/`bw` as subprocesses, minimal env, JSON output parsed into vault entries or *references* (fetch-on-use, user unlocks); never link `bw` code (GPL); scrub subprocess stderr.
- **R10 Redactor**: classes (names, emails, phones, ids, secrets, paths) configurable; runs before hosted-LLM egress; "local model switch" routes to a local OpenAI-compatible endpoint; works with 003 tokenization (reuse detectors).
- **R11 Policy lock**: signed lock document pulled from control plane; stored with last-good copy; enforcement in UI, API and driver layers; offline behaviour: keep last-good, expire after configurable grace.

## 4. Contracts
Host-agent protocol (guest lifecycle, image catalog, health); `SttEngine{start, push(pcm), finish -> transcript}`; update manifest JSON schema; policy-lock document schema + signature; IPC command list for Tauri (no secret-bearing commands).

## 5. Quickstart
`cargo tauri dev -p desktop`; `scripts/build-guest-image.sh`; sign dry-run with test certs: `cargo dist build --installers all`; run clean-VM matrix via `scripts/vm-matrix.sh` (Vagrant/Tart/Hyper-V images).

## 6. Test Strategy (delta)
Installer matrix on fresh Windows 11 / macOS / Ubuntu VMs; signature verification tests; updater tamper/rollback/replay tests; image tamper tests; driver conformance suite (shared with 001 container driver); STT offline tests + WER benchmark; hotkey tests per OS; import tests with fake `op`/`bw`; policy-lock enforcement tests.

## Complexity Tracking
Two new crates (`orcinus-import`, `orcinus-redactor`) for GPL isolation and reuse; Swift helper adds a second language (R5) — justified by entitlement/signing simplicity.
