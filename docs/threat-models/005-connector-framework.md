# Threat Model: Connector Framework & Catalog (`005-connector-framework`)

**Scope**: Builds on [001 Threat Model](../threat-model.md), [002 Threat Model](002-agent-core.md), [003 Threat Model](003-vault-policy-approvals.md), and [004 Threat Model](004-web-ui.md). Covers the `Connector` trait & `rmcp` adapter (`orcinus-mcp`), OAuth 2.1 PKCE + RFC 9728 + CIMD + Vault token storage, signed/countersigned `connector.toml` manifests & trust-root rotation, tool risk classification (`R4`), tool-description sanitisation (`R5`), connector egress allow-lists & sandboxed stdio runner (`R6`), rate limiting/circuit breaking (`R7`), search providers (`orcinus-search`), and first-wave / batch-2 / first-party connectors (`orcinus-mcp-first`).

## 1. Trust Boundaries & Data Flows

1. **Control Plane (`orcinus-mcp`) ↔ Remote / Sandboxed MCP Servers**:
   - Remote MCP servers run over TLS 1.3 (`rustls` + `ring`) through the control-plane egress guard (`is_denied_ip` + manifest `[egress].domains` allow-list + DNS rebinding check).
   - Third-party `stdio` MCP servers never execute unsandboxed on the host; they launch via `StdioSandboxRunner` with isolated network restricted strictly to declared `[egress].domains`.
2. **OAuth 2.1 PKCE / RFC 9728 / CIMD ↔ `orcinus-vault`**:
   - Authorization uses PKCE (`S256`), cryptographically random `state`, and exact redirect URI matching.
   - Access tokens, refresh tokens, and BYO OAuth client secrets are sealed in `orcinus-vault` (`VaultService::put_secret`) and referenced solely by `token_secret_id` in `connector_installs` (zero plaintext tokens in connector tables, logs, `Debug` impls, or errors).
   - Refresh failures transition `connector_installs.state` to `needs_reauth` fail-closed.
3. **Marketplace Listings & Trust Roots ↔ `connector_installs`**:
   - Canonical manifest bytes are hashed with SHA-256 (`manifest_digest`) and verified with Ed25519 publisher `signature` + OrcinusBot `countersignature` against active `trust_roots`.
   - Call-time enforcement verifies `connector_installs.pinned_digest == listing.manifest_digest`; updates are surfaced as explicit `UpdateProposal`s (never silent auto-upgrades or downgrades).
   - Hosted edition blocks `trust = 'unverified'`; self-host allows unverified only with forced `read`-only risk or blocks when `EnterprisePolicyLock.require_verified_marketplace` is enabled.
4. **Connector Tool Descriptions & Outputs ↔ Agent Policy Engine (`orcinus-approvals`)**:
   - Tool descriptions from external MCP servers are untrusted: truncated, stripped of control/bidi characters, and wrapped in untrusted delimiters.
   - Unknown tools and annotation mismatches (`manifest.read_only == true` vs MCP `readOnlyHint == false`) default to `ExternalWrite` (`Ask`).
   - Every `ConnectorOutput` and `SearchResponse` is structurally marked `tainted = true`, propagating run taint into 003 policy evaluation.

---

## 2. STRIDE Analysis

| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | OAuth redirect hijack / CSRF `state` forgery, spoofed manifest publisher, or compromised trust root | PKCE `S256`, constant-time `state` check, exact redirect URI equality, Ed25519 signature + countersignature verification against non-revoked `trust_roots`, trust-root rotation/revocation | OAuth mock IdP suite (`T006`), signature & rotation tests (`T002`, `T018`, `T021`) |
| **Tampering** | Tampered `connector.toml`, manifest downgrade/replay, tool annotation spoofing (`readOnlyHint`), or prompt injection in tool descriptions | Canonical TOML + SHA-256 `pinned_digest` checked on every call, monotonic version/replay rejection, R4 annotation-mismatch -> `Ask`, R5 description sanitizer + untrusted delimiters | Adversarial marketplace & injection corpus (`T002`, `T005`, `T021`, `SC-003`), fuzz targets (`T025`) |
| **Repudiation** | Unrecorded connector install, grant, revocation, tool call, or trust-root rotation | Zero-PII audit events (`connector.install`, `connector.oauth.connect`, `connector.grant.create`, `connector.grant.revoke`, `connector.call`, `connector.trust_root.rotate`) | Grant & policy audit tests (`T008`, `T018`) |
| **Information Disclosure** | OAuth access/refresh tokens or client secrets leaking in DB tables, `Debug`, logs, errors, or prompts | `token_secret_id` FK to `secrets` only; `[REDACTED]` `Debug` impls & `Zeroizing` wrappers; canary scans across logs, traces, errors, panics | Vault-only token scan & leak canaries (`T007`, `T031`, `SC-002`) |
| **Denial of Service** | 429 retry storms, upstream hangs, giant tool outputs, or KMS/DB outage causing silent fallback | `governor` token buckets per `(org, connector, tool)`, `Retry-After` jitter + circuit breaker, output byte cap, fail-closed errors | Rate limit & failure-injection suites (`T009`, `T023`, `T028`) |
| **Elevation of Privilege** | Undeclared SSRF/metadata egress, unsandboxed stdio execution, revoked grant still usable, or `MediaGen` bypassing budget | Manifest `[egress].domains` + `is_denied_ip` + DNS rebinding guard, `StdioSandboxRunner`, immediate grant revocation check (`<= 5s`), `MediaGen` `RiskClass::Spend` + `BudgetRepo` | Egress block suite (`T010`, `SC-004`), grant revocation (`T008`, `SC-002`), MediaGen budget test (`T020`) |

---

## 3. Residual Risks & Review Schedule

| ID | Residual Risk | Mitigation / Rationale | Owner | Review Date |
| --- | --- | --- | --- | --- |
| RR-005-01 | Hosted OAuth app verification (Google, Slack, GitHub, Microsoft) depends on external provider review timelines | Tracked in launch gate (`plan.md` §7 / `T022`); self-host BYO OAuth (`US5`) unblocks local/dev adoption immediately | `@chirag2793` | 2027-03-01 |
| RR-005-02 | Upstream third-party MCP tool schemas or API contracts can drift without notice | Weekly live-sandbox contract & schema-drift jobs in `nightly.yml` (`T029`), failing closed on validation errors | `@chirag2793` | 2027-03-01 |
| RR-005-03 | Compromised verified publisher submitting malicious updates or subtle prompt-injection text | Dual signature (publisher + OrcinusBot countersignature), update-as-proposal (pinned digests), R5 sanitizer, and mandatory structural `tainted = true` on all outputs | `@chirag2793` | 2027-03-01 |
