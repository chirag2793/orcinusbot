# Security Requirements Checklist: Agent Core

**Purpose**: validate that security requirements are complete, clear and testable. **Spec**: [../spec.md](../spec.md)

- [x] CHK001 Are trust boundaries and transports stated (TLS 1.3 / UDS / vsock / signed requests as applicable)? [plan.md Constitution Check]
- [x] CHK002 Are untrusted inputs identified and tied to fuzz/adversarial tests? [Phase Z T071, spec edge cases]
- [x] CHK003 Are secret/PII leak paths covered by canaries? [Phase Z T077: provider API keys, session tokens]
- [x] CHK004 Does the design fail closed on errors and outages? [plan.md decisions; Phase Z T074]
- [x] CHK005 Are new dependencies and artifacts covered by supply-chain gates? [Phase Z T078]
- [x] CHK006 Are audit events for security-relevant actions specified (zero PII)? [plan.md Constitution VIII row]
- [x] CHK007 Is a threat model (STRIDE) written and linked for this feature? [docs/threat-models/002-agent-core.md, linked in plan.md §7; Phase Z T070]
- [x] CHK008 Are residual risks listed with owner and review date? [plan.md §7 Residual Risk Register RR-002-01..05 with owner @chirag2793 and review dates]
- [ ] CHK009 Are NEEDS CLARIFICATION / proposed-resolution items confirmed by the owner? [See plan.md research decisions marked proposed/open: R6 default model & vision]
