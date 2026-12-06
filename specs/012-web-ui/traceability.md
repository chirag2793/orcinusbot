# Traceability Matrix: Web UI

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | UI MUST never render secret values; reveal flows are not in v0.1.0 web (mobile only with biometrics, if at all | T017, T022 | `tests/012/…` (name when written) |
| FR-002 | All state-changing actions MUST show clear confirmation for risky classes and surface audit references. | T012–T014 | `tests/012/…` (name when written) |
| FR-003 | UI MUST handle reconnect and out-of-order events idempotently. | T003, T007, T023 | `tests/012/…` (name when written) |
| FR-004 | UI MUST not bypass server policy: disabled controls are courtesy; server enforces. | T014, T018 | `tests/012/…` (name when written) |
| FR-005 | CSP, no inline scripts, strict origin/CSRF protection, no tokens in URLs/local storage when avoidable. | T004, T006 | `tests/012/…` (name when written) |
| FR-006 | i18n-ready strings; time zones explicit. | T004 | `tests/012/…` (name when written) |
| FR-007 | Constitution X: Playwright E2E for every user story against the real API; accessibility checks (axe) in CI; vi | T005, T007, T010, T012, T014, T019, T021–T023, T026 | `tests/012/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | All user stories have passing Playwright journeys on Chromium, Firefox and WebKit. | T021 | `tests/012/…` (name when written) |
| SC-002 | 0 critical/serious axe violations; manual screen-reader pass on core flows. | T019 | `tests/012/…` (name when written) |
| SC-003 | First meaningful chat render < 2 s on a mid-range laptop (p75); streaming adds no jank (no frame > 100 ms duri | T023 | `tests/012/…` (name when written) |
| SC-004 | Secret canary never appears in the DOM, network responses to the UI, or browser storage. | T022 | `tests/012/…` (name when written) |
| SC-005 | A new user creates a bot and gets a first result in under 5 minutes. | T024 | `tests/012/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T027–T037 apply cross-cutting to all rows: fuzz/property (T027), migrations (T028), performance (T029), failure injection (T030), nightly (T031), cross-platform (T032), leak canaries (T033), supply chain (T034), quality gates (T035), traceability (T036), deferred tracks (T037).
