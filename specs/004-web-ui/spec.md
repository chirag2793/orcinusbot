# Feature Specification: Web UI

**Feature Branch**: `004-web-ui` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 002, 003 | **README stage**: S4 client (also wrapped by Tauri in 007)
**Input**: React web app: sign-in (OIDC hosted, local owner self-host), bots, chat with streaming and tool-call trace, live view and take-control, approvals inbox, routines/run history, usage and limits, vault handles and fill approval, connector catalog and grants, EnterprisePolicyLock indications, WCAG 2.2 AA, responsive; Playwright E2E.

## User Scenarios & Testing *(mandatory)*

### US1 - Sign in (P1)
**Acceptance**: hosted OIDC SSO with org and roles; self-host local owner account with per-install token; sessions device-bound; sign-out revokes.
*(2026-12-07)* Login is switched off during testing: there is no sign-in page and the UI runs as a local owner. All of US1 is deferred to T054. The server still enforces authentication (FR-004).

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

### US9 - Chat-first workspace (P1) *(added 2026-12-07, revised the same day)*
**Acceptance**: the app opens on the conversation. The sidebar lists conversations across bots with search, "New chat" and "Create bot". An empty chat shows a centred composer with the user's bots below it; the first message creates and names the session. In a thread, the user's messages are bubbles and replies are plain text, with tool calls as one collapsed line. Pending approvals for the open session can be decided in the thread; the bot's computer opens beside it; Enter sends and Shift+Enter adds a line.

### US10 - Orca and ocean identity (P2) *(added 2026-12-07, redesign)*
**Acceptance**: light and dark themes use the orca and ocean palette in [design.md](design.md); the sidebar is pale foam in light and abyss in dark; the high-contrast theme stays black and white; all branding is original.

### US11 - Background work you can watch (P1) *(added 2026-12-08)*
**Why**: a longer job should not hold the conversation, and the user must be able to see and stop it.
**Independent Test**: ask a bot for something long; it says it started, the conversation stays usable, and the result arrives later.
**Acceptance**:
1. **Given** a conversation, **When** the bot hands work to a background task, **Then** the composer shows how many tasks are running, and a list gives each task's title, state, elapsed time and Cancel.
2. **Given** a task, **When** it is opened, **Then** a window shows its title, state, instructions (expandable), and what it said and did in order, with Cancel while it runs.
3. **Given** a finished, failed or cancelled task, **Then** the outcome is posted in the conversation once, and a failure is not presented as success.
4. **Given** a task step that needs approval, **Then** it can be decided in the conversation that started the task.
5. **Given** a reload or server restart, **Then** earlier replies still show their steps and tasks are still listed.
6. **Given** steps in a reply or task, **Then** each reads as a plain sentence, with the tool name and redacted detail available.

### Edge Cases
Task started from a conversation holding untrusted content; a fourth task while three run; the server stopping mid-task; two runs writing at once; a task needing approval while the user is away.
Session expiry mid-stream; WebSocket reconnect with replay; two users racing for the lease; approval resolved elsewhere; very long tool output; offline/slow network; RTL and long-name layouts; high-contrast and reduced-motion.

## Requirements *(mandatory)*
- **FR-001**: UI MUST never render secret values; reveal flows are not in v0.1.0 web (mobile only with biometrics, if at all).
- **FR-002**: All state-changing actions MUST show clear confirmation for risky classes and surface audit references.
- **FR-003**: UI MUST handle reconnect and out-of-order events idempotently.
- **FR-004**: UI MUST not bypass server policy: disabled controls are courtesy; server enforces.
- **FR-005**: CSP, no inline scripts, strict origin/CSRF protection, no tokens in URLs/local storage when avoidable.
- **FR-006**: i18n-ready strings; time zones explicit.
- **FR-007**: Constitution X: Playwright E2E for every user story against the real API; accessibility checks (axe) in CI; visual regression; security headers tests.

- **FR-008**: The home screen MUST be the conversation workspace with conversations as the main content of the sidebar. Management pages (usage, vault, connectors, settings) MUST be collapsed under one "Manage" item. While login is disabled the UI MUST NOT show any sign-in, account or sign-out control.
- **FR-009**: Approvals shown inside chat MUST use the same signing path, risk confirmation and expiry rules as the inbox. "Always" is offered only in the inbox.
- **FR-010**: Below 48rem the navigation MUST be closed until opened; at 48rem and above it is always visible and no menu button is shown.
- **FR-011**: Text and background token pairs MUST meet WCAG 2.2 AA contrast (4.5:1) in every theme, checked automatically.

- **FR-012**: A bot MUST be able to start a background task from a conversation. A task MUST run under the same policy, approvals, budgets, cancellation and receipts as any run, MUST NOT start further tasks, and at most three MAY run at once per conversation. Scheduled routines MUST NOT start tasks.
- **FR-013**: A task started from a conversation holding untrusted content MUST be untrusted, and so MUST its reported outcome (Constitution II).
- **FR-014**: What each run said and did MUST be readable after a reload or restart, in order.
- **FR-015**: Step labels MUST be built by the app from structured data, not from model-written text.
- **FR-016**: Activity views MUST show what the model asked for, never arguments with private values restored. Redaction of tool output is pattern-based.
- **FR-017**: The outcome of a task MUST be posted into its conversation exactly once.

### Key Entities
BackgroundTask, ActivityStep, Screen/Route, UiSession, TraceView, ApprovalCard, UsageFigure, PolicyBadge.

## Success Criteria
- **SC-001**: All user stories have passing Playwright journeys on Chromium, Firefox and WebKit.
- **SC-002**: 0 critical/serious axe violations; manual screen-reader pass on core flows.
- **SC-003**: First meaningful chat render < 2 s on a mid-range laptop (p75); streaming adds no jank (no frame > 100 ms during stream).
- **SC-004**: Secret canary never appears in the DOM, network responses to the UI, or browser storage.
- **SC-005**: A new user creates a bot and gets a first result in under 5 minutes.

- **SC-006**: At 1366x768 the chat composer and send button are visible without scrolling the page.
- **SC-007**: At 360 px the page content starts in the first screenful (navigation closed).

- **SC-008**: A user can start background work, keep chatting, watch it, cancel it, and read the result, with no accessibility violations in the task window.

## Assumptions
- The redesign takes interaction patterns common to agent workspaces. No code, names, UI or assets are copied from any reference project (Constitution IV).
- Shared with desktop (007) and mobile (012) via the same React code and a shared Rust client crate.
