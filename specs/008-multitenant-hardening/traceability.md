# Traceability Matrix: Multi-Tenant Hardening

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | Scheduler admission MUST encode tenant trust class and driver isolation level, fail closed on unknown. | T001–T003 | `tests/007/…` (name when written) |
| FR-002 | Firecracker (and/or Kata) driver MUST implement `SandboxDriver` incl. snapshot/hibernate; sandbox hosts hold n | T004–T008 | `tests/007/…` (name when written) |
| FR-003 | GPU tenants MUST NOT land on Firecracker hosts (deferred to 011). | see tasks.md Traceability | `tests/007/…` (name when written) |
| FR-004 | Per-tenant sandbox pools, network namespaces and volumes; zero shared writable storage. | T006, T011 | `tests/007/…` (name when written) |
| FR-005 | RLS test suite MUST cover every tenant-scoped relation and run in CI. | T009, T010 | `tests/007/…` (name when written) |
| FR-006 | Audit shipper MUST buffer encrypted, bounded, ordered, at-least-once with dedupe; thresholds 70%/95% as specif | T012–T015 | `tests/007/…` (name when written) |
| FR-007 | WAF/edge rate limits MUST apply to API, inference proxy and relay endpoints. | T016 | `tests/007/…` (name when written) |
| FR-008 | Backup/restore MUST be automated with documented RTO/RPO verification each release. | T018–T020 | `tests/007/…` (name when written) |
| FR-009 | Quotas and metering hooks MUST be tenant-scoped and tamper-resistant. | T017 | `tests/007/…` (name when written) |
| FR-010 | Pentest scope, rules of engagement and retest MUST be recorded before launch. | T021–T023 | `tests/007/…` (name when written) |
| FR-011 | Constitution X: red-team suite, chaos/DR automation, load tests at target tenant counts. | T001, T007, T009, T012, T022, T024, T025 | `tests/007/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | 0 cross-tenant reads/writes/network paths in red-team and RLS suites. | T010, T022 | `tests/007/…` (name when written) |
| SC-002 | DR drill passes RTO ≤ 4h and RPO ≤ 15 min on 3 consecutive monthly drills. | T020 | `tests/007/…` (name when written) |
| SC-003 | 0 audit events lost in a 6-hour SIEM outage test; vault fills blocked at 95%. | T015 | `tests/007/…` (name when written) |
| SC-004 | Microvm cold start p95 < 1 s from snapshot (target); noisy-neighbour impact < 10%. | T008 | `tests/007/…` (name when written) |
| SC-005 | Pentest: 0 open critical/high findings at launch. | T023 | `tests/007/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T026–T036 apply cross-cutting to all rows: fuzz/property (T026), migrations (T027), performance (T028), failure injection (T029), nightly (T030), cross-platform (T031), leak canaries (T032), supply chain (T033), quality gates (T034), traceability (T035), deferred tracks (T036).
