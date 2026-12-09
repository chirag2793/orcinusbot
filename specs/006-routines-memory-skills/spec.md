# Feature Specification: Routines, Memory, Skills & Receipts

**Feature Branch**: `006-routines-memory-skills` | **Created**: 2026-12-06 | **Status**: Draft
**Depends on**: 002, 003; 005 for app events; 013 for teaching | **README stage**: S3 | **Build order**: 3 of the revised order
**Revised**: 2026-12-08, added US7 (act on events) and US8 (teach by showing, moved from 010)
**Input**: Scheduler (cron, webhooks, retries, concurrency, SKIP LOCKED / transactional claim), routines with autonomy level, memory pipeline with embeddings, versioned skills with loader, allowlists, signed receipts with offline verifier, cost forecast, headless Linux tarball + systemd unit.

## User Scenarios & Testing *(mandatory)*

### US1 - A routine runs on schedule or event (P1)
**Independent Test**: Daily routine fires on hosted and on headless self-host.
**Acceptance**:
1. **Given** a cron or webhook trigger, **When** it fires, **Then** exactly one run starts even with multiple workers.
2. **Given** a failing step, **Then** retries follow policy with backoff and a clear terminal state.
3. **Given** concurrency limit reached, **Then** new fires queue or skip per setting.
4. **Given** autonomy level, **Then** risky steps still ask (003 policy); default level [NEEDS CLARIFICATION: default routine autonomy — README Q6; `supervised` is proposed and built].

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

### US7 - Acts when something happens (P1)
**Independent Test**: A new message in a connected app starts a run without anyone asking.
**Acceptance**:
1. **Given** a subscription such as new mail, a mention or a failed build, **When** a matching event arrives, **Then** one run starts, whether the app pushes events or has to be polled.
2. **Given** event content, **Then** it is outside content: it can inform the bot but not instruct it, and outward writes ask.
3. **Given** a burst of events, **Then** rate and budget limits batch or drop them and say so.
4. **Given** time away, **Then** the bot shows what it did, what it skipped and what is waiting for you.

### US8 - Teach a task by showing it (P2)
**Acceptance**: with take-control (013) the person records a task; the system proposes a skill bound to accessibility refs with evidence; typed secrets are not recorded; nothing is saved until the person approves; replay re-validates refs and asks when the page changed.

### Edge Cases
Missed fires during downtime (catch-up policy); duplicate webhook delivery (idempotency key); clock changes/DST; worker crash mid-fire; memory poisoning from untrusted content; receipt key rotation; SQLite single-writer contention; an event the bot's own action caused (self-trigger loop); expired app token while polling; replay on a changed page.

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
- **FR-011**: Event subscriptions MUST run through connector grants, de-duplicate by event id, and not trigger on the bot's own actions.
- **FR-012**: Event content MUST be tainted, and each subscription MUST have a rate limit and a budget that stop it when reached.
- **FR-013**: Teach-by-showing MUST create a proposal with evidence, bind steps to accessibility refs (never coordinates only), omit secret input, and save nothing without approval.

### Key Entities
Routine, Trigger, EventSubscription, Job, Run, Memory, Skill/SkillVersion, TeachRecording, Proposal, Receipt, Forecast.

## Success Criteria
- **SC-001**: 10,000 fires across 8 workers produce exactly 10,000 runs (no duplicates/loss) on both stores.
- **SC-002**: Receipt verifies offline in 100% of valid cases and fails in 100% of tampered cases.
- **SC-003**: Daily routine with memory and skills runs for 7 days on hosted Linux and headless self-host without manual intervention.
- **SC-004**: Memory poisoning corpus yields 0 instruction-following from stored memories.
- **SC-005**: Forecast within ±30% of actual cost for stable routines after 5 runs.
- **SC-006**: 1,000 redelivered and self-caused events start no duplicate or looping runs.
- **SC-007**: An event starts its run within 60 s for pushed events, or one polling interval plus 60 s.
- **SC-008**: Taught skills replay successfully on at least 90% of recorded tasks without edits.

## Assumptions
- Tauri desktop packaging is 007; this spec covers Linux headless only.
