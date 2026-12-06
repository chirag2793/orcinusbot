# Feature Specification: Differentiators

**Feature Branch**: `010-differentiators` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 006 (receipts), 008 (snapshots) | **README stage**: S7
**Input**: Rewind/replay; dry-run; receipt anchoring; bot-to-bot hiring; teach-once; trust scores. Implementation priority: rewind, dry-run, signed receipts, then the rest.

## User Scenarios & Testing *(mandatory)*

### US1 - Rewind a bad run (P1)
**Acceptance**: overlayfs file/profile checkpoints on all drivers restore a sandbox to a prior step; memory snapshots optional where supported; external side effects (sent emails) are shown as not undoable.

### US2 - Dry-run before real (P1)
**Acceptance**: writes are captured as intents through the tool layer and egress proxy; nothing external changes; user reviews intents and can promote them to a real run.

### US3 - Receipts you can anchor (P2)
**Acceptance**: receipts can be anchored to an external timestamp/transparency log; anchoring failure never blocks runs; verification works offline with proof.

### US4 - Hire another bot under a contract (P2)
**Acceptance**:
1. **Given** a contract with scope, budget, deadline, secret grants and deliverable schema, **Then** the callee's effective policy is the intersection of caller, callee and contract.
2. **Given** cross-tenant hiring, **Then** denied.
3. **Given** returned work, **Then** it is untrusted/tainted.
4. Mailbox rules: [NEEDS CLARIFICATION: who may message whom (same owner vs across users) and how approvals route — README open question 5].

### US5 - Teach once (P2)
**Acceptance**: user records a task in live view; the system proposes a skill bound to accessibility refs with evidence; user approves in the proposal inbox; replay re-validates refs.

### US6 - Trust scores that never auto-apply (P2)
**Acceptance**: suggestions based on approval history are shown; user must accept; destructive actions, sends, posts, spend, credential changes and new-origin secret use are never eligible.

### Edge Cases
Rewind across a vault fill; dry-run of non-deterministic steps; hire loops/recursion; budget exhaustion in a callee; contract expiry mid-run; replay on a changed page; trust score gaming.

## Requirements *(mandatory)*
- **FR-001**: Checkpoints MUST be portable (overlayfs) with per-driver capability flags.
- **FR-002**: Dry-run MUST never perform external writes; any attempt MUST be intercepted and recorded as an intent.
- **FR-003**: Anchoring MUST be optional, async and privacy-preserving (hashes only).
- **FR-004**: Hiring contracts MUST be policy upper-bounded by the caller; recursion depth and fan-out limited.
- **FR-005**: Teach-once proposals MUST include evidence and bind to refs, never raw coordinates only.
- **FR-006**: Trust-score ceiling MUST be enforced in code and tests, not configuration.
- **FR-007**: Constitution X: rewind equivalence tests, dry-run no-leak tests (egress capture), privilege-escalation tests for hiring, property tests on ceiling.

### Key Entities
Checkpoint, Intent, AnchorProof, Contract, Mailbox/Message, TeachRecording, Proposal, TrustSuggestion.

## Success Criteria
- **SC-001**: Rewind restores files/profile byte-identically in 100% of test scenarios on supported drivers.
- **SC-002**: Dry-run produces 0 outbound writes across the adversarial suite (verified at the proxy).
- **SC-003**: A hired bot never exceeds caller policy in 10,000 generated contracts.
- **SC-004**: Ineligible actions never appear as auto-approve suggestions (0 across property tests).
- **SC-005**: Taught skills replay successfully on ≥ 90% of recorded tasks without edits.

## Assumptions
- Memory snapshots are best-effort and only on Firecracker and macOS 14+.
