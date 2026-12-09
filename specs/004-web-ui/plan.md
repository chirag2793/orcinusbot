# Implementation Plan: Web UI

**Branch**: `004-web-ui` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 002, 003 (APIs); consumed by 007, 009, 012
Research, contracts, quickstart, test strategy: §3–§6. No new relational tables (`data-model.md`: none).

## Summary
One React/TypeScript app served by the hosted edition, embedded in Tauri (007) and reused in mobile (012): sign-in, bots, streaming chat with tool trace, live view and take-control, approvals, routines, usage/limits, vault handles, connectors, policy-lock indicators — accessible, responsive, and covered by Playwright journeys.

## Technical Context
**Language**: TypeScript 5.x strict, React 18/19. **Build**: Vite. **Router/data**: TanStack Router + TanStack Query (R1). **Client codegen**: `openapi-typescript` + typed fetch from server OpenAPI. **Styling**: CSS variables design tokens + CSS modules/Tailwind (R2). **Tests**: Vitest, Testing Library, Playwright, axe-core, Storybook + visual regression. **Perf**: first chat render < 2 s p75; stream render no frame > 100 ms.

## Constitution Check
I Pass (no secret values anywhere in UI/DOM/storage). II Pass (taint badges; approvals unmissable). V Pass (server enforces; UI courtesy). VI Pass (TLS 1.3, CSP, no tokens in URLs). VII Pass (no analytics PII; telemetry opt-in). VIII Pass (audit refs shown). IX Pass (lockfile, `npm audit`/OSV in CI, SRI where applicable). X Pass (E2E per story).

## Project Structure
```text
apps/web/
├── src/
│   ├── routes/            # auth, bots, chat, approvals, routines, usage, vault, connectors, settings
│   ├── features/          # chat/, liveview/, approvals/, workflow/ (009)
│   ├── api/               # generated client, ws client (reconnect+replay), event reducers
│   ├── components/        # design system primitives
│   ├── tokens/            # design tokens (light/dark/high-contrast)
│   └── i18n/
├── e2e/                   # Playwright journeys + fixtures (real API in docker-compose)
├── .storybook/
└── package.json, vite.config.ts, tsconfig.json, eslint config, csp.json
```

## 3. Research Decisions
- **R1 Framework/state**: Vite + React + TanStack Router/Query. Rationale: SPA (no SSR needed), works inside Tauri/mobile WebViews, strong caching, typed routes. Alternative Next.js rejected (SSR/runtime complexity in embedded shells).
- **R2 Styling**: design tokens as CSS variables; Radix primitives for accessible behaviours; CSS modules (no runtime CSS-in-JS for perf/CSP). Check licences in CI.
- **R3 Auth**: hosted = OIDC authorization code + PKCE via server (BFF cookie `HttpOnly; Secure; SameSite=Lax`, device-bound session); local = per-install token/owner login; no tokens in `localStorage`; CSRF via double-submit + Origin check. *(2026-12-07)* Login UI is off behind `LOGIN_ENABLED` (`features/auth/flags.ts`), with SSO separately behind `SSO_LOGIN_ENABLED`; the sign-in code and its unit tests stay. The mock server accepts cookieless requests unless `E2E_REQUIRE_LOGIN=1`.
- **R4 Realtime**: single WS multiplexing subscriptions; event reducer idempotent on `event_seq`; reconnect with `last_seq`; backoff with jitter; UI shows connection state.
- **R5 Live view**: noVNC/WebRTC component behind an interface; keyboard/pointer capture only while lease held; visible banner of controller; focus-trap safe for a11y.
- **R6 Secrets hygiene**: API never returns values (003); UI types have no value field; Playwright canary asserts DOM, network, storage clean.
- **R7 CSP/headers**: strict CSP with nonces/hashes, `frame-ancestors 'none'` (except Tauri), COOP/COEP if needed for WebRTC; Trusted Types where supported.
- **R8 A11y**: WCAG 2.2 AA; axe in CI; manual SR passes (NVDA/VoiceOver) on core flows; reduced-motion and high-contrast themes.
- **R9 i18n**: ICU message format (`@formatjs`), English only in v0.1.0 but no hard-coded strings; explicit time zones.
- **R10 Embedding**: build outputs reused by Tauri (desktop) and Tauri mobile; platform capability layer (`platform.ts`) abstracts push/biometrics/hotkeys.

- **R11 Layout (redesign)**: conversation-first: one sidebar (conversations, then Chat/Approvals/Live View/Routines and a collapsed Manage group), a centred chat column, and an optional computer panel. Bot and session state lives in `features/chat/workspace.tsx` so the sidebar and chat share it. No top bar.
- **R12 Visual identity (redesign)**: orca and ocean palette expressed only as CSS tokens, see [design.md](design.md). Original inline SVG mark; no new fonts or dependencies.

- **R13 Background tasks** *(2026-12-08)*: a task is an ordinary run in a session of its own, linked by a `background_tasks` row, so governance needs no second code path. The bot starts one with the `start_background_task` tool; ids derive from the step, so a repeated step finds the same task. The task cannot see the parent conversation. Its step limit is 24 (a chat reply has 8).
- **R14 Activity** *(2026-12-08)*: read from the stored run steps, not from the in-memory event log. The task list and window poll every 2 s while something runs.
- **R15 SQLite writers** *(2026-12-08)*: read-then-write transactions start `IMMEDIATE`. Deferred ones failed with "database is locked" when two runs wrote at once.

## 4. Contracts
`GET /v1/sessions/{id}/tasks`, `GET /v1/sessions/{id}/runs`, `GET /v1/runs/{id}/activity`; cancel through `POST /v1/runs/{id}/cancel`.
Consumes server OpenAPI (REST) and WS event schema (002/003); UI route map; component contracts documented in Storybook; `platform.ts` interface for shells; e2e fixtures API (`/test/*` endpoints only in test builds).

## 5. Quickstart
`pnpm demo` builds and serves the UI with the mock backend (no login) on http://127.0.0.1:4173.
`pnpm i && pnpm dev` (proxy to `server-local`); `pnpm test`; `pnpm e2e` (docker-compose with real API + fake provider + container sandbox); `pnpm storybook`.

## 6. Test Strategy (delta)
Playwright journeys for every user story on Chromium/Firefox/WebKit; axe checks per route; visual regression in Storybook; security header tests; canary-secret scans (DOM, network, storage); WS reconnect/chaos tests (kill server mid-stream); performance budgets in CI (Lighthouse CI); fuzz for markdown/HTML rendering sanitisation of tool output (XSS).

## 7. Security & Threat Model
- Threat model: [docs/threat-models/004-web-ui.md](../../docs/threat-models/004-web-ui.md) (STRIDE analysis, trust boundaries, and residual risks RR-004-01 through RR-004-03 owned by `@chirag2793`, review date `2027-03-01`).
- Research decisions R1–R10 confirmed for v0.1.0 implementation.

## Complexity Tracking
None.
