# OrcinusBot v0.1.0 — Hardened Enterprise & EU GDPR Architecture

* **Author:** Chirag Panchal
* **Status:** Draft
* **Date:** 2026-12-06

--------------------------------------------------------------------------------

## Overview

OrcinusBot is an AI-coworker platform written in Rust where each bot owns a persistent sandboxed computer (desktop and browser), interacts via chat or voice, executes scheduled or event-driven routines, connects to external systems through MCP connectors, uses saved credentials without exposing values to the model, and requires human approval before risky actions. It ships from one modular-monolith codebase as a hosted multi-tenant SaaS (`edition-hosted`), self-hosted native installers (`edition-local`: Windows `.exe`, macOS `.dmg`, Linux `.deb` and `.tar.gz`), and iOS/Android companion apps.

This design hardens the v0.1.0 architecture in [README.md](README.md) to satisfy EU GDPR compliance and applicable controls in [enterprise_sw_ai_security.md](enterprise_sw_ai_security.md) (with hardware Confidential Computing / TEEs deferred to v0.2 and model-training controls marked N/A since v0.1.0 does not train foundation models), while retaining the full v0.1.0 feature scope on an extended 75–90 week calendar for a 5-engineer team.

## The Problem

The baseline [README.md](README.md) design leaves critical security, privacy, and operational gaps for an enterprise product built for Europe:

1. **No GDPR Compliance Architecture:** The baseline has no EU data residency boundary, no Data Processing Agreement (DPA) or Zero Data Retention (ZDR) enforcement for external LLM/STT/Search providers, and no hard-deletion (Right to Erasure) workflow across Postgres, `pgvector` embeddings, overlayfs snapshots, wiki revisions, and backups. Additionally, its append-only hash-chained audit logs (`receipts`, `audit`) conflict with GDPR Art. 17 erasure if personal data or unkeyed hashes of PII are stored inside the chain.
2. **Incomplete Transport, At-Rest, & Access Posture:** While tenant sandboxes have no inbound ports and use MicroVMs for untrusted tenants, internal network boundaries (API/worker to Postgres, Stream gateway, and SIEM) lack explicit TLS 1.3 / mTLS requirements, operators lack Just-In-Time (JIT) auto-expiring cloud access, and the spec lacks explicit AES-256 at-rest requirements (including SQLCipher for self-host SQLite).
3. **Supply Chain & Continuous Testing Gaps:** Desktop installers and marketplace manifests are signed, but the build pipeline lacks GitHub Actions build provenance, automated SBOM generation, and CVE build-blocking gates (`cargo-audit`/`cargo-deny`, Trivy). Security testing relies on a single S5 external review rather than continuous SAST/DAST and adversarial red-teaming.
4. **Missing DR & Environment Isolation:** Backups are listed in S5 without defined RTO/RPO targets, automated restore drills, regional WORM SIEM log shipping, or explicit `dev` / `staging` / `prod` AWS account isolation.
5. **Uncontained Self-Host Surfaces vs. Enterprise Zero-Trust:** Local-PC mode (direct host filesystem access) and the Chrome-extension driver (controlling the user's signed-in browser) bypass VM isolation and egress proxies, requiring central enterprise policy locks so corporate tenants can disable them.
6. **Schedule Reality:** Hardening these gaps adds 25–40 engineer-weeks plus 8–16 weeks of external compliance/legal/review latency, making the prior 46–54 week estimate for 5 engineers infeasible without extending to 75–90 weeks.

### Baseline Terms & Build Stages

* **Build Stages (`S0`–`S8`):** `S0` Foundations & CI spikes; `S1` Core loop & Linux sandbox; `S2` Tools, policy, vault & batch-1 connectors; `S3` Routines, memory, skills & receipts; `S4` Desktop installers & voice; `S5` Multi-tenant hardening (Firecracker/Kata & external security review launch gate for untrusted tenants); `S6` Wiki, batch-2 connectors, marketplace & workflows; `S7` Rewind, dry-run, GPU, native guests, Local-PC & Chrome extension; `S8` iOS & Android companion apps (in parallel after `S4`).
* **Baseline Components:** `sandboxd` is the static in-guest agent communicating with the host sandbox manager (`sbm`) over outbound-only `vsock` / Unix socket. **Taint tracking** marks runs that read untrusted external content so outward writes or secret fills require human approval. **Stream gateway** proxies authenticated noVNC/WebRTC live-view sessions. **E2E-encrypted relay** tunnels self-host mobile traffic without opening inbound router ports. **Wiki revisions** store opt-in, versioned bot knowledge pages.

## Goals

* **Zero-Trust Network & IAM Boundaries:** Enforce Firecracker/Kata microVMs for all untrusted tenants, TLS 1.3 (and mTLS at service network boundaries between Edge, `server-hosted`/`worker`, `Stream gateway`, Postgres, and SIEM), AWS IAM Identity Center JIT auto-expiring operator access, `dev` / `staging` / `prod` account and KMS key isolation, and `EnterprisePolicyLock` to disable Local-PC, Chrome extension, and unverified marketplace listings.
* **EU GDPR Compliance by Design:** Launch hosted v0.1.0 in a single `eu-central-1` (Frankfurt) AWS cell; enforce O(1) KMS DEK crypto-shredding + out-of-band `shredded_key_tombstones` + async physical compaction across Postgres, `pgvector`, FTS, snapshots, and wiki revisions without breaking HMAC-SHA256 hash-chained audit verification; enforce fail-closed EU/ZDR routing (distinguishing platform-managed ZDR from BYO-key waivers); minimize APNs/FCM push payloads to opaque wake-ups; and run automated media retention TTLs.
* **Encryption & Structural AI Guardrails:** Enforce TLS 1.3 in transit, AES-256 at rest (AWS KMS for Postgres/S3/backups; `sqlx` + `bundled-sqlcipher` with Argon2id for self-host SQLite), reversible session-scoped PII tokenization before non-local LLM calls in `orcinus-llm`, structural taint tracking + approval gates, and edge/WAF rate limiting.
* **Supply Chain & Continuous Security:** Implement GitHub Actions build provenance (`actions/attest-build-provenance`), signed commits/containers/installers, automated CycloneDX/SPDX SBOMs, CVE build gates in S0, continuous SAST/DAST + adversarial prompt-injection/SSRF regression suites, an S5 external pentest, regional WORM SIEM shipping via an encrypted local buffer, and tested DR (**RTO <= 4 hours**, **RPO <= 15 minutes**).
* **Full v0.1.0 Product Scope on Extended 75–90 Week Schedule:** Deliver hosted SaaS, 3-OS self-host, iOS/Android companion apps, first-party + marketplace connectors, skill store, visual workflow builder, local-PC mode, and Chrome-extension driver over 75–90 weeks for 5 engineers.

## Non-Goals

* **LLM Subscription Sign-In & Partnerships:** Excluded from v0.1.0; providers connect by API key only.
* **Full SOC 2 Type II Audit Completion at Launch:** v0.1.0 targets GDPR compliance and SOC 2 Type I readiness; Type II completes after 6 months of production operation.
* **Confidential Computing (TEEs):** AWS Nitro Enclaves / Nvidia Confidential Computing are deferred to v0.2 Enterprise Dedicated; plaintext control-plane memory processing is an accepted residual risk in v0.1.0.
* **Model Training & Weight IP Protection:** N/A for v0.1.0 (OrcinusBot does not train foundation models; OSS STT/VAD weights are verified by pinned SHA-256 hashes).
* **Multi-Region Active Hosting (`us-east`):** Deferred post-v0.1.0 to avoid doubling SRE/DR/SIEM operational load on a 5-engineer team.

## Critical User Journeys (CUJs)

### CUJ 1: EU Enterprise Tenant Onboarding & ZDR-Compliant Run

* **Given:** An EU organization signs up on the hosted `eu-central-1` cell with OIDC SSO and configures a platform-managed EU ZDR LLM endpoint (or signs an explicit admin waiver for a BYO API key).
* **When:** A bot runs a scheduled routine that reads an untrusted web page and attempts to send a summary via Slack MCP.
* **Then:** `orcinus-llm` replaces detected PII with reversible session-scoped tokens (`[PERSON_1]`) before LLM egress and re-hydrates them at the policy-approved MCP boundary; taint tracking triggers a human approval request; APNs/FCM delivers an opaque wake-up notification with zero PII; and the pseudonymized HMAC-SHA256 audit log ships via an encrypted local buffer to the `eu-central-1` WORM SIEM.

### CUJ 2: GDPR Art. 17 Right to Erasure Without Breaking Audit Integrity

* **Given:** A user has historical chat sessions, `pgvector` embeddings, FTS tokens, overlayfs snapshots, wiki revisions, and signed hash-chained receipts.
* **When:** The user or org admin triggers a GDPR deletion request.
* **Then:** The synchronous path completes in O(1) by destroying the user's per-subject KMS DEK (leaving org-shared DEKs intact), writing the `key_id` to the out-of-band S3 Object Lock `shredded_key_tombstones` store, and marking rows tombstoned. An async `orcinus-scheduler` reaper hard-deletes rows, purges/compacts `pgvector` and FTS indexes, and deletes user files in object storage, while the HMAC-SHA256 audit chain remains intact and irreversible.

### CUJ 3: Supply Chain Verification & Incident Recovery

* **Given:** A release candidate is built in GitHub Actions across Linux, macOS, Windows, and mobile targets.
* **When:** A critical CVE is introduced or a production `eu-central-1` database fails.
* **Then:** The S0 CVE gate blocks the build before signing or SBOM publication; in production, operator access uses auto-expiring AWS IAM Identity Center JIT grants, and automated Terraform/PITR DR restores `eu-central-1` within **RTO <= 4 hours** and **RPO <= 15 minutes** while replaying out-of-band `shredded_key_tombstones` before traffic resumes.

## Technical Plan (Architecture)

The hardened v0.1.0 architecture keeps the modular-monolith, trait-driven design from [README.md](README.md) (`edition-hosted` vs. `edition-local` wired in binary `main`). Intra-process calls (`API <-> agent <-> vault <-> sbm`) remain direct Rust trait/function calls—no microservice RPC/IPC layer is added inside the binary. Hardening is applied at real network boundaries, data lifecycles, and CI/CD.

### 1. Hardened System Topology

```mermaid
flowchart LR
  client(["Web, Desktop, iOS/Android — TLS 1.3"])
  waf["Edge / WAF — Rate Limits & DDoS Protection"]
  api["server-hosted / server-local — axum + agent + vault + sbm"]
  stream["Stream Gateway — noVNC / WebRTC over TLS 1.3 / DTLS-SRTP"]
  zdr["ZDR & Residency Policy — Fail-Closed EU-Central"]
  llm(["LLM / STT / Search Providers"])
  box(["Bot Sandbox (sandboxd) — Outbound-Only vsock / UDS"])
  pg[("eu-central-1 Store — Postgres+RLS / SQLite+SQLCipher, AES-256")]
  kms["AWS KMS / OS Keychain — Per-Org & Per-Subject DEKs"]
  buf["Encrypted Local Audit Buffer"]
  siem[("eu-central-1 WORM SIEM — S3 Object Lock")]

  client -->|"TLS 1.3"| waf
  waf -->|"mTLS"| api
  client -.->|"TLS 1.3 / DTLS-SRTP"| stream
  stream -.->|"vsock / UDS"| box
  api -->|"Reversible PII Tokenize + ZDR Check"| zdr
  zdr -->|"TLS 1.3"| llm
  api -->|"vsock / UDS (Scrubbed OTel)"| box
  api ---|"TLS 1.3 + mTLS"| pg
  api ---|"IAM / mTLS"| kms
  api -.->|"HMAC-SHA256 Audit + OTel"| buf
  buf -.->|"Async Ship"| siem
```

### 2. Zero-Trust Network & IAM Boundaries

* **Network-Boundary TLS 1.3 / mTLS:** Enforce TLS 1.3 minimum on all external listeners (`rustls` in `axum`, `Stream gateway`, and E2E relay) and mTLS between `Edge/WAF <-> server-hosted`, `server-hosted/worker <-> Postgres/Stream Gateway`, and `audit shipper <-> S3 WORM SIEM`. Self-host remote access uses TLS 1.3 / E2E-encrypted relay (running in `eu-central-1` with minimal IP/session TTL), while desktop-to-embedded-server uses OS-permissioned Unix domain sockets / Windows named pipes. `sandboxd` remains outbound-only over `vsock`.
* **Account & VPC Isolation:** Separate AWS accounts, VPCs, and KMS key rings for `dev`, `staging`, and `prod` in `eu-central-1`. Within `prod`, isolate public edge/stream gateways, `server-hosted`/`worker`, RDS Postgres/S3, and Firecracker/Kata sandbox pools into separate security groups.
* **JIT Operator Access:** Operators have zero standing production privileges; elevated access uses AWS IAM Identity Center time-bound JIT grants logged to CloudTrail and the WORM SIEM (not stored in the application DB).
* **Enterprise Policy Locks:** `EnterprisePolicyLock` (pushed from control plane to managed self-host clients) can disable Local-PC mode, the Chrome-extension driver, unverified marketplace/skill listings, and cloud STT fallback.

### 3. EU GDPR by Design & Audit Integrity

* **Single EU Cell (`eu-central-1`):** Launch hosted v0.1.0 in AWS `eu-central-1` (Frankfurt) so all tenant data, `Stream gateway` traffic, E2E relay metadata, and WORM SIEM logs remain inside the EU.
* **Separated Org vs. Subject DEK Crypto-Shredding & Async Compaction:**
  * `orcinus-vault` (reusing its XChaCha20-Poly1305 envelope encryption) manages **per-org DEKs** for shared organizational data (wiki revisions, shared bot overlayfs volumes) and **per-subject DEKs** for user-owned PII (chat messages, personal `pgvector` memories, user profile). Self-host (`edition-local`) uses SQLCipher + local file/row deletion without KMS DEKs.
  * `audit` and `receipts` store **zero raw PII**—only opaque UUIDs (`actor_id`, `subject_ref`), action classes, policy decisions, and **keyed HMAC-SHA256** payload hashes (using a per-subject/per-org audit-salting key shredded on erasure) so erased payloads cannot be brute-forced.
  * **O(1) Erasure + Async Compaction:** On GDPR Art. 17 erasure, `orcinus-store` destroys the subject's KMS DEK and audit-salting key, writes `key_id` to an **out-of-band S3 Object Lock tombstone bucket** (outside the restored Postgres DB), and marks subject rows tombstoned. An `orcinus-scheduler` reaper asynchronously hard-deletes rows, purges/reindexes `pgvector` and FTS entries, deletes S3 object prefixes, and runs batched compaction.
  * **DR Tombstone Replay:** Staging and prod PITR restore scripts fetch the out-of-band S3 Object Lock `shredded_key_tombstones` list and purge any resurrected tombstoned rows/keys before opening traffic.
* **Fail-Closed ZDR & Residency Routing:** `LlmProvider`, `SttEngine`, `SearchProvider`, and `Connector` expose `ProviderZdrMetadata` (`region`, `zdr_status`: `PlatformManagedZdr` vs. `ByoKeyUnverified`). EU-resident orgs are fail-closed blocked from `ByoKeyUnverified` or non-EU endpoints unless an org admin signs an explicit cross-border waiver in `provider_zdr_policies`.
* **Opaque Push & Media TTLs:** APNs/FCM notifications send only opaque wake-up IDs (zero PII, zero secret names/origins); the mobile app fetches details over TLS 1.3 from `eu-central-1` after biometric unlock. `orcinus-scheduler` purges ephemeral screenshots, live-view frames, and voice buffers on configurable TTLs (default 7 days).

### 4. Encryption, Reversible PII Tokenization & Rate Limiting

* **Encryption:** TLS 1.3 minimum (`rustls`) everywhere in transit (mobile includes backup SPKI SHA-256 pins and an enterprise TLS-inspection override). AES-256 at rest for RDS Postgres, S3 object storage, and backups; self-host SQLite uses `sqlx` + `bundled-sqlcipher` (AES-256) keyed via OS keychain or Argon2id (`m=65536, t=3, p=4`, `cipher_page_size=4096`, `kdf_iter=256000`).
* **Reversible PII Tokenization & Structural Taint:** Inside `orcinus-llm` / `orcinus-tools`, deterministic regex/secret patterns replace PII and secrets with session-scoped placeholder tokens (`[PERSON_1]`, `[EMAIL_1]`) stored in an ephemeral encrypted run map and re-hydrated only at policy-approved MCP/tool execution. Prompt injection is contained structurally via taint tracking + fail-closed human approval gates (no inline ML classifier sidecar in v0.1.0).
* **Rate Limiting:** Edge/WAF enforces per-IP and per-org request/token rate limits on API, inference proxy, and relay endpoints alongside existing budget caps.

### 5. Supply Chain Security & Continuous Testing

* **S0 CI Gates:** Use GitHub Actions ephemeral runners with `actions/attest-build-provenance`, signed git commits, signed containers/guest images/Tauri installers, CycloneDX/SPDX SBOMs (`cargo-sbom`, `Syft`), and merge-blocking CVE gates (`cargo-audit`, `cargo-deny`, `Trivy`).
* **Continuous Security Testing:** Run `cargo clippy -- -D warnings`, `semgrep` SAST, automated API DAST against staging, and an automated adversarial prompt-injection/SSRF regression suite on every PR, plus the S5 external pentest (acceptance criteria: all critical/high findings remediated).

### 6. Reliability, Observability & Disaster Recovery

* **Buffered Regional WORM SIEM:** `server-hosted` and `worker` write PII-scrubbed OpenTelemetry traces and HMAC-SHA256 audit hashes to a bounded, AES-256-encrypted local write-ahead buffer, shipped asynchronously to an `eu-central-1` S3 Object Lock WORM bucket (failing closed on `vault` secret fills if the buffer hits high-watermark). `sandboxd` telemetry is scrubbed, capped, and rate-limited at the host `sbm` boundary.
* **DR Targets:** Hosted `eu-central-1` targets **RTO <= 4 hours** and **RPO <= 15 minutes** using RDS automated PITR + S3 cross-AZ replication, verified by automated staging restore drills that confirm all `shredded_key_tombstones` DEKs remain unrecoverable.

## Risks & Mitigations

* **5-Engineer Staffing & 24/7 SRE Bottleneck (High):** Operating Firecracker, KMS, SIEM, and 3-OS/2-mobile releases with 5 engineers risks burnout and ops overload. *Mitigation:* Use managed AWS services (RDS Postgres, KMS, S3 Object Lock, IAM Identity Center, AWS WAF) rather than self-hosted SPIRE or bare-metal storage, and extend the timeline to 75–90 weeks.
* **BYO-API-Key ZDR Availability (Medium):** EU orgs restricted to `PlatformManagedZdr` have fewer model choices initially. *Mitigation:* Support explicit admin-signed cross-border/BYO-key waivers in `provider_zdr_policies`.
* **Audit Shipper Buffer Saturation (Medium):** Prolonged S3/SIEM outages could fill the local write-ahead buffer. *Mitigation:* Enforce bounded disk quotas with alerting at 70% and fail-closed gating only on high-risk `vault` fills at 95%.
* **TEE Deferral Residual Risk (Low–Medium):** Deferring Nitro Enclaves / Nvidia CC to v0.2 means the hosted control plane holds plaintext prompts and decrypted fill-time secrets transiently in memory. *Mitigation:* Short-lived in-memory `zeroize`/`secrecy` wrappers, strict IAM/JIT isolation, and documented residual risk.

## Alternatives Considered

### Alternative A: Defer Peripheral Surfaces (Local-PC, Chrome Extension, Win/macOS Guests, Guest GPU, Public Marketplace) to Hold 46–54 Weeks

* **Pros:** Saves 29–41 engineer-weeks, keeping 5 engineers near the original 46–54 week calendar while removing high-blast-radius surfaces.
* **Cons:** Delays full-product parity for v0.1.0 and forces staggered post-launch releases for native guests, GPU pools, and public ecosystems.
* **Reason for Rejection:** Scope commitment requires shipping the full planned v0.1.0 surface (except LLM subscription sign-in), accepting an extended 75–90 week calendar rather than cutting capabilities.

### Alternative B: Defer iOS & Android Companion Apps and Self-Host Relay to v0.1.x

* **Pros:** Saves 22–30 engineer-weeks, removes Apple 4.2.7 remote-desktop review risk, eliminates IAP/Play Billing legal scope, and avoids relay GDPR metadata obligations.
* **Cons:** Removes mobile push-approval and mobile live-view workflows from the initial public release.
* **Reason for Rejection:** Mobile companion apps are required in v0.1.0; the extended 75–90 week schedule absorbs mobile security and store-compliance work.

### Alternative C: Internal `ServiceChannel` RPC/mTLS Across In-Process Modules

* **Pros:** Enforces uniform mTLS/UDS boundaries between API, agent, vault, and sandbox manager if split into microservices later.
* **Cons:** Invents distributed-systems serialization, SPIFFE/SPIRE cert-rotation ops, and IPC overhead inside a single-process modular monolith.
* **Reason for Rejection:** Intra-process Rust traits provide clean boundaries with zero IPC overhead; TLS 1.3 / mTLS is enforced at actual network boundaries instead.

### Alternative D: Mutable / Soft-Deleted Audit Logs for GDPR Art. 17 Compliance

* **Pros:** Simplifies deletion via standard SQL `DELETE` without per-subject DEK management.
* **Cons:** Destroys the SHA-256 hash chain and invalidates signed compliance receipts.
* **Reason for Rejection:** Rejected in favor of zero-PII HMAC-SHA256 hash chains paired with per-subject KMS DEK crypto-shredding and out-of-band `shredded_key_tombstones`.

## Non-Functional Requirements

* **Security & Privacy:** TLS 1.3 minimum (`rustls`); AES-256 at rest (RDS/S3/backups and `bundled-sqlcipher` with Argon2id for SQLite); mTLS at internal service network boundaries; AWS IAM Identity Center JIT access; `eu-central-1` isolation with fail-closed ZDR routing; TEEs deferred to v0.2.
* **Reliability & Recovery:** Hosted `eu-central-1` targets **RTO <= 4 hours** and **RPO <= 15 minutes**, verified by automated staging restore drills confirming `shredded_key_tombstones` enforcement.
* **Supply Chain & Testing:** GitHub Actions build provenance, CycloneDX/SPDX SBOMs, CVE build-blocking (`cargo-audit`/`cargo-deny`/Trivy), continuous SAST/DAST and adversarial prompt-injection/SSRF CI suites, plus S5 external pentest.

## Detailed Implementation Plan

Note: The workspace (`/home/chirag/Projects/orcinusbot`) is currently greenfield (only documentation files exist on disk). Every code, CI, IaC, and test file below is **`Create`**; only [README.md](README.md) is **`Modify`**. Work is partitioned into sequential, buildable phases.

### Phase S0: Workspace Scaffolding, Hermetic CI/Supply Chain & AWS Foundation

1. **`Cargo.toml` (Create):** Root workspace manifest defining `crates/orcinus-core`, `orcinus-store`, `orcinus-store-pg`, `orcinus-store-sqlite`, `orcinus-vault`, `orcinus-llm`, `orcinus-tools`, `orcinus-mcp`, `orcinus-approvals`, `orcinus-scheduler`, `orcinus-sandbox`, `orcinus-guest`, `bins/server-hosted`, `bins/server-local`, `bins/worker`, and `bins/sandboxd-host`.
2. **`.github/workflows/ci.yml` & `.github/workflows/release.yml` (Create):** Ephemeral GitHub Actions runners enforcing signed commits, `cargo clippy -- -D warnings`, `cargo-audit`, `cargo-deny`, `Trivy`, `semgrep`, CycloneDX/SPDX SBOMs (`cargo-sbom`, `Syft`), and `actions/attest-build-provenance`.
3. **`infra/terraform/envs/{dev,staging,prod}/main.tf` & `infra/terraform/modules/{vpc,rds,kms,siem_worm,iam_jit}/main.tf` (Create):** Provision isolated `dev`/`staging`/`prod` AWS accounts in `eu-central-1`, VPC security groups, RDS Postgres (AES-256 KMS + WAL/PITR for RTO <= 4h, RPO <= 15m), S3 Object Lock WORM SIEM & `shredded_key_tombstones` buckets, AWS KMS CMKs, and AWS IAM Identity Center JIT roles.
* **Phase S0 Exit Gate:** `cargo check --workspace` passes; CI workflow runs `cargo-deny`/`cargo-audit` and `terraform validate` cleanly.

### Phase S1: Core Traits, Encrypted Dual-Store & Sandbox Channel

4. **`crates/orcinus-core/Cargo.toml`, `src/lib.rs`, `src/policy.rs`, `src/zdr.rs` (Create):**
   * Define `EnterprisePolicyLock { disable_local_pc: bool, disable_chrome_ext: bool, require_verified_marketplace: bool, disable_cloud_stt: bool }`.
   * Define `ProviderZdrMetadata { region: Region, zdr_status: ZdrStatus }` where `ZdrStatus` is `PlatformManagedZdr | ByoKeyUnverified`.
5. **`crates/orcinus-store/Cargo.toml`, `src/lib.rs`, `src/schema/001_privacy_audit.sql` (Create):**
   * Exact SQL DDL for `subject_keys (subject_id UUID PRIMARY KEY, org_id UUID NOT NULL, kms_key_ref TEXT NOT NULL, audit_salt_enc BYTEA NOT NULL, rotated_at TIMESTAMPTZ NOT NULL)`, `provider_zdr_policies (org_id UUID NOT NULL, provider_id TEXT NOT NULL, region TEXT NOT NULL, zdr_status TEXT NOT NULL, waiver_signed_by UUID, waiver_signed_at TIMESTAMPTZ, PRIMARY KEY (org_id, provider_id))`, `retention_policies (org_id UUID NOT NULL, resource_kind TEXT NOT NULL, ttl_days INT NOT NULL, PRIMARY KEY (org_id, resource_kind))`, and zero-PII `audit (id UUID PRIMARY KEY, org_id UUID NOT NULL, actor_uuid UUID NOT NULL, action_class TEXT NOT NULL, payload_hmac BYTEA NOT NULL, prev_hash BYTEA NOT NULL, created_at TIMESTAMPTZ NOT NULL)`.
6. **`crates/orcinus-store-pg/Cargo.toml`, `src/lib.rs` & `crates/orcinus-store-sqlite/Cargo.toml`, `src/lib.rs` (Create):**
   * Configure `orcinus-store-pg` with `sqlx` TLS 1.3 (`rustls`) + Postgres RLS (`org_id`).
   * Configure `orcinus-store-sqlite` with `sqlx` + `libsqlite3-sys` (`bundled-sqlcipher`), Argon2id KDF (`m=65536, t=3, p=4`), OS keychain storage, and PRAGMAs `cipher_page_size = 4096`, `kdf_iter = 256000`.
7. **`crates/orcinus-sandbox/Cargo.toml`, `src/lib.rs` & `crates/orcinus-guest/Cargo.toml`, `src/lib.rs` & `bins/sandboxd-host/Cargo.toml`, `src/main.rs` (Create):**
   * Outbound-only `vsock` / UDS channel, TLS 1.3 egress proxy, and `sbm`-boundary OTel scrubbing/rate-limiting.
* **Phase S1 Exit Gate:** `cargo test -p orcinus-store-pg -p orcinus-store-sqlite` passes dual-store contract tests including SQLCipher wrong-key rejection.

### Phase S2: Vault DEKs, Reversible PII Tokenization, ZDR Policy & Erasure

8. **`crates/orcinus-vault/Cargo.toml`, `src/lib.rs`, `src/dek.rs`, `src/erasure.rs` (Create):**
   * Reuse XChaCha20-Poly1305 envelope encryption for per-org and per-subject DEKs (`DekEnvelope { key_id: Uuid, scope: DekScope, wrapped_dek: Vec<u8> }`).
   * Implement O(1) GDPR Art. 17 erasure: destroy subject KMS DEK + audit-salting key, write `key_id` to out-of-band S3 Object Lock `shredded_key_tombstones`, and mark rows tombstoned.
9. **`crates/orcinus-llm/Cargo.toml`, `src/lib.rs`, `src/tokenizer.rs` & `crates/orcinus-tools/Cargo.toml`, `src/lib.rs` & `crates/orcinus-approvals/Cargo.toml`, `src/lib.rs` (Create):**
   * Implement reversible session-scoped PII/secret placeholder tokenization (`[PERSON_1]`, `[EMAIL_1]`) in `orcinus-llm` before non-local egress, re-hydrated only at policy-approved tool execution in `orcinus-tools`, plus fail-closed `ProviderZdrMetadata` enforcement in `orcinus-approvals`.
10. **`crates/orcinus-scheduler/Cargo.toml`, `src/lib.rs`, `src/reaper.rs` (Create):**
    * Async GDPR physical compaction (batched `DELETE`, `pgvector`/FTS cleanup, S3 prefix deletion) and media TTL purging (default 7 days).
* **Phase S2 Exit Gate:** `cargo test --workspace` passes DEK crypto-shredding, reversible PII tokenization, fail-closed ZDR blocking (with/without waiver), and HMAC-SHA256 chain verification post-erasure.

### Phase S3–S5: Binaries, Buffered WORM SIEM, Stream Gateway & DR Drills

11. **`bins/server-hosted/Cargo.toml`, `src/main.rs`, `src/siem_shipper.rs`, `src/stream_gateway.rs` & `bins/worker/Cargo.toml`, `src/main.rs` & `bins/server-local/Cargo.toml`, `src/main.rs` (Create):**
    * Wire `rustls` TLS 1.3 listeners, mTLS to Postgres/Edge/Stream Gateway, and the AES-256-encrypted local write-ahead buffer shipping OTel + HMAC-SHA256 audit hashes to `eu-central-1` S3 Object Lock (failing closed on `vault` fills at 95% buffer).
12. **`tests/security/mod.rs` & `tests/gdpr/mod.rs` (Create):**
    * Concrete test suite: (a) mid-run DEK shredding + async reaper idempotency; (b) staging PITR DR restore verifying out-of-band `shredded_key_tombstones` keep erased DEKs unrecoverable within RTO <= 4h, RPO <= 15m; (c) `ByoKeyUnverified` blocked in `eu-central-1` without waiver; (d) `EnterprisePolicyLock` blocking Local-PC/Chrome-ext; (e) `sandboxd` forged-OTel span drop/rate-limit; (f) adversarial prompt-injection & SSRF regression suite.
* **Phase S5 Exit Gate:** Automated staging DR restore drill passes RTO <= 4h / RPO <= 15m; S5 external pentest completes with all critical and high findings remediated.

### Phase S6–S8: Client Apps, Enterprise Locks & Mobile Security

13. **`apps/desktop/src-tauri/Cargo.toml`, `apps/web/package.json`, `apps/mobile/src-tauri/Cargo.toml`, `apps/chrome-extension/manifest.json` (Create):**
    * Enforce `EnterprisePolicyLock` in desktop/web/extension UIs; implement opaque wake-up APNs/FCM push notifications (zero PII/secret names/origins) and backup SPKI SHA-256 certificate pins with enterprise TLS-inspection override in `apps/mobile`.
14. **`README.md` (Modify):** Sync [README.md](README.md) with the finalized architecture, crate consolidation, and phased implementation plan.

### Verification Plan

* **Build & Supply Chain:** Run `cargo build --no-default-features --features edition-hosted` and `cargo build --no-default-features --features edition-local` separately in GitHub Actions, plus `cargo-audit`, `cargo-deny`, `Trivy`, and SBOM/provenance verification.
* **Unit & Contract Tests:** `cargo test --workspace` covering `tests/security/` and `tests/gdpr/` dual-store contract tests.
* **Static Analysis & Continuous Security:** `cargo clippy -- -D warnings`, `semgrep` SAST, staging API DAST, and CI adversarial prompt-injection/SSRF regression suite.
* **DR & External Pentest (S5 Launch Gate):** Automated staging restore drill verifying **RTO <= 4h** and **RPO <= 15m** with all `shredded_key_tombstones` DEKs remaining unrecoverable, plus external microVM/crypto/GDPR pentest with all critical and high findings remediated.

--------------------------------------------------------------------------------

*Drafted with EGM*
