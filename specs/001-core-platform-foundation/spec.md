# Feature Specification: Core Platform Foundation (Stages S0–S1)

**Feature Branch**: `001-core-platform-foundation`

**Created**: 2026-12-06

**Status**: Draft

**Input**: User description: "Specify Phase S0-S1 core platform (workspace scaffolding, encrypted dual-store, outbound-only sandboxd, and EU residency/policy traits) based on README.md and design_draft.md."

**Governing documents**: `.specify/memory/constitution.md` (v1.0.0), `README.md`, `design_draft.md`, `enterprise_sw_ai_security.md`.

## Scope

**In scope (S0–S1 only):**
- A buildable multi-crate workspace with two editions (hosted, local) from one codebase.
- CI that enforces supply-chain and quality gates, and isolated dev/staging/prod cloud foundations in the EU.
- Core domain types and policy/residency traits: enterprise policy lock, provider zero-data-retention (ZDR) metadata.
- Privacy/audit data schema and an encrypted dual-store (hosted relational store with tenant row isolation; self-host encrypted local store) behind one repository contract.
- An outbound-only host↔guest sandbox channel (`sandboxd`), an egress proxy, and telemetry scrubbing at the host boundary.

**Out of scope (later stages):** vault DEK management and erasure workflow, PII tokenization, approvals engine, reaper/TTL purge, connectors, agent loop behaviours beyond what S1 exit needs, SIEM shipping, stream gateway, desktop/mobile apps, microVM isolation (S5), DR drills (S5). Where this spec defines a *schema or trait* that those stages fill in, only the shape and its enforcement contract are in scope.

## User Scenarios & Testing *(mandatory)*

Users of this feature are the engineering team and CI (developers), operators, and — indirectly — tenants whose data the foundation protects.

### User Story 1 - Buildable, gated two-edition workspace (Priority: P1)

A developer clones the repository, builds each edition separately, and opens a pull request. CI builds and tests both editions and blocks merge on lint failures, vulnerable dependencies, or missing provenance/SBOM.

**Why this priority**: Every later stage depends on a compiling workspace and trustworthy gates; the constitution requires supply-chain and dual-edition checks from day one.

**Independent Test**: Run both edition builds and the workspace check locally and in CI; introduce a known-vulnerable dependency on a test branch and confirm the merge is blocked.

**Acceptance Scenarios**:

1. **Given** a fresh checkout, **When** the hosted and local editions are each built with only their own feature set, **Then** both succeed and neither pulls in the other's edition-specific dependencies.
2. **Given** a PR with a dependency carrying a critical advisory, **When** CI runs, **Then** the pipeline fails before any artifact is signed or an SBOM is published.
3. **Given** a successful release build, **When** artifacts are produced, **Then** each has a build-provenance attestation and an SBOM, and commits are verified as signed.
4. **Given** domain code, **When** reviewed or linted, **Then** edition differences appear only as trait implementations selected in each binary's entry point, never as conditional compilation inside domain logic.

---

### User Story 2 - Encrypted dual-store with one contract (Priority: P1)

The platform persists organizations, privacy keys, provider ZDR policies, retention policies and audit rows in either store. A single contract test suite passes against both stores. The self-host store is unreadable without its key; the hosted store never returns another tenant's rows.

**Why this priority**: All later features persist through this seam; encryption at rest and tenant isolation cannot be retrofitted.

**Independent Test**: Run the shared contract suite against both stores; open the local store with a wrong key; query the hosted store as tenant A for tenant B's data.

**Acceptance Scenarios**:

1. **Given** the contract suite, **When** run against the hosted and local stores, **Then** results are identical for every repository operation.
2. **Given** an encrypted local database, **When** opened with an incorrect key or passphrase, **Then** access is rejected and no plaintext is exposed.
3. **Given** two tenants in the hosted store, **When** tenant A's session queries any tenant-scoped table, **Then** no tenant B row is returned, including via direct query without an explicit tenant filter.
4. **Given** the local store key, **When** it is created, **Then** it is derived by a memory-hard function with the specified parameters and held in the OS keychain, with a passphrase fallback.
5. **Given** a connection to the hosted store, **When** established, **Then** it uses TLS 1.3 minimum and rejects weaker protocols.
6. **Given** audit rows, **When** inspected, **Then** they contain only opaque identifiers, an action class, a keyed payload hash, and the previous-row hash — no raw personal data.

---

### User Story 3 - Tamper-evident, zero-PII audit chain (Priority: P2)

Every audited action appends a row whose keyed hash links to the previous one. An operator can verify the chain; any alteration or reordering is detected, and verification does not require any personal data.

**Why this priority**: Establishes the audit foundation that later erasure (crypto-shredding) must not break; getting the schema wrong is expensive to migrate.

**Independent Test**: Append N rows, verify the chain, mutate one row, and confirm verification fails at that row.

**Acceptance Scenarios**:

1. **Given** an appended sequence of audit rows, **When** the chain is verified, **Then** verification succeeds.
2. **Given** a modified, deleted or reordered row, **When** verified, **Then** the first broken link is reported.
3. **Given** the keyed-hash salt for one subject is later destroyed, **When** the rest of the chain is verified, **Then** chain linkage remains verifiable. *(Full erasure workflow is S2; this story only requires the schema and verification to be salt-independent at the chain-link level.)*

---

### User Story 4 - Outbound-only sandbox channel (Priority: P1)

A host sandbox manager starts a guest and communicates with `sandboxd` inside it over a host-local channel that the guest initiates outward. The guest exposes no listening network port, and its network traffic exits only through a policy-enforcing egress proxy.

**Why this priority**: This is the core isolation seam (Constitution III); a bot's computer cannot be considered safe without it.

**Independent Test**: Start a guest under the Linux container driver; confirm the host↔guest exchange works; scan the guest for listening ports and attempt inbound connections from the LAN; attempt egress to private ranges and the cloud metadata address.

**Acceptance Scenarios**:

1. **Given** a running guest, **When** the host sends an execute-command request, **Then** the result returns over the outbound-only channel.
2. **Given** a running guest, **When** its listening sockets are enumerated and an inbound connection is attempted from the network, **Then** no network-reachable listener exists and the connection fails.
3. **Given** guest code attempts to reach a private IP range, loopback of the host, or the cloud metadata address, **When** traffic passes the egress proxy, **Then** it is denied and logged.
4. **Given** an outbound request to an allowed destination, **When** proxied, **Then** it succeeds, DNS lookups are logged, and the connection uses TLS 1.3 minimum where the proxy terminates TLS.
5. **Given** `sandboxd` emits telemetry with forged or oversized spans, **When** received at the host boundary, **Then** non-conforming data is dropped and the volume is rate-limited.
6. **Given** a guest, **When** inspected, **Then** it contains no LLM keys and no connector tokens.

---

### User Story 5 - Enterprise policy lock and ZDR/residency traits (Priority: P2)

Core types let an enterprise administrator lock down risky surfaces (local-PC mode, browser-extension driver, unverified marketplace listings, cloud speech-to-text) and let the platform classify every external provider by region and ZDR status. For EU-resident organizations, a provider that is non-EU or ZDR-unverified is refused unless a signed admin waiver exists.

**Why this priority**: These types are consumed by nearly every later stage; defining and testing them now prevents unsafe defaults from spreading.

**Independent Test**: Evaluate residency decisions for a matrix of (org residency, provider region, ZDR status, waiver present/absent) and policy-lock flags against surface-enable requests.

**Acceptance Scenarios**:

1. **Given** an EU org and a platform-managed-ZDR EU provider, **When** evaluated, **Then** the provider is allowed.
2. **Given** an EU org and a BYO-key (ZDR-unverified) or non-EU provider, **When** evaluated without a waiver, **Then** it is blocked (fail-closed).
3. **Given** the same provider with a waiver signed by an org admin, **When** evaluated, **Then** it is allowed and the waiver signer and time are recorded.
4. **Given** missing, malformed or expired provider metadata, **When** evaluated, **Then** the decision is "block".
5. **Given** a policy lock disabling a surface, **When** a client or bot tries to enable it, **Then** the request is refused regardless of user preference.
6. **Given** no lock has been pushed, **When** the local-PC and browser-extension surfaces are queried, **Then** they default to off.

---

### User Story 6 - Isolated EU cloud foundation (Priority: P3)

Operators can provision separate dev, staging and prod environments in the EU region, each with its own account, network, and key ring, plus encrypted relational storage with point-in-time recovery and object-locked buckets for audit logs and erasure tombstones. Production access is time-bound.

**Why this priority**: Required before hosted dogfood (end of S3), but not before the local-edition path works.

**Independent Test**: Run infrastructure validation and plan for all three environments; confirm no shared accounts/keys and that the object-lock buckets and recovery settings are present.

**Acceptance Scenarios**:

1. **Given** the infrastructure definitions, **When** validated, **Then** all environments validate cleanly with no shared credentials or key rings between them.
2. **Given** the production environment definition, **When** reviewed, **Then** public edge, application, data, and sandbox-pool tiers sit in separate network security groups.
3. **Given** the production definition, **When** reviewed, **Then** the relational store is encrypted, has point-in-time recovery sized for a 15-minute recovery-point target, and the object-lock buckets exist in the EU region.
4. **Given** an operator needs production access, **When** granted, **Then** access is time-bound and logged outside the application database; no standing production credentials exist.

---

### Edge Cases

- Local store key lost or keychain unavailable: fall back to passphrase; if neither is available, the store stays locked and the app reports a recoverable error (no silent plaintext store creation).
- Local store opened by a newer or older schema version: refused with a clear migration message; never auto-downgraded.
- Hosted store session with no tenant context set: queries return nothing and writes fail (fail-closed), rather than falling back to "all tenants".
- Audit row appended concurrently from two workers: chain remains linear and verifiable (serialised or conflict-detected, never forked).
- Guest crashes or disconnects mid-request: host marks the request failed, does not retry non-idempotent commands, and cleans up the channel.
- Guest attempts to open a listener or dial the host's other interfaces: blocked and logged.
- Egress DNS rebinding to a private address after an allowed lookup: still denied at connect time.
- Both edition feature sets enabled at once: build fails with a clear message.
- Wrong-clock environments (clock skew) on audit timestamps: chain integrity depends on hashes, not timestamps.
- Provider metadata present but region string unrecognised: treated as non-EU and blocked for EU orgs.

## Requirements *(mandatory)*

### Functional Requirements

**Workspace & supply chain (S0)**
- **FR-001**: The repository MUST provide a single workspace containing the core, store (contract + hosted + local), sandbox, guest, and binary crates named in the architecture, such that a workspace check passes.
- **FR-002**: The system MUST support two editions (hosted, local) selected by build features that only control which dependencies compile; domain crates MUST NOT contain conditional compilation on edition.
- **FR-003**: CI MUST build and test both editions independently on every pull request, and on all three target operating systems for the portable crates.
- **FR-004**: CI MUST run on ephemeral runners and enforce: signed commits, warnings-as-errors linting, static analysis, dependency advisory/licence checks, and container/image vulnerability scanning; any critical finding MUST block merge.
- **FR-005**: Release builds MUST produce build-provenance attestations and software bills of materials (CycloneDX and SPDX) and MUST NOT publish artifacts if a gate failed.
- **FR-006**: No secrets, keys or tokens MAY be committed; secret scanning MUST run in CI.

**Cloud foundation (S0)**
- **FR-007**: Infrastructure-as-code MUST define separate dev, staging and prod environments in the EU region, each with its own account, network and key ring.
- **FR-008**: The production environment MUST segregate public edge, application, data, and sandbox-pool tiers by network security group.
- **FR-009**: The hosted relational store MUST be encrypted at rest (AES-256 via managed keys) with point-in-time recovery supporting RPO ≤ 15 minutes and a documented restore path supporting RTO ≤ 4 hours.
- **FR-010**: Object-locked (WORM) storage MUST exist for audit/SIEM logs and for erasure tombstones, outside the relational store's restore scope.
- **FR-011**: Operator access to production MUST be time-bound and logged outside the application database; no standing production credentials.

**Core traits & policy (S1)**
- **FR-012**: The core crate MUST define an enterprise policy lock with independent switches for: local-PC mode, browser-extension driver, unverified marketplace/skill listings, and cloud speech-to-text; unspecified means the restrictive default for local-PC and browser-extension (off).
- **FR-013**: The core crate MUST define provider metadata comprising region and ZDR status, where ZDR status is exactly one of *platform-managed ZDR* or *BYO-key unverified*.
- **FR-014**: A residency/ZDR decision function MUST be fail-closed: for EU-resident orgs, any provider that is non-EU, BYO-key unverified, or has missing/invalid metadata is blocked unless a valid waiver (signer and timestamp) exists for that org and provider.
- **FR-015**: Policy-lock and residency decisions MUST be deterministic, side-effect free, and testable without network or cloud access.

**Data & stores (S1)**
- **FR-016**: The store layer MUST define repository contracts and a shared contract test suite that every store implementation passes.
- **FR-017**: The schema MUST include: per-subject key references (subject, org, key reference, encrypted audit salt, rotation time), provider ZDR policies (org, provider, region, status, waiver signer/time), retention policies (org, resource kind, TTL days), and audit rows (id, org, opaque actor id, action class, keyed payload hash, previous hash, timestamp).
- **FR-018**: Audit rows MUST NOT contain raw personal data or unkeyed hashes of personal data; payload hashes MUST be keyed (HMAC-SHA256) so erased payloads cannot be brute-forced.
- **FR-019**: Audit rows MUST form a verifiable hash chain per run/org scope; a verification routine MUST detect modification, deletion, or reordering.
- **FR-020**: The hosted store MUST enforce tenant isolation at the database level (row-level security keyed by org) so that application bugs cannot cross tenants; sessions without tenant context see no tenant rows.
- **FR-021**: Hosted store connections MUST require TLS 1.3 minimum.
- **FR-022**: The local store MUST be encrypted at rest with AES-256, keyed through a memory-hard KDF (Argon2id: memory 65536 KiB, 3 iterations, parallelism 4; page size 4096; 256000 KDF iterations as configured for the cipher), with the key held in the OS keychain and a passphrase fallback; a wrong key MUST be rejected.
- **FR-023**: The local store MUST use a single constant organization identity and MUST NOT require external key-management services.
- **FR-024**: Migrations MUST be forward-only, versioned, and refuse to run on unknown newer versions.

**Sandbox channel (S1)**
- **FR-025**: The sandbox crate MUST define a driver interface for guest lifecycle and a host↔guest protocol covering at least: execute, file transfer, screenshot, and health.
- **FR-026**: `sandboxd` MUST connect outward to the host over vsock or a local Unix socket; the guest MUST NOT expose any network-reachable listener, and the host MUST NOT expose the channel on any LAN interface.
- **FR-027**: All guest network egress MUST traverse a host-side policy proxy that denies private ranges, loopback, link-local and cloud-metadata addresses by default (including after DNS resolution), supports per-bot allowlists, logs DNS, and rate-limits.
- **FR-028**: Guests MUST receive no LLM provider keys or connector tokens.
- **FR-029**: Telemetry from `sandboxd` MUST be validated, size-capped and rate-limited at the host boundary before entering the observability pipeline, and scrubbed of personal data.
- **FR-030**: At least one driver (Linux rootless container) MUST be implemented to satisfy the S1 exit test; guests run non-root with dropped capabilities, read-only base, writable per-bot volume, and CPU/memory/pid/disk quotas.

**Secrets hygiene & verification (cross-cutting)**
- **FR-031**: Key material and secrets MUST be held in zeroizing, non-printing wrapper types; they MUST NOT appear in logs, traces, error messages, panics or `Debug`/`Display` output.
- **FR-032**: Every functional requirement and success criterion MUST map to at least one automated test, and CI MUST fail if a requirement has no test reference (see traceability.md).
- **FR-033**: Untrusted-input parsers (protocol frames, message payloads, file paths, telemetry, provider metadata) MUST have fuzz coverage, and security-critical logic MUST meet the coverage and mutation thresholds in test-strategy.md.

### Key Entities

- **Organization (tenant)**: Unit of isolation, residency and policy; the local edition has exactly one.
- **Subject**: A person whose data is held; owns a key reference and an audit-salting key (basis for later erasure).
- **Enterprise Policy Lock**: Org-level switches that disable risky surfaces on managed clients.
- **Provider ZDR Metadata / Policy**: Per-provider region and ZDR status, plus an optional admin-signed waiver per org.
- **Retention Policy**: Per-org, per-resource-kind TTL in days.
- **Audit Entry**: Zero-PII, hash-linked record of an action.
- **Sandbox / Guest**: A bot's isolated computer, managed by a driver.
- **Sandbox Channel**: Outbound-only host↔guest connection carrying protocol messages and telemetry.
- **Egress Policy**: Rules governing what a guest may reach.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new developer builds either edition from a fresh checkout with one documented command per edition, and the workspace check passes on Linux, macOS and Windows.
- **SC-002**: 100% of pull requests run both edition builds, lint, static analysis, advisory scan and secret scan; a seeded critical advisory blocks merge in 100% of trials.
- **SC-003**: Every release artifact has an attestation and SBOM; 0 artifacts are published from a run with a failed gate.
- **SC-004**: The shared repository contract suite passes with identical results on both stores (0 divergent test outcomes).
- **SC-005**: Opening the local store with a wrong key fails in 100% of trials and exposes 0 plaintext bytes; a raw-file scan of the local store finds no recognisable seeded plaintext.
- **SC-006**: In a two-tenant test, 0 cross-tenant rows are returned across every tenant-scoped table, including with the tenant filter deliberately omitted.
- **SC-007**: Audit chain verification detects 100% of seeded modifications, deletions and reorderings in a 10,000-row chain, and verifies an intact chain in under 5 seconds.
- **SC-008**: In the S1 exit scenario, a bot opens a website and summarises it through a guest, and a worker kill mid-run resumes without data loss.
- **SC-009**: Port scan and inbound-connection tests against a running guest find 0 network-reachable listeners; egress tests to private, loopback, link-local and metadata destinations are 100% denied.
- **SC-010**: The residency/ZDR decision matrix (org residency × provider region × ZDR status × waiver × metadata validity) yields the expected block/allow outcome in 100% of cases, with every ambiguous case blocked.
- **SC-011**: Infrastructure validation succeeds for dev, staging and prod; a review confirms 0 shared accounts, networks or key rings between environments.
- **SC-012**: 100% of FR/SC entries map to a test (traceability check passes); line coverage ≥ 85% overall and ≥ 95% on security-critical modules; ≥ 80% of mutants caught in core, audit and egress code; nightly fuzz, soak and infrastructure tests run clean for 3 consecutive nights before S1 exit.

## Assumptions

- Greenfield repository; only documentation exists today.
- Build stages S2+ (vault DEK workflow, tokenization, approvals, reaper, SIEM shipper) consume the schema and traits defined here but are specified separately.
- Hosted v0.1.0 is a single EU cell (`eu-central-1`); multi-region is out of scope.
- Hosted isolation for S1 may use the Linux container driver under gVisor for staff dogfood only; microVM isolation is an S5 launch gate and not required to pass S1.
- The key-management service in hosted is the cloud provider's managed KMS; the local edition uses the OS keychain.
- Cryptographic parameter values (Argon2id, SQLCipher) are taken from `design_draft.md` and may be revised in planning after review.
- TEEs/confidential computing and model-training controls are out of scope for v0.1.0.
- Spec uses implementation vocabulary (HMAC-SHA256, TLS 1.3, AES-256, vsock) where the constitution or design makes it a binding constraint rather than an implementation choice.
- Windows and macOS sandbox drivers are S0 spikes only; production drivers arrive in S4.
