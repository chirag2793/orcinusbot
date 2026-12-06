# Stage 7: Critic Review Report (`FeatureRange` 1..175)

* **Target:** [design_draft.md](../../design_draft.md) (lines 1..175)
* **Context:** [README.md](../../README.md), [enterprise_sw_ai_security.md](../../enterprise_sw_ai_security.md)
* **Date:** 2026-12-06

---

## Part 1: Design Critique (`egm-design`)

### 1. [Blocker] Crypto-Shredding Granularity Contradiction & `pgvector` / Overlayfs Erasure Failure
* **Affected Scope**: `design_draft.md` lines 57–59, 109–112, 136 (`orcinus-privacy`, `subject_keys`, `shredded_key_tombstones`, Postgres/`pgvector`, overlayfs snapshots).
* **Finding & Recommendation**:
  1. **Per-subject vs. Per-org conflation**: Line 111 states all mutable PII, chat messages, `pgvector` embeddings, wiki revisions, and overlayfs snapshot metadata are encrypted with a "per-subject / per-org Data Encryption Key (DEK)". Destroying a *per-org* DEK on a single user's GDPR Art. 17 erasure request destroys the entire organization's data. Conversely, if DEKs are *per-subject*, the spec does not explain how shared multi-user resources (org chat sessions, shared wiki revisions, shared bot snapshots) are encrypted or selectively erased without breaking access for remaining org members.
  2. **`pgvector` & FTS incompatibility**: Vector similarity search (`pgvector` HNSW/IVFFlat) and full-text search (`tsvector` / FTS5) cannot run over ciphertext. If embeddings or indexed tokens are stored unencrypted in index structures for search, crypto-shredding the row's DEK does not erase the semantic vector representation (which can leak PII), and `VACUUM` does not guarantee immediate removal from WAL or index pages.
  3. **Overlayfs snapshot data gap**: Line 111 only encrypts "overlayfs snapshot metadata", leaving the underlying guest filesystem layers/blocks unaddressed by per-subject DEKs.
  4. **Backup tombstone race**: Line 112 stores `shredded_key_tombstones` inside the same database being backed up. A Point-In-Time Recovery (PITR) restore to a timestamp prior to the erasure request will not contain the tombstone row, allowing resurrected DEKs to be unwrapped if the KMS KEK still exists.
  * **Recommendation**: Separate org-owned vs. user-owned data lifecycles; explicitly define how `pgvector`/FTS indexes are hard-deleted and reindexed/compacted on erasure; encrypt guest data volumes per-bot/per-org and define explicit file-level purge for user PII inside shared bots; and store `shredded_key_tombstones` in an independent, immutable store outside the restored database (or use dedicated KMS CMKs per subject/tenant that are permanently scheduled for deletion in KMS).

### 2. [Blocker] Standard Compliance Gap: Missing "Risks & Mitigations" Section and "Alternatives Rule" Violations
* **Affected Scope**: `design_draft.md` lines 138–175 (Feature Spec structure vs. `feature-spec-standard.md`).
* **Finding & Recommendation**:
  1. **Missing Risks & Limits**: `feature-spec-standard.md` mandates that the specification explicitly call out constraints, failure modes, security implications, scalability limits, and mitigations. Lines 1..175 contain no "Risks & Mitigations" or "Constraints & Scalability Limits" section (only a single residual-risk clause in NFRs at line 172).
  2. **Alternatives Rule violations**: Alternatives A–D (lines 140–162) attribute rejections directly to the author ("Rejected by author: ...") without linking an issue, discussion, or PR, and justify rejection by restating scope commitment rather than concrete technical trade-offs. Furthermore, the spec evaluates no architectural alternatives for the newly introduced security/GDPR subsystems themselves (e.g., SPIFFE/SPIRE vs. service mesh vs. KMS certs for `ServiceChannel`; hardware TEEs vs. standard VMs; local NER/regex vs. ML classifiers for pre-egress PII redaction).
  * **Recommendation**: Add a dedicated **Risks, Scalability Limits & Mitigations** section covering operational complexity, classifier false-positive/latency risks, KMS/SIEM scaling limits, and residual risks. Replace "Rejected by author" rationales in Alternatives A–D with concrete technical/business trade-offs (or link the decision record), and add architectural alternatives for the core security mechanisms.

### 3. [Major] Unverifiable "ZDR Verified" Guarantee for BYO-API-Key & OpenAI-Compatible Endpoints
* **Affected Scope**: `design_draft.md` lines 36, 91, 113, 136 (`zdr`, `ProviderRegistry`, `provider_zdr_policies`).
* **Finding & Recommendation**: v0.1.0 connects to LLM providers exclusively via user-supplied API keys and supports arbitrary OpenAI-compatible base URLs. An API key or endpoint URL does not programmatically prove that Zero Data Retention (ZDR) is enabled on the provider's account (OpenAI/Anthropic ZDR is an account-level contractual setting, not an API-discoverable flag). Claiming "ZDR Verified" routing in `ProviderRegistry` is a faulty assumption unless restricted to platform-managed provider accounts or backed by verified enterprise org IDs.
* **Recommendation**: Distinguish platform-managed ZDR endpoints (where OrcinusBot holds the DPA/ZDR contract) from customer-supplied BYO keys, and treat BYO-key / custom OpenAI-compatible URLs as "unverified ZDR" requiring an explicit admin attestation/waiver before EU routing.

### 4. [Major] Contradictory Open Questions vs. Committed Architecture & NFRs
* **Affected Scope**: `design_draft.md` lines 42, 44 vs. lines 113, 131, 136, 173.
* **Finding & Recommendation**: Line 42 asks whether EU-hosted orgs should be strictly locked to EU/ZDR endpoints or allowed a cross-border waiver, yet lines 113 and 136 commit `waiver_signed_at`. Line 44 asks what concrete RTO/RPO targets govern DR, yet lines 131 and 173 commit `RTO <= 4 hours` and `RPO <= 15 minutes`.
* **Recommendation**: Move decided items out of Open Questions into Goals/Decisions, or mark the corresponding NFR/table fields as tentative (`TBD` pending sign-off).

### 5. [Major] Unaddressed GDPR & Residency Exposure in Mobile Push (APNs/FCM) and Hosted Self-Host Relay
* **Affected Scope**: `design_draft.md` lines 11, 32, 108, 162.
* **Finding & Recommendation**: The spec enforces `eu-central` regional isolation and retains both iOS/Android companion apps and the hosted E2E-encrypted self-host relay in v0.1.0, but omits how APNs/FCM push notifications (transiting US-controlled push infrastructure with bot name, secret name, and origin) and relay routing metadata (IPs, device tokens, timestamps) comply with EU data residency and GDPR minimization.
* **Recommendation**: Specify opaque wake-up notifications with zero PII/secret names/origins in APNs/FCM payloads (fetching details over TLS 1.3 from `eu-central` on app open) and define regional deployment/retention rules for the hosted relay.

### 6. [Major] Pseudonymous Audit Chain Reversibility Risk Under GDPR Art. 17
* **Affected Scope**: `design_draft.md` lines 59, 110, 112 (`audit` and `receipts` tables).
* **Finding & Recommendation**: Line 110 states that `audit` and `receipts` store opaque UUIDs (`actor_id`, `subject_ref`) and "SHA-256 payload hashes". Unkeyed SHA-256 hashes of low-entropy or predictable payloads (e.g., email addresses, URLs, short prompts) can be reversed via dictionary/brute-force attacks, which under GDPR can still classify those hashes as personal data even after `subject_keys` is shredded.
* **Recommendation**: Use keyed HMAC-SHA256 with a per-subject (or per-org) audit-salting key stored alongside the subject's DEK, or ensure payload hashes only cover canonicalized non-PII action metadata.

### 7. [Major] Central WORM SIEM Regional Isolation, Untrusted Guest Trace Injection, and Cost Blindness
* **Affected Scope**: `design_draft.md` lines 96, 108, 130, 173 (`siem`, OpenTelemetry, `sandboxd`).
* **Finding & Recommendation**:
  1. **Residency conflict**: Line 130 describes a single "central WORM SIEM sink", conflicting with `eu-central` regional isolation.
  2. **Untrusted guest telemetry**: Propagating OTel traces through `sandboxd` inside the untrusted guest VM allows a compromised sandbox to emit forged spans, PII-laden attributes, or span floods.
  3. **Missing cost/volume bounds**: No cardinality limits, sampling strategy, or WORM storage budget is specified.
* **Recommendation**: Require region-pinned WORM SIEM sinks (`eu-central` vs. `us-east`), scrub/rate-limit `sandboxd` telemetry at the host `sbm` boundary without trusting guest-supplied attributes, and define OTel sampling/cardinality caps.

### 8. [Major] Pre-Egress PII/Injection Classifiers: Unspecified Latency, Functional Breakage, and Compute Placement
* **Affected Scope**: `design_draft.md` lines 78, 90, 119 (`orcinus-guardrails`, `agent` runtime).
* **Finding & Recommendation**: Blindly redacting PII before the LLM sees a prompt breaks legitimate user workflows unless a reversible pseudonymization/re-hydration token map is maintained. Additionally, no latency budget, classifier mechanism (regex/NER vs. ONNX/LLM), or control-plane compute sizing is specified.
* **Recommendation**: Specify reversible PII token substitution for user-authorized entities vs. hard redaction for untrusted data, and define p95 latency and compute budgets.

### 9. [Major] Incomplete Topology (`stream` Gateway Omitted) & `ServiceChannel` Self-Host Ambiguity
* **Affected Scope**: `design_draft.md` lines 73–97, 101 (`ServiceChannel`, `stream` gateway).
* **Finding & Recommendation**: `Stream gateway` (noVNC/WebRTC proxy) from `README.md` is absent from the Hardened System Topology and `ServiceChannel` list, leaving its mTLS, authz, and isolation posture unspecified. Furthermore, UDS/named pipes in self-host only cover same-host IPC, not remote mobile/headless access.
* **Recommendation**: Add `Stream gateway` to the topology diagram and `ServiceChannel` scope, delineating internal UDS/mTLS from external TLS 1.3 / DTLS-SRTP.

### 10. [Major] 5-Engineer Staffing & Operational Feasibility Risk for Full-Scope + Enterprise Hardening
* **Affected Scope**: `design_draft.md` lines 13, 24, 32, 101–131.
* **Finding & Recommendation**: Adding SPIFFE/SPIRE mTLS, multi-account VPC segmentation, JIT automation, `eu-central` cell isolation, DEK crypto-shredding, ZDR routing, AI classifiers, SLSA L3 + SBOM/CVE gates, continuous SAST/DAST, WORM SIEM, and automated DR drills on top of the full v0.1.0 surface with 5 engineers in ~75–90 weeks lacks a 24/7 SRE/security-ops staffing model.
* **Recommendation**: Document engineering vs. ongoing SRE/security-ops bottlenecks as a Major operational risk, and clarify managed cloud services used to avoid building/operating custom infra (e.g., self-hosted SPIRE).

### 11. [Nit] `enterprise_sw_ai_security.md` Checklist Coverage Gaps (Model Weights & Training Data)
* **Affected Scope**: `design_draft.md` lines 13, 116–121 vs. `enterprise_sw_ai_security.md` lines 35–36.
* **Finding & Recommendation**: Clarify that OrcinusBot does not train foundation models (marking Training Data Sanitization N/A, aside from pinned-hash verification of downloaded OSS STT/classifier weights).

---

## Part 2: Structural Review (`egm-structural`)

### 1. [Blocker] Missing Mandatory `## Risks & Mitigations` Section
* **Affected Scope**: Document-level structure (lines 1–175, notably around `## Non-Functional Requirements`, lines 170–175).
* **Discrepancy Description & Rationale**: `feature-spec-standard.md` requires a dedicated **Risks & Mitigations** (or **Risks & Limits**) section identifying potential failure modes, security implications, scalability limits, and mitigations.

### 2. [Major] Unlinked Maintainer Attribution in `## Alternatives Considered`
* **Affected Scope**: Alternatives A, B, C, and D (lines 144, 150, 156, 162).
* **Discrepancy Description & Rationale**: `feature-spec-standard.md` forbids attributing rejections to a maintainer/author (`Rejected by author:`) without linking an issue, discussion, or PR.

### 3. [Nit] Inconsistent Bold/Colon Placement in List-Item Labels
* **Affected Scope**: Lines 3–5, 19–45, 51–65, 101–136, 142–168, 172–174.
* **Discrepancy Description & Rationale**: Some sections use `**Label:**` (colon inside bold) while others use `**Label**:` (colon outside bold). Standardize on one convention.

### 4. [Nit] Open Questions Contradicting Settled NFRs
* **Affected Scope**: Line 44 vs. lines 131 and 173 (`RTO <= 4 hours`, `RPO <= 15 minutes`).

---

## Part 3: Style Review (`egm-style`)

1. **[Major] Overview (line 13) vs. Non-Goals (line 38) / NFRs (line 172):** Uncalibrated claim (`CALIBRATE`)—line 13 claims the design satisfies `enterprise_sw_ai_security.md`, while lines 38 and 172 defer TEEs to v0.2. Narrow Overview to state applicable controls with TEEs deferred, and replace redundant "European GDPR" with "EU GDPR" or "GDPR."
2. **[Major] Open Questions (lines 44–45) vs. Technical Plan (lines 104, 131) / NFRs (line 173):** Internal status contradiction (`CALIBRATE`) on RTO/RPO and `EnterprisePolicyLock`.
3. **[Nit] Goals (line 32):** Replace subjective "Realistic Schedule" with "Extended 75–90 Week Schedule."
4. **[Nit] CUJ 2 (line 59) & Technical Plan §3 (lines 110, 112, 168):** Drop pleonastic "mathematically" in "mathematically intact"; standardize `SHA-2` (line 59) to `SHA-256`.
5. **[Nit] Technical Plan (line 69):** Align "six defense-in-depth and GDPR compliance layers" with the actual seven numbered subsections.
6. **[Nit] Technical Plan §4 (line 118):** Clarify whether "documented OS full-disk encryption" is a user-managed assumption compared to runtime-enforced SQLCipher.
7. **[Nit] The Problem (line 19) & Alternatives (lines 144, 150, 156, 162):** Replace conversational "Worse," (line 19), informal "from day one" (line 156), and marketing filler "zero-port-forwarding experience" (line 162); remove repeated "Rejected by author:".
