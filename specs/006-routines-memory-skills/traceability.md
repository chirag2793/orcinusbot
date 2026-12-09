# Traceability Matrix: Routines, Memory, Skills & Receipts

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test.

## Functional requirements

| Req | Summary | Tasks | Test / policy location |
| --- | --- | --- | --- |
| FR-001 | Job queue MUST use `SKIP LOCKED` claims (Postgres) and a transactional claim (SQLite) with identical contract | T001, T002, T006 | `tests/contract/migrations_006.rs`, `tests/contract/scheduler_006.rs`, `crates/orcinus-scheduler/tests/stress_006.rs` |
| FR-002 | Cron via `croner` with timezone and DST semantics documented and tested; webhooks authenticated and idempotent | T001, T003, T004 | `crates/orcinus-scheduler/tests/scheduler_contract.rs`, `tests/props/scheduler_006.rs`, `tests/security/fuzz_006.rs` |
| FR-003 | Routines MUST define trigger, steps/prompt, bot, budget, autonomy, retry and concurrency policy. | T003, T005 | `crates/orcinus-scheduler/tests/scheduler_contract.rs`, `tests/contract/migrations_006.rs` |
| FR-004 | Memory MUST be extracted from tool output only under taint rules (untrusted content cannot write memory as instructions) and stored subject-keyed. | T011–T013 | `crates/orcinus-memory/tests/memory_contract.rs`, `tests/props/routines_006.rs` |
| FR-005 | Recall MUST inject memory as a clearly delimited, non-instruction note. | T011, T012 | `crates/orcinus-memory/tests/memory_contract.rs`, `tests/props/routines_006.rs` |
| FR-006 | Skills MUST be versioned, immutable, pinned by digest; loader enforces allowlists. | T014, T015 | `crates/orcinus-skills/tests/skill_contract.rs`, `tests/props/routines_006.rs`, `tests/contract/migrations_006.rs` |
| FR-007 | Receipts MUST be hash-chained per run and ed25519-signed with keys in KMS/keychain; verifier MUST work offline | T007–T010 | `crates/orcinus-receipts/tests/receipt_contract.rs`, `tests/props/routines_006.rs` |
| FR-008 | Forecast MUST label uncertainty and use versioned price tables. | T016 | `crates/orcinus-forecast/tests/forecast_contract.rs`, `tests/integration/soak_006.rs` |
| FR-009 | Self-host tarball MUST include systemd unit, signed checksums and upgrade path. | T017, T018 | `tests/integration/packaging_006.rs`, `dist/orcinus.service`, `dist/install.sh` |
| FR-010 | Constitution X: concurrency stress on claims, DST/cron property tests, receipt tamper tests, memory-poisoning corpus. | T001, T006, T007, T011, T014 | `crates/orcinus-scheduler/tests/stress_006.rs`, `tests/props/scheduler_006.rs`, `tests/props/routines_006.rs`, `crates/orcinus-memory/tests/memory_contract.rs` |
| FR-011 | Event subscriptions run through grants, de-duplicate, and ignore the bot's own actions. | T033, T034, T036 | `crates/orcinus-scheduler/tests/events_contract.rs` |
| FR-012 | Event content is tainted; each subscription has a rate limit and budget. | T033, T035 | `crates/orcinus-scheduler/tests/events_contract.rs`, `tests/security/fuzz_006.rs` |
| FR-013 | Teaching creates a proposal bound to accessibility refs, without secrets, saved only on approval. | T037–T040 | `crates/orcinus-teach/tests/teach_contract.rs`, `tests/security/leak_canaries_006.rs` |

## Success criteria

| Req | Summary | Tasks | Test / policy location |
| --- | --- | --- | --- |
| SC-001 | 10,000 fires across 8 workers produce exactly 10,000 runs (no duplicates/loss) on both stores. | T006 | `crates/orcinus-scheduler/tests/stress_006.rs`, `tests/contract/scheduler_006.rs` |
| SC-002 | Receipt verifies offline in 100% of valid cases and fails in 100% of tampered cases. | T007, T010 | `crates/orcinus-receipts/tests/receipt_contract.rs`, `tests/props/routines_006.rs` |
| SC-003 | Daily routine with memory and skills runs for 7 days on hosted Linux and headless self-host without manual intervention. | T019 | `tests/integration/soak_006.rs`, `.github/workflows/nightly.yml` |
| SC-004 | Memory poisoning corpus yields 0 instruction-following from stored memories. | T011 | `crates/orcinus-memory/tests/memory_contract.rs`, `tests/props/routines_006.rs` |
| SC-005 | Forecast within ±30% of actual cost for stable routines after 5 runs. | T016 | `crates/orcinus-forecast/tests/forecast_contract.rs` |
| SC-006 | Redelivered and self-caused events start no duplicate or looping runs. | T033 | `crates/orcinus-scheduler/tests/events_contract.rs` |
| SC-007 | An event starts its run within 60 s, or one polling interval plus 60 s. | T035, T036 | `crates/orcinus-scheduler/tests/events_contract.rs` |
| SC-008 | Taught skills replay on at least 90% of recorded tasks without edits. | T040 | `crates/orcinus-teach/tests/teach_contract.rs` |

## Added by Phase Z (test hardening)
Tasks T022–T032 apply cross-cutting to all rows: fuzz/property (`tests/security/fuzz_006.rs`, `tests/props/routines_006.rs`), migrations (`tests/contract/migrations_006.rs`), performance (`crates/orcinus-agent/benches/routines_006_bench.rs`), failure injection (`tests/security/failure_injection_006.rs`), nightly (`.github/workflows/nightly.yml`), cross-platform (`.github/workflows/ci.yml`), leak canaries (`tests/security/leak_canaries_006.rs`), supply chain (`tests/supplychain/routines_006_gates.rs`), quality gates (`.github/workflows/nightly.yml`), traceability (`scripts/check-traceability.sh`), deferred tracks (`deferred-006-tracks` in `.github/workflows/nightly.yml`).
