# Traceability Matrix: Bot Computer (Browser, Live Screen, Take-Control)

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | Each bot computer MUST run a real browser in its guest, with the browser's own process sandbox enabled; … | T001, T002 | `tests/013/…` (name when written) |
| FR-002 | The agent MUST drive the browser through filtered DevTools commands and accessibility element refs … | T006, T007 | `tests/013/…` (name when written) |
| FR-003 | Browser tools MUST carry risk classes; submit, send, post, spend, delete and credential changes MUST ask … | T006, T008 | `tests/013/…` (name when written) |
| FR-004 | All page content, downloads and screenshots MUST be tagged untrusted (taint). | T006, T008 | `tests/013/…` (name when written) |
| FR-005 | A live screen MUST be streamed through the authenticated gateway in view-only and control modes; input … | T010, T011 | `tests/013/…` (name when written) |
| FR-006 | The bot MUST be able to request human help as a durable run state that survives restarts. | T012 | `tests/013/…` (name when written) |
| FR-007 | The guest MUST have no network interface of its own; all traffic MUST pass through the egress proxy, which … | T003, T004 | `tests/013/…` (name when written) |
| FR-008 | Browser profiles MUST be per bot, encrypted at rest, clearable, and removed with the bot and on subject … | T014 | `tests/013/…` (name when written) |
| FR-009 | Screen frames MUST NOT be stored by default; any kept screenshot expires after 7 days or less … | T011 | `tests/013/…` (name when written) |
| FR-010 | Files in and out MUST be size-limited, confined to the bot's workspace, and recorded in the audit log. | T015 | `tests/013/…` (name when written) |
| FR-011 | Tab, memory, CPU and computer-count caps and idle suspend MUST apply to browser computers (002 FR-012). | T005 | `tests/013/…` (name when written) |
| FR-012 | Take-control, hand-back, help requests, fills and file transfers MUST be audited with initiator kind, … | T013 | `tests/013/…` (name when written) |
| FR-013 | Vision input: [NEEDS CLARIFICATION: whether screenshots go to the model in this feature. Proposed: no; … | T009 | `tests/013/…` (name when written) |
| FR-014 | Constitution X: egress escape suite, injection pages corpus, stale-ref tests, lease race tests, … | T003, T006, T010, T016 | `tests/013/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | A bot completes at least 18 of 20 scripted tasks on a local test site. | T017 | `tests/013/…` (name when written) |
| SC-002 | The egress escape suite reaches 0 forbidden destinations. | T003 | `tests/013/…` (name when written) |
| SC-003 | Input-to-screen delay is at most 300 ms p95 on the same machine. | T011 | `tests/013/…` (name when written) |
| SC-004 | Taking control pauses the bot within 1 s, with 0 bot actions while a person holds the lease. | T010 | `tests/013/…` (name when written) |
| SC-005 | Canary secrets and typed input appear in 0 snapshots, traces, logs or model requests. | T016 | `tests/013/…` (name when written) |
| SC-006 | A person watches a task, takes over for a sign-in and hands back, in the shipped local server. | T018 | `tests/013/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T022–T032 apply cross-cutting to all rows.
