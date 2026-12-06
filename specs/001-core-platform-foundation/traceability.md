# Traceability Matrix: Core Platform Foundation

Source of truth for T069 / `scripts/check-traceability.sh`: every FR and SC row must name at least one test file and the task that creates it. Update in the same PR as the test.

## Functional requirements

| Req | Summary | Tasks | Test files (planned) |
| --- | --- | --- | --- |
| FR-001 | Workspace with named crates | T003–T005 | CI `cargo check --workspace` |
| FR-002 | Edition via features only | T005, T007, T009 | `tests/security/edition_features.rs`, `scripts/check-no-edition-cfg.sh` |
| FR-003 | Both editions built/tested; 3 OSes | T008, T062, T063 | `ci.yml` matrix |
| FR-004 | CI gates, critical blocks merge | T008, T066 | `tests/supplychain/gates.rs` |
| FR-005 | Provenance + SBOM, no publish on failure | T011, T013, T066 | `tests/supplychain/attestation.rs` |
| FR-006 | Secret scanning | T008, T067 | `tests/security/log_leaks.rs`, gitleaks job |
| FR-007 | Separate EU envs | T019, T021, T064 | `tests/infra/check_isolation.sh`, `policy/*.rego` |
| FR-008 | SG tier separation | T015, T064 | `policy/network.rego` |
| FR-009 | RDS encrypted, PITR, RPO/RTO capability | T017, T064, T065 | `policy/rds.rego`, terratest |
| FR-010 | Object-locked buckets | T016, T064, T065 | `policy/s3_worm.rego`, terratest |
| FR-011 | JIT operator access | T018, T065 | terratest `jit_session` |
| FR-012 | Policy lock switches | T022, T025 | `orcinus-core/tests/policy_lock.rs` |
| FR-013 | Provider metadata types | T022, T024 | `orcinus-core/tests/residency_matrix.rs` |
| FR-014 | Fail-closed residency decision | T022, T024, T054 | `residency_matrix.rs`, proptest, fuzz target |
| FR-015 | Deterministic, side-effect free | T024 | `cargo tree` no-I/O check, proptest |
| FR-016 | Repository contract + shared suite | T026, T033, T055 | `orcinus-store/src/contract/`, `tests/contract/*.rs` |
| FR-017 | Schema tables | T028, T029, T056 | `tests/contract/migrations.rs` |
| FR-018 | Zero-PII keyed audit | T030, T052, T067 | `audit_props.rs`, `log_leaks.rs` |
| FR-019 | Verifiable chain | T030, T035, T052, T058 | `audit_props.rs`, `audit_concurrency.rs` |
| FR-020 | Tenant isolation (RLS) | T031, T034 | `tests/security/store_security.rs` |
| FR-021 | Hosted TLS 1.3 min | T031, T034, T065 | `store_security.rs`, terratest |
| FR-022 | SQLCipher + Argon2id + keychain | T032, T034, T059, T062 | `store_security.rs`, failure-injection suite |
| FR-023 | Local single org, no KMS | T032 | contract suite (sqlite) |
| FR-024 | Forward-only migrations | T027, T056 | `tests/contract/migrations.rs` |
| FR-025 | Driver trait + protocol | T038, T039 | `orcinus-sandbox/tests/protocol.rs` |
| FR-026 | Outbound-only channel | T037, T040, T044 | `tests/security/sandbox_listeners.rs` |
| FR-027 | Egress proxy deny + DNS log | T037, T041, T053 | `sandbox_egress.rs`, `egress_props.rs` |
| FR-028 | No keys in guest | T037, T046, T067 | `sandbox_no_keys.rs` |
| FR-029 | Telemetry validation/scrub | T037, T042, T054 | `sandbox_telemetry.rs`, fuzz |
| FR-030 | Container driver hardening | T037, T040, T060 | `sandbox_hardening.rs`, `sandbox_faults.rs` |
| FR-031 | Secrets hygiene | T067, T068 | `log_leaks.rs`, `zeroize_probe.rs` |
| FR-032 | Every FR/SC has a test | T069 | `scripts/check-traceability.sh` |
| FR-033 | Fuzz + coverage/mutation thresholds | T054, T070 | fuzz targets, llvm-cov/mutants jobs |

## Success criteria

| SC | Tasks | Verified by |
| --- | --- | --- |
| SC-001 | T003–T008, T050, T062 | Quickstart on 3 OSes |
| SC-002 | T008, T066 | Seeded-advisory fixture branch |
| SC-003 | T011, T013, T066 | Release dry-run + negative test |
| SC-004 | T026, T033, T055 | Contract results diff in CI |
| SC-005 | T034, T059 | Wrong-key + raw-file scan |
| SC-006 | T034 | Two-tenant isolation test |
| SC-007 | T030, T052, T057 | 10k-row chain bench + mutation cases |
| SC-008 | T046, T058, T060 | `tests/integration/s1_exit.rs` |
| SC-009 | T037, T053 | Listener scan, egress matrix |
| SC-010 | T022, T024, T054 | Matrix + proptest |
| SC-011 | T019, T021, T064, T065 | Isolation script + policy tests |
| SC-012 | T054, T057, T069, T070 | Coverage, mutation, nightly gates |

## User-story scenario coverage

| Story | Scenarios | Primary tests |
| --- | --- | --- |
| US1 | 1–4 | edition_features, CI fixtures, attestation tests, edition-cfg lint |
| US2 | 1–6 | contract suite, store_security, migrations |
| US3 | 1–3 | audit_props, store contract (salt-destroy case, T035) |
| US4 | 1–6 | sandbox_* security tests, fuzz, faults |
| US5 | 1–6 | residency_matrix, policy_lock |
| US6 | 1–4 | policy/*.rego, check_isolation.sh, terratest |

## Constitution principle coverage

| Principle | Evidence |
| --- | --- |
| I | FR-028 tests, T067 |
| II | FR-014, T022, T072 (deferred) |
| III | FR-026/027/030 tests; microVM red-team T079 (deferred) |
| IV | FR-002, FR-016 tests |
| V | FR-020, T064 |
| VI | FR-021/022, T065 |
| VII | FR-014, schema tests; T073/T080 (deferred) |
| VIII | FR-018/019 tests |
| IX | FR-004/005 tests, T066 |
| X | this matrix, T069–T071 |
