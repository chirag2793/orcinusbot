# Implementation Plan: Routines, Memory, Skills & Receipts

**Branch**: `006-routines-memory-skills` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 002, 003, 005, 013 (revised 2026-12-08)
Research, contracts, quickstart, test strategy: §3–§6.

## Summary
Unattended work: a trigger-driven scheduler with exactly-once fires, durable memory with taint-aware writes, immutable skills, ed25519-signed receipts with an offline verifier, cost forecast, and a headless Linux tarball.

## Technical Context
**Deps**: `croner`, `jiff` (IANA tzdb for DST/tz; replaces `chrono-tz` due to `RUSTSEC-2026-0555`), `ed25519-dalek`, `ciborium`, portable vector storage (`BYTEA`/`BLOB`) with optional `pgvector`/`sqlite-vec`, an embedding provider (`Embedder` trait via `LlmProvider` or local model). **Perf**: scheduler fire latency ≤ 2 s from due time p95; recall ≤ 150 ms p95 for 10k memories.

## Constitution Check
I–X Pass. Notes: II — memory writes from tainted runs are quarantined (needs approval to promote); VII — memories subject-keyed; VIII — receipts extend audit; X — claim and DST property tests.

## Project Structure
```text
crates/orcinus-scheduler/  # cron.rs, triggers/{cron,webhook,event}.rs, claim.rs, retry.rs, catchup.rs, routine.rs
crates/orcinus-memory/     # extract.rs, consolidate.rs, recall.rs, embed.rs, store.rs
crates/orcinus-skills/     # bundle.rs, loader.rs, allowlist.rs, digest.rs
crates/orcinus-receipts/   # chain.rs, sign.rs, export_cosign.rs; bins/receipt-verify (static, offline)
crates/orcinus-forecast/   # forecast.rs
dist/                      # package.sh, install.sh, systemd unit orcinus.service
```

## 3. Research Decisions
- **R1 Exactly-once fire**: a `routine_fires(routine_id, due_at)` row with `UNIQUE(routine_id, due_at)` inserted by whoever computes the due time; fire creates the run in the same tx; duplicates fail on the constraint. Webhooks: idempotency key table with TTL.
- **R2 Cron/time**: `croner` with IANA tz stored per routine; DST rules: skipped local times fire at the next valid instant once; repeated local times fire once (first occurrence). Documented and property-tested.
- **R3 Catch-up**: per routine `catchup = skip | run_once | run_all(max N)`; default `run_once`.
- **R4 Default autonomy [proposed resolution]**: `supervised` — risky steps ask, with approvals routed to the owner; `autonomous` only by explicit per-routine opt-in and never overrides 003 policy or the trust-score ceiling. Needs owner confirmation (README Q6). As built, the value is stored but `autonomous` behaves like `supervised`.
- **R5 Memory pipeline**: extract (LLM, from run transcript) → consolidate (dedupe/merge, versioned) → recall (top-k hybrid FTS+vector) injected as a delimited non-instruction note. Writes from tainted runs land as `pending` proposals.
- **R6 Embeddings**: provider-agnostic `Embedder` trait; local model default for self-host; hosted uses a ZDR-compliant provider per 003; vectors encrypted? (not feasible with ANN) ⇒ stored per-subject with reaper purge + index rebuild on erasure (003 reaper).
- **R7 Skills**: bundle = manifest + instruction files + optional scripts; stored content-addressed; version immutable; a skill cannot declare tool/secret grants (permissions shown only).
- **R8 Receipts**: per run: ordered list of (step hash, policy decision hash, approval hash) → chain `h_i = SHA256(h_{i-1} ‖ entry_i)`; signature ed25519 over final hash + run metadata; keys in KMS/keychain with `key_id`; verifier is a separate static binary with no network deps; cosign-compatible bundle export optional.
- **R9 Forecast**: median/p90 of historical run cost per routine with price-table version; label uncertainty; fall back to estimate by model/steps for new routines.
- **R10 Tarball**: `cargo-dist` tar.gz with `orcinus-server`, systemd unit (hardened: `ProtectSystem=strict`, `NoNewPrivileges`), signed checksums, upgrade script preserving data dir.

- **R11 App events**: `EventSource` per connector, push where the app offers it, otherwise polling with a stored cursor. Self-host has no inbound port, so polling or an outbound connection is the default there.
- **R12 Teaching** (moved from 010 R6): record take-control events with accessibility snapshots; compile to a skill draft bound to role, name and path; evidence is the snapshot diffs; creates a `proposal(kind='teach_skill')`. Code in `crates/orcinus-teach/`.
- **R13 Proposals**: the `proposals` table is created here; 009 and 010 reuse it.

### As built (differences from R1–R13, awaiting owner approval)
- **Vectors**: stored as `BYTEA`/`BLOB` and ranked in the server, not in `pgvector`/`sqlite-vec`.
- **R5**: no extraction pass over the transcript. The bot saves memories with a `memory_remember` tool.
- **R6**: the only embedder is a local token/trigram hash (similar wording, not similar meaning). No hosted embedding provider.
- **R10**: `dist/package.sh` builds and signs the tarball; `cargo-dist` is not used.
- **R11**: event sources are polled. Nothing is pushed.

## 4. Contracts
`Trigger::next_due(after)`; `Claim::claim_due(now, limit)`; REST `/v1/routines`, `/v1/routines/{id}/runs`, `/v1/memories`, `/v1/skills`, `/v1/runs/{id}/receipt`; verifier CLI `receipt-verify <receipt.json> --pubkey <file>` exit 0/1; webhook `POST /v1/hooks/{id}` with HMAC header.

## 5. Quickstart
`cargo test -p orcinus-scheduler`; `dist/package.sh`; on Ubuntu: `install.sh --pubkey <file>`, create a routine through `POST /v1/routines`, `receipt-verify` offline. See [running-the-server.md](../../docs/running-the-server.md).

## 6. Test Strategy (delta)
Claims: stress 10,000 fires × 8 workers on both stores. Property: cron/DST vs reference model; receipt chain tamper. Fuzz: webhook payload, skill bundle parser. Poisoning corpus for memory. Failure injection: worker crash mid-fire, DB failover. 7-day soak on hosted Linux and headless install.

## Complexity Tracking
Two extra crates (`orcinus-receipts`, `orcinus-forecast`) justified by the offline-verifier requirement and independent release of the verifier; `orcinus-teach` holds R12 teaching recorder/replay.

## Residual Risks & Threat Model (`CHK007`, `CHK008`)
Full STRIDE analysis and trust boundaries live in [docs/threat-models/006-routines-memory-skills.md](../../docs/threat-models/006-routines-memory-skills.md).

| ID | Residual Risk | Mitigation Summary | Owner | Review Date |
| --- | --- | --- | --- | --- |
| RR-006-01 | Self-host runtime memory inspection if host is compromised | Hardened `orcinus.service`, SQLCipher + OS keychain at rest | `@chirag2793` | 2027-03-01 |
| RR-006-02 | Upstream app layout shifts breaking taught skills | Accessibility ref re-validation + pause/ask on mismatch (`SC-008`) | `@chirag2793` | 2027-03-01 |
| RR-006-03 | Forecast divergence on price-table changes or branching runs | Versioned price tables, labelled uncertainty, `003` hard budget caps | `@chirag2793` | 2027-03-01 |
| RR-006-04 | Subtle adversarial phrasing in approved memories | Taint quarantine (`pending`), delimited non-instruction recall | `@chirag2793` | 2027-03-01 |
| RR-006-05 | 30-day reliability & external cosign verifier interop | Nightly 7-day soak gate (`T026`) + tracked deferred tracks (`T032`) | `@chirag2793` | 2027-03-01 |
