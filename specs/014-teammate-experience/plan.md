# Implementation Plan: Teammate Experience (Web UI)

**Branch**: `014-teammate-experience` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **Depends on**: 004, 013
Research, contracts, quickstart, test strategy: §3–§6.

## Summary
Reorganise the existing React app around one conversation per bot with the computer beside it and a single "needs you" inbox. Reuse components, tokens and avatars; change navigation and flows.

## Technical Context
**Deps**: none new expected. **Perf**: first meaningful render < 2 s; screen drawn on a canvas outside React state.

## Constitution Check
I Pass (no values in UI). II Pass (untrusted marker, activity built from structured data). IV Pass (original design; no UI copied from other products). VII Pass (content-free notifications). X Pass.

## Project Structure
```text
apps/web/src/features/chat/        # conversation, activity steps, result card
apps/web/src/features/computer/    # screen panel, take-control
apps/web/src/features/needsyou/    # inbox, notifications
apps/web/src/features/botprofile/  # purpose, access, memory, routines
apps/web/src/features/onboarding/  # first run
```
Folder names are proposed; follow what exists on the branch.

## 3. Research Decisions
- **R1 Design first**: clickable mock-ups of first run, chat with screen, and inbox, approved by the owner before code. This is the step that went wrong the first time.
- **R2 Navigation**: bots in the sidebar; "Needs you" above them; everything else under settings or the bot's page.
- **R3 Mid-run messages**: default is queue; "send now" interrupts at the next step boundary.
- **R4 Notifications**: browser Notification API only while a tab is open. Push to closed browsers and phones is 012.

## 4. Contracts
New or extended endpoints: list available models; cross-bot pending items; interrupt or queue a message; run summary with files. OpenAPI file and drift check updated.

## 5. Quickstart
As in `docs/running-the-server.md`, with the sign-in build flag.

## 6. Test Strategy (delta)
Journeys against the shipped local server with a scripted model; visual regression for chat, screen panel and inbox; five-person usability check.

## Risks
Redesigning again without agreeing the picture first. R1 is the guard.

## Complexity Tracking
No new crates or services.
