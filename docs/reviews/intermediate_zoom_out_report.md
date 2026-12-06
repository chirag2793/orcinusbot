# Stage 8: Intermediate Zoom Out Review Report

* **Target:** [design_draft.md](../../design_draft.md)
* **Context:** [README.md](../../README.md), [enterprise_sw_ai_security.md](../../enterprise_sw_ai_security.md), [zoom_out_report.md](zoom_out_report.md)
* **Date:** 2026-12-06
* **Verdict:** **FAIL (Changes Required)**

## Summary: Bloat & Resolution Status

1. **Comprehension / Critic Additions Check:** No new bloat from Comprehension or Critic stages was observed in `design_draft.md`. The document still reflects the pre-resolution draft (and does not include any new additions).
2. **Stage 5 Zoom Out Resolution Check:** **All 6 findings (1 Blocker, 4 Major, 1 Nit) from `zoom_out_report.md` remain completely unresolved** in `design_draft.md`. Because none of the Stage 5 simplifications were applied, the architecture still carries unnecessary distributed-systems IPC/mTLS complexity, duplicated crate boundaries, over-engineered per-subject crypto-shredding, premature AI/infra scope, and internal contradictions.

---

## Unresolved Findings

### 1. [Blocker] Premature `ServiceChannel` IPC/mTLS Abstraction Across an In-Process Modular Monolith
* **Affected Scope:** `Goals` (line 28), `1. Hardened System Topology` (lines 74–97), `2. Zero-Trust Architecture` (line 101), `Detailed Implementation Plan` items 2 & 8 (lines 185–187, 210–212)
* **Simplicity Rationale:** Per `README.md`, OrcinusBot is a single-codebase modular monolith: in `edition-local`, the API, agent runtime, vault, and sandbox manager run embedded in-process inside the Tauri binary; in `edition-hosted`, `server-hosted` and `worker` are Rust binaries sharing Postgres and talking to `sandboxd` over outbound-only `vsock`. Forcing `API <-> agent`, `agent <-> vault`, and `agent <-> sandbox manager` behind a `ServiceChannel` RPC/IPC trait—wired to SPIFFE/SPIRE mTLS in hosted and Unix domain sockets / Windows named pipes with OS peer-credential checks in self-host—invents a microservice network/IPC boundary between modules of the same process.
* **Simpler Alternative:** Keep intra-process Rust trait/function calls inside `server-hosted`, `server-local`, and `worker`. Apply TLS 1.3 (and mTLS where needed) only at real network boundaries (`Edge/WAF -> server-hosted`, `server/worker -> Postgres`, `server -> external SIEM`, and `vsock` to `sandboxd`).

### 2. [Major] Over-Engineered Dual-Store Crypto-Shredding & `VACUUM` Orchestration
* **Affected Scope:** `CUJ 2` (lines 55–59), `3. EU GDPR by Design & Audit Integrity` (lines 109–112), `7. New / Updated Workspace Crates & Data Model Additions` (lines 135–136), `Detailed Implementation Plan` items 3 & 5 (lines 188–194, 201–203)
* **Simplicity Rationale:**
  * **YAGNI on Self-Host (`edition-local`):** Per-subject KMS/OS-keychain DEK wrapping, `subject_keys`, and `shredded_key_tombstones` are unnecessary for a single-user local SQLite file (already encrypted with SQLCipher + single-org constant).
  * **Redundant Erasure Mechanics on Hosted (`edition-hosted`):** Because `audit` and `receipts` already hold zero raw PII (opaque UUIDs + hashes), hard-deleting mutable PII/vector/object-store rows removes user data from live storage. Running per-subject DEK lifecycle *and* synchronous cascading `DELETE` + `VACUUM` in `erasure.rs` doubles complexity (and standard Postgres `VACUUM` does not reclaim/zero OS blocks anyway, while `VACUUM FULL` locks tables). If backup erasure is required, per-org DEKs or short backup retention windows are much simpler.
  * **Reinventing the Wheel:** `README.md` already defines `orcinus-vault` with XChaCha20-Poly1305 envelope encryption and KMS/keychain KEK wrapping. Adding `dek.rs` in `orcinus-privacy` duplicates vault key management.

### 3. [Major] Crate Proliferation & Fragmented Responsibilities (`orcinus-privacy` and `orcinus-guardrails`)
* **Affected Scope:** `4. Encryption, AI Guardrails & Abuse Prevention` (lines 119–120), `7. New / Updated Workspace Crates & Data Model Additions` (line 135), `Detailed Implementation Plan` items 3, 4, & 6 (lines 188–200, 204–206)
* **Simplicity Rationale:** `orcinus-privacy` and `orcinus-guardrails` fragment responsibilities that already belong to existing `README.md` crates (`orcinus-tools`, `orcinus-llm`, `orcinus-approvals`, `orcinus-scheduler`, `orcinus-store`). `design_draft.md` contradicts itself by placing classifiers "in `orcinus-tools` / `orcinus-llm`" on line 119 while putting `classifier.rs` in `orcinus-guardrails` on lines 195–199.
* **Simpler Alternative:** Keep PII redaction in `orcinus-llm` / `orcinus-tools`, residency/ZDR checks in provider traits + `orcinus-approvals`, and GDPR deletion/TTL jobs in `orcinus-scheduler` + `orcinus-store`.

### 4. [Major] Premature AI Classifiers & Custom Anomaly Detection (YAGNI)
* **Affected Scope:** `4. Encryption, AI Guardrails & Abuse Prevention` (lines 119–120), `Detailed Implementation Plan` item 4 (`classifier.rs`, `rate_limit.rs`, lines 199–200)
* **Simplicity Rationale:** `README.md` already addresses prompt injection structurally via taint tracking and fail-closed human approval gates. Adding ML/heuristic input/output classifiers and custom per-tenant/per-IP anomaly detection in Rust is premature before structural taint tracking and standard gateway rate limits are built.

### 5. [Major] Premature Multi-Cell Infra, Full SLSA L3, and Misplaced `jit_access_grants` Table
* **Affected Scope:** `2. Zero-Trust Architecture` (line 103), `3. EU GDPR by Design` (line 108), `5. Supply Chain Security (SLSA L3)` (lines 124–126), `7. New / Updated Workspace Crates & Data Model Additions` (line 136), `Detailed Implementation Plan` items 1, 5, & 9 (lines 182–184, 203, 213–215)
* **Simplicity Rationale:** `jit_access_grants` belongs in cloud IAM/PAM/SSH, not the app DB; launching hosted v0.1.0 in a single `eu-central` cell avoids doubling ops overhead; and GitHub Actions native provenance + `cargo-audit`/`cargo-deny`/`Trivy` avoids a heavyweight full SLSA L3 pipeline across 5+ targets in S0.

### 6. [Nit] Open Questions Contradicted by Implementation Plan & Doc-Sync Drift
* **Affected Scope:** `Open Questions` (lines 40–45) vs. `Detailed Implementation Plan` (lines 187, 193, 203, 222)
* **Simplicity Rationale:** `Open Questions` still lists resolved items (`waiver_signed_at`, TEE deferral, `EnterprisePolicyLock`), and item 12 (`README.md`) lists updates already applied to `README.md`.
