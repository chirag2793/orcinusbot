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
- **R1 rmcp**: confirm licence file and maintenance; wrap behind `Connector`; pin version; vendor a thin fallback client only if blocked.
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

## Complexity Tracking
Three new crates beyond 001 layout: `orcinus-mcp-first`, `orcinus-search`, `orcinus-mcp-kit` — justified to keep first-party code and test harness out of the core trait crate.
