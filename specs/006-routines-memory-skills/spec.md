# Feature Specification: Routines, Memory, Skills & Receipts

**Feature Branch**: `006-routines-memory-skills` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 002, 003 | **README stage**: S3
**Input**: Scheduler (cron, webhooks, retries, concurrency, SKIP LOCKED / transactional claim), routines with autonomy level, memory pipeline with embeddings, versioned skills with loader, allowlists, signed receipts with offline verifier, cost forecast, headless Linux tarball + systemd unit.

## User Scenarios & Testing *(mandatory)*

### US1 - A routine runs on schedule or event (P1)
**Independent Test**: Daily routine fires on hosted and on headless self-host.
**Acceptance**:
1. **Given** a cron or webhook trigger, **When** it fires, **Then** exactly one run starts even with multiple workers.
2. **Given** a failing step, **Then** retries follow policy with backoff and a clear terminal state.
3. **Given** concurrency limit reached, **Then** new fires queue or skip per setting.
4. **Given** autonomy level, **Then** risky steps still ask (003 policy); default level [NEEDS CLARIFICATION: default routine autonomy — README Q6].

### US2 - Bots remember (P1)
**Acceptance**: facts are extracted, consolidated and recalled as a hidden note; memories are subject-keyed for erasure; embeddings via pgvector/sqlite-vec; user can view, edit and delete memories.

### US3 - Reusable skills (P2)
**Acceptance**: skills are versioned bundles loaded into runs; changes create new immutable versions; skills cannot grant tools or secrets themselves; allowlists restrict which skills a bot may load.

### US4 - Verifiable receipts (P1)
**Acceptance**: each run yields a hash-chained, ed25519-signed receipt; an offline verifier validates it without network; tampering is detected; export is cosign-compatible.

### US5 - Know cost before it happens (P3)
**Acceptance**: forecast per routine from historical usage with labelled uncertainty; budget caps (003) still enforce.

### US6 - Headless self-host (P2)
**Acceptance**: a .tar.gz with systemd unit installs and runs a routine on Linux without a desktop.

### Edge Cases
Missed fires during downtime (catch-up policy); duplicate webhook delivery (idempotency key); clock changes/DST; worker crash mid-fire; memory poisoning from untrusted content; receipt key rotation; SQLite single-writer contention.

## Requirements *(mandatory)*
- **FR-001**: Job queue MUST use `SKIP LOCKED` claims (Postgres) and a transactional claim (SQLite) with identical contract tests.
- **FR-002**: Cron via `croner` with timezone and DST semantics documented and tested; webhooks authenticated and idempotent.
- **FR-003**: Routines MUST define trigger, steps/prompt, bot, budget, autonomy, retry and concurrency policy.
- **FR-004**: Memory MUST be extracted from tool output only under taint rules (untrusted content cannot write memory as instructions) and stored subject-keyed.
- **FR-005**: Recall MUST inject memory as a clearly delimited, non-instruction note.
- **FR-006**: Skills MUST be versioned, immutable, pinned by digest; loader enforces allowlists.
- **FR-007**: Receipts MUST be hash-chained per run and ed25519-signed with keys in KMS/keychain; verifier MUST work offline.
- **FR-008**: Forecast MUST label uncertainty and use versioned price tables.
- **FR-009**: Self-host tarball MUST include systemd unit, signed checksums and upgrade path.
- **FR-010**: Constitution X: concurrency stress on claims, DST/cron property tests, receipt tamper tests, memory-poisoning corpus.

### Key Entities
Routine, Trigger, Job, Run, Memory, Skill/SkillVersion, Receipt, Forecast.

## Success Criteria
- **SC-001**: 10,000 fires across 8 workers produce exactly 10,000 runs (no duplicates/loss) on both stores.
- **SC-002**: Receipt verifies offline in 100% of valid cases and fails in 100% of tampered cases.
- **SC-003**: Daily routine with memory and skills runs for 7 days on hosted Linux and headless self-host without manual intervention.
- **SC-004**: Memory poisoning corpus yields 0 instruction-following from stored memories.
- **SC-005**: Forecast within ±30% of actual cost for stable routines after 5 runs.

## Assumptions
- Tauri desktop packaging is 007; this spec covers Linux headless only.
