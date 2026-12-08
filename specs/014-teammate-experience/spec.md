# Feature Specification: Teammate Experience (Web UI)

**Feature Branch**: `014-teammate-experience` | **Created**: 2026-12-08 | **Status**: Draft
**Depends on**: 004, 013 | **README stage**: S4 client | **Build order**: 2 of the revised order
**Input**: Rework the web app so using it feels like working with a teammate: talk to a bot, watch it work, step in when it needs you, and get the result, instead of moving between administration screens.

## Relationship to 004
004's security, accessibility and test requirements all stay in force. Its approved design principles ("a coworker you talk to, watch and stop"), palette, avatars and trust elements stay (`../004-web-ui/design.md`). This spec changes what is on screen and when.

[NEEDS CLARIFICATION: the owner reports a misunderstanding in the first UI design but has not yet described it. This draft assumes the intended experience is one chat per bot with the bot's screen beside it. Confirm or correct before planning is final.]

## User Scenarios & Testing *(mandatory)*

### US1 - First result without learning the product (P1)
**Independent Test**: A new user signs in and gets something useful done.
**Acceptance**: with no bots, the app asks what the bot should help with; it creates one with a name and avatar and starts the chat; models offered are those the server's provider has; missing setup (no model key) is said plainly with how to fix it.

### US2 - Chat with the screen beside it (P1)
**Acceptance**: the screen panel opens when the bot starts using its computer and can be closed; each step reads as a plain sentence with details on demand; take-control is one action from the panel.

### US3 - One place for "needs you" (P1)
**Acceptance**: approvals and help requests appear in the chat where they arose and in one inbox across bots, with a count; an opted-in browser notification says a bot needs you, with no content or secret names; deciding in one place updates the other.

### US4 - Stop and redirect (P1)
**Acceptance**: Stop is visible while a run is active; a message sent during a run is queued or interrupts, and the user can tell which; stopping says what was already done.

### US5 - Results first (P2)
**Acceptance**: a finished task leads with the outcome, then files and links, then the steps; unfinished or failed work says what did not happen.

### US6 - A bot's page (P2)
**Acceptance**: one place per bot shows what it is for, what it may use, what it remembers and what it does on a schedule or event (006), with each changeable there; usage, vault and organisation settings move out of the main path.

### US7 - Phone-sized browser (P2)
**Acceptance**: at 360 px, "needs you" comes first, then chat, then the screen on demand.

### Edge Cases
Several bots needing attention at once; long unattended run with thousands of steps; screen unavailable; notification permission denied; decision already taken elsewhere; untrusted text in activity lines; reconnect after sleep.

*(2026-12-08)* Background tasks, stored activity, plain-language step labels and in-order replies were built in 004 (US11). This feature builds on them; its FR-002 is met for the tool names listed there.

## Requirements *(mandatory)*
- **FR-001**: The main view MUST be the conversation; the computer panel MUST be openable beside it and MUST open when the bot starts using the computer, unless the user turned that off.
- **FR-002**: Tool activity MUST be shown as plain-language steps built by the app from structured data, not from model-written text, with raw detail available.
- **FR-003**: Approvals and help requests MUST appear both in context and in one inbox, and show the trust elements of the 004 design.
- **FR-004**: Notifications MUST be opt-in and carry no message content, secret names or origins.
- **FR-005**: Stop MUST be available for every active run; the outcome of stopping and of mid-run messages MUST be shown.
- **FR-006**: The model list MUST come from the configured provider; the app MUST NOT assume one vendor's model.
- **FR-007**: First run MUST detect missing setup and explain the fix.
- **FR-008**: Results MUST be presented before steps, and failures MUST NOT be presented as success.
- **FR-009**: 004 requirements MUST still hold: WCAG 2.2 AA, CSP, no secrets in the DOM or storage, i18n-ready strings, explicit time zones.
- **FR-010**: Constitution X: end-to-end journeys against a shipped server, accessibility checks, visual regression for the main views.

### Key Entities
Conversation, ActivityStep, NeedsYouItem, Notification, ResultCard, BotProfile.

## Success Criteria
- **SC-001**: A new user gets a first useful result in under 5 minutes (5 people, at least 4 succeed unaided).
- **SC-002**: 0 critical or serious accessibility violations; keyboard-only completion of the main journeys.
- **SC-003**: No frame over 100 ms while streaming with the screen open (p95).
- **SC-004**: Users in the same check find and decide a waiting approval in under 15 seconds.
- **SC-005**: All journeys pass on Chromium, Firefox and WebKit against the shipped local server.

## Assumptions
- Web only here. Desktop wraps it (007) and phones reuse it (012).
- Hosted browser sign-in remains open from 004 and is not solved by this spec.
