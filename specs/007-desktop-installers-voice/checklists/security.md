# Security Requirements Checklist: Desktop, Installers & Voice

**Purpose**: validate that security requirements are complete, clear and testable. **Spec**: [../spec.md](../spec.md)

- [x] CHK001 Are trust boundaries and transports stated (TLS 1.3 / UDS / vsock / signed requests as applicable)? [plan.md Constitution Check]
- [x] CHK002 Are untrusted inputs identified and tied to fuzz/adversarial tests? [Phase Z T038, spec edge cases]
- [x] CHK003 Are secret/PII leak paths covered by canaries? [Phase Z T044: imported password values, passphrases]
- [x] CHK004 Does the design fail closed on errors and outages? [plan.md decisions; Phase Z T041]
- [x] CHK005 Are new dependencies and artifacts covered by supply-chain gates? [Phase Z T045]
- [x] CHK006 Are audit events for security-relevant actions specified (zero PII)? [plan.md Constitution VIII row]
- [X] CHK007 Is a threat model (STRIDE) written and linked for this feature? [docs/threat-models/007-desktop-installers-voice.md]
- [X] CHK008 Are residual risks listed with owner and review date? [Added to plan.md and docs/threat-models/007-desktop-installers-voice.md]
- [X] CHK009 Are NEEDS CLARIFICATION / proposed-resolution items confirmed by the owner? [R2/R5-R7 spike resolutions confirmed 2026-12-08]
