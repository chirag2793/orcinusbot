# Feature Specification: Reach: Chat Apps, Group Chats & Your Own Tools

**Feature Branch**: `015-reach-teams-own-tools` | **Created**: 2026-12-08 | **Status**: Draft
**Depends on**: 005, 006, 014 | **README stage**: S3–S6 | **Build order**: 4 of the revised order
**Input**: Message your bot from Slack (then Teams), put several bots in one chat, share a bot with your team, and connect your own MCP servers.

## Why this spec exists
005 lists Slack as a tool a bot can use, not a place where people talk to it. No spec covers several bots in one conversation, a bot shared by a team, or a user adding an MCP server of their own.

## User Scenarios & Testing *(mandatory)*

### US1 - Message your bot from Slack (P1)
**Independent Test**: Link a Slack account, send a direct message, get a reply from a bot.
**Acceptance**:
1. **Given** a linked account, **When** the person messages or mentions the bot, **Then** the run starts and replies go to the same thread and appear in the web chat.
2. **Given** an unlinked Slack user, **Then** nothing runs.
3. **Given** a self-hosted install with no open ports, **Then** it still works through an outbound connection.
4. **Given** an approval, **Then** low-risk actions can be decided in Slack by the linked owner; destructive, spend, credential and new-origin secret actions open the web app.

### US2 - Add your own MCP server (P1)
**Acceptance**: paste a remote URL (OAuth or token) or choose a local command, which runs only inside a sandbox; its tools are listed with risk classes; it is marked unverified and read-only until verified (005 FR-007); grants are per bot.

### US3 - Several bots in one chat (P2)
**Acceptance**: a person adds bots to a conversation and addresses one by name; each bot keeps its own permissions; one bot's message is outside content to another; turn and budget limits stop loops and say why.

### US4 - A bot shared with a team (P3)
**Acceptance**: an owner shares a bot with members as user or manager; each person's private conversations stay private; approvals go to someone with the right to give them; sharing and removal are audited.

### US5 - Microsoft Teams (P3)
**Acceptance**: as US1 on Teams. [NEEDS CLARIFICATION: Teams needs a publicly reachable endpoint. Proposed: hosted edition only until the 012 relay exists.]

### Edge Cases
Duplicate or out-of-order events; message edited or deleted after a run started; account unlinked mid-run; channel with people who are not linked; MCP server changes its tools after approval; MCP server returns enormous output; two bots addressing each other; member removed while approval is pending.

## Requirements *(mandatory)*
- **FR-001**: A chat-app adapter MUST authenticate every inbound event and de-duplicate by event id.
- **FR-002**: Account linking MUST be started from a signed-in web session with a one-time, short-lived code; unlinked senders MUST NOT start runs.
- **FR-003**: Only the linked sender's own message is an instruction; other people's messages, quoted text, files and channel history MUST be treated as untrusted data.
- **FR-004**: Approvals from a chat app MUST be limited to classes that are safe to decide without the app; destructive, spend, credential change and new-origin secret use MUST require the web or mobile app.
- **FR-005**: Self-host Slack MUST use an outbound connection and require no inbound port.
- **FR-006**: Content sent to a chat app MUST pass the same secret redaction as the trace, and provider residency rules (003) MUST be applied and disclosed at link time.
- **FR-007**: User-added MCP servers MUST follow 005: remote from the control plane with egress limits, stdio only in a sandbox, unverified is read-only, tool descriptions untrusted.
- **FR-008**: A change in a server's tool list or schema MUST suspend the changed tools until the user accepts it.
- **FR-009**: In group chats each bot MUST act only under its own grants, and messages between bots MUST be tainted; turn count and budget MUST be hard-limited.
- **FR-010**: Shared bots MUST have explicit roles; conversations, memories and vault grants MUST NOT leak between members.
- **FR-011**: Linking, unlinking, adding servers, sharing and chat-app decisions MUST be audited without message content.
- **FR-012**: Writes from the owner's own MCP server: [NEEDS CLARIFICATION: 005 FR-007 makes them read-only, which limits the value of adding your own server. Allowing writes with per-call approval for a self-host owner would change that rule and needs an explicit owner decision. This spec keeps the rule.]
- **FR-013**: Constitution X: forged-event, replay and linking attacks; injection corpus for chat and tool text; loop tests.

### Key Entities
ChannelInstall, ChannelIdentity, LinkCode, ChannelThread, CustomMcpServer, ToolPin, Conversation participants, BotShare.

## Success Criteria
- **SC-001**: Forged, replayed and unlinked events start 0 runs.
- **SC-002**: A Slack message gets a first reply within 5 s plus model time (p95).
- **SC-003**: Adding an MCP server and calling a read tool takes under 3 minutes.
- **SC-004**: Group-chat loop tests always stop within the configured limit.
- **SC-005**: Cross-member and cross-bot leak tests find 0 leaks.

## Assumptions
- Slack first. Other messengers are not planned here.
- Bot-to-bot hiring with contracts stays in 010; group chat does not delegate authority.
