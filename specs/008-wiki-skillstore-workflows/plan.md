# Implementation Plan: LLM Wiki, Skill Store & Visual Workflow Builder

**Branch**: `008-wiki-skillstore-workflows` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 004, 005 (+012 for canvas)
Research, contracts, quickstart, test strategy: §3–§6.

## Summary
Three opt-in knowledge/automation surfaces that must not weaken safety: a human-approved versioned wiki, a signed digest-pinned skill store, and a typed workflow graph that compiles into the existing routine model.

## Technical Context
**Deps**: `pulldown-cmark`, `similar`, FTS5/`tsvector`, `ed25519-dalek`, `petgraph` (validation), `serde_json`; web canvas library chosen in 012 (e.g. React Flow — licence check). **Perf**: workflow validate+compile ≤ 200 ms for 200 nodes.

## Constitution Check
II Pass (wiki never instruction; quarantine). VII Pass (org vs subject DEK split decided in R3). VIII Pass (all edits audited; app-written change log). IX Pass (signed listings). Others Pass. X Pass.

## Project Structure
```text
crates/orcinus-wiki/        # page.rs, revision.rs, ingest.rs, query.rs, lint.rs, retro.rs, proposal.rs, quarantine.rs
crates/orcinus-skills/      # + store/{listing,publish,install,update_proposal}.rs, sign.rs
crates/orcinus-workflow/    # graph.rs (types), validate.rs, compile.rs, risk.rs, version.rs
crates/orcinus-review/      # reviewer.rs (escalate-only), compose.rs
apps/web/src/workflow/      # canvas (spec 012 integration)
```

## 3. Research Decisions
- **R1 Wiki model**: pages are Markdown with front-matter; every change is a `proposal` (diff against current revision) with provenance (source ids, run id, taint flag); approval creates a new immutable revision; app (not LLM) appends the change log.
- **R2 Poisoning defence**: ingest from untrusted sources → `quarantined` until a human releases; retrieved wiki text is injected as delimited reference data, never in system/tool-instruction channels; lint flags imperative-instruction patterns for review; no auto-apply in v0.1.0.
- **R3 Scope & erasure [proposed resolution of NEEDS CLARIFICATION]**: default **per bot**; shared (org-wide) wiki is opt-in by org admin. Shared pages are encrypted under the **org DEK**; any page containing subject-attributed personal data must live in a per-subject area under the **subject DEK** (ingest classifier + human review); erasure shreds subject areas and queues shared pages that cite the subject for review/redaction. Needs owner confirmation (README open question 8).
- **R4 Skill store**: listing = (digest, signature, publisher, permissions_declared, review_status, visibility); public listings countersigned post-review; install copies an immutable `skill_version`; updates create proposals showing diff and permission changes; skills carry no grants.
- **R5 Workflow graph**: nodes `trigger|model|tool|approval|branch|hire_bot|wait`; edges typed; validator: DAG except via `wait`, single trigger root per flow, every tool node has a risk class from its connector, approval gates cannot be bypassed on risky paths (reachability check), max nodes/depth.
- **R6 Compile**: graph → routine steps IR identical to hand-written routine IR (spec 005); workflow ↔ routine mapping is 1:1 and versioned; differential test: execute compiled workflows and equivalent hand-written routines on a fake provider and compare traces/policy decisions/receipts.
- **R7 Reviewer**: runs after deterministic rules; output ∈ {no-change, add-approval, deny}; `compose(rule_decision, reviewer_decision)` = max-restrictive (property-tested).

## 4. Contracts
REST `/v1/wiki/pages|proposals|sources`, `/v1/skills/listings|install|proposals`, `/v1/workflows` (+`/validate`, `/compile`); workflow JSON schema v1; listing signature format = 004 manifest scheme.

## 5. Quickstart
`cargo test -p orcinus-wiki -p orcinus-workflow`; ingest a planted-instruction document via CLI and observe quarantine; build a sample workflow JSON and run `orcinus workflow compile`.

## 6. Test Strategy (delta)
Planted-instruction corpus; property tests (reviewer monotonicity, graph validator vs oracle); differential compile equivalence; graph fuzzing (random graphs never produce a bypassed approval); signature tamper/downgrade; erasure tests for wiki areas; usability test for builder.

## Complexity Tracking
`orcinus-review` is a separate crate to make the "escalate-only" invariant independently testable.
