# Traceability Matrix: Differentiators

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | Checkpoints MUST be portable (overlayfs) with per-driver capability flags. | T001, T003, T005 | `tests/009/…` (name when written) |
| FR-002 | Dry-run MUST never perform external writes; any attempt MUST be intercepted and recorded as an intent. | T006–T008 | `tests/009/…` (name when written) |
| FR-003 | Anchoring MUST be optional, async and privacy-preserving (hashes only). | T009, T010 | `tests/009/…` (name when written) |
| FR-004 | Hiring contracts MUST be policy upper-bounded by the caller; recursion depth and fan-out limited. | T011–T013 | `tests/009/…` (name when written) |
| FR-005 | Teach-once proposals MUST include evidence and bind to refs, never raw coordinates only. | T015–T017 | `tests/009/…` (name when written) |
| FR-006 | Trust-score ceiling MUST be enforced in code and tests, not configuration. | T018, T019 | `tests/009/…` (name when written) |
| FR-007 | Constitution X: rewind equivalence tests, dry-run no-leak tests (egress capture), privilege-escalation tests f | T001, T006, T011, T018, T021 | `tests/009/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | Rewind restores files/profile byte-identically in 100% of test scenarios on supported drivers. | T001 | `tests/009/…` (name when written) |
| SC-002 | Dry-run produces 0 outbound writes across the adversarial suite (verified at the proxy). | T006 | `tests/009/…` (name when written) |
| SC-003 | A hired bot never exceeds caller policy in 10,000 generated contracts. | T011 | `tests/009/…` (name when written) |
| SC-004 | Ineligible actions never appear as auto-approve suggestions (0 across property tests). | T018 | `tests/009/…` (name when written) |
| SC-005 | Taught skills replay successfully on ≥ 90% of recorded tasks without edits. | T015 | `tests/009/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T022–T032 apply cross-cutting to all rows: fuzz/property (T022), migrations (T023), performance (T024), failure injection (T025), nightly (T026), cross-platform (T027), leak canaries (T028), supply chain (T029), quality gates (T030), traceability (T031), deferred tracks (T032).
