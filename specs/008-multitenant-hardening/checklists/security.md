# Security Requirements Checklist: Multi-Tenant Hardening

**Purpose**: validate that security requirements are complete, clear and testable. **Spec**: [../spec.md](../spec.md)

- [x] CHK001 Are trust boundaries and transports stated (TLS 1.3 / UDS / vsock / signed requests as applicable)? [plan.md Constitution Check]
- [x] CHK002 Are untrusted inputs identified and tied to fuzz/adversarial tests? [Phase Z T026, spec edge cases]
- [x] CHK003 Are secret/PII leak paths covered by canaries? [Phase Z T032: tenant canary data across pools and snapshots; PII scan of audit/telemetry]
- [x] CHK004 Does the design fail closed on errors and outages? [plan.md decisions; Phase Z T029]
- [x] CHK005 Are new dependencies and artifacts covered by supply-chain gates? [Phase Z T033]
- [x] CHK006 Are audit events for security-relevant actions specified (zero PII)? [plan.md Constitution VIII row]
- [ ] CHK007 Is a threat model (STRIDE) written and linked for this feature? [Gap: create docs/threat-models/008-multitenant-hardening.md]
- [ ] CHK008 Are residual risks listed with owner and review date? [Gap: add to plan.md before implementation starts]
- [ ] CHK009 Are NEEDS CLARIFICATION / proposed-resolution items confirmed by the owner? [See plan.md research decisions marked proposed/open]
