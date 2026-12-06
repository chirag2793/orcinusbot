# Traceability Matrix: Wiki, Skill Store & Workflows

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | Wiki MUST be opt-in, per bot, with every edit a versioned, human-approved diff; self-improvement has no auto-a | T001–T004 | `tests/008/…` (name when written) |
| FR-002 | Ingested content MUST be tainted/quarantined; wiki pages MUST never be executed as instructions. | T001, T004 | `tests/008/…` (name when written) |
| FR-003 | Wiki data MUST honour erasure (org vs subject DEKs) and retention. | T005, T006 | `tests/008/…` (name when written) |
| FR-004 | Skill listings MUST carry digest, signature, publisher, declared permissions, review status; install pins dige | T007–T009 | `tests/008/…` (name when written) |
| FR-005 | Skill updates MUST be proposals; no silent pulls. | T007, T008 | `tests/008/…` (name when written) |
| FR-006 | Workflow graph MUST be typed and validated; compile output MUST be indistinguishable to the runtime from hand- | T010–T013 | `tests/008/…` (name when written) |
| FR-007 | Reviewer MUST be escalate-only (property-tested: output policy ⊇ input policy). | T016, T017 | `tests/008/…` (name when written) |
| FR-008 | Constitution X: poisoning corpus, compile-equivalence tests, graph fuzzing, signature tamper tests. | T001, T007, T010, T012, T016, T019 | `tests/008/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | Planted-instruction corpus: 0 silent applies, 0 instruction executions. | T001 | `tests/008/…` (name when written) |
| SC-002 | 100% of tampered/unsigned skill listings rejected or flagged. | T007 | `tests/008/…` (name when written) |
| SC-003 | Workflow→routine compile preserves policy/receipt behaviour in 100% of equivalence tests. | T012 | `tests/008/…` (name when written) |
| SC-004 | Reviewer never relaxes a rule across 10,000 generated cases. | T016 | `tests/008/…` (name when written) |
| SC-005 | Non-engineer user builds and runs a 5-node workflow in under 10 minutes (usability test). | T015 | `tests/008/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T020–T030 apply cross-cutting to all rows: fuzz/property (T020), migrations (T021), performance (T022), failure injection (T023), nightly (T024), cross-platform (T025), leak canaries (T026), supply chain (T027), quality gates (T028), traceability (T029), deferred tracks (T030).
