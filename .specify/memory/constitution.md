<!--
Sync Impact Report
Version change: 1.0.0 -> 1.1.0 (MINOR: added Principle X, testing)
Modified principles: none (initial ratification)
Added sections: Core Principles I-X, Security & Compliance Baseline, Delivery Workflow & Quality Gates, Governance
Removed sections: none
Templates requiring review: .specify/templates/plan-template.md (Constitution Check should list the principles below), spec-template.md, tasks-template.md (add security/GDPR test tasks) - not yet updated
Follow-up TODOs: none
Sources: README.md (Architecture & v0.1.0 Build Plan, rev. 4 Dec 2026), enterprise_sw_ai_security.md
-->

# OrcinusBot Constitution

## Core Principles

### I. The Model Never Holds Secrets or Authority
The LLM loop, policy, approvals and vault live in the control plane. Sandboxes get no LLM keys and no inbound ports. The model sees only secret handles (e.g. `secret://github/login`), never values; values are released to `sandboxd` for a single fill after an origin check and, by default, a human approval. Connector tokens and LLM keys never enter a sandbox. Residual risk (a filled password is visible to the page) is stated, not hidden.

### II. Untrusted Content Is Data, Never Instructions (Taint & Fail-Closed Approvals)
All tool output, web content, wiki pages, skills and marketplace content are untrusted. Once a run has read untrusted content, any outward write or secret fill requires approval (breaking the prompt-injection trifecta). Policy is deny-first and fail-closed; risk class x bot x taint yields allow / ask / deny. External writes, spend, secret use and anything irreversible ask by default. A reviewer or trust score may only escalate, never relax a rule. Destructive actions, sends, posts, spend, credential changes and new-origin secret use are never eligible for auto-approve suggestions, and suggestions never auto-apply.

### III. Hardware-Grade Isolation for Untrusted Tenants
Sandboxes are non-root, capability-dropped, quota-limited, with read-only base images, no host mounts, no Docker socket, outbound-only guest channels (vsock / UDS), and all egress through a policy proxy (private ranges and cloud metadata denied, DNS logged). Untrusted public tenants run only on Firecracker or Kata microVMs, after an accepted external security review. gVisor is staff dogfood only. Guest GPU never lands on Firecracker tenants. Local-PC mode and the Chrome-extension driver are off by default, always ask, and are instantly revocable.

### IV. One Codebase, Two Editions, Seams Behind Traits
Hosted and self-host editions share domain crates; differences sit behind traits wired in each binary's `main`, never `#[cfg]` inside domain logic. Cargo features only select dependencies. Both feature sets build and test on every PR. Repository traits have a single shared contract test suite run against Postgres and SQLite so stores cannot drift. Everything here is original design: no code, names, UI or assets copied from reference projects, and licences (e.g. GPL tools called as external processes only) are checked before any dependency is added.

### V. Zero Trust and Least Privilege
Every user, service and API call is authenticated and authorized (OIDC hosted; per-install token, UDS or named pipe self-host). Grants are per bot and per origin; hiring contracts inherit the caller's policy as an upper bound (effective policy is the intersection of caller, callee and contract); cross-tenant hiring is denied. `org_id` plus Postgres RLS, per-tenant pools and no shared volumes. Operators hold zero standing production credentials: elevated access is time-bound JIT, logged outside the app DB. `dev`, `staging` and `prod` are separate accounts, networks and key rings. Mobile sessions are bound to hardware-backed device keys with immediate, audited revocation.

### VI. Encryption and Key Management by Default
TLS 1.3 minimum (`rustls`) for all network traffic; mTLS at real service network boundaries (intra-process calls stay direct Rust trait calls). AES-256 at rest for databases, object storage and backups; self-host SQLite uses SQLCipher with Argon2id. Vault uses XChaCha20-Poly1305 envelope encryption with the KEK in KMS or the OS keychain; secrets are zeroized in memory. No secrets in code, `.env` files or version control. Known residual risks (e.g. plaintext control-plane memory until TEEs arrive in v0.2) are documented, not ignored.

### VII. Privacy and EU GDPR by Design
Hosted v0.1.0 runs in a single EU cell (`eu-central-1`). PII and secrets are replaced with reversible session-scoped tokens before non-local LLM egress. Provider routing is fail-closed on zero-data-retention status: EU orgs cannot use `ByoKeyUnverified` or non-EU endpoints without a signed admin waiver. Erasure (Art. 17) is by per-subject / per-org DEK crypto-shredding with out-of-band tombstones, followed by async compaction; DR restores replay tombstones before opening traffic. Ephemeral media (screenshots, live-view frames, voice buffers) is purged on TTL (default 7 days). Audio stays in memory; cloud STT is off by default and visibly indicated. Push payloads carry zero PII and zero secret names or origins. Telemetry is PII-scrubbed (self-host: off by default).

### VIII. Auditable, Reversible, Honest
Every action is recorded in an append-only, zero-PII, HMAC-SHA256 hash-chained audit log with an initiator kind on every row; receipts are ed25519-signed and verifiable offline; logs ship to an object-locked WORM store, failing closed on vault fills if the buffer fills. Runs are checkpointed so workers can die and resume; risky work supports dry-run and rewind. Usage and limits are labelled provider-reported, computed or estimated. Budgets use reserve-then-settle with stop / ask / degrade behaviour. Wiki and self-improvement are opt-in per bot, every edit is a versioned diff a human approves, and none auto-apply in v0.1.0. LLM providers connect by API key only; never scrape consumer sessions or use unofficial endpoints.

### IX. Supply Chain Integrity and Continuous Security Testing
All commits, containers, guest images, installers, skills and connector manifests are signed; installs are pinned by digest; updates are proposals, not silent pulls; downgrade and replay are blocked. CI runs on ephemeral runners with build provenance attestation, CycloneDX/SPDX SBOMs, and merge-blocking CVE gates (`cargo-audit`, `cargo-deny`, Trivy). Unsigned or unverified marketplace items are read-only or blocked. Skills and connectors are server-side data, never code downloaded into mobile apps. Security is tested continuously, not at the end (see Quality Gates).

### X. Solid, Traceable Testing (NON-NEGOTIABLE)
Tests are written first and must fail before implementation. Every functional requirement and success criterion maps to at least one automated test, enforced in CI. Security properties are tested adversarially (property tests, fuzzing for every untrusted-input parser, failure injection, secret-leak canaries), not only by example. Both editions pass one shared contract suite. Coverage and mutation thresholds apply to security-critical code; flaky tests are defects. Later-stage tracks (adversarial injection/SSRF, DR drills, real E2E, DAST, device-farm, external pentest) are scheduled before the stage that needs them.

## Security & Compliance Baseline

- **Reference checklist:** `enterprise_sw_ai_security.md` (zero trust, supply chain, encryption, AI security, governance, observability/response) is binding; any unchecked item in a feature's plan needs a written justification.
- **Technology constraints:** Rust backend (`axum`, `tokio`, `sqlx`); Postgres + pgvector (hosted), SQLite + `sqlite-vec` (self-host), no bundled Postgres; Tauri 2 for desktop and mobile; MCP-first connectors behind our own `Connector` trait; local-first STT behind `SttEngine`.
- **Disaster recovery:** hosted RTO <= 4 hours and RPO <= 15 minutes, verified by automated staging restore drills.
- **Standards alignment:** design toward SOC 2 and ISO 27001 evidence; HIPAA / PCI-DSS only if scope is explicitly extended.
- **Mobile and store rules:** pairing QRs are device pairing only, never licence unlock; honour Apple 4.2.7, 3.1.x and Google Play payments constraints; do not market as a remote-desktop client.

## Delivery Workflow & Quality Gates

- **Single public release:** v0.1.0 is one full-scope release (only provider subscription sign-in is excluded). Stages S0-S8, dogfood and private alpha are internal checkpoints, not versions. Features are specified against their build stage and exit test.
- **Hard launch gates (non-negotiable):** (1) microVM isolation plus accepted external security review before any untrusted tenant; (2) signed, notarized installers with working auto-update; (3) OAuth app verification for the hosted edition; (4) store approval for mobile apps, which may slip to v0.1.x rather than hold hosted and desktop.
- **Per-PR gates:** `cargo clippy -- -D warnings`, SAST (`semgrep`), unit and contract tests, dual-edition build, dependency/CVE and SBOM checks, and an adversarial prompt-injection / SSRF suite. Security and GDPR tests (`tests/security`, `tests/gdpr`) cover crypto-shredding, audit hashing, ZDR waivers and telemetry scrubbing.
- **Scope control:** when gates or calendar are at risk, cut per the README's ordered cut list (native guests, guest GPU, public marketplaces, workflow builder, trust scores, extension/local-PC, mobile); never cut a Core Principle or hard gate to hold a date.
- **Simplicity:** prefer own small structured rules and audited primitives over heavy dependencies; complexity beyond these principles must be justified in the plan.

## Governance

This constitution supersedes other practices. Amendments require a written proposal, owner approval (Chirag), a migration plan for affected specs and code, and a version bump. Versioning is semantic: MAJOR for removing or redefining a principle, MINOR for adding or materially expanding one, PATCH for clarifications. All PRs and reviews must verify compliance, and the plan template's Constitution Check must be completed against Principles I-X. Deviations require a documented exception with owner, rationale and expiry. `README.md` is the runtime architecture guidance; where it conflicts with this constitution, resolve the conflict by amendment.

**Version**: 1.1.0 | **Ratified**: 2026-12-06 | **Last Amended**: 2026-12-06
