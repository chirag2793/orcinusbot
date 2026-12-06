# Cross-Artifact Analysis: Core Platform Foundation

**Date**: 2026-12-06 | Artifacts: constitution v1.1.0, spec.md, plan.md, research.md, data-model.md, contracts/, tasks.md, test-strategy.md, traceability.md, checklists/

## Result: no blocking inconsistencies; 6 follow-ups

| # | Severity | Finding | Action |
| --- | --- | --- | --- |
| A1 | Medium | spec.md FR-022 lists `kdf_iter=256000` as a requirement, but research R3 makes it moot on the raw-key path | Reword FR-022 at next spec revision: "memory-hard KDF with specified Argon2id parameters; PBKDF2 settings only on the passphrase-direct fallback" |
| A2 | Medium | RDS `ssl_min_protocol_version=TLSv1.3` unverified (R5, T017) | Verify during T017; keep client-side enforcement as fallback; update FR-021 if server-side is impossible |
| A3 | Low | design_draft audit DDL omits `seq`/`row_hash` (added in R2) | Note deviation in design_draft or README sync (T049) |
| A4 | Low | Security checklist open items: CHK004 (admission rule for container driver), CHK008 (chain-key rotation), CHK014, CHK018, CHK020 (threat model) | Create `docs/threat-model.md`; decide rotation before S2 |
| A5 | Low | tasks.md Phase 8 tests T052–T071 attach to earlier phases; "Gate S1 exit" requires 3 clean nights, which adds ≥3 calendar days after code-complete | Accept; schedule nightly jobs from first merge |
| A6 | Info | Spike R13 (T010) recorded as done in research.md but tasks.md checkbox unchecked | Tick T010 when confirmed |

## Coverage
- Every FR (001–033) and SC (001–012) maps to tasks and tests (traceability.md).
- Every user story has independent tests and a gate.
- Constitution I–X: all Pass; Principle III carries one scoped exception (container driver, dogfood only).
- Deferred tracks T072–T083 are explicitly outside S1 exit.
