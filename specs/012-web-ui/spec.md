# Feature Specification: Web UI

**Feature Branch**: `012-web-ui` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 002, 003 | **README stage**: S4 client (also wrapped by Tauri in 006)
**Input**: React web app: sign-in (OIDC hosted, local owner self-host), bots, chat with streaming and tool-call trace, live view and take-control, approvals inbox, routines/run history, usage and limits, vault handles and fill approval, connector catalog and grants, EnterprisePolicyLock indications, WCAG 2.2 AA, responsive; Playwright E2E.

## User Scenarios & Testing *(mandatory)*

### US1 - Sign in (P1)
**Acceptance**: hosted OIDC SSO with org and roles; self-host local owner account with per-install token; sessions device-bound; sign-out revokes.

### US2 - Create a bot and chat (P1)
**Acceptance**: bot list/create/configure; chat streams tokens with a collapsible tool-call trace; secrets redacted in the trace; voice transcript lands in the input box, never auto-sent.

### US3 - Watch and take control (P1)
**Acceptance**: live view; "Take control" requests the lease, agent pauses, banner shows who controls; "Hand back" resumes; terminal view needs the lease.

### US4 - Approvals inbox (P1)
**Acceptance**: pending list with bot, action summary, origin, taint badge; approve once/this run/deny/always; expired items disabled; decisions signed.

### US5 - Routines and runs (P2)
**Acceptance**: list/enable/disable/trigger/stop; run history with trace, receipt download and verify.

### US6 - Usage and limits (P2)
**Acceptance**: every figure labelled provider-reported, computed or estimated; budgets and fallback chain editable; subscription plan quotas not shown.

### US7 - Vault handles and connectors (P2)
**Acceptance**: browse handles (never values), manage grants, approve fills; connector catalog with permissions, verified/unverified badges and grants; policy-lock indicators explain disabled controls.

### US8 - Accessible and responsive (P1)
**Acceptance**: WCAG 2.2 AA; keyboard-only operation; screen-reader labels; works from 360 px to desktop.

### Edge Cases
Session expiry mid-stream; WebSocket reconnect with replay; two users racing for the lease; approval resolved elsewhere; very long tool output; offline/slow network; RTL and long-name layouts; high-contrast and reduced-motion.

## Requirements *(mandatory)*
- **FR-001**: UI MUST never render secret values; reveal flows are not in v0.1.0 web (mobile only with biometrics, if at all).
- **FR-002**: All state-changing actions MUST show clear confirmation for risky classes and surface audit references.
- **FR-003**: UI MUST handle reconnect and out-of-order events idempotently.
- **FR-004**: UI MUST not bypass server policy: disabled controls are courtesy; server enforces.
- **FR-005**: CSP, no inline scripts, strict origin/CSRF protection, no tokens in URLs/local storage when avoidable.
- **FR-006**: i18n-ready strings; time zones explicit.
- **FR-007**: Constitution X: Playwright E2E for every user story against the real API; accessibility checks (axe) in CI; visual regression; security headers tests.

### Key Entities
Screen/Route, UiSession, TraceView, ApprovalCard, UsageFigure, PolicyBadge.

## Success Criteria
- **SC-001**: All user stories have passing Playwright journeys on Chromium, Firefox and WebKit.
- **SC-002**: 0 critical/serious axe violations; manual screen-reader pass on core flows.
- **SC-003**: First meaningful chat render < 2 s on a mid-range laptop (p75); streaming adds no jank (no frame > 100 ms during stream).
- **SC-004**: Secret canary never appears in the DOM, network responses to the UI, or browser storage.
- **SC-005**: A new user creates a bot and gets a first result in under 5 minutes.

## Assumptions
- Shared with desktop (006) and mobile (011) via the same React code and a shared Rust client crate.
