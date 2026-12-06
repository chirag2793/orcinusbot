# Traceability Matrix: Routines, Memory, Skills & Receipts

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | Job queue MUST use `SKIP LOCKED` claims (Postgres) and a transactional claim (SQLite) with identical contract | T001, T002, T006 | `tests/005/…` (name when written) |
| FR-002 | Cron via `croner` with timezone and DST semantics documented and tested; webhooks authenticated and idempotent | T001, T003, T004 | `tests/005/…` (name when written) |
| FR-003 | Routines MUST define trigger, steps/prompt, bot, budget, autonomy, retry and concurrency policy. | T003, T005 | `tests/005/…` (name when written) |
| FR-004 | Memory MUST be extracted from tool output only under taint rules (untrusted content cannot write memory as ins | T011–T013 | `tests/005/…` (name when written) |
| FR-005 | Recall MUST inject memory as a clearly delimited, non-instruction note. | T011, T012 | `tests/005/…` (name when written) |
| FR-006 | Skills MUST be versioned, immutable, pinned by digest; loader enforces allowlists. | T014, T015 | `tests/005/…` (name when written) |
| FR-007 | Receipts MUST be hash-chained per run and ed25519-signed with keys in KMS/keychain; verifier MUST work offline | T007–T010 | `tests/005/…` (name when written) |
| FR-008 | Forecast MUST label uncertainty and use versioned price tables. | T016 | `tests/005/…` (name when written) |
| FR-009 | Self-host tarball MUST include systemd unit, signed checksums and upgrade path. | T017, T018 | `tests/005/…` (name when written) |
| FR-010 | Constitution X: concurrency stress on claims, DST/cron property tests, receipt tamper tests, memory-poisoning | T001, T006, T007, T011, T014 | `tests/005/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | 10,000 fires across 8 workers produce exactly 10,000 runs (no duplicates/loss) on both stores. | T006 | `tests/005/…` (name when written) |
| SC-002 | Receipt verifies offline in 100% of valid cases and fails in 100% of tampered cases. | T007, T010 | `tests/005/…` (name when written) |
| SC-003 | Daily routine with memory and skills runs for 7 days on hosted Linux and headless self-host without manual int | T019 | `tests/005/…` (name when written) |
| SC-004 | Memory poisoning corpus yields 0 instruction-following from stored memories. | T011 | `tests/005/…` (name when written) |
| SC-005 | Forecast within ±30% of actual cost for stable routines after 5 runs. | T016 | `tests/005/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T022–T032 apply cross-cutting to all rows: fuzz/property (T022), migrations (T023), performance (T024), failure injection (T025), nightly (T026), cross-platform (T027), leak canaries (T028), supply chain (T029), quality gates (T030), traceability (T031), deferred tracks (T032).
