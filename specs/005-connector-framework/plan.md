# Implementation Plan: Connector Framework & Catalog

**Branch**: `005-connector-framework` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 003
Research, contracts, quickstart and test strategy are §3–§6.

## Summary
An MCP-first connector layer: one `Connector` trait, OAuth 2.1 + PKCE with vault-held tokens, a signed `connector.toml` manifest, per-tool risk classes feeding the 003 policy engine, per-connector egress allow-lists, a first wave of seven services plus search providers, batch 2, and a signed marketplace.

## Technical Context
**Deps**: `rmcp` (licence check = first task), `oauth2`, `reqwest`, `toml`, `serde`, `ed25519-dalek`, `jsonschema`, `governor` (rate limits). **Storage**: tables in data-model.md. **Perf**: connector call overhead ≤ 50 ms p95 excluding upstream.

## Constitution Check
I Pass (tokens only in vault). II Pass (all output tainted; tool descriptions untrusted). III Pass (stdio servers in sandbox; egress allow-lists). IV Pass (trait). V Pass (grants per bot). VI Pass. VII Pass (EU residency of connector metadata; provider ZDR n/a). VIII Pass. IX Pass (signed manifests, digest pins). X Pass.

## Project Structure
```text
crates/orcinus-mcp/        # connector.rs (trait), rmcp_adapter.rs, oauth/{pkce,discovery,cimd}.rs, manifest/{schema,verify}.rs,
                           # risk.rs, ratelimit.rs, egress.rs, stdio_sandbox.rs, marketplace/{listing,install}.rs
crates/orcinus-mcp-first/  # first-party connectors: discord.rs, meet.rs, mediagen/*.rs
crates/orcinus-search/     # SearchProvider trait + ddg, tavily, brave, exa, firecrawl, youcom
crates/orcinus-mcp-kit/    # conformance kit + mock MCP server + mock IdP (dev-dependency)
connectors/*.toml          # catalog manifests (endpoints as data)
```

## 3. Research Decisions
- **R1 rmcp**: verified `rmcp` `3.12.1` (`Apache-2.0` / MIT relicensing transition, active upstream `https://github.com/modelcontextprotocol/rust-sdk/`, MSRV `1.88`, compatible with workspace MSRV `1.100` and `deny.toml` allowed licences); wrapped behind `orcinus_mcp::Connector` trait; pinned in workspace `Cargo.toml` (`features = ["client", "server", "transport-async-rw", "transport-streamable-http-client", "transport-streamable-http-client-reqwest", "reqwest-tls-no-provider", "base64", "uuid", "chrono"]`). Also verified `oauth2 = 5.0.0` (MIT/Apache-2.0), `governor = 0.10.4` (MIT), `ed25519-dalek = 3.0.0` (BSD-3-Clause), `jsonschema = 0.64.1` (MIT, `default-features = false` + `idna`), and `toml = 1.2.3+spec-1.1.0`.
- **R2 OAuth**: PKCE + `state` + exact redirect match; RFC 9728 protected-resource metadata discovery; CIMD support; refresh tokens in vault; refresh failure ⇒ connector `needs_reauth`, runs get a clear error not a retry loop.
- **R3 Manifest**: TOML with `[connector] id,name,publisher,version`, `[transport]`, `[auth]`, `[egress] domains=[]`, `[[tool]] name,risk_class,idempotent`, `[permissions]`. Canonical bytes = TOML re-serialised canonically; signature ed25519 over SHA-256 digest; countersignature by us after review; trust roots shipped in app and rotated via signed update.
- **R4 Risk classification**: unknown tools default `write` (ask); read-only only if manifest says so **and** MCP tool annotation (`readOnlyHint`) agrees; mismatch ⇒ treated as write.
- **R5 Tool descriptions**: length-capped, stripped of control chars, labelled untrusted, never concatenated into system prompts without delimiters; injection corpus in tests.
- **R6 Egress**: connector HTTP goes through the control-plane egress proxy with the manifest's domain allow-list; stdio servers get sandbox network with only those domains.
- **R7 Rate limits**: per (org, connector, tool) token buckets + honour upstream 429/`Retry-After` with jitter; circuit breaker after N failures.
- **R8 Hosted OAuth verification**: tracked as a launch gate task with owner/legal entity (README open question 2); BYO OAuth app supported in local edition via config.

## 4. Contracts (summary)
`Connector{id, tools()->Vec<ToolSpec>, call(ctx, tool, args)->ToolOutput, health()}`; `ToolOutput{content, tainted=true}`; `Manifest::verify(trust_roots)->Verified|Unverified`; REST `/v1/connectors` (catalog), `/v1/connectors/{id}/install|connect|revoke`, `/v1/bots/{id}/grants`; conformance kit trait `ConformanceCase`.

## 5. Quickstart
`cargo test -p orcinus-mcp-kit` (mock servers); `ORCINUS_BYO_OAUTH=… cargo run -p server-local` then connect GitHub in dev; marketplace dev: `cargo run -p orcinus-mcp --bin sign-manifest -- connectors/github.toml`.

## 6. Test Strategy (delta)
Conformance kit for every connector (auth, list tools, read, gated write, 429 handling, revoke). Fuzz manifest parser and OAuth redirect handling. Injection corpus for tool descriptions/outputs. Signature tamper tests, downgrade/replay of listings. Egress enforcement tests (undeclared domain blocked). Weekly live-sandbox contract runs for first-wave services. Token-leak scan.

## 7. Security, Threat Model & OAuth Launch Gate Tracking
- Threat model: [docs/threat-models/005-connector-framework.md](../../docs/threat-models/005-connector-framework.md) (STRIDE analysis and residual risks `RR-005-01`–`RR-005-03`, owner `@chirag2793`, review date `2027-03-01`).
- Hosted OAuth app verification tracking (`T022`, owner `@chirag2793`, legal entity: OrcinusBot Inc. / EU verification dossier):
  - **GitHub OAuth / GitHub App**: scope `repo:status`, `read:user`; owner `@chirag2793`; target pre-alpha gate `2027-01-15`; local BYO OAuth supported via `ByoOAuthConfig`.
  - **Slack OAuth v2**: scopes `channels:read`, `chat:write`; owner `@chirag2793`; target pre-alpha gate `2027-01-22`; local BYO OAuth supported.
  - **Google (Gmail & Calendar) CASA / Restricted Scopes**: scopes `gmail.readonly`, `gmail.send`, `calendar.events`; owner `@chirag2793`; target GA gate `2027-02-15` (external CASA Tier 2 audit); local BYO OAuth supported.
  - **Microsoft Graph (Outlook)**: scopes `Mail.Read`, `Mail.Send`, `Calendars.ReadWrite`; owner `@chirag2793`; target GA gate `2027-02-15`; local BYO OAuth supported.

## Complexity Tracking
Three new crates beyond 001 layout: `orcinus-mcp-first`, `orcinus-search`, `orcinus-mcp-kit` — justified to keep first-party code and test harness out of the core trait crate.
