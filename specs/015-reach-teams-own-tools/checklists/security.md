# Security Requirements Checklist: Reach: Chat Apps, Group Chats & Your Own Tools

**Purpose**: validate that security requirements are complete, clear and testable. **Spec**: [../spec.md](../spec.md)

- [x] CHK001 Are trust boundaries and transports stated (TLS 1.3 / UDS / vsock / signed requests as applicable)? [plan.md]
- [x] CHK002 Are untrusted inputs identified and tied to fuzz/adversarial tests? [Phase Z, spec edge cases]
- [x] CHK003 Are secret/PII leak paths covered by canaries? [Phase Z: chat-app tokens, MCP server credentials, message content in logs]
- [x] CHK004 Does the design fail closed on errors and outages? [plan.md decisions; Phase Z]
- [x] CHK005 Are new dependencies and artifacts covered by supply-chain gates? [Phase Z]
- [x] CHK006 Are audit events for security-relevant actions specified (zero PII)? [spec.md requirements]
- [ ] CHK007 Is a threat model (STRIDE) written and linked for this feature? [Gap: create docs/threat-models/015-reach-teams-own-tools.md]
- [ ] CHK008 Are residual risks listed with owner and review date? [Gap: plan.md lists risks without owner or date]
- [ ] CHK009 Are NEEDS CLARIFICATION / proposed-resolution items confirmed by the owner? [Open]
