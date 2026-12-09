# 006 — Routines, Memory, Skills & Receipts (`006-routines-memory-skills`)

Status: **works from the server; not complete.** Routines, webhooks, app events, memory, skills and receipts are connected to the server in both editions, and the headless Linux bundle installs. The work is on branch `specs/013-015-teammate-bot`. There is no screen to create routines, memories or skills (planned in 014), and the feature exit gate is not met (see below).

Checked locally on 2026-12-08: `fmt`, `clippy -D warnings`, 256 tests (2 skipped), 10,000-fire stress on SQLite and Postgres, traceability, `gitleaks`, `cargo deny`, web checks. GitHub Actions has not run this work.

## Implemented Crates & Packaging
- **Migration 006 (`006_routines_memory_skills.sql`)**: PG & SQLite schemas with forced PG tenant RLS on all 12 tables and append-only triggers on `receipts` and `skill_versions`, plus `orcinus-store` (`RoutineRepo`, `MemoryRepo`, `SkillRepo`, `ReceiptRepo`, `EventRepo`, `ProposalRepo`), `orcinus-store-pg`, and `orcinus-store-sqlite` implementations, and GDPR Art. 17 erasure/compaction integration in `repo_003.rs`.
- **Scheduler & App Events (`crates/orcinus-scheduler/`)**: `croner` + `jiff` IANA timezone DST engine (`R2`), `routine_fires` exactly-once insert (`R1`), Postgres `FOR UPDATE OF rf SKIP LOCKED` & SQLite `BEGIN IMMEDIATE` claim engine, constant-time HMAC webhook verification + idempotency key deduplication, retry backoff, catch-up policies (`R3`), `supervised` default autonomy (`R4`, proposed), `EventSource` trait (`Mail`, `Slack`, `GitHub`), self-trigger suppression, burst rate/budget caps, and "while you were away" summary.
- **Receipts & Offline Verifier (`crates/orcinus-receipts/`)**: hash-chained zero-PII run entries, Ed25519 signing/key rotation, cosign-compatible bundle export (`export_cosign.rs`), and network-free `receipt-verify` CLI binary.
- **Taint-Aware Memory (`crates/orcinus-memory/`)**: poisoning/instruction-smuggling quarantine (`pending`), consolidation supersession, hybrid FTS+cosine recall in `<orcinus_memory_context>` non-instruction delimiters, DEK encryption via `VaultService`, and subject erasure index purging.
- **Immutable Skills (`crates/orcinus-skills/`)**: canonical CBOR SHA-256 content addressing, TOML parser with traversal/size bounds, per-bot allowlist pinning (`bot_skill_allow`), and zero tool/secret grant escalation.
- **Cost Forecast (`crates/orcinus-forecast/`)**: versioned `PriceTable`, empirical median/p90 forecast with labelled uncertainty + cold-start heuristic fallback, and `003` budget enforcement.
- **Teach-by-Showing (`crates/orcinus-teach/`)**: accessibility-ref binding (coordinates-only rejected), password/secret field omission, `proposals(kind = 'teach_skill')` approval flow, and replay re-validation on page snapshots.
- **Headless Linux Packaging (`dist/`)**: `dist/package.sh` (signed bundle), `dist/install.sh` (verifies the signature; install, upgrade and rollback keep data) and a hardened `dist/orcinus.service`.

## Not done

| Task | What is missing |
| --- | --- |
| T009 | Key rotation in the server; KMS signing for hosted. |
| T010, T027 | Windows and macOS builds and tests; reproducible verifier build. |
| T018 | Install/upgrade/rollback on a CI VM. |
| T019 | The live 7-day run on hosted Linux and a self-host. Only a simulated soak passes. |
| T021, T030 | Coverage thresholds, mutation, Miri, TSan, geiger. |
| T022 | Longer fuzz runs (5 min per PR, 1 h nightly per target). |
| T026 | Three clean nightly runs in CI. |
| T032 | GitHub issues for the deferred test tracks. |
| T034 | Push delivery for apps that offer it. |

## Known limitations

- Routines, memories and skills are managed through the API only.
- Each routine fire creates its own chat session, so the chat list fills up.
- `autonomous` behaves like `supervised`.
- A run that uses a skill is treated as untrusted, so its outward writes ask for approval.
- Skill scripts are stored but never executed.
- Teaching accepts recorded steps through the API; nothing records a browser yet.
- A receipt's policy hash is derived from approval records; steps do not carry a rule id.
- Recall decrypts and ranks every memory: 113 ms at 10,000 (target 150 ms), 1.1 s at 100,000.
- A crash between accepting a webhook and storing its payload loses that delivery.
