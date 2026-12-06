# Security Requirements Checklist: Core Platform Foundation

**Purpose**: Validate that the *requirements* are complete, clear and testable for security (not that code works). **Created**: 2026-12-06 | **Spec**: [spec.md](../spec.md)

## Zero trust & isolation
- [x] CHK001 Is every network boundary's transport (TLS 1.3 / mTLS / UDS / vsock) specified? [FR-021, FR-026, plan §Architecture]
- [x] CHK002 Are guest inbound-listener and egress rules both quantified? [FR-026, FR-027]
- [x] CHK003 Are denied address ranges enumerated, including IPv6 and v4-mapped forms? [contracts/sandbox-channel.md]
- [ ] CHK004 Is the timing of microVM isolation (S5) explicitly bounded so container-driver use cannot reach untrusted tenants? [Assumptions; needs a hosted-admission rule in S2+]
- [x] CHK005 Is tenant isolation defined for the "no tenant context" case? [Edge Cases, FR-020]

## Cryptography & secrets
- [x] CHK006 Are algorithms and parameters stated (AES-256, Argon2id, HMAC-SHA256)? [FR-018, FR-022]
- [x] CHK007 Is the separation of chain key vs subject salt justified? [research R1]
- [ ] CHK008 Is key rotation for the per-org chain key specified? [Gap — decide before S2]
- [x] CHK009 Is the fallback when the keychain is unavailable defined and non-plaintext? [Edge Cases]
- [x] CHK010 Are zeroization and no-`Debug` requirements stated as requirements? [FR-031]

## Privacy & GDPR
- [x] CHK011 Are zero-PII audit constraints measurable? [FR-018, SC-007]
- [x] CHK012 Is fail-closed residency behaviour defined for missing/invalid metadata? [FR-014, SC-010]
- [x] CHK013 Is the erasure scope boundary (S2) clear so it is not assumed delivered here? [Scope]
- [ ] CHK014 Are retention TTL defaults and their enforcement point stated? [Partial — enforcement is S2]

## Supply chain & operations
- [x] CHK015 Are blocking criteria for CI gates defined (severity thresholds)? [FR-004]
- [x] CHK016 Are provenance/SBOM formats named? [FR-005]
- [x] CHK017 Is operator access time-bound and logged outside the app DB? [FR-011]
- [ ] CHK018 Are alerting/monitoring requirements for failed gates and audit-buffer saturation specified? [Gap — S3]

## Threat coverage
- [x] CHK019 Are SSRF, DNS rebinding, path escape and forged telemetry each tied to a requirement and test? [traceability.md]
- [ ] CHK020 Is a written STRIDE/threat model for the channel and store linked from the plan? [Gap — create `docs/threat-model.md`]

Open items (CHK004, 008, 010, 014, 018, 020) are tracked as follow-ups; none block S0-a.
