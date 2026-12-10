# Threat Model (STRIDE): 011 Extra Surfaces

**Feature**: `011-extra-surfaces` (GPU Pools, Native Windows/macOS Guests, Local-PC Mode, Chrome Extension Bridge)  
**Owner**: `@chirag2793`  
**Review Date**: 2027-03-01  
**Spec**: [../../specs/011-extra-surfaces/spec.md](../../specs/011-extra-surfaces/spec.md)

## Trust Boundaries
1. **Control Plane ↔ Host Agent / Extension Native Host**: Authenticated OIDC/token or Ed25519 pairing key + pinned Chrome extension ID; zero raw secrets leave control plane.
2. **Host Filesystem ↔ `uggla-localpc`**: Confined handle-relative operations inside explicit canonicalized root grants (`O_NOFOLLOW`, Windows reparse-point checks, TOCTOU identity checks); raw paths HMAC-hashed in audit logs.
3. **Browser Tab ↔ `apps/chrome-extension` ↔ `uggla-extdriver`**: Chrome Native Messaging 4-byte LE framed JSON protocol v1; extension holds only `activeTab`, `scripting`, `nativeMessaging`, and per-origin runtime `optional_host_permissions`.
4. **Control Plane Scheduler ↔ GPU Pools (`ContainerNvidia` / `KataVfio`)**: Dedicated single-tenant hosts (`multi_tenant = false` enforced in DB + scheduler); Firecracker excluded at type/capability level.
5. **Host Hypervisor ↔ Native Guest (`sandboxd-windows` / `sandboxd-macos`)**: Hyper-V/QEMU or Apple Virtualization.framework (Apple Silicon only, ≤ 2 VMs); guest catalog Ed25519-signed and SHA-256-verified.

## STRIDE Analysis

| Threat | Surface | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Chrome extension impersonation | Pinned 32-char CRX extension ID + one-time pairing code + Ed25519 signed `Hello` handshake | `crates/uggla-extdriver/tests/extdriver_contract.rs` |
| **Spoofing / Tampering** | Native guest image replacement | Ed25519-signed `GuestCatalog` + SHA-256 verification before install; hardware/licensing metadata | `tests/integration/extra_surfaces_011.rs` |
| **Tampering** | Path escape / symlink / junction / TOCTOU | Segment validation, NFC/NFD normalization check, `O_NOFOLLOW`, reparse-point rejection, post-open `dev`/`ino` check | `crates/uggla-localpc/tests/localpc_escape_corpus.rs` |
| **Tampering** | Malicious UIA / Accessibility / Native frame | Bounded parsers (`MAX_UIA_NODES`, `AX_MAX_NODES`, `MAX_NATIVE_FRAME_BYTES`) + fuzz targets | `tests/security/fuzz_011.rs` |
| **Repudiation** | Unaudited local-PC or extension actions | Zero-PII audit entries with HMAC-SHA256 hashed paths and initiator identity | `tests/security/leak_canaries_011.rs` |
| **Information Disclosure** | Cookie/profile theft via extension or outside-root reads | `cookies`/`webRequest`/`host_permissions` banned in MV3 manifest; scheme & payload cookie filter; leak canaries | `tests/security/leak_canaries_011.rs`, `tests/supplychain/extra_surfaces_011_gates.rs` |
| **Information Disclosure** | GPU memory residue / cross-tenant side-channel | Single-tenant GPU pools (`CHECK multi_tenant = false`), per-host org exclusivity, mandatory reset failing closed to `Faulty` | `crates/uggla-sandbox/tests/gpu_placement.rs`, `tests/security/failure_injection_011.rs` |
| **Denial of Service** | Runaway or unwanted background local access | Per-action approvals (no `always-allow` for delete/overwrite) + instant kill-switch revoke ≤ 1 s | `crates/uggla-localpc/tests/localpc_escape_corpus.rs`, `tests/security/failure_injection_011.rs` |
| **Elevation of Privilege** | Enabling locked surfaces locally or via API | `EnterprisePolicyLock` checked at UI, API, DB trigger (`surface_enablement`), driver start, and extension handshake; all surfaces default-off | `tests/integration/extra_surfaces_011.rs`, `tests/contract/migrations_011.rs` |

## Residual Risks
- **Host Isolation Bypass (Local-PC & Chrome Extension)**: Both surfaces intentionally operate on user-selected local folders or signed-in browser tabs outside a VM. Mitigated by default-off opt-in, root/tab scoping, per-action approvals (never `always-allow` for delete/overwrite), instant kill-switch revoke, and `EnterprisePolicyLock`. **Owner**: `@chirag2793` | **Next Review**: 2027-03-01.
- **GPU Microarchitectural Side Channels**: Dedicated single-tenant hosts and mandatory reset hygiene (`Faulty` on reset failure) isolate tenants temporally; external GPU security review tracked as deferred track (`T031`). **Owner**: `@chirag2793` | **Next Review**: 2027-03-01.
- **Instructions hidden in shared files (Local-PC, 2026-12-10)**: Text read from a shared folder is not marked untrusted, so standing "always" rules keep working while the bot reads a project. A file in that folder could carry prompt-injection text. Mitigated by: the person chooses each folder; every read asks unless they allowed reads for that bot; writes outside the folder are impossible; replacing or deleting a file is approved one at a time (risk `irreversible`, server refuses `run`/`always` scope). Revisit if bots are given folders the person did not write themselves, such as downloads. **Owner**: `@chirag2793` | **Next Review**: 2027-03-01.
- **Breadth of a grant (Local-PC)**: The filesystem root and the person's home folder itself are refused; any folder below them can be shared. A grant of a large folder (for example `~/Documents`) is allowed and is the person's choice. Audit entries carry a digest of the path under a key made fresh at each start, so paths are never logged and digests cannot be matched across restarts.
- **Deferred surfaces**: GPU pool (US1), Windows/macOS guest desktops (US2) and the Chrome extension (US4) are deferred for the local edition; their switches are not shown in Settings. Driving the person's own browser is covered by spec 016 instead.
