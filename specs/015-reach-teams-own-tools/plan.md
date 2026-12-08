# Implementation Plan: Reach: Chat Apps, Group Chats & Your Own Tools

**Branch**: `015-reach-teams-own-tools` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **Depends on**: 005, 006, 014
Research, contracts, quickstart, test strategy: §3–§6.

## Summary
A channel adapter layer that turns chat-app messages into runs, a screen for adding MCP servers on the existing connector framework, multi-bot conversations, and bot sharing.

## Technical Context
**Deps**: Slack Socket Mode and Web API over existing HTTP and WebSocket clients; existing MCP adapter. Check licences before any SDK. **Perf**: routing overhead ≤ 200 ms p95.

## Constitution Check
I Pass (tokens only in the vault). II Pass (only the linked sender instructs; bot and tool text tainted). V Pass (linked identity, per-bot grants, roles). VII: chat apps are third-party processors, disclosed at link time. VIII Pass. IX: unverified servers read-only. X Pass.

## Project Structure
```text
crates/orcinus-channels/   # adapter.rs (trait), slack/{socket,events,format}.rs, link.rs, approvals.rs
crates/orcinus-mcp/        # user-added servers, tool pinning
crates/orcinus-agent/      # multi-participant conversations, limits, sharing
apps/web/src/features/     # channels, add-server, participants, sharing
```

## 3. Research Decisions
- **R1 Slack transport**: Socket Mode for self-host (outbound only); Events API with signature checks for hosted.
- **R2 Linking**: one-time code shown in the web app and sent to the bot in a direct message; expires in 10 minutes.
- **R3 Approvals in Slack**: buttons only for the `write` class on connected apps; the server re-checks class, identity and expiry on every click.
- **R4 Tool pinning**: store a digest of each tool's name, description and schema; a change suspends that tool.
- **R5 Group limits**: default 8 bot turns per human message and the lowest participating budget; both configurable downward, upper bound fixed.

## 4. Contracts
`ChannelAdapter{receive, post, update}`; REST `/v1/channels`, `/v1/channels/link`, `/v1/mcp-servers`, `/v1/conversations/{id}/participants`, `/v1/bots/{id}/shares`.

## 5. Quickstart
Create a Slack app in a test workspace, store its tokens in the vault, link from the web app, send a direct message.

## 6. Test Strategy (delta)
A fake Slack server for CI; a real test workspace for the exit run; a hostile MCP server fixture; multi-member leak tests.

## Risks
Message text leaves your machine when a chat app is used. A chat account takeover gives access to the linked bot, which is why risky decisions stay in the app.

## Complexity Tracking
One new crate for channel adapters keeps third-party formats out of the agent loop.
