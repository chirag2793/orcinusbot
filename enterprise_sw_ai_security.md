# Enterprise Software & AI Security Architecture Checklist

A foundational pre-development security checklist modeled after the defense-in-depth practices used by industry leaders (**Google, Meta, Nvidia, Anthropic, and OpenAI**).

---

## 1. Zero-Trust Architecture (ZTA)
Eliminate implicit trust across your network, assuming any component could be breached.

- [ ] **Identity-Centric Access:** Enforce strict authentication and authorization (OAuth 2.0, OIDC, mTLS) for every user, service, and API call.
- [ ] **Principle of Least Privilege:** Restrict users and microservices to the absolute minimum permissions required.
- [ ] **Just-In-Time (JIT) Access:** Require temporary, auto-expiring credentials for elevated production access.
- [ ] **Network Micro-Segmentation:** Isolate databases, internal services, and public-facing APIs into strict security groups/VPCs to prevent lateral movement.

## 2. Software Supply Chain Security
Protect your codebase and CI/CD pipelines from tampering and dependency attacks (modeled after the **SLSA** framework).

- [ ] **Code Signing & Provenance:** Cryptographically sign commits, container images, and build artifacts.
- [ ] **Automated Dependency Scanning:** Enable continuous vulnerability checks (e.g., Dependabot, Snyk) and block builds with critical CVEs.
- [ ] **Software Bill of Materials (SBOM):** Maintain an automated inventory of all third-party libraries and open-source licenses.
- [ ] **Hermetic & Isolated Builds:** Run CI/CD pipelines in locked-down, ephemeral environments with strict secrets isolation.

## 3. Encryption & Hardware-Level Security
Protect data at rest, in transit, and actively in memory.

- [ ] **Encryption in Transit:** Enforce **TLS 1.3** for all external traffic and **mTLS** for internal service-to-service communication.
- [ ] **Encryption at Rest:** Encrypt all databases, object storage, and backups using **AES-256**.
- [ ] **Secrets & Key Management:** Store API keys, tokens, and certificates in a dedicated vault (e.g., AWS Secrets Manager, HashiCorp Vault, KMS)—never in code or `.env` files in version control.
- [ ] **Confidential Computing (TEEs):** Use Trusted Execution Environments (e.g., AWS Nitro Enclaves, Nvidia Confidential Computing) when processing highly sensitive data or proprietary models in memory.

## 4. AI & Model-Specific Security *(If Applicable)*
Defend machine learning pipelines, model weights, and LLM interfaces against adversarial attacks.

- [ ] **Prompt Injection & Jailbreak Guardrails:** Implement input/output classifiers and sanitization layers to block malicious prompts and data exfiltration.
- [ ] **Model Weight & IP Protection:** Restrict access to model weights using strict IAM policies, encryption, and audit logging.
- [ ] **Training Data Sanitization:** Validate data provenance and scan datasets to prevent data poisoning and backdoor triggers.
- [ ] **Rate Limiting & Abuse Prevention:** Enforce strict token/request rate limits and anomaly detection on inference endpoints.

## 5. Governance, Compliance & Privacy
Embed regulatory requirements directly into your data architecture.

- [ ] **Data Privacy Compliance:** Build support for **GDPR / CCPA** requirements (consent management, data minimization, and hard-deletion workflows).
- [ ] **Industry Standards:** Align architecture with required frameworks (**SOC 2**, **ISO 27001**, **HIPAA**, or **PCI-DSS**).
- [ ] **Data Residency & Retention:** Enforce geographic storage boundaries and automated data-purging schedules.

## 6. Reliability, Observability & Threat Response
Ensure rapid detection and recovery when incidents occur.

- [ ] **Immutable Audit Logging:** Log all authentication events, privilege escalations, and data access to a tamper-proof central system.
- [ ] **Environment Isolation:** Strictly separate `development`, `staging`, and `production` environments and credentials.
- [ ] **Disaster Recovery (DR):** Define **RTO** (Recovery Time Objective) and **RPO** (Recovery Point Objective) with automated, tested backups.
- [ ] **Continuous Security Testing:** Schedule regular penetration testing, automated DAST/SAST scans, and adversarial red-teaming.
