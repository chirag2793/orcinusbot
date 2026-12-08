# Traceability Matrix: Teammate Experience (Web UI)

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | The main view MUST be the conversation; the computer panel MUST be openable beside it and MUST open when … | T006, T007 | `tests/014/…` (name when written) |
| FR-002 | Tool activity MUST be shown as plain-language steps built by the app from structured data, not from … | T006, T008 | `tests/014/…` (name when written) |
| FR-003 | Approvals and help requests MUST appear both in context and in one inbox, and show the trust elements of … | T009, T010 | `tests/014/…` (name when written) |
| FR-004 | Notifications MUST be opt-in and carry no message content, secret names or origins. | T011 | `tests/014/…` (name when written) |
| FR-005 | Stop MUST be available for every active run; the outcome of stopping and of mid-run messages MUST be shown. | T012 | `tests/014/…` (name when written) |
| FR-006 | The model list MUST come from the configured provider; the app MUST NOT assume one vendor's model. | T004 | `tests/014/…` (name when written) |
| FR-007 | First run MUST detect missing setup and explain the fix. | T004, T005 | `tests/014/…` (name when written) |
| FR-008 | Results MUST be presented before steps, and failures MUST NOT be presented as success. | T013 | `tests/014/…` (name when written) |
| FR-009 | 004 requirements MUST still hold: WCAG 2.2 AA, CSP, no secrets in the DOM or storage, i18n-ready strings, … | T003, T016 | `tests/014/…` (name when written) |
| FR-010 | Constitution X: end-to-end journeys against a shipped server, accessibility checks, visual regression for … | T003, T016, T017 | `tests/014/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | A new user gets a first useful result in under 5 minutes (5 people, at least 4 succeed unaided). | T018 | `tests/014/…` (name when written) |
| SC-002 | 0 critical or serious accessibility violations; keyboard-only completion of the main journeys. | T016 | `tests/014/…` (name when written) |
| SC-003 | No frame over 100 ms while streaming with the screen open (p95). | T015 | `tests/014/…` (name when written) |
| SC-004 | Users in the same check find and decide a waiting approval in under 15 seconds. | T018 | `tests/014/…` (name when written) |
| SC-005 | All journeys pass on Chromium, Firefox and WebKit against the shipped local server. | T017 | `tests/014/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T019–T029 apply cross-cutting to all rows.
