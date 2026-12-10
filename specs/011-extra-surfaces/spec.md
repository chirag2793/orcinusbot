# Feature Specification: Extra Surfaces (GPU, Native Guests, Local-PC, Chrome Extension)

**Feature Branch**: `011-extra-surfaces` | **Created**: 2026-12-06 | **Status**: Local edition done (US3 Local-PC folders, US5 lock); US1, US2, US4 deferred
**Depends on**: 008, 007 | **README stage**: S7 (first candidates on the cut list)
**Input**: GPU pool; opt-in Windows/macOS guest desktops; local-PC mode; Chrome-extension driver; all disableable by EnterprisePolicyLock.

## User Scenarios & Testing *(mandatory)*

### US1 - GPU workloads on an isolated pool (P2)
**Acceptance**: host-side GPU serves STT and local models without entering the guest; guest GPU is opt-in on dedicated non-multi-tenant hosts (NVIDIA Container Toolkit or Kata/QEMU VFIO); jobs declare a GPU class; the scheduler places them only on eligible hosts; Firecracker tenants never receive a GPU.

### US2 - Windows and macOS guest desktops (P3)
**Acceptance**: opt-in signed images; Windows guest under Hyper-V/QEMU with a UI Automation agent; macOS guest only on Apple Silicon via Virtualization.framework with an Accessibility agent; same driver protocol; Linux stays default; no macOS guests on non-Apple hardware.

### US3 - Local-PC mode (P2)
**Acceptance**: off by default; explicit opt-in; chosen folders only; every action asks; instant revoke; no silent whole-disk access.

### US4 - Chrome-extension driver (P2)
**Acceptance**: off by default; user pairs the extension; every action asks; no silent access to cookies or signed-in profile; instant revoke; extension is our own design with minimal permissions.

### US5 - Enterprise lock (P1)
**Acceptance**: `EnterprisePolicyLock` disables Local-PC and the extension for managed orgs in UI, server and extension.

### Edge Cases
GPU driver mismatch; device escape attempts; extension permission creep via store update; local folder symlink escapes; revoke during an in-flight action; Windows licensing and Apple virtualization terms; guest image tampering.

## Requirements *(mandatory)*
- **FR-001**: `GpuDevice` capability on `SandboxDriver`; scheduler enforces class-to-host eligibility.
- **FR-002**: Guest images MUST be signed, hash-verified and recorded in `guest_images` with capabilities.
- **FR-003**: Local-PC MUST confine to selected roots (canonicalised, symlink-safe) and route every action through approvals.
- **FR-004**: Extension MUST communicate only with the local host agent over an authenticated channel; revocation immediate and audited.
- **FR-005**: No feature in this spec MAY be enabled by default or by remote configuration alone.
- **FR-006**: Constitution X: symlink/path-escape fuzzing, extension permission audit, GPU placement tests, lock-enforcement tests.

### Key Entities
GpuPool, SandboxDevice, GuestImage, LocalPcGrant, ExtensionPairing.

## Success Criteria
- **SC-001**: GPU job lands only on GPU pool hosts in 100% of placement tests; 0 on Firecracker.
- **SC-002**: Path-escape corpus: 0 accesses outside granted roots.
- **SC-003**: Revoke stops actions ≤ 1 s; locks block 100% of enable attempts.
- **SC-004**: Windows and macOS guests pass the sandboxd conformance suite.

## Assumptions
- Candidates to slip to v0.1.x per README cut list if gates or calendar are at risk.
