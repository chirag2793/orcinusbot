# Traceability Matrix: Connector Framework

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and a concrete test or verification file. Update in the same PR as the test.

## Functional requirements

| Req | Summary | Tasks | Test / verification location |
| --- | --- | --- | --- |
| FR-001 | A `Connector` trait MUST wrap rmcp (confirm licence before dependency) so protocol churn is isolated. | T001, T004, T032 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/failure_injection_005.rs`, `tests/supplychain/connector_gates.rs` |
| FR-002 | Remote MCP servers run from the control plane; third-party stdio servers MUST run only inside a sandbox. | T010, T028 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/egress_005.rs` |
| FR-003 | OAuth MUST use PKCE with RFC 9728 discovery and Client ID Metadata Documents where supported; tokens only in the vault. | T006, T007, T025, T031 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/leak_canaries_005.rs`, `tests/security/failure_injection_005.rs`, `tests/security/fuzz_005.rs`, `tests/props/connectors.rs` |
| FR-004 | `connector.toml` MUST declare tools, risk classes, scopes, egress domains and publisher identity. | T002, T003, T025 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/props/connectors.rs`, `tests/security/fuzz_005.rs`, `crates/orcinus-mcp/fuzz/corpus/manifest/corpus.json` |
| FR-005 | Per-tool risk classes MUST default reads=allow, writes/sends=ask; per-bot grants; rate limits; full audit. | T008, T009, T025, T027 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/props/connectors.rs`, `tests/security/failure_injection_005.rs`, `crates/orcinus-mcp/benches/connector_bench.rs` |
| FR-006 | All connector output MUST be tagged untrusted (taint). | T004, T005, T028 | `crates/orcinus-mcp/tests/core_005.rs`, `crates/orcinus-search/tests/providers.rs`, `tests/security/failure_injection_005.rs` |
| FR-007 | Unsigned manifests MUST install as unverified and read-only; hosted blocks them. | T017 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/contract/migrations_005.rs` |
| FR-008 | Signed manifests MUST be verified, pinned by digest, countersigned after review; updates are proposals. | T002, T017, T018, T026 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/contract/migrations_005.rs`, `tests/props/connectors.rs` |
| FR-009 | Egress for connectors MUST be restricted to declared domains. | T010, T028 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/egress_005.rs` |
| FR-010 | A `SearchProvider` trait MUST allow swapping providers; results labelled untrusted. | T015, T028 | `crates/orcinus-search/tests/providers.rs`, `tests/security/failure_injection_005.rs` |
| FR-011 | `MediaGen` adapters MUST be classed as spend and respect budgets. | T020 | `crates/orcinus-mcp/tests/core_005.rs`, `connectors/mediagen.toml` |
| FR-012 | Hosted OAuth app verification MUST be tracked as a launch gate; self-host BYO OAuth supported. | T022, T031, T035 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/leak_canaries_005.rs`, `.github/workflows/nightly.yml` |
| FR-013 | Tool descriptions from third parties MUST be treated as untrusted and size-limited. | T005, T021, T025 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/props/connectors.rs`, `tests/security/fuzz_005.rs`, `crates/orcinus-mcp/fuzz/corpus/tool_description/corpus.json` |
| FR-014 | Constitution X: conformance test kit, fuzzed manifest parser, injection corpus for tool descriptions. | T003, T012, T021, T024, T025, T034 | `tests/security/fuzz_005.rs`, `crates/orcinus-mcp/fuzz/corpus/manifest/corpus.json`, `crates/orcinus-mcp/fuzz/corpus/oauth_redirect/corpus.json`, `crates/orcinus-mcp/fuzz/corpus/tool_description/corpus.json`, `crates/orcinus-mcp/fuzz/corpus/mcp_message/corpus.json`, `scripts/check-traceability.sh` |

## Success criteria

| Req | Summary | Tasks | Test / verification location |
| --- | --- | --- | --- |
| SC-001 | All first-wave connectors pass conformance in CI against recorded/mocked servers and weekly against live sandboxes. | T013–T015, T029, T033 | `crates/orcinus-mcp/tests/core_005.rs`, `crates/orcinus-search/tests/providers.rs`, `.github/workflows/ci.yml`, `.github/workflows/nightly.yml` |
| SC-002 | 0 tokens outside the vault (scan); revocation takes effect <= 5 s. | T007, T008, T031 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/leak_canaries_005.rs`, `tests/security/failure_injection_005.rs` |
| SC-003 | 100% of unsigned/tampered manifests rejected or read-only in the adversarial corpus. | T021, T025 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/fuzz_005.rs`, `crates/orcinus-mcp/fuzz/corpus/manifest/corpus.json` |
| SC-004 | Undeclared-egress attempts blocked 100%. | T010, T028 | `crates/orcinus-mcp/tests/core_005.rs`, `tests/security/egress_005.rs` |
| SC-005 | Install-to-first-call <= 2 min for first-wave connectors in usability test. | T016, T027 | `crates/orcinus-mcp/tests/core_005.rs`, `crates/orcinus-mcp/benches/connector_bench.rs`, `tests/bench/baselines.json` |

## Added by Phase Z (test hardening)
Tasks T025–T035 apply cross-cutting to all rows:
- Fuzz & property (`T025`): `tests/security/fuzz_005.rs`, `tests/props/connectors.rs`, `crates/orcinus-mcp/fuzz/fuzz_targets/manifest_parse.rs`, `crates/orcinus-mcp/fuzz/fuzz_targets/oauth_redirect.rs`, `crates/orcinus-mcp/fuzz/fuzz_targets/tool_desc.rs`, `crates/orcinus-mcp/fuzz/fuzz_targets/mcp_message.rs`
- Migrations (`T026`): `tests/contract/migrations_005.rs`
- Performance (`T027`): `crates/orcinus-mcp/benches/connector_bench.rs`, `tests/bench/baselines.json`, `scripts/check-bench.sh`
- Failure injection & egress (`T028`): `tests/security/failure_injection_005.rs`, `tests/security/egress_005.rs`
- Leak canaries (`T031`): `tests/security/leak_canaries_005.rs`
- Supply chain (`T032`): `tests/supplychain/connector_gates.rs`, `deny.toml`
- Nightly, cross-platform, quality gates, traceability, deferred tracks (`T029`, `T030`, `T033`, `T034`, `T035`): `.github/workflows/ci.yml`, `.github/workflows/nightly.yml`, `scripts/check-traceability.sh`, `specs/005-connector-framework/traceability.md`
