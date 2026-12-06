# Stage 9: Implementation Readiness Report (`DetailedRange` 176..235)

* **Target:** [design_draft.md](../../design_draft.md) (lines 176..235)
* **Context:** [README.md](../../README.md), [enterprise_sw_ai_security.md](../../enterprise_sw_ai_security.md)
* **Date:** 2026-12-06
* **Verdict:** **FAIL (Not Implementation-Ready)**

---

## Part 1: Implementation Readiness (`egm-implementation-readiness`)

### 1. [Blocker] Directory-Level Paths Instead of Exact Repository-Relative File Paths
* **Affected Scope:** Target Files & Components (lines 188–221, Items 3, 4, 5, 7, 8, 9, 10, 11).
* **Finding & Guidance:** Bare directories (`crates/orcinus-privacy/`, `crates/orcinus-guardrails/`, `crates/orcinus-store/src/schema/`, `crates/orcinus-sandbox/`, `crates/orcinus-guest/`, `bins/server-hosted/`, `infra/`, `apps/mobile/`, `tests/security/`, etc.) omit exact file paths, `Cargo.toml` manifests (including root workspace `Cargo.toml`), and `src/lib.rs` / `src/main.rs` entrypoints. Replace every directory reference with exact repository-relative file paths.

### 2. [Blocker] Missing Sequential Buildable/Testable Phasing & Checkpoints
* **Affected Scope:** Detailed Implementation Plan (lines 176–231).
* **Finding & Guidance:** Work is grouped by component with multi-stage tags (`S0–S1`, `S1–S3`, `S1–S5`, `S1/S5/S7`) rather than sequential phases (S0, S1, S2, ...) with exact per-phase file changes and build/test exit gates.

### 3. [Blocker] Zero-Decision Violations in `ServiceChannel`, `EnterprisePolicyLock`, and Transport Stack
* **Affected Scope:** Item 2 (lines 185–187) and Item 8 (lines 210–212).
* **Finding & Guidance:** `ServiceChannel` lacks trait signatures, async/error types, and leaves SPIFFE/SPIRE vs. KMS short-lived certs and `rustls` vs. `tonic` undecided. `EnterprisePolicyLock` lacks struct fields, serialization schema, and precedence semantics.

### 4. [Blocker] Unspecified Crate APIs & Crypto/Erasure Parameters in `orcinus-privacy`
* **Affected Scope:** Item 3 (lines 188–194).
* **Finding & Guidance:** `dek.rs` omits DEK envelope format, AEAD cipher, and rotation triggers; `erasure.rs` omits deletion order and idempotent retry handling; `zdr_registry.rs` leaves admin waiver existence/schema open; `reaper.rs` omits default TTL values per resource kind and scheduling interval.

### 5. [Blocker] Unspecified AI Guardrail Mechanisms in `orcinus-guardrails`
* **Affected Scope:** Item 4 (lines 195–200).
* **Finding & Guidance:** `sanitizer.rs` omits PII/secret detection method and placeholder format; `classifier.rs` omits scoring engine (regex/ONNX/LLM-as-judge), thresholds, and hook signatures; `rate_limit.rs` omits concrete limits, window algorithm, and storage backend.

### 6. [Blocker] Missing SQL DDL & Repository Trait Signatures
* **Affected Scope:** Item 5 (lines 201–203).
* **Finding & Guidance:** `subject_keys`, `shredded_key_tombstones`, `provider_zdr_policies`, `retention_policies`, `jit_access_grants`, and refactored `audit`/`receipts` tables lack column definitions, types, keys, indexes, RLS policies, and Rust repository trait methods.

### 7. [Blocker] Undecided Cloud Vendor & IaC Tooling in `infra/`
* **Affected Scope:** Item 9 (lines 213–215).
* **Finding & Guidance:** Leaves AWS vs. GCP undecided, omits IaC tool (Terraform/OpenTofu/Pulumi), and omits WAL/backup tooling (`pgBackRest`, `WAL-G`, or managed PITR).

### 8. [Major] Unspecified `sqlx` + SQLCipher Linking & Argon2id Parameters
* **Affected Scope:** Item 5 (line 203).
* **Finding & Guidance:** `sqlx` does not ship SQLCipher by default; specify the Cargo dependency/linking setup, Argon2id parameters, keychain service/account naming, and SQLCipher PRAGMAs.

### 9. [Major] Unspecified WORM SIEM Protocol & `sandboxd` OTel Propagation
* **Affected Scope:** Item 8 (line 212) and Item 7 (line 209).
* **Finding & Guidance:** Specify the concrete WORM SIEM protocol/sink (e.g., OTLP/gRPC, S3 Object Lock, Splunk HEC), batching/backpressure behavior, and `sandboxd` trace-context propagation format.

### 10. [Major] Verification Plan Lacks Specific Happy-Path & Edge-Case Test Cases
* **Affected Scope:** Item 11 (lines 219–221) and Verification Plan (lines 226–231).
* **Finding & Guidance:** Enumerate specific test cases (e.g., partial GDPR erasure idempotency, DR restore with `shredded_key_tombstones`, fail-closed ZDR with/without waiver, expired JIT grants, mobile cert-pin override).

### 11. [Nit] Omitted `bins/sandboxd-host/` & Undefined `Step 6 Finalization`
* **Affected Scope:** Item 8 (line 210) and Item 12 (line 222).

---

## Part 2: Codebase Details Audit (`egm-codebase-details`)

**Workspace Status:** Verified `/home/chirag/Projects/orcinusbot` is **greenfield** (`Cargo.toml`, `.github/workflows/ci.yml`, and `crates/orcinus-core/src/lib.rs` do not exist; only documentation files are present).

1. **[Blocker] False `Modify` / `Refactor` Claims Against a Greenfield Workspace (Items 2, 5, 6, 7, 8, 10):** All code items except `README.md` must be marked `Create` (including root `Cargo.toml` and workspace scaffolding), because no crates, binaries, apps, or schemas exist on disk yet.
2. **[Blocker] Zero-Decision Rule Violations (Items 2–10):** Unspecified traits, schemas, cloud vendor, IaC tool, WORM SIEM protocol, TLS stack, and AI guardrail mechanisms.
3. **[Major] Bare Directories Instead of Exact File Paths (Items 3, 4, 5, 7, 8, 9, 10, 11):** Plus Item 12 (`README.md`) lists updates already applied to `README.md`.
4. **[Major] Missing Actionable Steps & Unreconciled Open Questions (lines 40–45 vs. 182–224).**
5. **[Major] Multi-Stage Tags Instead of Buildable/Testable Phases (lines 180–224).**
6. **[Major] Verification Plan Lacks Specific Happy-Path & Edge-Case Test Cases (lines 219–221, 226–231).**
7. **[Nit] Omitted `bins/sandboxd-host/` & `apps/web/`, plus Conflicting `--all-features` Command (line 228):** `edition-hosted` and `edition-local` should be built separately (`--no-default-features --features edition-hosted` and `--no-default-features --features edition-local`).

---

## Part 3: Style Review (`egm-style`)

1. **[Major] Verification Plan (line 231):** Uncalibrated claim (`proving RTO <= 4h` -> `verifying` in staging), metaphorical jargon (`zero resurrection` -> `remain unrecoverable`), and unspecified acceptance criteria for `accepted external ... penetration test`.
2. **[Nit] Intro & Item 12 (lines 178, 224):** Drop redundant `~` before range `75–90 weeks`.
3. **[Nit] Intro (line 178):** Add `tests/` to the mapped directory list alongside `crates/`, `bins/`, `apps/`.
4. **[Nit] Item 3 (`zdr_registry.rs`, line 193):** Replace vague `(with explicit admin waiver support if enabled)` with the concrete enabling control.
5. **[Nit] Item 12 (`README.md`, lines 223–224):** Align title with `Architecture & v0.1.0 Build Plan` and drop subjective `hardened`.
