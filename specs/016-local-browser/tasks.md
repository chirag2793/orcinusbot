# Tasks: 016 Local browser

- [x] T001 Local launch flags and the runtime's local mode.
- [x] T002 Grants with expiry, revoke, and audit.
- [x] T003 Navigation guard and post-navigation check.
- [x] T004 Tool dispatch while granted; secrets refused.
- [x] T005 API endpoints.
- [x] T006 Web control with consent text and stop button.
- [x] T007 Live test with a real Chromium (`#[ignore]`d).
- [ ] T008 Run the live test in CI on a runner with a browser and a display-less mode.
- [x] T009 Native window controls (bring to front, "bot is using this window" banner). (done 2026-12-10: the window title reads "Uggla: <bot> is using this window" via `--window-name`, set by the browser, not the page; "Show window" calls `POST /v1/bots/{id}/local-browser/focus` → `Page.bringToFront`. Tests: `the_window_is_named_after_the_bot_without_control_characters`, `bringing_the_window_forward_needs_a_grant_and_an_open_window`, `LocalBrowserControl.test.tsx`)
- [ ] T010 Optional: let the user pick an existing profile after a warning. Not planned (2026-12-10): FR-003 requires a dedicated profile and never the user's everyday one; this task would need FR-003 changed first.
