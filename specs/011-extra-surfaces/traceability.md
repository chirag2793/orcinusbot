# Traceability Matrix: Extra Surfaces

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | `GpuDevice` capability on `SandboxDriver`; scheduler enforces class-to-host eligibility. | T011–T014 | `tests/010/…` (name when written) |
| FR-002 | Guest images MUST be signed, hash-verified and recorded in `guest_images` with capabilities. | T015–T017 | `tests/010/…` (name when written) |
| FR-003 | Local-PC MUST confine to selected roots (canonicalised, symlink-safe) and route every action through approvals | T004–T006 | `tests/010/…` (name when written) |
| FR-004 | Extension MUST communicate only with the local host agent over an authenticated channel; revocation immediate | T007–T010 | `tests/010/…` (name when written) |
| FR-005 | No feature in this spec MAY be enabled by default or by remote configuration alone. | T001–T003 | `tests/010/…` (name when written) |
| FR-006 | Constitution X: symlink/path-escape fuzzing, extension permission audit, GPU placement tests, lock-enforcement | T001, T004, T007, T011, T020 | `tests/010/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | GPU job lands only on GPU pool hosts in 100% of placement tests; 0 on Firecracker. | T011 | `tests/010/…` (name when written) |
| SC-002 | Path-escape corpus: 0 accesses outside granted roots. | T004 | `tests/010/…` (name when written) |
| SC-003 | Revoke stops actions ≤ 1 s; locks block 100% of enable attempts. | T001, T006, T007 | `tests/010/…` (name when written) |
| SC-004 | Windows and macOS guests pass the sandboxd conformance suite. | T017 | `tests/010/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T021–T031 apply cross-cutting to all rows: fuzz/property (T021), migrations (T022), performance (T023), failure injection (T024), nightly (T025), cross-platform (T026), leak canaries (T027), supply chain (T028), quality gates (T029), traceability (T030), deferred tracks (T031).
