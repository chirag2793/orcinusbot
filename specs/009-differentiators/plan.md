# Implementation Plan: Differentiators

**Branch**: `009-differentiators` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 005, 007 (and 003, 008 proposals)
Research, contracts, quickstart, test strategy: §3–§6. Implementation order inside this feature: rewind → dry-run → receipt anchoring → hiring → teach-once → trust scores.

## Summary
Features that depend on snapshots, receipts and budgets: rewind/replay, dry-run via intent capture, optional receipt anchoring, contract-bound bot-to-bot hiring, teach-once from recordings, and trust-score suggestions with a code-enforced ceiling.

## Technical Context
**Deps**: overlayfs (guest), existing snapshot service (007), `ed25519-dalek`, an optional transparency-log client (decision R3). **Perf**: rewind ≤ 5 s for ≤ 1 GB diff; dry-run overhead ≤ 20%.

## Constitution Check
I–X Pass. II: hired-bot output is untrusted/tainted; III: dry-run enforced at proxy/tool layer, not by guest cooperation; VIII: all contract actions audited. Trust ceiling coded as a const table with tests (VIII/II).

## Project Structure
```text
crates/orcinus-snapshot/   # overlay.rs, checkpoint.rs, rewind.rs, capability.rs (per driver)
crates/orcinus-dryrun/     # intent.rs, capture.rs (tool layer + proxy hooks), promote.rs
crates/orcinus-receipts/   # + anchor.rs (optional, async)
crates/orcinus-hire/       # contract.rs, mailbox.rs, policy_intersect.rs, limits.rs
crates/orcinus-teach/      # recorder.rs, ref_binding.rs, proposal.rs, replay_check.rs
crates/orcinus-trust/      # score.rs, ceiling.rs (const), suggest.rs
```

## 3. Research Decisions
- **R1 Rewind**: base image RO + overlayfs upperdir per checkpoint; checkpoint = tar/btrfs-style snapshot of upperdir + browser profile dir; restore = swap upperdir; browser profile included; external side effects listed in a "not undone" report derived from the audit trail.
- **R2 Dry-run**: run mode flag in run context; tool layer routes every tool with `risk_class ≥ write` to `capture(intent)` instead of executing; egress proxy in `dryrun` mode denies non-GET/HEAD and records the attempted request; reads execute normally; intent list is reviewable and can be promoted to a real run (re-validated, since the world may have changed).
- **R3 Anchoring**: optional hash-only anchoring of receipt `final_hash` to an RFC 3161 TSA or a transparency log (Rekor-compatible); async with retry; never blocks runs; proof stored with the receipt.
- **R4 Mailbox & hiring [proposed resolution of NEEDS CLARIFICATION]**: messaging allowed only within the same org; default same-owner bots; cross-owner requires the callee-owner's explicit acceptance of a contract; approvals for callee-side risky actions route to the callee's owner; cross-tenant denied at the type level (`OrgId` equality required). Needs owner confirmation (README open question 5).
- **R5 Contract**: `{scope, budget, deadline, secret_grants, deliverable_schema, max_depth, max_children}`; effective policy = intersection(caller_policy, callee_policy, contract_policy) computed by set operations on rules (never union); recursion depth and fan-out hard-limited; budget carved from caller's budget with reserve/settle (003).
- **R6 Teach-once**: record live-view events (clicks/keys) alongside AX snapshots; compile to a skill draft whose steps bind to AX refs (role+name+path), not coordinates; evidence = screenshots/AX diffs; creates a `proposal(kind='teach_skill')`; replay re-validates refs, on mismatch pauses and asks.
- **R7 Trust scores**: features = approval history by (tool, origin, bot); suggestion = proposed `policy_rule` shown in inbox; **ceiling** = const set of action classes `{destructive, send, post, spend, credential_change, new_origin_secret_use}` excluded from eligibility; suggestion generator filters through `ceiling::eligible(class)` and policy writer re-checks (defence in depth).

## 4. Contracts
`Checkpoint{create(sandbox)->Id, restore(id)}`; `RunMode::{Live, DryRun}`; `Intent{tool, args_hash, target, class}`; `HireRequest{contract}`/`HireResult{deliverable, tainted:true}`; `TrustSuggestion{rule_draft, evidence}`; REST `/v1/checkpoints`, `/v1/runs/{id}/dryrun`, `/v1/contracts`, `/v1/mailbox`, `/v1/teach/recordings`, `/v1/trust/suggestions`.

## 5. Quickstart
`cargo test -p orcinus-snapshot -p orcinus-dryrun`; run dry-run demo: `orcinus run --dry-run routine.yaml` then `orcinus intents list`; rewind demo against the Linux container driver.

## 6. Test Strategy (delta)
Byte-identical rewind tests; dry-run no-leak suite (proxy capture shows zero non-read egress); 10,000 generated contracts to check privilege bounds (property: effective ⊆ each input); recursion/fan-out limit tests; trust ceiling property test (no ineligible class ever suggested or written); teach-once replay robustness on mutated pages.

## Complexity Tracking
Six small crates mirror six independently testable capabilities; merging would blur the safety invariants (ceiling, intersection, dry-run).
