# 004-web-ui — Feature Status & Open Items

## Background tasks 2026-12-08 (US11)

Built and run against the local server with a scripted stand-in model: start a task, keep chatting, watch it, read the result, and see the steps again after a restart. Not tried with a real model provider.

- Cancelling a reply does not cancel tasks it already started.
- The task list and window refresh every 2 seconds rather than being pushed.
- A task cannot see the conversation that started it, so it relies on the bot's instructions.
- Tool output is redacted by pattern, so an unusual secret format in output would show.
- The Playwright journey runs against the mock API, like the others (T046).

## Wiring update 2026-12-07

- **Item 1 fixed for the local edition.** Token sign-in with an HttpOnly, SameSite=Strict cookie and a CSRF header; build with `VITE_LOGIN_ENABLED=1`. Ran in Chromium: sign in, create a bot, chat, approve a command, use the terminal. Sessions are held in memory and sign-in is not rate limited. Hosted has no browser sign-in.
- **Item 3 fixed** with `ORCINUS_WEB_DIR`.
- **Item 5 fixed.** The format check passes and `pnpm audit` reports no high or critical issues (`tinypool` is pinned forward).
- **Item 8 partly fixed:** the computer panel now shows the selected bot's computer.
- **Also fixed:** listing a bot's chats had no endpoint, and live updates were refused on ports other than 8080 or 8081.
- **Item 2 open** (feature 006). **Items 4, 6, 7, 9 and 10 open.**
- **Also open:** new bots default to a Claude model whatever provider the server uses.

The validation table below describes commit `9b7e685`, before this work. Setup: [docs/running-the-server.md](../../docs/running-the-server.md).

## Validation 2026-12-07 (commit `9b7e685`)

**Works only against the mock server.** The screens and their tests are in good shape; they have not been run against the real API.

"Ran" means observed by running the code. "Code" means read in the source and not exercised.

| # | Severity | Missing or broken | Evidence |
| --- | --- | --- | --- |
| 1 | Blocker | **The UI cannot sign in to the real server.** It sends cookies, the API accepts only bearer tokens, and `/auth/*` returns 404. Login is switched off (T045, T054). | Ran: `/auth/session` 404. Code: `client.ts`, `flags.ts` |
| 2 | High | `/v1/routines*` does not exist, so the Routines screen has no backend (T045). | Ran: 404 |
| 3 | High | Neither server serves the built web app; `/` returns 404. | Ran |
| 4 | High | Playwright journeys run against `e2e/run-e2e-servers.ts`, not the real API (FR-007, T046). | `playwright.config.ts` |
| 5 | High | **The Web CI job will fail:** `format:check` flags `openapi/orcinus-api.openapi.json`, and `pnpm audit --audit-level=high` reports 2 critical issues (`tinypool`, a development dependency through `vitest`). | Ran |
| 6 | Medium | No visual regression tests (FR-007, T047). | `tasks.md` T047 |
| 7 | Medium | Firefox and WebKit journeys (SC-001), the screen-reader pass (SC-002) and the new-user test (SC-005) have no recorded evidence (T049). | Only Chromium was run |
| 8 | Medium | Approvals do not show the bot name (T048); the computer panel shows the default sandbox, not the selected bot's (T051). | `tasks.md` |
| 9 | Low | The trust elements in `design.md` (control banner, untrusted-content marker, secret name on approvals) have not been checked against the screens. | Not verified |
| 10 | Low | Node version is not pinned. On Node 26, 29 unit tests fail unless run with `NODE_OPTIONS=--no-experimental-webstorage`; CI uses Node 22. | Ran |

**Checked and passing:** typecheck, lint (2 warnings), OpenAPI drift, licences, 144 unit tests (90.4% line coverage), build, web benchmarks, and 46 Chromium journeys including axe checks (8 login tests skipped).
