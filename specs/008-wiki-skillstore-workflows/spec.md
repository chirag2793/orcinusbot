# Feature Specification: LLM Wiki, Skill Store & Visual Workflow Builder

**Feature Branch**: `008-wiki-skillstore-workflows` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 004, 005 | **README stage**: S6
**Input**: Opt-in per-bot wiki (ingest, query, lint, revisions, human-approved diffs, quarantine, no auto-apply); skill store (signed, digest-pinned, workspace/public, proposals for updates, no tool/secret grants); visual workflow builder (typed graph compiled to the routine model); optional escalate-only reviewer.

## User Scenarios & Testing *(mandatory)*

### US1 - A wiki that cannot silently rewrite the bot (P1)
**Acceptance**:
1. **Given** wiki off (default), **Then** no wiki content enters any run.
2. **Given** wiki on, **When** a source is ingested, **Then** pages are drafted as versioned diffs awaiting human approval; untrusted sources are quarantined.
3. **Given** a planted instruction in a source, **Then** it is never applied silently and pages are never treated as instructions.
4. **Given** lint/retro, **Then** findings are proposals; the app writes the change log.

### US2 - Publish and install skills safely (P1)
**Acceptance**: listings are signed and digest-pinned; install copies an immutable version and shows requested permissions; public skills cannot grant tools/secrets; updates arrive as proposals; private workspace sharing is signed and pinned but skips public review.

### US3 - Build workflows visually (P2)
**Acceptance**: node types trigger, model step, tool step, approval gate, branch, hire-bot, wait; saving validates (no cycles without wait, every node has a risk class) and compiles to the existing routine model; execution, policy, receipts and rewind do not fork; versioned with migration.

### US4 - Optional reviewer that can only escalate (P3)
**Acceptance**: LLM review after rule checks may add approval requirements, never remove or relax rules.

### Edge Cases
Wiki scope per bot vs shared [NEEDS CLARIFICATION: wiki scope — README open question 8]; erasure of subject data referenced by wiki revisions (per-org vs per-subject DEK split); popular-skill update poisoning; malicious workflow import; concurrent wiki edits; very large sources.

## Requirements *(mandatory)*
- **FR-001**: Wiki MUST be opt-in, per bot, with every edit a versioned, human-approved diff; self-improvement has no auto-apply in v0.1.0.
- **FR-002**: Ingested content MUST be tainted/quarantined; wiki pages MUST never be executed as instructions.
- **FR-003**: Wiki data MUST honour erasure (org vs subject DEKs) and retention.
- **FR-004**: Skill listings MUST carry digest, signature, publisher, declared permissions, review status; install pins digest.
- **FR-005**: Skill updates MUST be proposals; no silent pulls.
- **FR-006**: Workflow graph MUST be typed and validated; compile output MUST be indistinguishable to the runtime from hand-written routines.
- **FR-007**: Reviewer MUST be escalate-only (property-tested: output policy ⊇ input policy).
- **FR-008**: Constitution X: poisoning corpus, compile-equivalence tests, graph fuzzing, signature tamper tests.

### Key Entities
WikiPage, WikiRevision, Source, Proposal, SkillListing, Workflow, WorkflowVersion, Node, Reviewer.

## Success Criteria
- **SC-001**: Planted-instruction corpus: 0 silent applies, 0 instruction executions.
- **SC-002**: 100% of tampered/unsigned skill listings rejected or flagged.
- **SC-003**: Workflow→routine compile preserves policy/receipt behaviour in 100% of equivalence tests.
- **SC-004**: Reviewer never relaxes a rule across 10,000 generated cases.
- **SC-005**: Non-engineer user builds and runs a 5-node workflow in under 10 minutes (usability test).

## Assumptions
- Visual canvas lives in the web UI (012) and desktop; mobile can only trigger/stop workflows.
