# Feature Specification: Agent Core

**Feature Branch**: `002-agent-core` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 001-core-platform-foundation | **README stage**: S1 remainder
**Input**: Agent core: bot CRUD, sessions/messages, LLM provider trait (API keys), usage metering, streaming checkpointed agent loop, chat over REST/WebSocket, live view and take-control (ControlLease), CDP accessibility snapshots, terminal view, idle suspend and browser caps, derived credentials. Out of scope: vault, approvals engine, connectors, routines.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Chat with a bot that works on its own computer (P1)
A user creates a bot, opens a session and asks it to open a website and summarise it. Replies stream in with a visible trace of tool calls.
**Why**: This is the product's core loop and the S1 exit test.
**Independent Test**: Create a bot, send "summarise example.org"; verify streamed answer and tool trace.
**Acceptance**:
1. **Given** a bot with a running sandbox, **When** the user sends a message, **Then** tokens stream over WebSocket and the final message is persisted.
2. **Given** a REST client, **When** it posts a message and polls, **Then** it receives the same final content.
3. **Given** a tool call, **When** it executes, **Then** the trace shows tool, arguments (redacted of secrets) and result summary.

### User Story 2 - Runs survive worker death (P1)
**Why**: Durable execution is a launch-grade requirement.
**Independent Test**: Start a multi-step run, kill the worker mid-step, observe resume.
**Acceptance**:
1. **Given** a run at step N, **When** the worker is killed, **Then** another worker resumes from the last checkpoint without repeating completed side effects.
2. **Given** a non-idempotent step in flight at kill time, **Then** the run pauses and reports uncertainty rather than blindly retrying.

### User Story 3 - Take control and hand back (P1)
**Acceptance**:
1. **Given** a live run, **When** a human takes the ControlLease, **Then** the agent pauses, human input reaches the desktop/terminal, and the grant is audited.
2. **Given** the human hands back, **Then** the agent resumes with a fresh snapshot.
3. **Given** a lease held by one user, **When** another requests it, **Then** it is denied unless the holder releases or the lease expires.

### User Story 4 - Choose and meter LLM providers (P2)
Connect Anthropic, OpenAI, Gemini, DeepSeek or an OpenAI-compatible/local endpoint by API key; see usage labelled provider-reported, computed or estimated.
**Acceptance**:
1. **Given** an EU org, **When** a BYO-key or non-EU provider is selected without waiver, **Then** it is blocked (001 residency rules).
2. **Given** a provider returns limit headers, **Then** they appear as "provider-reported"; token counts from responses as "computed"; price-table cost as "estimated".
3. **Given** a rate limit or failure, **Then** fallback follows the user-approved chain, never switching mid-call.
4. **Given** local and hosted models, **Then** both complete the S1 exit scenario.

### User Story 5 - Reliable page understanding (P2)
Accessibility snapshots give stable element refs that are re-validated before use.
**Acceptance**: a click on a stale ref is rejected and re-snapshotted; refs from another page/tab are refused.

### User Story 6 - Resource discipline (P3)
Idle bots suspend; browser/tab/CPU caps and host admission control prevent runaway use.
**Acceptance**: idle timers suspend and resume with state intact; the (N+1)th browser over cap is queued or refused with a clear error.

### Edge Cases
- Provider stream drops mid-message; duplicate delivery of a checkpointed step; lease holder disconnects; model returns malformed tool call; oversize tool output; sandbox dies during a run; clock skew between workers; user deletes a bot during a run.

## Requirements *(mandatory)*

- **FR-001**: Bots MUST support create, read, update, archive and delete with org scoping and audit.
- **FR-002**: Sessions and messages MUST be persisted per bot and org (subject-keyed for later erasure) and fetchable with pagination.
- **FR-003**: An `LlmProvider` trait MUST support streaming, tool calls, usage extraction and cancellation for Anthropic, OpenAI, Gemini, DeepSeek and OpenAI-compatible/local endpoints via API key only. Subscription sign-in and unofficial endpoints MUST NOT be used.
- **FR-004**: Provider selection MUST apply 001 `decide_provider` before any request; blocked providers MUST fail closed with an explanatory error.
- **FR-005**: Every usage figure MUST carry a label: provider-reported, computed or estimated; price tables MUST be versioned.
- **FR-006**: The agent loop MUST checkpoint after every step and resume from the last checkpoint on another worker; completed side effects MUST NOT repeat.
- **FR-007**: Chat MUST be available over REST and WebSocket with streaming, cancellation and reconnect-with-replay.
- **FR-008**: A `ControlLease` MUST ensure at most one controller per sandbox; taking it pauses the agent; all grants, releases and expiries MUST be audited.
- **FR-009**: Live view MUST be available in view-only and control modes through an authenticated stream proxy; control requires the lease.
- **FR-010**: CDP accessibility snapshots MUST expose element refs that are validated for page/frame/version before each action.
- **FR-011**: The sandbox terminal MUST be viewable; typing requires the lease.
- **FR-012**: Idle suspend (layered timers), browser/tab caps and host admission control MUST be configurable and enforced.
- **FR-013**: Derived credentials MUST scope per-bot access to platform services without exposing LLM keys to sandboxes.
- **FR-014**: LLM calls MUST run only in the control plane; sandboxes receive no provider keys (001 FR-028).
- **FR-015**: All tool output MUST be tagged untrusted (taint metadata recorded now; enforcement arrives in 003).
- **FR-016**: Default model and vision support: [NEEDS CLARIFICATION: default model per provider and whether screenshot/vision input is in v0.1.0 — README Q2].
- **FR-017**: Tests MUST be written first and map to this spec in a traceability matrix (Constitution X); parsers of provider streams MUST be fuzzed.

### Key Entities
Bot, Session, Message, Run, RunStep/Checkpoint, ToolCall, ControlLease, ProviderConnection, UsageRecord, PriceTable, Snapshot/ElementRef, DerivedCredential.

## Success Criteria *(mandatory)*
- **SC-001**: S1 exit scenario passes on hosted and local models: bot opens a site and returns a summary.
- **SC-002**: Killing a worker at any step (property/chaos test over 1,000 runs) never duplicates a completed side effect and ≥ 99% of runs resume.
- **SC-003**: Lease exclusivity holds under 100 concurrent contenders with zero double grants.
- **SC-004**: 100% of usage figures in API responses carry a label.
- **SC-005**: Streaming first token reaches the client ≤ 500 ms after provider first token (p95, excluding provider latency).
- **SC-006**: Stale or foreign element refs are rejected in 100% of test cases.
- **SC-007**: Zero provider keys present in any sandbox filesystem/environment (scan test).

## Assumptions
- Vault absent: provider keys are held by a minimal control-plane key store replaced by 003 vault; keys never logged (001 FR-031).
- Approvals absent: all tools default to a temporary allow-list suitable for dogfood only; real gating arrives in 003.
- Linux container driver only; Windows/macOS drivers are 006.
