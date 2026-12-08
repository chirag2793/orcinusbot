# Traceability Matrix: Reach: Chat Apps, Group Chats & Your Own Tools

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | A chat-app adapter MUST authenticate every inbound event and de-duplicate by event id. | T001, T003 | `tests/015/…` (name when written) |
| FR-002 | Account linking MUST be started from a signed-in web session with a one-time, short-lived code; unlinked … | T001, T004 | `tests/015/…` (name when written) |
| FR-003 | Only the linked sender's own message is an instruction; other people's messages, quoted text, files and … | T001, T005 | `tests/015/…` (name when written) |
| FR-004 | Approvals from a chat app MUST be limited to classes that are safe to decide without the app; destructive, … | T006 | `tests/015/…` (name when written) |
| FR-005 | Self-host Slack MUST use an outbound connection and require no inbound port. | T003 | `tests/015/…` (name when written) |
| FR-006 | Content sent to a chat app MUST pass the same secret redaction as the trace, and provider residency rules … | T005 | `tests/015/…` (name when written) |
| FR-007 | User-added MCP servers MUST follow 005: remote from the control plane with egress limits, stdio only in a … | T008, T009 | `tests/015/…` (name when written) |
| FR-008 | A change in a server's tool list or schema MUST suspend the changed tools until the user accepts it. | T010 | `tests/015/…` (name when written) |
| FR-009 | In group chats each bot MUST act only under its own grants, and messages between bots MUST be tainted; … | T012, T013 | `tests/015/…` (name when written) |
| FR-010 | Shared bots MUST have explicit roles; conversations, memories and vault grants MUST NOT leak between members. | T015, T016 | `tests/015/…` (name when written) |
| FR-011 | Linking, unlinking, adding servers, sharing and chat-app decisions MUST be audited without message content. | T007 | `tests/015/…` (name when written) |
| FR-012 | Writes from the owner's own MCP server: [NEEDS CLARIFICATION: 005 FR-007 makes them read-only, which … | T011 | `tests/015/…` (name when written) |
| FR-013 | Constitution X: forged-event, replay and linking attacks; injection corpus for chat and tool text; loop tests. | T001, T008, T012, T019 | `tests/015/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | Forged, replayed and unlinked events start 0 runs. | T001 | `tests/015/…` (name when written) |
| SC-002 | A Slack message gets a first reply within 5 s plus model time (p95). | T005 | `tests/015/…` (name when written) |
| SC-003 | Adding an MCP server and calling a read tool takes under 3 minutes. | T009 | `tests/015/…` (name when written) |
| SC-004 | Group-chat loop tests always stop within the configured limit. | T012 | `tests/015/…` (name when written) |
| SC-005 | Cross-member and cross-bot leak tests find 0 leaks. | T015 | `tests/015/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T021–T031 apply cross-cutting to all rows.
