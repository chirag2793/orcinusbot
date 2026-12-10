# Security Requirements Checklist: Bot Computer (Browser, Live Screen, Take-Control)

**Purpose**: validate that security requirements are complete, clear and testable. **Spec**: [../spec.md](../spec.md)

- [x] CHK001 Are trust boundaries and transports stated (TLS 1.3 / UDS / vsock / signed requests as applicable)? [plan.md]
- [x] CHK002 Are untrusted inputs identified and tied to fuzz/adversarial tests? [Phase Z, spec edge cases]
- [x] CHK003 Are secret/PII leak paths covered by canaries? [Phase Z: saved-login values, site cookies, typed take-control input]
- [x] CHK004 Does the design fail closed on errors and outages? [plan.md decisions; Phase Z]
- [x] CHK005 Are new dependencies and artifacts covered by supply-chain gates? [Phase Z]
- [x] CHK006 Are audit events for security-relevant actions specified (zero PII)? [spec.md requirements]
- [x] CHK007 Is a threat model (STRIDE) written and linked for this feature? [docs/threat-models/013-bot-computer.md]
- [x] CHK008 Are residual risks listed with owner and review date? [docs/threat-models/013-bot-computer.md: RR-013-01..04, @chirag2793, 2027-03-01]
- [x] CHK009 Are NEEDS CLARIFICATION / proposed-resolution items confirmed by the owner? [specs/013-bot-computer/plan.md: T001 spike + FR-013 accessibility-snapshot default]
