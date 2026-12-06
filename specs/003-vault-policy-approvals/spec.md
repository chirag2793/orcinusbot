# Feature Specification: Vault, Policy & Approvals

**Feature Branch**: `003-vault-policy-approvals` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 001, 002 | **README stage**: S2 core
**Input**: Credential vault with per-org/per-subject DEKs, secret handles, fill-time injection, PII tokenization, fail-closed ZDR routing, policy engine, approvals, taint tracking, budget caps, audit integration, GDPR Art. 17 erasure, usage UI API and fallback routing. Out of scope: connectors, UI.

## User Scenarios & Testing *(mandatory)*

### US1 - Log in without the model ever seeing the password (P1)
**Why**: The central trust promise.
**Independent Test**: Bot logs into a test site via `secret://site/login`; scan prompts, logs and traces for the value.
**Acceptance**:
1. **Given** a granted handle and matching origin, **When** the bot calls fill, **Then** an approval is requested (by default), and on approval sandboxd receives the value for one fill and returns only "filled".
2. **Given** a different origin, **Then** the fill is refused.
3. **Given** no grant for this bot, **Then** it is denied.

### US2 - Risky actions ask first (P1)
**Acceptance**:
1. **Given** a run that read untrusted content (tainted), **When** it attempts an outward write or secret fill, **Then** approval is required regardless of prior "always" rules unless the rule is explicitly taint-safe.
2. **Given** pending approval, **Then** the run checkpoints and holds no worker; decisions are signed; once/this-run/always and expiry work.
3. **Given** policy evaluation errors, **Then** result is deny (fail-closed).

### US3 - Erasure that keeps the audit chain intact (P1)
**Acceptance**:
1. **Given** a subject with messages, memories, snapshots and receipts, **When** erasure is requested, **Then** the subject DEK and audit salt are destroyed synchronously, `key_id` is written to the out-of-band Object Lock tombstone bucket, rows are marked tombstoned, and data is unreadable immediately.
2. **Given** the async reaper, **Then** rows, pgvector/FTS entries and S3 prefixes are hard-deleted idempotently; audit chain still verifies.
3. **Given** a PITR restore, **Then** tombstones replay before traffic opens and erased data stays unrecoverable.

### US4 - PII stays out of non-local LLMs (P2)
**Acceptance**: PII/secret patterns become session-scoped tokens (`[PERSON_1]`) before egress and are re-hydrated only at policy-approved tool execution; token maps are encrypted and ephemeral.

### US5 - Compliant provider routing (P2)
**Acceptance**: EU orgs are blocked from `ByoKeyUnverified`/non-EU providers without an admin-signed waiver in `provider_zdr_policies`; waivers are audited and revocable.

### US6 - Budgets and fallback (P2)
**Acceptance**: spend caps use reserve-then-settle; hitting a cap stops, asks or degrades per config; provider limits trigger the user-approved fallback chain; usage API exposes labelled figures.

### Edge Cases
Approval expiring mid-run; duplicate approval submissions; DEK destroyed mid-run (run fails safe); tokenization collisions; KMS outage (vault fails closed); reaper crash mid-batch; erasure of a subject referenced by shared org data.

## Requirements *(mandatory)*
- **FR-001**: Vault MUST envelope-encrypt (XChaCha20-Poly1305) with per-org and per-subject DEKs wrapped by KMS (hosted) or OS keychain/Argon2id (local); values zeroized in memory.
- **FR-002**: Models MUST only see handles; values MUST be released only to sandboxd for a single fill after origin check, grant check and (default) approval.
- **FR-003**: Grants MUST be per bot, per origin, revocable, and audited; no secret value MAY appear in logs, traces, notifications or errors.
- **FR-004**: The policy engine MUST be deny-first and fail-closed with a dry-run mode; inputs are tool, risk class, bot, origin, taint, initiator.
- **FR-005**: Risk classes MUST default: reads allow; external writes, sends, spend, secret use, irreversible actions ask; credential changes are handed to a human.
- **FR-006**: Taint MUST be tracked structurally from any untrusted source; tainted runs need approval for outward writes and fills.
- **FR-007**: Approvals MUST support once/this run/always, expiry, signed decisions, notifications, and suspended runs MUST hold no worker.
- **FR-008**: Reversible tokenization MUST apply to all non-local LLM egress; re-hydration only at policy-approved execution.
- **FR-009**: Fail-closed ZDR/residency routing MUST consume `provider_zdr_policies` with signed waivers.
- **FR-010**: Budget caps MUST reserve-then-settle and never be exceeded by concurrent runs by more than one in-flight reservation.
- **FR-011**: Every decision (policy, approval, grant, fill, erasure) MUST be appended to the 001 audit chain (zero PII).
- **FR-012**: Erasure MUST implement synchronous O(1) shredding, out-of-band tombstones, async idempotent compaction, and DR tombstone replay.
- **FR-013**: Media retention TTL purge (default 7 days) MUST run via the reaper and respect per-org `retention_policies`.
- **FR-014**: A usage/limits API MUST expose labelled figures and fallback-chain configuration for the UI.
- **FR-015**: Chain-key rotation policy MUST be decided and implemented [NEEDS CLARIFICATION: rotation cadence and re-wrap procedure — carried from 001 security checklist CHK008].
- **FR-016**: Constitution X: tests first, traceability matrix, fuzz tokenization and policy inputs.

### Key Entities
Secret, SecretHandle, Grant, DekEnvelope, Policy/Rule, ApprovalRequest/Decision, TaintLabel, TokenMap, Budget/Reservation, Waiver, ErasureRequest, Tombstone, RetentionPolicy.

## Success Criteria *(mandatory)*
- **SC-001**: Seeded canary secrets never appear in any model prompt, log, trace, notification or error (automated scan, 0 hits).
- **SC-002**: 100% of tainted-run outward writes/fills require approval in the adversarial suite.
- **SC-003**: After erasure, 0 recoverable subject bytes in DB, indexes, object storage and restored backups; audit chain verifies.
- **SC-004**: Sync erasure completes in O(1) (< 1 s regardless of data volume); reaper completes within the configured window.
- **SC-005**: Fill never succeeds on a non-bound origin across 10,000 fuzzed origin variants (homograph, subdomain, redirect).
- **SC-006**: Budget overrun ≤ one in-flight reservation under 100 concurrent runs.
- **SC-007**: Approval decision to run resume ≤ 2 s p95.

## Assumptions
- KMS is AWS KMS (hosted) provisioned in 001 infra; Nitro/TEEs deferred to v0.2.
- Approval notification channels beyond in-app (push, Slack, email) are delivered by 011/004.
