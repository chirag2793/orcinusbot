# Traceability Matrix: Vault, Policy & Approvals

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | Vault MUST envelope-encrypt (XChaCha20-Poly1305) with per-org and per-subject DEKs wrapped by KMS (hosted) or | T001–T003 | `crates/orcinus-vault/tests/crypto_core.rs`, `crates/orcinus-vault/tests/kms_backend.rs` |
| FR-002 | Models MUST only see handles; values MUST be released only to sandboxd for a single fill after origin check, g | T013–T015 | `crates/orcinus-vault/tests/vault_fill.rs`, `tests/security/secret_fill_canaries.rs` |
| FR-003 | Grants MUST be per bot, per origin, revocable, and audited; no secret value MAY appear in logs, traces, notifi | T013, T015 | `crates/orcinus-vault/tests/vault_fill.rs`, `tests/security/secret_fill_canaries.rs` |
| FR-004 | The policy engine MUST be deny-first and fail-closed with a dry-run mode; inputs are tool, risk class, bot, or | T007, T008 | `crates/orcinus-approvals/tests/policy_props.rs` |
| FR-005 | Risk classes MUST default: reads allow; external writes, sends, spend, secret use, irreversible actions ask; c | T008 | `crates/orcinus-approvals/tests/policy_props.rs` |
| FR-006 | Taint MUST be tracked structurally from any untrusted source; tainted runs need approval for outward writes an | T009 | `crates/orcinus-tools/tests/taint_props.rs`, `crates/orcinus-agent/tests/approvals_suspend_resume.rs` |
| FR-007 | Approvals MUST support once/this run/always, expiry, signed decisions, notifications, and suspended runs MUST | T010, T011 | `crates/orcinus-approvals/tests/approvals_queue.rs`, `crates/orcinus-agent/tests/approvals_suspend_resume.rs` |
| FR-008 | Reversible tokenization MUST apply to all non-local LLM egress; re-hydration only at policy-approved execution | T016, T017 | `crates/orcinus-tools/tests/tokenize_golden.rs`, `crates/orcinus-agent/tests/tokenization_egress.rs` |
| FR-009 | Fail-closed ZDR/residency routing MUST consume `provider_zdr_policies` with signed waivers. | T018 | `crates/orcinus-llm/tests/zdr_policy_store.rs` |
| FR-010 | Budget caps MUST reserve-then-settle and never be exceeded by concurrent runs by more than one in-flight reser | T019 | `tests/integration/budget_concurrency.rs`, `tests/integration/budget_and_limits.rs` |
| FR-011 | Every decision (policy, approval, grant, fill, erasure) MUST be appended to the 001 audit chain (zero PII). | T006, T010, T014 | `crates/orcinus-store/src/contract/mod.rs`, `crates/orcinus-store/tests/audit_props.rs` |
| FR-012 | Erasure MUST implement synchronous O(1) shredding, out-of-band tombstones, async idempotent compaction, and DR | T021–T025 | `crates/orcinus-vault/tests/gdpr_erasure.rs`, `tests/integration/gdpr.rs` |
| FR-013 | Media retention TTL purge (default 7 days) MUST run via the reaper and respect per-org `retention_policies`. | T023 | `crates/orcinus-scheduler/tests/reaper_ttl.rs` |
| FR-014 | A usage/limits API MUST expose labelled figures and fallback-chain configuration for the UI. | T020 | `tests/integration/budget_and_limits.rs` |
| FR-015 | Chain-key rotation policy MUST be decided and implemented [NEEDS CLARIFICATION: rotation cadence and re-wrap p | T006, T027 | `crates/orcinus-store/tests/audit_props.rs`, `crates/orcinus-store/src/contract/mod.rs`, `tests/contract/migrations_003.rs` |
| FR-016 | Constitution X: tests first, traceability matrix, fuzz tokenization and policy inputs. | T007, T012, T016, T028 | `crates/orcinus-vault/tests/origin_fuzz_10k.rs`, `crates/orcinus-tools/fuzz/fuzz_targets/pii_detect.rs`, `crates/orcinus-approvals/fuzz/fuzz_targets/policy_rule.rs`, `scripts/check-traceability.sh` |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | Seeded canary secrets never appear in any model prompt, log, trace, notification or error (automated scan, 0 h | T015 | `tests/security/secret_fill_canaries.rs` |
| SC-002 | 100% of tainted-run outward writes/fills require approval in the adversarial suite. | T007–T010 | `crates/orcinus-approvals/tests/policy_props.rs`, `crates/orcinus-agent/tests/approvals_suspend_resume.rs` |
| SC-003 | After erasure, 0 recoverable subject bytes in DB, indexes, object storage and restored backups; audit chain ve | T025 | `crates/orcinus-vault/tests/gdpr_erasure.rs`, `tests/integration/gdpr.rs` |
| SC-004 | Sync erasure completes in O(1) (< 1 s regardless of data volume); reaper completes within the configured windo | T022 | `crates/orcinus-vault/tests/gdpr_erasure.rs`, `tests/integration/gdpr.rs` |
| SC-005 | Fill never succeeds on a non-bound origin across 10,000 fuzzed origin variants (homograph, subdomain, redirect | T012 | `crates/orcinus-vault/tests/origin_fuzz_10k.rs` |
| SC-006 | Budget overrun ≤ one in-flight reservation under 100 concurrent runs. | T019 | `tests/integration/budget_concurrency.rs` |
| SC-007 | Approval decision to run resume ≤ 2 s p95. | T011 | `crates/orcinus-agent/tests/approvals_suspend_resume.rs` |

## Added by Phase Z (test hardening)
Tasks T029–T039 apply cross-cutting to all rows:
- Property/fuzz (`T029`): `tests/props/mod.rs`, `crates/orcinus-core/fuzz/fuzz_targets/origin_match.rs`, `crates/orcinus-tools/fuzz/fuzz_targets/pii_detect.rs`, `crates/orcinus-approvals/fuzz/fuzz_targets/policy_rule.rs`, `crates/orcinus-approvals/fuzz/fuzz_targets/approval_env.rs`
- Migrations & differential (`T026`, `T030`): `tests/contract/migrations_003.rs`, `tests/contract/differential_003.rs`
- Performance (`T031`): `crates/orcinus-agent/benches/vault_policy_bench.rs`, `tests/bench/baselines.json`, `scripts/check-bench.sh`
- Failure injection (`T032`): `tests/security/failure_injection_003.rs`
- Leak canaries (`T035`): `tests/security/leak_canaries_003.rs`, `tests/security/secret_fill_canaries.rs`
- Nightly, cross-platform, supply chain, quality, traceability, deferred tracks (`T033`, `T034`, `T036–T039`): `.github/workflows/ci.yml`, `.github/workflows/nightly.yml`, `scripts/check-traceability.sh`, `specs/003-vault-policy-approvals/README.md`
