# Implementation Plan: Desktop App, Installers & Voice

**Branch**: `007-desktop-installers-voice` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 002, 003, 004 (UI content)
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
- **R2 Signing [decided 2026-12-08]**: Windows — Authenticode via Azure Trusted Signing (pluggable cloud HSM `CodesignProvider` interface supporting test-cert dry runs locally); macOS — Developer ID + `notarytool` + stapling, hardened runtime, `com.apple.security.virtualization` entitlement; Linux — signed apt repo (`dpkg-sig`/`reprepro`) + detached checksum signatures for tarball. Stable channel requires all signatures; CI refuses otherwise.
- **R3 Updater**: Tauri updater with minisign-style signed manifest; manifest has monotonic `version` + `pub_date`; client rejects lower versions and manifests older than the last seen; staged rollout flag; automatic rollback via kept previous bundle if first-launch health check fails.
- **R4 Guest image pipeline**: one Linux build in CI → OCI image, WSL2 rootfs tarball, kernel+raw disk; each signed (cosign/minisign) with digest in a signed catalog; app downloads from CDN, verifies hash + signature, caches; side-load path for offline.
- **R5 macOS driver**: Virtualization.framework via Swift helper process (simplest entitlement/signing story) speaking the host-agent protocol; fallback `objc2-virtualization` if helper proves heavy. Needs signing with `com.apple.security.virtualization`.
- **R6 Windows driver**: dedicated WSL2 distro imported via `wsl --import` with hardened `wsl.conf` (no automount of host drives, interop disabled, no systemd units from user); Hyper-V/WHPX as options behind detection; Windows Home supported with WSL2 default.
- **R7 STT**: whisper-rs default (base.en) with GPU backends where available; Silero VAD via `ort`; models downloaded from pinned URLs with SHA-256; audio only in memory; transcript → chat box via event, never auto-send; mobile uses platform dictation (012).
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
Two new crates (`orcinus-import`, `orcinus-redactor`) for GPL isolation and reuse, plus `orcinus-stt` (`native-whisper` is a placeholder feature so pure-Rust workspace & headless Linux builds succeed without `libasound2-dev`/`libclang-dev` installed globally); Swift helper (`T001` resolved: Swift helper speaking the host-agent protocol over `objc2` FFI for clean `codesign` virtualization entitlement isolation).

## Phase A Spike Resolutions (`T001`–`T004`, resolved 2026-12-08)

_These are design choices made on paper. Nothing was built or measured on macOS, Windows or audio hardware: T003 is still open, `native-whisper` is an empty feature, and there is no `whisper-rs`, `cpal` or `ort` dependency._

- **T001 (macOS VZ)**: Selected a standalone Swift `orcinus-vz-helper` process (`R5`) speaking the host-agent CBOR protocol rather than inline `objc2-virtualization` bindings, isolating `com.apple.security.virtualization` entitlements to the small signed helper binary (`crates/orcinus-sandbox/src/drivers/vz.rs`).
- **T002 (Windows WSL2/Hyper-V)**: Selected `wsl --import` of a dedicated hardened `orcinus-guest` distro with `wsl.conf` disabling `/mnt` drive automount (`automount.enabled = false`) and Win32 interop (`interop.enabled = false`), exposing `IsolationKind::Wsl2SharedKernel` with explicit UI weaker-isolation metadata and Hyper-V/WHPX upgrade detection (`crates/orcinus-sandbox/src/drivers/wsl2.rs`, `hyperv.rs`, `whpx_qemu.rs`).
- **T003 (STT GPU/CPU matrix)**: Defined `SttEngine` trait + pure-Rust frame/energy VAD + pinned SHA-256 `ModelCatalog` (`base.en`), feature-gating `whisper-rs`/`cpal`/`ort` native C++ bindings behind `--features native-whisper` so portable crates & headless CI verify cleanly without audio hardware (`crates/orcinus-stt/`).
- **T004 (Signing vendor)**: Selected Azure Trusted Signing (cloud HSM Authenticode) behind a pluggable CI/dry-run signing abstraction in `.github/workflows/release.yml`, failing closed if `stable` release tags lack live signing credentials while supporting self-signed test certs in dry-run tests.

## Residual Risks & Threat Model (`CHK007`, `CHK008`)
Full STRIDE analysis and trust boundaries live in [docs/threat-models/007-desktop-installers-voice.md](../../docs/threat-models/007-desktop-installers-voice.md).

| ID | Residual Risk | Mitigation Summary | Owner | Review Date |
| --- | --- | --- | --- | --- |
| RR-007-01 | WSL2 shares host kernel across distros | Hardened `wsl.conf` (`automount=false`, `interop=false`) + UI label + Hyper-V/WHPX options | `@chirag2793` | 2027-03-01 |
| RR-007-02 | Live notarization/EV certs require external accounts | `release.yml` fails closed on `stable` without signing secrets; dry-run verified (`T048`) | `@chirag2793` | 2027-03-01 |
| RR-007-03 | Wayland without `GlobalShortcuts` DBus portal | Returns explicit compositor shortcut setup instructions (`R8`) | `@chirag2793` | 2027-03-01 |
| RR-007-04 | Upstream `op` / `bw` CLI output format drift | Strict JSON parser, `env_clear()`, stderr scrubbing, fake CLI fuzz/unit suite | `@chirag2793` | 2027-03-01 |
| RR-007-05 | Free-form PII/path edge cases before hosted LLM | Multi-class redactor + `003` tokenizer + one-click `local_switch` local LLM route | `@chirag2793` | 2027-03-01 |
