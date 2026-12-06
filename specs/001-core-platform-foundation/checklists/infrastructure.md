# Infrastructure Requirements Checklist: AWS eu-central-1

**Purpose**: Validate infrastructure requirements before writing Terraform. **Created**: 2026-12-06 | **Spec**: [spec.md](../spec.md) FR-007–FR-011

- [x] CHK001 One account, backend and key ring per environment? [FR-007, R9]
- [x] CHK002 Region restricted to `eu-central-1` by policy, not convention? [plan: SCP region lock]
- [x] CHK003 Network tiers and the rule "SG references, not CIDRs" stated? [plan, FR-008]
- [x] CHK004 Encryption at rest for DB, buckets, backups with env-specific CMKs? [FR-009, FR-010]
- [x] CHK005 Object Lock mode per environment defined (COMPLIANCE vs GOVERNANCE)? [R10]
- [x] CHK006 PITR retention sized for RPO ≤ 15 min; restore path for RTO ≤ 4 h? [FR-009]
- [ ] CHK007 Is the RDS `ssl_min_protocol_version=TLSv1.3` support confirmed, with a documented fallback? [R5, T017 — verify]
- [ ] CHK008 Is cost ceiling per environment (and for live-infra tests) specified? [Gap]
- [ ] CHK009 Are break-glass access procedures defined (JIT unavailable)? [Gap — runbook]
- [ ] CHK010 Is Terraform state protection (encryption, locking, access) specified per account? [Partial — backends named]
- [x] CHK011 Are tombstone-bucket permissions (app write-only, restore read) defined? [plan §AWS]
- [ ] CHK012 Are tagging, naming and drift-detection requirements specified? [Gap]
