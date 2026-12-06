# Stage 5: Initial Zoom Out Review Report

* **Target:** [design_draft.md](../../design_draft.md)
* **Context:** [README.md](../../README.md), [enterprise_sw_ai_security.md](../../enterprise_sw_ai_security.md)
* **Date:** 2026-12-06

---

## Part 1: Zoom Out Review (`egm-zoom-out`)

**Verdict: FAIL (Changes Required)** — Context is sufficient, and the goals (EU GDPR compliance and enterprise defense-in-depth) are legitimate, but the proposed architecture introduces severe over-engineering, premature distributed-systems complexity, duplicated crate boundaries, and misplaced responsibilities that inflate a 5-engineer v0.1.0 timeline from 46–54 weeks to 75–90 weeks.

### Findings

#### 1. [Blocker] Premature `ServiceChannel` IPC/mTLS Abstraction Across an In-Process Modular Monolith
* **Affected Scope:** `Goals` (line 28), `1. Hardened System Topology` (lines 74–97), `2. Zero-Trust Architecture` (line 101), `Detailed Implementation Plan` items 2 & 8 (lines 185–187, 210–212)
* **Simplicity Rationale:** Per `README.md`, OrcinusBot is a single-codebase modular monolith: in `edition-local`, the API, agent runtime, vault, and sandbox manager run **embedded in-process** inside the Tauri binary; in `edition-hosted`, `server-hosted` and `worker` are Rust binaries sharing Postgres and talking to `sandboxd` over outbound-only `vsock`.
  * Forcing `API <-> agent`, `agent <-> vault`, and `agent <-> sandbox manager` behind a `ServiceChannel` RPC/IPC trait—implemented as **SPIFFE/SPIRE mTLS** in hosted and **Unix domain sockets / Windows named pipes with OS peer-credential checks** in self-host—invents a microservice network/IPC boundary between modules of the *same process*.
  * **Simpler Alternative:** Keep intra-process Rust trait/function calls inside `server-hosted`, `server-local`, and `worker`. Use standard TLS 1.3 (and mTLS if required) only at actual network boundaries (`Edge/WAF -> server-hosted`, `server/worker -> Postgres`, `server -> external SIEM`, and `vsock` to `sandboxd`).

#### 2. [Major] Over-Engineered Dual-Store Crypto-Shredding & `VACUUM` Orchestration
* **Affected Scope:** `3. EU GDPR by Design & Audit Integrity` (lines 109–112), `7. New / Updated Workspace Crates & Data Model Additions` (lines 135–136), `Detailed Implementation Plan` items 3 & 5 (lines 188–194, 201–203)
* **Simplicity Rationale:**
  * **YAGNI on Self-Host (`edition-local`):** Per-subject KMS/OS-keychain DEK wrapping, `subject_keys`, and `shredded_key_tombstones` make no sense for a single-user local SQLite file (which already uses SQLCipher + single-org constant). Local users control their own disk and can simply delete rows/files.
  * **Redundant Erasure Mechanics on Hosted (`edition-hosted`):** Because `audit` and `receipts` are already refactored to hold zero raw PII (opaque UUIDs + hashes), hard-deleting mutable PII/vector/object-store rows already removes user data from live storage. Maintaining per-subject DEKs *and* running cascading `DELETE` + `VACUUM` in `erasure.rs` doubles the complexity—and standard Postgres `VACUUM` does not zero/reclaim OS blocks anyway (while `VACUUM FULL` locks tables). If backup erasure is required, **per-org** DEKs (or short backup retention windows) are vastly simpler than per-subject DEK lifecycle + tombstone replay logic.
  * **Reinventing the Wheel:** `README.md` already specifies `orcinus-vault` with XChaCha20-Poly1305 envelope encryption and KMS/keychain KEK wrapping. Creating a separate `dek.rs` in `orcinus-privacy` duplicates vault key-management infrastructure.

#### 3. [Major] Crate Proliferation & Fragmented Responsibilities (`orcinus-guardrails` and `orcinus-privacy`)
* **Affected Scope:** `4. Encryption, AI Guardrails & Abuse Prevention` (lines 119–120), `7. New / Updated Workspace Crates & Data Model Additions` (line 135), `Detailed Implementation Plan` items 3, 4, & 6 (lines 188–200, 204–206)
* **Simplicity Rationale:** Adding `orcinus-guardrails` and `orcinus-privacy` fragments logic that already belongs to existing crates defined in `README.md`:
  * `orcinus-tools` already owns "policy hook, redaction" and `orcinus-llm` / S4 already owns the "hosted-brain redactor". `design_draft.md` (line 119) blurs the boundary by placing classifiers "in `orcinus-tools` / `orcinus-llm`" while line 195 puts them in `orcinus-guardrails`.
  * `zdr_registry.rs` belongs as metadata on existing provider/connector traits and policy checks in `orcinus-approvals`, not in a separate `orcinus-privacy` crate.
  * **Simpler Alternative:** Keep PII redaction in `orcinus-llm` / `orcinus-tools`, residency/ZDR checks in provider traits + `orcinus-approvals`, and GDPR deletion/TTL jobs in `orcinus-scheduler` + `orcinus-store`.

#### 4. [Major] Premature AI Classifiers & Custom Anomaly Detection (YAGNI)
* **Affected Scope:** `4. Encryption, AI Guardrails & Abuse Prevention` (lines 119–120), `Detailed Implementation Plan` item 4 (`classifier.rs`, `rate_limit.rs`, lines 199–200)
* **Simplicity Rationale:**
  * **Prompt-Injection/Jailbreak Classifiers (`classifier.rs`):** `README.md` already contains prompt injection structurally via **taint tracking + fail-closed human approval gates**. Adding ML/heuristic input/output classifiers introduces latency, false positives, and model-bundling/API-cost questions (especially in offline self-host) before structural taint tracking is even built.
  * **Custom Anomaly Detection (`rate_limit.rs`):** Building custom per-tenant/per-IP anomaly detection in Rust on top of existing budget caps and edge/WAF rate limits is premature optimization. Standard gateway rate-limiting + existing budget caps suffice until real abuse patterns are observed.

#### 5. [Major] Premature Multi-Cell Infra, Full SLSA L3, and Misplaced `jit_access_grants` Table
* **Affected Scope:** `2. Zero-Trust Architecture` (line 103), `3. EU GDPR by Design` (line 108), `5. Supply Chain Security (SLSA L3)` (lines 124–126), `7. New / Updated Workspace Crates & Data Model Additions` (line 136), `Detailed Implementation Plan` items 1, 5, & 9 (lines 182–184, 203, 213–215)
* **Simplicity Rationale:**
  * **Misplaced Layer (`jit_access_grants`):** Storing infrastructure operator JIT access grants inside the application's `orcinus-store` Postgres/SQLite schema is the wrong architectural layer (and meaningless in self-host SQLite). Infrastructure JIT access belongs in the cloud IAM / PAM / SSH layer (e.g., AWS IAM Identity Center, Teleport, Tailscale), not in the app database.
  * **Premature Dual-Cell (`eu-central` + `us-east`) at v0.1.0:** Operating two isolated regional cells with duplicate DR, KMS, and SIEM pipelines from day one doubles ops overhead. Launching hosted v0.1.0 in a single `eu-central` cell satisfies EU GDPR residency while keeping the architecture open to adding `us-east` when demand warrants it.
  * **SLSA L3 Heavyweight Pipeline:** True hermetic SLSA L3 across 3 desktop OSes, 2 mobile OSes, server containers, and a Linux guest rootfs is a large DevOps sink. Using GitHub Actions native provenance (`actions/attest-build-provenance`), `cargo-audit`/`cargo-deny`, `Trivy`, and Tauri's existing signing/notarization achieves ~90% of the security benefit at a fraction of the cost.

#### 6. [Nit] Open Questions Contradicted by Implementation Plan & Doc-Sync Drift
* **Affected Scope:** `Open Questions` (lines 40–45) vs. `Detailed Implementation Plan` (lines 187, 193, 203, 222)
* **Simplicity Rationale:** `Open Questions` still asks whether EU orgs can use a cross-border waiver, whether TEEs are deferred, and whether `EnterprisePolicyLock` is server-pushed—yet the `Detailed Implementation Plan` already commits to `waiver_signed_at`, TEE deferral, and `EnterprisePolicyLock`. Additionally, item 12 (`README.md (Modify — Step 6 Finalization)`) lists updates that are already present in `README.md`.

---

## Part 2: Inventive Catalyst Review (`egm-inventive-catalyst`)

### Finding 1
1. **Severity**: Major
2. **Affected Scope**: `4. Encryption, AI Guardrails & Abuse Prevention` / `crates/orcinus-guardrails/` (`sanitizer.rs`, `classifier.rs`) & `crates/orcinus-llm/`
3. **False Compromise**: The design specifies "mandatory PII/secret sanitization before any non-local LLM call" (lines 119, 198) and embeds both PII sanitization and prompt-injection/jailbreak classifiers inline within `orcinus-tools` / `orcinus-llm`. Treating PII protection as one-way redaction forces an unnecessary trade-off between **EU privacy compliance** (stripping PII before egress) and **agent task utility** (the LLM needing entity identities—such as names, emails, or recipients in CUJ 1—to reason and populate downstream MCP tool arguments). Inline classifier execution also couples synchronous LLM request latency to ML inference.
4. **Proposed Resolution**:
   * **Intermediary (Reversible Pseudonymizing Egress Proxy):** Replace destructive sanitization with a session-scoped tokenization proxy that swaps detected PII for deterministic opaque placeholders (e.g., `[PERSON_1]`, `[EMAIL_1]`) prior to LLM egress, and re-hydrates them only at the policy-approved tool/MCP execution boundary inside the control plane.
   * **Extraction / Taking Out:** Extract ML prompt-injection and PII/NER classifiers into an isolated, independently scalable sidecar or pre-flight service rather than coupling classifier execution into `orcinus-tools` / `orcinus-llm`.
5. **Secondary Liabilities**:
   * *Intermediary:* Requires maintaining an ephemeral, encrypted token-mapping store per run (covered by GDPR TTL purging and crypto-shredding) and handling edge cases where LLMs reformat or partially quote placeholder tokens.
   * *Extraction:* Adds IPC/network serialization latency between the agent runtime and classifier service, plus an extra operational artifact to deploy and monitor.

### Finding 2
1. **Severity**: Major
2. **Affected Scope**: `3. EU GDPR by Design & Audit Integrity` / `crates/orcinus-privacy/src/erasure.rs`
3. **False Compromise**: `erasure.rs` is designed as a synchronous orchestrator that destroys subject DEKs and immediately executes cascading hard `DELETE` + `VACUUM` across Postgres, `pgvector`, and object-store prefixes (lines 112, 192). Running `VACUUM` and cascading `pgvector` index mutations per erasure request introduces severe I/O spikes and lock contention on a multi-tenant database, while still not purging historical WAL archives or snapshots (which is why crypto-shredding and `shredded_key_tombstones` exist).
4. **Proposed Resolution**: **Segmentation + Inversion (O(1) Crypto-Shredding with Asynchronous Compaction)**:
   * Keep the synchronous GDPR Art. 17 path *O(1)*: destroy the subject's KMS DEK, write the `shredded_key_tombstones` entry, and mark subject records/prefixes as logically tombstoned so all encrypted payloads are immediately unrecoverable.
   * Invert physical reclamation (batched `DELETE`s, `pgvector` index cleanup, object-store prefix deletion, and scheduled `VACUUM` or partitioned table drops) into an asynchronous, rate-limited background worker (`reaper.rs`).
5. **Secondary Liabilities**:
   * *Segmentation / Inversion:* Unreadable ciphertext rows and non-PII structural metadata (UUIDs, timestamps) remain on disk until the asynchronous compaction window completes; requires durable job tracking and retry logic in `reaper.rs` to guarantee physical deletion SLAs.

### Finding 3
1. **Severity**: Major
2. **Affected Scope**: `6. Reliability, Observability & Disaster Recovery` & `1. Hardened System Topology` (`api`, `vault`, `sbm` -> `siem`)
3. **False Compromise**: Control-plane components (`api`, `vault`, `sbm`) stream PII-scrubbed OpenTelemetry traces and audit hashes directly to an external WORM SIEM sink (lines 96, 130) with no specified buffering, backpressure, or failure-mode policy. When the external SIEM is unreachable or throttled, the system either silently drops audit hashes (breaking tamper-evident audit completeness) or blocks control-plane operations such as `vault` secret fills and `api` requests.
4. **Proposed Resolution**: **Beforehand Cushioning + Intermediary (Encrypted Local Write-Ahead Buffer & Audit Shipper)**:
   * Decouple `api`, `vault`, and `sbm` from direct external SIEM network calls using an intermediate audit-shipper sidecar backed by a bounded, encrypted local write-ahead buffer.
   * Buffer events locally during transient SIEM outages and apply explicit backpressure/fail-closed rules for high-risk actions (e.g., `vault` fills) only when the buffer reaches its high-watermark.
5. **Secondary Liabilities**:
   * *Beforehand Cushioning / Intermediary:* Introduces local disk/queue management, requires AES-256 encryption for buffered telemetry/hashes at rest, and creates a small eventual-consistency lag before events appear in the central WORM SIEM.
