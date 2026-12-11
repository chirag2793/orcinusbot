# Implementation Plan: Extra Surfaces (GPU, Native Guests, Local-PC, Chrome Extension)

**Branch**: `011-extra-surfaces` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 007, 008
Research, contracts, quickstart, test strategy: §3–§6. These are the first cut candidates (README "If we need to cut").

## Summary
High-blast-radius or high-support-cost surfaces, each opt-in and lockable: GPU pools, Windows/macOS guest desktops, local-PC mode, and a Chrome-extension driver.

## Technical Context
**Deps**: NVIDIA Container Toolkit, Kata/QEMU VFIO (hosts), `windows` crate (UI Automation), `objc2` Accessibility bindings, WebExtension MV3, native messaging host binary. **Perf**: GPU job placement ≤ 5 s; extension action round trip ≤ 300 ms.

## Constitution Check
I Pass (extension never reads cookies; local-PC no secrets to model). II Pass (all actions ask). III Pass (GPU only on dedicated non-multi-tenant hosts; Firecracker never). IV Pass. V Pass (least privilege extension permissions). VI Pass. VII Pass. VIII Pass. IX Pass (signed images, extension store review + pinned ID). X Pass. **Note**: local-PC and extension intentionally bypass VM isolation — mitigated by consent, scope and per-action approval (documented residual risk).

## Project Structure
```text
crates/uggla-sandbox/        # gpu.rs (GpuDevice, GpuClass, placement), drivers/hyperv_windows.rs, drivers/vz_macos.rs
crates/uggla-guest-windows/  # sandboxd-windows (UIA, Win32 input, screenshot)
crates/uggla-guest-macos/    # sandboxd-macos (Accessibility, CGEvent)
crates/uggla-localpc/        # roots.rs (canonicalise), fs.rs (confined ops), consent.rs, revoke.rs
crates/uggla-extdriver/      # native_host.rs, protocol.rs, pairing.rs
apps/chrome-extension/         # manifest.json (MV3), background.ts, content.ts, pairing UI
images/{windows,macos}/        # build + sign scripts
```

## 3. Research Decisions
- **R1 GPU classes**: `GpuClass{None, HostStt, GuestNvidia, GuestVfio}`; scheduler placement table: `GuestNvidia` → dedicated pool with container driver on non-multi-tenant host; `GuestVfio` → Kata/QEMU pool; **Firecracker never** (type-level: Firecracker driver's capability set excludes `Gpu`). Host-side GPU used by STT/local models stays outside guests.
- **R2 Windows guest**: Hyper-V/QEMU image, licensing documented (user supplies licence/ISO; we never redistribute Windows); agent exposes the 001 sandboxd protocol using UI Automation tree as snapshot with refs; test against conformance suite subset (no CDP; browser inside guest via its own CDP).
- **R3 macOS guest**: Apple Silicon only via Virtualization.framework; Apple EULA allows ≤ 2 VMs on Apple hardware; agent via Accessibility API + CGEvent; refuse on non-Apple hardware (detect at install).
- **R4 Local-PC**: explicit enable per root; roots stored canonicalised; every op re-canonicalises and rejects symlink/`..`/junction escapes (use `openat`-style handle-relative APIs: Linux `openat2(RESOLVE_BENEATH)`, Windows reparse-point checks, macOS `O_NOFOLLOW_ANY`); each action → approval (not "always" for delete/overwrite); kill-switch revokes in-flight ops.
- **R5 Extension**: MV3; minimal permissions (`activeTab`, `scripting`, `nativeMessaging`; host permissions requested per-origin at runtime); pairing code shown in desktop app; native messaging host verifies the extension ID; no `cookies`, no `webRequest` body access; actions operate on user-chosen tab only; instant revoke removes pairing and disconnects.
- **R6 Policy lock**: all four surfaces check `EnterprisePolicyLock` at: UI toggle, API, driver start, extension handshake (server-pushed lock reaches host agent).
- **R7 Cut order**: recorded here: guest desktops and GPU first, then extension/local-PC (README order).

## 4. Contracts
`SandboxDriver::capabilities()->{gpu: bool,…}`; `Scheduler::place(job{gpu_class})->HostId|Refusal`; local-PC API `grant_root(path)`, `revoke_root`, ops via tool `fs.*` with approvals; extension native-messaging JSON protocol v1 (`hello`, `act`, `result`, `revoke`).

## 5. Quickstart
`cargo test -p uggla-localpc` (fuzz corpus); load unpacked extension in Chrome dev, pair via desktop dev build; GPU placement tests with mock hosts: `cargo test -p uggla-sandbox gpu`.

## 6. Test Strategy (delta)
Path-escape fuzzing (symlinks, junctions, `..`, case folding, Unicode normalisation, TOCTOU races); extension permission audit and pairing/revoke tests; GPU placement property tests; guest conformance suites; policy-lock enforcement tests across all four surfaces.

## Complexity Tracking
Five crates/apps are inherent; every one is independently deferrable (R7).

## 7. Threat Model & Residual Risks
- **Threat Model**: [../../docs/threat-models/011-extra-surfaces.md](../../docs/threat-models/011-extra-surfaces.md)
- **Research Decisions Confirmed**: R1–R7 confirmed by `@chirag2793` on 2026-12-10.
- **Residual Risks**:
  - Local-PC and Chrome extension intentionally bypass VM isolation; mitigated by default-off opt-in, canonical root / active-tab scoping, per-action approvals (no always-allow for delete/overwrite), instant revoke ≤ 1 s, and `EnterprisePolicyLock`. Owner: `@chirag2793`, Review Date: `2027-03-01`.
  - GPU side-channel and device-reset review, Chrome Web Store review, and Apple/Windows legal review are tracked as deferred post-exit gates (T031). Owner: `@chirag2793`, Review Date: `2027-03-01`.
