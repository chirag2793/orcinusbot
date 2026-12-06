# Stage 6: Comprehension Test Report

* **Target:** [design_draft.md](../../design_draft.md)
* **Date:** 2026-12-06

---

**What this proposes**

This document proposes hardening the OrcinusBot v0.1.0 architecture to achieve EU GDPR compliance and enterprise defense-in-depth security across its hosted SaaS, self-hosted, and mobile offerings, extending the delivery schedule for a 5-engineer team to ~75–90 weeks. Key additions include internal zero-trust transport (`ServiceChannel` using mTLS in hosted builds and UDS/named pipes in self-host builds), VPC micro-segmentation, Just-In-Time (JIT) operator access, and enterprise policy locks to disable high-blast-radius surfaces like Local-PC mode and the Chrome-extension driver. For GDPR compliance, it introduces isolated regional cells (`eu-central` and `us-east`), fail-closed Zero Data Retention (ZDR) and residency routing, automated media retention TTLs, and per-subject/per-org KMS-wrapped Data Encryption Keys (DEKs) for crypto-shredding alongside pseudonymized SHA-256 hash-chained audit logs. It also adds mandatory pre-egress PII sanitization, prompt-injection classifiers, TLS 1.3 and AES-256/SQLCipher encryption, SLSA Level 3 hermetic CI/CD with CVE/SBOM gates, central WORM SIEM logging, and automated disaster recovery targeting an RTO <= 4 hours and RPO <= 15 minutes.

**How the existing system works, per this document**

Per this document, OrcinusBot is a Rust-based AI-coworker platform built from a single codebase that compiles into hosted multi-tenant SaaS (`edition-hosted`) and self-hosted (`edition-local`) editions, plus iOS/Android companion apps. Each bot owns a persistent sandboxed computer (desktop and browser) with outbound-only `vsock` communication (using Firecracker/Kata microVMs for untrusted hosted tenants), interacts via chat or voice, runs scheduled or event-driven routines, connects to external systems via MCP connectors using saved credentials hidden from the model, and uses taint tracking with human approval gates before risky actions. The baseline system already includes append-only hash-chained `audit` and `receipts` tables, Postgres with `pgvector` embeddings, SQLite for self-hosting, overlayfs snapshots, wiki revisions, signed installers/manifests, an E2E-encrypted mobile relay, Local-PC mode, and a Chrome-extension driver. However, the baseline lacks EU data residency, ZDR enforcement, GDPR hard-erasure workflows, internal mTLS, JIT operator access, SLSA L3/CVE CI gates, defined DR targets, and central WORM SIEM logging.

---

### Findings

1. **Severity**: Major
   **Affected Scope**: Milestone stage identifiers `S0`–`S8` and `Step 6 Finalization` (`The Problem` line 21, `Goals` line 31, `CUJ 3` line 65, `Technical Plan § 5` lines 124–126, `NFRs` line 174, `Detailed Implementation Plan` lines 178–231).
   **Discrepancy Description & Rationale**: The document schedules deliverables and security gates against stages `S0`, `S1`, `S2`, `S3`, `S4`, `S5`, `S7`, `S8` and `Step 6 Finalization` (e.g., `S0 CVE gate`, `S5 external pentest`, `S5 Launch Gate`, `S4/S8`). None of these stage identifiers are defined in this document, nor is it stated where they are defined. A fresh reader cannot determine what each stage represents or why `S7` and `S8` occur after `S5 Launch Gate`.

2. **Severity**: Major
   **Affected Scope**: `shredded_key_tombstones` DR restore enforcement (`CUJ 2` line 59, `Technical Plan § 3` line 112, `Technical Plan § 6` line 131, `Detailed Implementation Plan` items 3 & 9 lines 192, 215).
   **Discrepancy Description & Rationale**: The document states that on GDPR Art. 17 erasure, the system destroys the subject's DEK, `VACUUM`s mutable rows, and records `key_id` in `shredded_key_tombstones` "so DR backup restores never resurrect erased data." It does not explain *how* a point-in-time database backup taken prior to the erasure—which would not contain the new tombstone row—avoids resurrecting deleted rows, or whether tombstones are stored out-of-band and replayed post-restore.

3. **Severity**: Major
   **Affected Scope**: Per-subject vs. per-org DEK scope (`Technical Plan § 3` lines 111–112, `Detailed Implementation Plan` item 3 lines 191–192).
   **Discrepancy Description & Rationale**: Lines 111 and 191 describe DEKs as "per-subject / per-org", while lines 112 and 192 state that GDPR Art. 17 erasure "destroys the subject's DEK". It is unstated which data is encrypted with a per-subject DEK versus a per-org DEK, and how destroying a DEK for a single user avoids shredding shared organizational data (e.g., wiki revisions or org-wide embeddings).

4. **Severity**: Major
   **Affected Scope**: `Open Questions` (lines 40–45) vs. `Technical Plan`, `NFRs`, and `Detailed Implementation Plan` (lines 104, 113, 131, 172–173, 187, 193, 215, 231).
   **Discrepancy Description & Rationale**: All four items in `Open Questions` (BYO-API-key cross-border waiver, TEE deferral to v0.2, concrete RTO/RPO targets, and server-pushed `EnterprisePolicyLock`) are framed as unresolved questions, yet the remainder of the document treats all four as already decided and includes them in concrete implementation tasks and verification gates (e.g., `RTO <= 4h, RPO <= 15m`, `EnterprisePolicyLock` struct, TEEs deferred to v0.2). A new reader cannot tell which decisions are finalized versus still open.

5. **Severity**: Major
   **Affected Scope**: Undefined project-specific components and baseline concepts (`sandboxd` lines 101, 130, 209; `taint tracking` lines 53, 119; `Local-PC mode` & `Chrome-extension driver` lines 23, 32, 45, 104, 187, 209; `hosted-brain redactor` line 198; `stream gateway` lines 20, 101; `E2E-encrypted relay` lines 162, 200; `wiki revisions` lines 19, 57, 111).
   **Discrepancy Description & Rationale**: While `README.md` is linked in line 13, these project-specific terms are used in core architectural explanations without brief inline definitions:
   - `sandboxd` is not shown in the System Topology diagram (`§ 1`, which shows `Sandbox Manager` and `Bot Sandbox`) and its host/guest role is unstated.
   - `taint tracking` is cited as triggering human approval gates without explaining what taint represents or how it is tracked.
   - `Local-PC mode` and `Chrome-extension driver` are described only as high-blast-radius surfaces to be disabled by `EnterprisePolicyLock`, without explaining what they do.
   - `hosted-brain redactor` is referenced as an existing S4 component being promoted, with no explanation.
   - `stream gateway` and `E2E-encrypted relay` are omitted from the System Topology diagram (`§ 1`) despite being part of the hosted attack surface and rate-limiting scope.
   - `wiki revisions` is referenced as an existing data store without context on what the wiki feature is.

6. **Severity**: Nit
   **Affected Scope**: Existing workspace crate boundaries (`Technical Plan § 4` line 119, `Detailed Implementation Plan` items 4–7 lines 199, 201, 204, 207).
   **Discrepancy Description & Rationale**: New crates (`orcinus-privacy`, `orcinus-guardrails`) are clearly defined in `§ 7`, whereas existing crates (`orcinus-tools`, `orcinus-llm`, `orcinus-sandbox`, `orcinus-guest`) are referenced without a brief summary of their responsibilities (for example, how `orcinus-sandbox` differs from `orcinus-guest`).
