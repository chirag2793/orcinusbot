# Feature Specification: Multi-Tenant Hardening

**Feature Branch**: `007-multitenant-hardening` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 001, 003 | **README stage**: S5 — hard launch gate for untrusted tenants
**Input**: Firecracker/Kata drivers with snapshot hibernate; full RLS suite; per-tenant pools, no shared volumes; billing/quota hooks; backup; buffered encrypted audit/OTel shipper to eu-central-1 WORM SIEM; edge/WAF rate limits; automated DR drills (RTO ≤ 4h, RPO ≤ 15 min, tombstone replay); admission rule keeping gVisor/container off untrusted tenants; external pentest with critical/high fixed.

## User Scenarios & Testing *(mandatory)*

### US1 - Untrusted tenants run only on hardware isolation (P1)
**Acceptance**:
1. **Given** an untrusted tenant, **When** a sandbox is scheduled, **Then** only Firecracker/Kata hosts are eligible; gVisor/container/WSL2 are refused by an admission rule.
2. **Given** a tenant sandbox, **Then** it has no shared volumes, no host mounts, no access to metadata or other tenants' networks.
3. **Given** hibernate, **Then** snapshots restore state and are tenant-keyed and encrypted.

### US2 - Tenant data never crosses (P1)
**Acceptance**: the full RLS suite passes across every tenant-scoped table, joins, views, functions and background jobs; cross-tenant fuzzing finds nothing.

### US3 - Audit that survives outages (P1)
**Acceptance**: audit and PII-scrubbed OTel go through an AES-256 encrypted write-ahead buffer to the WORM SIEM; alerts at 70% buffer; vault fills fail closed at 95%; no loss across a 6-hour SIEM outage.

### US4 - Recover from disaster (P1)
**Acceptance**: automated staging restore meets RTO ≤ 4h and RPO ≤ 15 min, replays tombstones before opening traffic, and confirms shredded DEKs stay unrecoverable.

### US5 - Abuse and cost control (P2)
**Acceptance**: edge/WAF per-IP and per-org rate limits; quotas (CPU/mem/pids/disk/egress) enforced; billing/metering hooks emit usage events.

### US6 - Independently validated (P1)
**Acceptance**: external pentest (microVM escape, crypto, GDPR) completes; all critical/high findings fixed and retested.

### Edge Cases
Noisy neighbour; host kernel CVE requiring pool drain; snapshot restore with stale credentials; KMS throttling; SIEM bucket policy misconfiguration; partial AZ loss; tenant promoted from trusted to untrusted.

## Requirements *(mandatory)*
- **FR-001**: Scheduler admission MUST encode tenant trust class and driver isolation level, fail closed on unknown.
- **FR-002**: Firecracker (and/or Kata) driver MUST implement `SandboxDriver` incl. snapshot/hibernate; sandbox hosts hold no other workloads or credentials.
- **FR-003**: GPU tenants MUST NOT land on Firecracker hosts (deferred to 010).
- **FR-004**: Per-tenant sandbox pools, network namespaces and volumes; zero shared writable storage.
- **FR-005**: RLS test suite MUST cover every tenant-scoped relation and run in CI.
- **FR-006**: Audit shipper MUST buffer encrypted, bounded, ordered, at-least-once with dedupe; thresholds 70%/95% as specified.
- **FR-007**: WAF/edge rate limits MUST apply to API, inference proxy and relay endpoints.
- **FR-008**: Backup/restore MUST be automated with documented RTO/RPO verification each release.
- **FR-009**: Quotas and metering hooks MUST be tenant-scoped and tamper-resistant.
- **FR-010**: Pentest scope, rules of engagement and retest MUST be recorded before launch.
- **FR-011**: Constitution X: red-team suite, chaos/DR automation, load tests at target tenant counts.

### Key Entities
TenantTrustClass, SandboxPool, HostNode, Snapshot, QuotaPolicy, UsageEvent, AuditBuffer, DrDrillReport, PentestFinding.

## Success Criteria
- **SC-001**: 0 cross-tenant reads/writes/network paths in red-team and RLS suites.
- **SC-002**: DR drill passes RTO ≤ 4h and RPO ≤ 15 min on 3 consecutive monthly drills.
- **SC-003**: 0 audit events lost in a 6-hour SIEM outage test; vault fills blocked at 95%.
- **SC-004**: Microvm cold start p95 < 1 s from snapshot (target); noisy-neighbour impact < 10%.
- **SC-005**: Pentest: 0 open critical/high findings at launch.

## Assumptions
- External review lead time 3–6 weeks; scheduled early to overlap S6–S7.
- Single EU cell; multi-region out of scope.
