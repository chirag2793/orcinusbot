# OrcinusBot v0.1.0 Enterprise Security & EU GDPR Hardening

* **Author:** Chirag Panchal
* **Date:** 2026-12-06

## Overview

This brief evaluates [README.md](../../README.md) against the defense-in-depth checklist in [enterprise_sw_ai_security.md](../../enterprise_sw_ai_security.md), with European GDPR compliance as a hard launch requirement. It also stress-tests whether the current v0.1.0 scope (hosted multi-tenant SaaS, 3-OS self-host installers, iOS and Android apps, public marketplace/skill store, local-PC mode, Chrome-extension driver, Windows/macOS guest desktops, and guest GPU passthrough) can ship with 5 engineers in 46–54 weeks once these security and compliance requirements are included.

## Analysis

### Gap Summary vs. Enterprise Security & GDPR

| Checklist Domain | Current `README.md` Coverage | Missing or Incomplete (Severity) |
| --- | --- | --- |
| **1. Zero-Trust Architecture (ZTA)** | OIDC (hosted), `org_id` + Postgres RLS (S2/S5), per-install loopback/named-pipe token (self-host), outbound-only `sandboxd` over vsock/unix socket. | **Blocker:** No internal **mTLS** (SPIFFE/SPIRE or short-lived service certs) between control plane, workers, stream gateway, vault, and Postgres. **Blocker:** No **Just-In-Time (JIT)** auto-expiring elevated production access for operators. **Major:** VPC/security-group micro-segmentation for hosted Firecracker hosts, stream gateway, and DBs is unspecified. **Major:** Self-host local-PC mode and Chrome-extension driver implicitly trust the host OS and signed-in browser session. |
| **2. Software Supply Chain (SLSA)** | Signed/notarized desktop installers (S4), signed `connector.toml` and `skill_listings` digests (S6), signed guest images. | **Major:** No **SLSA Level 3 hermetic/isolated CI builds**, no automated **SBOM** generation (Rust crates, npm/Tauri UI, bundled Linux guest rootfs, `whisper-rs` models), no **commit signing**, and no **automated CVE build-blocking gate** (`cargo-audit`/`cargo-deny`, Dependabot, Trivy) in S0. |
| **3. Encryption & Hardware** | XChaCha20-Poly1305 vault + KMS/keychain KEK; TLS for API and mobile. | **Major:** No explicit **TLS 1.3** floor or **AES-256** at-rest enforcement for Postgres, SQLite (e.g., SQLCipher vs. OS disk encryption), object storage (wiki, recordings, snapshots), and backups. **Major:** **Confidential Computing (TEEs)** such as AWS Nitro Enclaves or Nvidia Confidential Computing are absent; the hosted control plane holds plaintext prompts, LLM keys, and decrypted secrets in memory. |
| **4. AI & Model Security** | Taint tracking + approval gates for untrusted content; optional escalate-only LLM reviewer (S6); hosted-brain redactor (S4). | **Major:** No dedicated **input/output prompt-injection and PII/secret-leakage classifiers** on LLM ingress/egress beyond basic redaction. **Major:** **Per-tenant anomaly detection** and DDoS/abuse rate limiting at the public API, inference proxy, and self-host relay are underspecified (only budget caps and connector limits exist). *(Model weight protection and training data sanitization are N/A for API-key-only v0.1.0 unless fine-tuning or hosted local weights are offered.)* |
| **5. Governance, GDPR & Privacy** | Telemetry off by default in self-host; API-key-only LLM connections. | **Blocker:** **No GDPR architecture**—no EU data residency boundary, no DPA / Zero Data Retention (ZDR) enforcement for LLM/STT/Search providers, no consent management, no **hard-deletion (Right to Erasure)** workflow across Postgres, `pgvector` embeddings, overlayfs snapshots, wiki revisions, and backups, and no automated data-purging/retention schedules (including screenshots and voice audio). **Major:** No **SOC 2 / ISO 27001** readiness controls. |
| **6. Reliability, Observability & DR** | `tracing` + OpenTelemetry, append-only hash-chained audit log (S2), backups in S5. | **Blocker:** No defined **RTO/RPO**, automated tested restore drills, or explicit **`dev` / `staging` / `prod` environment isolation**. **Major:** No PII-scrubbed structured log pipeline, no tamper-proof central SIEM/WORM log sink separate from the app DB, and no end-to-end trace propagation across `sandboxd` ↔ stream gateway ↔ MCP ↔ LLM. **Major:** **Continuous security testing** (SAST/DAST, recurring pentests, automated adversarial red-teaming) is reduced to a single S5 external review. |

### Critical Architectural Contradictions & Inventive Resolutions

1. **Immutable Hash-Chained Audit Logs vs. GDPR Hard Erasure (Art. 17) — Blocker**
   * **Contradiction:** `README.md` (S2/S3/S7) requires append-only, hash-chained, signed, and anchored audit logs (`receipts`, `audit`). GDPR Art. 17 requires hard erasure of personal data (user IDs, emails, prompts, IPs, filenames, connector payloads) across active stores, `pgvector` indexes, overlayfs snapshots, and backups. Deleting rows breaks the SHA-2 hash chain and invalidates signed receipts.
   * **Resolution (Crypto-Shredding + Pseudonymous Event Core):** Store zero raw PII inside the hash-chained audit table or signed receipts—record only opaque UUIDs (`actor_id`, `subject_ref`), action class, policy decision, and payload hashes. Bind all PII and content rows in Postgres, `pgvector`, and snapshot metadata to a per-subject or per-org Data Encryption Key (DEK) wrapped by KMS. On GDPR erasure, destroy the subject's DEK (crypto-shredding) and run hard `DELETE` + `VACUUM` on mutable PII/vector tables and object-store prefixes. Maintain a shredded-key tombstone list so backup restores never resurrect deleted DEKs.
   * **Secondary Trade-off:** Adds per-subject/per-org KMS key lifecycle management and tombstone checks during DR restore.

2. **Hosted Multi-Provider LLM/MCP/Search Calls vs. EU Data Residency & ZDR — Blocker**
   * **Contradiction:** `README.md` routes prompts to global API-key providers (Anthropic, OpenAI, Gemini, DeepSeek, search providers, and third-party remote MCP servers). Sending EU tenant PII/workspace data to non-EU endpoints or providers without Zero Data Retention (ZDR) violates EU data residency and GDPR Chapter V.
   * **Resolution (Regional Control Planes + Fail-Closed ZDR Registry):** Partition hosted deployments into isolated regional cells (`eu-central` vs. `us-east`) with zero cross-region replication. Attach a Data Residency & ZDR Capability Registry to `LlmProvider`, `SttEngine`, `SearchProvider`, and `Connector`: EU-resident orgs are fail-closed blocked from routing to non-EU or non-ZDR endpoints unless the customer explicitly opts into a cross-border waiver, and the S4 `hosted-brain redactor` becomes a mandatory PII/secret sanitization gate before any non-local LLM call.
   * **Secondary Trade-off:** EU-resident hosted tenants have a narrower default provider/connector set (EU-hosted Bedrock/Vertex/Azure/Mistral or local models).

3. **Local-PC Mode & Chrome-Extension Driver vs. Enterprise Zero-Trust — Blocker**
   * **Contradiction:** Local-PC mode and the Chrome-extension driver (S7) run inside the user's host OS and signed-in browser session, bypassing Firecracker/VM isolation, egress proxies, and network micro-segmentation. Approval fatigue plus a prompt-injected local file or browser tab creates a direct lateral-movement path into corporate SSO sessions and local disks.
   * **Resolution:** Defer Local-PC mode and the Chrome-extension driver out of v0.1.0 (or isolate them strictly to an explicit, non-enterprise self-host flag disabled by org policy).

4. **Zero-Trust Internal mTLS vs. Single-Binary Self-Host Simplicity — Major**
   * **Contradiction:** Requiring internal mTLS across services conflicts with keeping self-host desktop/headless installs simple without certificate-management ops.
   * **Resolution:** Abstract inter-service communication behind a `ServiceChannel` trait: hosted compiles in **mTLS (SPIFFE/SPIRE or KMS-issued short-lived certs)** + VPC security groups; self-host compiles in **Unix domain sockets / Windows named pipes with OS peer-credential checks** (eliminating loopback TCP). Keep `sandboxd` outbound-only over vsock.

5. **Schedule Reality: 5 Engineers / 46–54 Weeks vs. Hardened Full Scope — Blocker**
   * **Contradiction:** `README.md` already flags 5 engineers / 46–54 weeks as ambitious for the unhardened scope. Adding mTLS, JIT access, SLSA L3 hermetic CI + SBOMs + CVE gates, EU regional cells, GDPR crypto-shredding + erasure pipelines, ZDR routing, SAST/DAST/red-teaming, DR/RTO/RPO automation, and SOC 2 readiness adds an estimated **25–40 engineer-weeks** plus **8–16 weeks of external legal/compliance/review latency**.
   * **Ideal Final Result vs. Reality:** Five engineers cannot deliver the full v0.1.0 surface *and* enterprise/GDPR compliance in 46–54 weeks. Either the team/timeline expands (~75–90 weeks for 5 engineers), or v0.1.0 cuts high-risk/high-cost peripheral surfaces to fund the security and compliance work.

## Goals vs. Non-Goals

* **In-Scope Goals (Hardened v0.1.0):**
  * **Zero-Trust Hosted Core:** Firecracker/Kata microVMs for untrusted tenants, internal mTLS (`ServiceChannel`), VPC micro-segmentation, JIT prod access, explicit `dev`/`staging`/`prod` isolation.
  * **EU GDPR by Design:** EU regional cell (`eu-central`), crypto-shredding + hard erasure across Postgres/`pgvector`/snapshots/backups, pseudonymized hash-chained audit logs, fail-closed ZDR/EU-residency provider routing, automated retention TTLs.
  * **SLSA Supply Chain & Continuous Security:** Hermetic CI builds, signed commits/containers/installers, automated SBOMs, CVE build gates (`cargo-audit`/`cargo-deny`/Trivy), SAST/DAST + adversarial prompt-injection regression suite in CI, external S5 pentest, defined RTO/RPO with automated restore drills, central tamper-proof SIEM/WORM log shipping.
  * **Core Product:** Hosted multi-tenant + 3-OS self-host (bundled Linux guest VM/Podman/WSL2), API-key LLMs with mandatory PII redactor, vault with fill-time injection, first-party MCP catalog, rewind/dry-run/signed receipts.
* **Out-of-Scope Non-Goals (Deferred to v0.1.x+):**
  * Local-PC mode and Chrome-extension driver (highest ZTA blast radius).
  * Windows and macOS guest desktops and guest GPU passthrough (2× guest OS/SBOM/licensing burden and VFIO escape surface).
  * Public third-party connector marketplace and public skill store (sub-processor sprawl and supply-chain review load; keep first-party catalog + org-private skills + signed URL manifests).
  * Confidential Computing (TEEs / Nitro Enclaves) for the hosted control plane in v0.1.0 (defer to v0.2 Enterprise Dedicated/BYOK tier; document as an accepted residual risk).
  * LLM subscription sign-in (already excluded) and full SOC 2 Type II audit completion (target Type I / readiness at v0.1.0, Type II after 6 months of prod operation).
  * *(Cut candidate if needed for schedule margin)*: iOS and Android companion apps + self-host relay (22–30 eng-wks, Apple 4.2.7 risk, relay GDPR metadata).

## Alternatives Weighed

1. **Ship Full `README.md` Scope + Enterprise/GDPR Hardening with 5 Engineers:** Rejected by schedule/risk analysis—pushes v0.1.0 to ~75–90 weeks and leaves high-blast-radius surfaces (local-PC, public marketplace, Win/macOS guests) under-tested.
2. **Self-Host Only for v0.1.0, Defer Hosted SaaS:** Eliminates multi-tenant Firecracker, EU residency, and hosted DPA obligations, *but* sacrifices recurring SaaS revenue and centralized enterprise governance.
3. **Keep Mobile in v0.1.0 Using Tailscale/WireGuard Only (No Hosted Relay):** Eliminates hosted relay GDPR metadata and relay ops, at the cost of higher self-host setup friction and lingering Apple 4.2.7 review risk.

## Key Decisions & Staging for Next Steps

1. **Scope Cut Authorization:** Decide whether to defer Local-PC, Chrome extension, Win/macOS guests, guest GPU, and the public marketplace (saves ~29–41 eng-wks, offsetting the security/GDPR hardening cost), and whether iOS/Android slips to v0.1.x.
2. **EU Residency & LLM ZDR Policy:** Confirm fail-closed EU/ZDR endpoint enforcement vs. explicit customer-waived BYO-API-key routing.
3. **TEE Scope:** Confirm deferring Nitro Enclaves / Confidential Computing to v0.2+ vs. requiring hardware enclave isolation for the v0.1.0 vault/LLM proxy.
4. **Compliance & DR Targets:** Confirm targeting **GDPR + SOC 2 Type I readiness** at v0.1.0 and set concrete **RTO / RPO** targets (e.g., RTO ≤ 4 hours, RPO ≤ 15 minutes).
5. **S0 Pipeline & Legal Kickoff:** Move SLSA L3, SBOMs, CVE gates, EU legal entity/DPA templates, OAuth app verification, and S5 pentest booking into S0.
