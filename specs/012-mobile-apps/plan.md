# Implementation Plan: Mobile Apps (iOS & Android)

**Branch**: `012-mobile-apps` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 003, 004, 014 (and 008 for relay hosting). Revised 2026-12-08: not dependent on 007; pairing and approvals first
Research, contracts, quickstart, test strategy: §3–§6. Mobile may slip to v0.1.x without blocking hosted/desktop.

## Summary
Companion apps: chat, approvals with biometric-gated actionable push, routines, usage, vault handles, live view/take-control, QR pairing with hardware-backed device keys, an E2E-encrypted relay for self-host, offline cache, SPKI backup pins and store compliance. Built with Tauri 2 mobile reusing the web UI; Expo is the fallback if early device spikes fail.

## Technical Context
**Deps**: Tauri 2 mobile, Swift (UserNotifications, LocalAuthentication, Security/Secure Enclave), Kotlin (FCM, BiometricPrompt, Android Keystore), WebRTC (platform WebView), `snow`/Noise or `libsodium` sealed boxes for relay E2E, `rustls`. **Perf**: approval push → decision visible on host ≤ 3 s p95; live view ≥ 10 fps on LTE reference.

## Constitution Check
I Pass (no values at rest; reveal biometric-only if at all). II Pass (approval fatigue controls; destructive never from shade). III n/a (no sandbox on phone). V Pass (device-bound sessions). VI Pass (E2E relay, TLS 1.3, pins with escape hatch). VII Pass (relay metadata TTL, EU; opaque pushes). VIII Pass (pair/revoke audited). IX Pass (signed builds). X Pass.

## Project Structure
```text
apps/mobile/src-tauri/          # Tauri mobile crate; plugins/ (push, biometric, keystore: swift + kotlin)
crates/orcinus-client/          # shared Rust client (API, WS, signing, offline queue)
crates/orcinus-relay/           # relay server (hosted in eu-central-1): session routing, rate limits, no payload access
crates/orcinus-pairing/         # QR payload, handshake, device registry logic
bins/relay/                     # relay binary; infra/terraform/modules/relay/
docs/store/                     # 4.2.7 pre-review notes, IAP decision, privacy labels
```

## 3. Research Decisions
- **R1 Early spike (week 1 of S8)**: real devices — APNs/FCM actionable push, biometric-bound signing, WebRTC in WKWebView/Android WebView, background constraints. **Expo trigger**: if any of push actions, biometric-bound key use, or ≥ 10 fps live view cannot be met after 2 weeks, switch to Expo/React Native for the shell, keeping `orcinus-client` via UniFFI.
- **R2 Device key & signed requests**: key generated in Secure Enclave / Android Keystore (non-exportable, biometric-bound for approval signing); request = `{op, approval_id, request_hash, nonce, ts}` signed ES256; server verifies against registered public key, checks nonce replay window (≤ 60 s, single use) and approval state/expiry; software key fallback flagged.
- **R3 Push payload**: `{category, id, title∈fixed set}` only; details fetched after unlock over TLS; notification-service extension (iOS) and data message handler (Android) never receive PII; test asserts schema.
- **R4 Destructive/spend/new-origin**: server marks approvals `app_only`; notification actions absent for those; opening the app required.
- **R5 Pairing**: QR carries `{host_id, one_time_secret(32B), relay_hints, expires_at ≤ 5 min}` rendered by desktop/web; phone generates key, sends `register(public_key, device_name, proof(one_time_secret))`; host user confirms on desktop; secret single-use; QR/phrase has no licence semantics (Apple 3.1.1).
- **R6 Relay E2E**: Noise XX or sealed-box session between phone key and host key established via pairing; relay forwards opaque frames keyed by `relay_session`; stores only routing metadata, TTL ≤ 24 h; rate-limited; hosted in `eu-central-1`; alternative = Tailscale/WireGuard (no relay).
- **R7 Live view**: WebRTC (via stream gateway) preferred; fallback WebSocket frames; touch mapping per spec; taking control calls 002 lease API.
- **R8 Offline**: encrypted local cache (SQLCipher via keystore-wrapped key); queued messages only; approvals/reveals never queued past expiry; reject on sync.
- **R9 Pinning**: SPKI SHA-256 pins for API/relay with ≥ 1 backup; remote-config override signed + short-lived; enterprise TLS-inspection toggle (admin policy); never pin third-party hosts.
- **R10 Jailbreak/root**: detection heuristics + Play Integrity / App Attest; warn; block vault reveal and notification approve on compromised devices.
- **R11 Store compliance [NEEDS CLARIFICATION carried]**: Apple 4.2.7 — pre-review before S8 deep work; fallbacks ordered: (1) LAN-only live view for self-host, (2) screenshots only on hosted phone app, (3) full take-control on web/desktop only. IAP/Play Billing decision recorded in `docs/store/` (README open question 3).

## 4. Contracts
Pairing protocol v1; signed-decision envelope; push payload JSON schema; relay frame format (`session_id, seq, ciphertext`); REST `/v1/devices` (list/revoke), `/v1/devices/pair`, `/v1/approvals/{id}/decision` (device-signed).

## 5. Quickstart
`cargo tauri ios dev` / `cargo tauri android dev` against dev hosted; run relay locally `cargo run -p relay`; pair with QR from the web app; TestFlight/Play internal builds via CI lanes.

## 6. Test Strategy (delta)
Device-farm tests (real iOS/Android devices); forgery/replay/expiry tests on signed decisions; push payload PII audit (schema + traffic capture); relay crypto tests and metadata minimisation checks; offline queue and expiry-reject tests; touch-mapping UI tests; pinning rotation drill; jailbreak behaviour tests; store-guideline checklist review.

## Complexity Tracking
Own relay service is required by the no-inbound-ports rule; Tailscale option reduces operating burden for those users.
