# Feature Specification: Mobile Apps (iOS & Android)

**Feature Branch**: `012-mobile-apps` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 003, 004, 014 | **README stage**: S8 (may slip to v0.1.x) | **Build order**: 5 of the revised order
**Revised**: 2026-12-08, no longer waits for the desktop app (007). Deliver pairing and approvals (US1, US2) first.
**Input**: Tauri 2 mobile reusing the web UI; chat, approvals inbox, routines, usage, vault handles, on-device dictation; opaque push; biometric approvals; live view and take-control; QR pairing; E2E relay for self-host; offline cache; SPKI pins; jailbreak warnings; store compliance.

## User Scenarios & Testing *(mandatory)*

### US1 - Approve from a locked phone safely (P1)
**Acceptance**: push shows bot, short action summary, no secrets; approve/deny requires biometric/device unlock and a signed device-key request; destructive, spend and new-origin fills always open the app.

### US2 - Pair a phone (P1)
**Acceptance**: QR or typed phrase from desktop/web (short-lived, one-time secret, host id, relay hints); phone generates Secure Enclave/Keystore key; host confirms; device list with last seen and instant audited revoke; QR is pairing-only, never a licence unlock.

### US3 - Chat, routines, usage, vault handles (P2)
**Acceptance**: same sessions as web; run/stop routines; usage labelled as on web; vault handles listed, values never shown in lists, notifications or screenshot-prone views; any reveal needs biometric re-auth and is capture-blocked where the OS allows.

### US4 - Live view and take-control (P2)
**Acceptance**: WebRTC preferred with WebSocket fallback; touch-to-mouse (tap=click, pinch=scroll, two-finger=right-click, on-screen keyboard); taking control is explicit, audited and pauses the agent. If Apple 4.2.7 blocks this: [NEEDS CLARIFICATION: whether live view/take-control over hosted and relay is acceptable — fallback LAN-only or screenshots-only].

### US5 - Self-host without open ports (P1)
**Acceptance**: E2E-encrypted relay (device key + host key; relay sees opaque packets and routing metadata only), or Tailscale/WireGuard overlay; LAN discovery as a bonus.

### US6 - Poor network (P3)
**Acceptance**: cached sessions, send queue, offline banner; approvals and reveals need network; queued approval decisions are rejected if expired.

### US7 - Passing store review (P1 for release)
**Acceptance**: pre-review and checklist for Apple 4.2.7, 4.2, 3.1.1/3.1.3(b), 2.5.2, 4.7 and Google Play Billing; IAP/Play products for hosted plans if sold in-app; no steering to web checkout where disallowed.

### Edge Cases
Lost/stolen device; jailbroken/rooted device (warn, refuse reveal/notification approve); clock skew on signed requests; replayed approval; push token rotation; backup pin rotation and enterprise TLS inspection; relay outage.

## Requirements *(mandatory)*
- **FR-001**: Every session MUST be bound to a registered device key; stolen cookie alone MUST NOT work.
- **FR-002**: Push payloads MUST contain only category, approval/run id and a non-sensitive title; zero PII, secret names or origins (001/003 constraints).
- **FR-003**: Relay MUST not decrypt payloads; metadata retention minimal with TTL; relay hosted in `eu-central-1`.
- **FR-004**: TLS 1.3 minimum; backup SPKI pins with emergency unpin plan and enterprise inspection override; third-party endpoints never pinned.
- **FR-005**: Device keys hardware-backed where available; software keys flagged.
- **FR-006**: Apps MUST NOT download executable code that changes features (Apple 2.5.2).
- **FR-007**: Offline queue MUST reject expired approvals on sync.
- **FR-008**: Constitution X: device-farm tests, replay/forgery tests on signed requests, push-payload PII audit, relay crypto tests, store-guideline checklist.

### Key Entities
Device, PairingSession, RelaySession, PushToken, SignedDecision, OfflineQueueItem.

## Success Criteria
- **SC-001**: Approve-from-lock-screen works only after biometrics in 100% of tests; forged/replayed requests rejected 100%.
- **SC-002**: Push payload audit finds 0 PII/secrets.
- **SC-003**: Revoke blocks the device ≤ 5 s across API, stream and relay.
- **SC-004**: Self-host pairing and chat via relay with 0 inbound ports opened.
- **SC-005**: TestFlight and Play internal builds pass the pre-review checklist; store approval tracked as launch gate.

## Assumptions
- Mobile may slip to v0.1.x without blocking hosted/desktop (README).
- Spike push, biometrics and streaming on real devices early; fallback is Expo/React Native.
