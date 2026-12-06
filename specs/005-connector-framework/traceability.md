# Traceability Matrix: Connector Framework

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | A `Connector` trait MUST wrap rmcp (confirm licence before dependency) so protocol churn is isolated. | T001, T004 | `tests/004/…` (name when written) |
| FR-002 | Remote MCP servers run from the control plane; third-party stdio servers MUST run only inside a sandbox. | T010 | `tests/004/…` (name when written) |
| FR-003 | OAuth MUST use PKCE with RFC 9728 discovery and Client ID Metadata Documents where supported; tokens only in t | T006, T007 | `tests/004/…` (name when written) |
| FR-004 | `connector.toml` MUST declare tools, risk classes, scopes, egress domains and publisher identity. | T002, T003 | `tests/004/…` (name when written) |
| FR-005 | Per-tool risk classes MUST default reads=allow, writes/sends=ask; per-bot grants; rate limits; full audit. | T008, T009 | `tests/004/…` (name when written) |
| FR-006 | All connector output MUST be tagged untrusted (taint). | T004, T005 | `tests/004/…` (name when written) |
| FR-007 | Unsigned manifests MUST install as unverified and read-only; hosted blocks them. | T017 | `tests/004/…` (name when written) |
| FR-008 | Signed manifests MUST be verified, pinned by digest, countersigned after review; updates are proposals. | T002, T017, T018 | `tests/004/…` (name when written) |
| FR-009 | Egress for connectors MUST be restricted to declared domains. | T010 | `tests/004/…` (name when written) |
| FR-010 | A `SearchProvider` trait MUST allow swapping providers; results labelled untrusted. | T015 | `tests/004/…` (name when written) |
| FR-011 | `MediaGen` adapters MUST be classed as spend and respect budgets. | T020 | `tests/004/…` (name when written) |
| FR-012 | Hosted OAuth app verification MUST be tracked as a launch gate; self-host BYO OAuth supported. | T022 | `tests/004/…` (name when written) |
| FR-013 | Tool descriptions from third parties MUST be treated as untrusted and size-limited. | T005, T021 | `tests/004/…` (name when written) |
| FR-014 | Constitution X: conformance test kit, fuzzed manifest parser, injection corpus for tool descriptions. | T003, T012, T021, T024 | `tests/004/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | All first-wave connectors pass conformance in CI against recorded/mocked servers and weekly against live sandb | T013–T015 | `tests/004/…` (name when written) |
| SC-002 | 0 tokens outside the vault (scan); revocation takes effect ≤ 5 s. | T007, T008 | `tests/004/…` (name when written) |
| SC-003 | 100% of unsigned/tampered manifests rejected or read-only in the adversarial corpus. | T021 | `tests/004/…` (name when written) |
| SC-004 | Undeclared-egress attempts blocked 100%. | T010 | `tests/004/…` (name when written) |
| SC-005 | Install-to-first-call ≤ 2 min for first-wave connectors in usability test. | T016 | `tests/004/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T025–T035 apply cross-cutting to all rows: fuzz/property (T025), migrations (T026), performance (T027), failure injection (T028), nightly (T029), cross-platform (T030), leak canaries (T031), supply chain (T032), quality gates (T033), traceability (T034), deferred tracks (T035).
