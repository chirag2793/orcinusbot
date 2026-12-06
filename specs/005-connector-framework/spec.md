# Feature Specification: Connector Framework & Catalog

**Feature Branch**: `005-connector-framework` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 003 (vault, policy, approvals) | **README stages**: S2 (first wave), S6 (batch 2, marketplace)
**Input**: MCP-first `Connector` trait over rmcp; OAuth 2.1 PKCE; `connector.toml`; per-bot grants; per-tool risk classes; rate limits; audit; unsigned = unverified read-only; first-wave and batch-2 catalog; SearchProvider providers; public marketplace with signed/countersigned manifests, declared egress, org-scoped install.

## User Scenarios & Testing *(mandatory)*

### US1 - Connect a service and use it safely (P1)
**Independent Test**: Connect GitHub via OAuth, grant a bot read access, have it list issues; attempt a write and see approval.
**Acceptance**:
1. **Given** a catalog entry, **When** an admin connects via OAuth 2.1 + PKCE, **Then** tokens are stored only in the vault.
2. **Given** a granted bot, **When** it calls a read tool, **Then** it succeeds without approval; a write/send tool asks.
3. **Given** a grant revoked, **Then** the next call fails immediately.

### US2 - First-wave catalog (P1)
Gmail, Google Calendar, GitHub, Notion, Linear, Slack and swappable web search (DuckDuckGo default, Tavily, Brave, Exa, Firecrawl, You.com).
**Acceptance**: each connector passes a conformance suite (auth, list tools, a read, a gated write, rate-limit handling, revocation); search results are always labelled untrusted.

### US3 - Batch 2 (P2)
Outlook, Calendly, Granola, Google Meet, Discord, Figma, Canva, MediaGen (spend risk class). Same conformance suite.

### US4 - Public marketplace (P2)
**Acceptance**:
1. **Given** a signed manifest countersigned by us, **Then** install is org-scoped, then granted per bot.
2. **Given** an unsigned/unverified listing, **Then** it installs read-only (self-host) or is blocked (hosted).
3. **Given** a connector tries to reach an undeclared domain, **Then** egress denies it.
4. **Given** an `EnterprisePolicyLock` requiring verified listings, **Then** unverified listings cannot install.

### US5 - Bring your own OAuth app (P3)
Self-host users can configure their own OAuth app while hosted verification is pending.

### Edge Cases
Token refresh failure/revocation upstream; provider rate limits and 429 storms; MCP server schema drift; malicious tool descriptions (injection); stdio server crash; marketplace manifest downgrade/replay; OAuth redirect hijack; very large tool outputs.

## Requirements *(mandatory)*
- **FR-001**: A `Connector` trait MUST wrap rmcp (confirm licence before dependency) so protocol churn is isolated.
- **FR-002**: Remote MCP servers run from the control plane; third-party stdio servers MUST run only inside a sandbox.
- **FR-003**: OAuth MUST use PKCE with RFC 9728 discovery and Client ID Metadata Documents where supported; tokens only in the vault.
- **FR-004**: `connector.toml` MUST declare tools, risk classes, scopes, egress domains and publisher identity.
- **FR-005**: Per-tool risk classes MUST default reads=allow, writes/sends=ask; per-bot grants; rate limits; full audit.
- **FR-006**: All connector output MUST be tagged untrusted (taint).
- **FR-007**: Unsigned manifests MUST install as unverified and read-only; hosted blocks them.
- **FR-008**: Signed manifests MUST be verified, pinned by digest, countersigned after review; updates are proposals.
- **FR-009**: Egress for connectors MUST be restricted to declared domains.
- **FR-010**: A `SearchProvider` trait MUST allow swapping providers; results labelled untrusted.
- **FR-011**: `MediaGen` adapters MUST be classed as spend and respect budgets.
- **FR-012**: Hosted OAuth app verification MUST be tracked as a launch gate; self-host BYO OAuth supported.
- **FR-013**: Tool descriptions from third parties MUST be treated as untrusted and size-limited.
- **FR-014**: Constitution X: conformance test kit, fuzzed manifest parser, injection corpus for tool descriptions.

### Key Entities
Connector, Manifest, Listing, Publisher, Signature/Countersignature, OAuthApp, ConnectorInstall (org), Grant (bot), ToolRisk, SearchProvider.

## Success Criteria
- **SC-001**: All first-wave connectors pass conformance in CI against recorded/mocked servers and weekly against live sandboxes.
- **SC-002**: 0 tokens outside the vault (scan); revocation takes effect ≤ 5 s.
- **SC-003**: 100% of unsigned/tampered manifests rejected or read-only in the adversarial corpus.
- **SC-004**: Undeclared-egress attempts blocked 100%.
- **SC-005**: Install-to-first-call ≤ 2 min for first-wave connectors in usability test.

## Assumptions
- Official MCP endpoints per README (checked 4 Dec 2026) may change; endpoint list lives in config, not code.
- Google, Slack, GitHub and Microsoft app verification has external latency and may delay hosted availability.
