# Threat Model: Routines, Memory, Skills & Receipts (`006-routines-memory-skills`)

**Scope**: Builds on [001 Threat Model](../threat-model.md), [002 Threat Model](002-agent-core.md), [003 Threat Model](003-vault-policy-approvals.md), [004 Threat Model](004-web-ui.md), and [005 Threat Model](005-connector-framework.md). Covers the trigger-driven scheduler (`orcinus-scheduler`), tamper-evident Ed25519 run receipts & offline `receipt-verify` binary (`orcinus-receipts`), taint-aware durable memory & hybrid recall (`orcinus-memory`), content-addressed immutable skill bundles & allowlists (`orcinus-skills`), routine cost forecasting (`orcinus-forecast`), app event subscriptions & teach-by-showing proposals (`orcinus-teach`), and the headless Linux tarball & hardened `systemd` unit (`dist/`).

## 1. Trust Boundaries & Data Flows

1. **Multi-Worker Scheduler (`orcinus-scheduler`) <-> Stores (`orcinus-store-pg` / `orcinus-store-sqlite`)**:
   - Trigger evaluation (`croner` + IANA `chrono-tz`) writes `(routine_id, due_at)` into `routine_fires` with `PRIMARY KEY (routine_id, due_at)` before job claim/run creation; duplicate due instants fail on the constraint and never double-start a run.
   - Postgres claims use `FOR UPDATE SKIP LOCKED`; SQLite uses `BEGIN IMMEDIATE` transactional claims with bounded retry/backoff and identical contract tests.
   - Webhooks authenticate callers with constant-time HMAC-SHA256 verification and deduplicate `(routine_id, idempotency_key)` inside `webhook_deliveries` before inserting a fire/run.
   - Routine default autonomy is `supervised` (`R4`): risky actions continue to pass through `003` policy evaluation and owner approval queues; `autonomous` opt-in never overrides `003` policy denies, trust-score ceilings, or budget caps.
2. **Untrusted Content / App Events <-> Memory Pipeline (`orcinus-memory`)**:
   - Text extracted from tool outputs, web fetches, or external app events carries `tainted = true`. Tainted writes land exclusively in `status = 'pending'` proposals and never enter `status = 'active'` recall without explicit human promotion.
   - Active recalled memories injected into prompts are wrapped in strict non-instruction delimiters (escaping any lookalike closing delimiter) so stored text cannot spoof system/developer instructions.
   - Memory ciphertext uses `dek_envelopes` keyed by `subject_id`; 003 erasure tombstones memory rows, purges vector embeddings, and rebuilds indices.
3. **Skill Bundles & Proposals <-> Agent Runs (`orcinus-skills`)**:
   - Skill versions are stored content-addressed (`SHA-256` digest over canonical bundle manifest + instructions + optional script metadata) and are immutable once published (`UNIQUE (skill_id, version)`).
   - Skills cannot self-grant tools, connectors, or vault secrets; declared permissions are advisory metadata only. Actual execution checks per-bot `bot_skill_allow` + pinned digest before loading.
4. **Run Telemetry / Signing Keys <-> Receipts & `receipt-verify` (`orcinus-receipts`)**:
   - Per-run entries `(step_hash, policy_decision_hash, approval_hash)` form a SHA-256 hash chain (`h_i = SHA256(h_{i-1} || entry_i)`), signed with Ed25519 over the final hash and run metadata.
   - Receipt bodies store cryptographic hashes and opaque UUIDs only (zero PII / prompt secrets); Postgres/SQLite triggers enforce immutability (`BEFORE UPDATE OR DELETE`).
   - `receipt-verify` verifies chains and Ed25519 signatures completely offline (no network stack linked or called).
5. **External Event Sources & Take-Control Recorder <-> Teach Proposals (`orcinus-teach`)**:
   - App events flow through active connector grants, deduplicate `(subscription_id, event_id)`, drop or batch bursts under per-subscription `max_per_hour` and `003` budgets, ignore self-originated event IDs/actor markers, and mark all event payloads `tainted = true`.
   - Teach-by-showing drops secret/password field inputs before encrypting recordings, rejects coordinate-only steps (requires accessibility role/name/path refs), creates a `proposals` row (`kind = 'teach_skill'`) requiring owner approval before saving a skill version, and re-validates accessibility refs on replay.
6. **Self-Host Tarball & `systemd` Unit (`dist/`) <-> Host Linux OS**:
   - Tarballs carry signed SHA-256 checksums verified by the install/upgrade script prior to unpacking; `orcinus.service` enables `NoNewPrivileges=yes`, `ProtectSystem=strict`, `ProtectHome=yes`, and `PrivateTmp=yes` while preserving the operator data directory on upgrade.

---

## 2. STRIDE Analysis

| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Forged webhook deliveries, unauthenticated event pushes, spoofed receipt signatures, or impersonated skill publishers | Constant-time HMAC verification on webhooks (`T004`), Ed25519 signature verification against trusted `key_id` in `receipt-verify` (`T009`, `T010`), digest-pinned `bot_skill_allow` (`T015`) | Webhook auth & idempotency suite (`T001`, `T004`), signature tamper suite (`T007`, `SC-002`) |
| **Tampering** | Mutating stored receipts, swapping skill bundles after approval, prompt injection into memory/events, or replaying coordinates onto a moved UI button | Append-only DB triggers on `receipts`, hash-chain linkage + offline verifier (`T007`, `T008`), content-addressed immutable `skill_versions` (`T014`, `T015`), taint quarantine + non-instruction recall delimiters (`T011`, `SC-004`), accessibility ref re-validation before replay (`T037`, `T040`) | Chain tamper tests (`SC-002`), skill digest fuzz/immutability (`T014`), poisoning corpus (`T011`), changed-page replay test (`T037`, `T040`) |
| **Repudiation** | Missing record of why a routine ran, what policy/approval allowed a step, or who promoted a memory/taught skill | `routine_fires`, `event_deliveries`, immutable signed `receipts`, `proposals.decided_by` / `decided_at`, and `001` audit trail entries | Receipt & proposal audit contract tests (`T008`, `T038`) |
| **Information Disclosure** | Receipt signing keys or decrypted memory contents leaked to logs, errors, `Debug`, or prompts; typed passwords captured during teach-by-showing; erased subject embeddings left behind | `Zeroizing` wrappers & `[REDACTED]` `Debug` impls (`T028`), zero-PII receipt body (`data-model.md`), secret-field omission prior to persistence (`T037`), per-subject `dek_envelopes` + 003 reaper index purge (`T013`) | Leak canaries (`T028`), secret-input rejection test (`T037`), subject erasure test (`T013`) |
| **Denial of Service** | 8-worker claim contention / duplicate fires, self-trigger event loops, webhook/event floods, or SQLite lock contention / DST transitions | `PRIMARY KEY (routine_id, due_at)` + `SKIP LOCKED`/transactional claim (`T001`, `T006`), self-caused event suppression & per-subscription rate/budget caps (`T033`, `T035`), bounded webhook idempotency & backoff (`T004`, `T005`), DST property model (`T001`) | 10k-fire × 8-worker chaos stress (`T006`, `SC-001`), self-trigger & burst suite (`T033`, `SC-006`) |
| **Elevation of Privilege** | Tainted tool/event output promoting active instructions, skill bundles claiming extra tools/secrets, or `autonomous` routines bypassing 003 approvals/budgets | Default `supervised` autonomy (`R4`), tainted memories quarantined (`pending`), skills barred from declaring tool/secret grants (`T014`), mandatory 003 policy/budget enforcement (`T005`, `T016`) | Memory poisoning & taint tests (`T011`), no-grant-escalation property test (`T014`, Gate D) |

---

## 3. Residual Risks & Review Schedule

| ID | Residual Risk | Mitigation / Rationale | Owner | Review Date |
| --- | --- | --- | --- | --- |
| RR-006-01 | Host compromise on self-host Linux can inspect local memory plaintext while an active unlocked session runs | `orcinus.service` hardens filesystem/privilege boundaries (`ProtectSystem=strict`, `NoNewPrivileges=yes`); encrypted SQLCipher + OS keychain protects at-rest data (`001`/`003`) | `@chirag2793` | 2027-03-01 |
| RR-006-02 | Upstream external app UI/DOM changes can break taught skills even with accessibility role/name/path bindings | Replay re-validates target accessibility refs and pauses for owner confirmation on mismatch (`T040`), targeting `>= 90%` zero-edit replay (`SC-008`) | `@chirag2793` | 2027-03-01 |
| RR-006-03 | Historical run-cost forecasts can mispredict after sudden upstream LLM price changes or multi-step workflow branching | Versioned price tables, explicit confidence/uncertainty labels (`T016`), and mandatory `003` hard budget caps prevent unbounded spend | `@chirag2793` | 2027-03-01 |
| RR-006-04 | Subtle indirect prompt injection phrasing within user-approved memories or untainted summaries | Quarantined by default when any tainted source participates, human confirmation required on promotion (`T013`), and delimited non-instruction recall injection (`T012`) | `@chirag2793` | 2027-03-01 |
| RR-006-05 | Long-horizon clock skew / multi-day reliability & external cosign verifier compatibility require continuous soak | 7-day hosted/self-host soak (`T019`, `T026`) nightly jobs plus deferred 30-day reliability trial and external cosign interoperability check (`T032`) | `@chirag2793` | 2027-03-01 |
