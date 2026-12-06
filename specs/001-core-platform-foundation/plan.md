# Implementation Plan: Core Platform Foundation (S0–S1)

**Branch**: `001-core-platform-foundation` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/001-core-platform-foundation/spec.md`

## Summary

Stand up the greenfield Rust workspace and its trust foundations: a two-edition modular monolith (`edition-hosted`, `edition-local`) selected only in binary `main`; supply-chain CI gates; isolated dev/staging/prod AWS environments in `eu-central-1`; core policy/residency types; a dual-store (Postgres + RLS / SQLCipher SQLite) behind one repository contract with a zero-PII HMAC hash-chained audit log; and an outbound-only `sandboxd` channel with an egress proxy and telemetry scrubbing. Approach follows `design_draft.md` phases S0–S1, with the refinements recorded in [research.md](research.md).

## Technical Context

**Language/Version**: Rust stable (pin via `rust-toolchain.toml`, edition 2024), `resolver = "3"`; SQL (Postgres 16, SQLite via SQLCipher 4); Terraform ≥ 1.9, AWS provider 5.x

**Primary Dependencies**: `tokio`, `axum`/`tower-http` (S1 skeleton only), `sqlx` (postgres + sqlite, `tls-rustls`), `libsqlite3-sys` (`bundled-sqlcipher`), `argon2`, `keyring`, `hmac`+`sha2`, `zeroize`/`secrecy`, `thiserror`, `serde`, `uuid`, `tracing`+`opentelemetry`, `tokio-vsock`, `rustls`, `bollard` (container driver), `hickory-resolver` (egress DNS), `proptest`, `testcontainers`

**Storage**: Postgres (RDS, hosted) with RLS; SQLite + SQLCipher (self-host); S3 Object Lock buckets (provisioned only in S0–S1; written in later stages)

**Testing**: `cargo test` + `cargo nextest`; shared contract suite crate; `testcontainers` for Postgres; adversarial/egress tests in `tests/security`; `terraform validate`/`tflint`/`checkov`

**Target Platform**: Linux (hosted, headless self-host), macOS and Windows (portable crates compile and test; sandbox drivers beyond Linux container are S0 spikes)

**Project Type**: Multi-crate Rust workspace (library crates + binaries) with IaC and CI

**Performance Goals**: audit chain verify 10k rows < 5 s (SC-007); host↔guest exec round-trip p95 < 50 ms on loopback vsock/UDS (internal target); contract suite < 2 min in CI

**Constraints**: TLS 1.3 minimum on all network boundaries; no `#[cfg(edition…)]` in domain crates (enforced by lint script); no inbound guest listeners; zero PII in audit and telemetry; RPO ≤ 15 min / RTO ≤ 4 h (infra capability only; drill is S5)

**Scale/Scope**: ~12 crates, 4 binaries (skeletons), 3 environments, 1 EU region; ≈ 21 engineer-weeks (S1) + 3 calendar weeks (S0)

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design — all pass.*

| Principle | Gate | Status |
| --- | --- | --- |
| I. Model never holds secrets | Guests receive no LLM keys/connector tokens (FR-028); no vault code in this feature | Pass |
| II. Untrusted = data; fail-closed | Residency/ZDR decision fail-closed (FR-014); policy lock defaults off for risky surfaces | Pass |
| III. Hardware isolation | Container driver is dogfood-only; microVM is S5 gate, documented in Assumptions; no inbound listeners, egress proxy | Pass (with scoped exception: gVisor/container for S1 only, no untrusted tenants) |
| IV. Two editions behind traits | Editions wired in `bins/*/main.rs`; contract suite shared; CI lint forbids edition `cfg` in domain crates | Pass |
| V. Zero trust / least privilege | RLS non-owner role, FORCE RLS; per-env accounts; JIT only | Pass |
| VI. Encryption | TLS 1.3, AES-256 (RDS KMS, S3 SSE-KMS, SQLCipher), Argon2id | Pass |
| VII. GDPR by design | Per-subject key refs + salts schema, tombstone bucket, retention table, EU-only region | Pass (erasure workflow deferred to S2 by scope) |
| VIII. Auditable | HMAC hash chain, append-only enforcement | Pass |
| IX. Supply chain | Provenance, SBOM, cargo-deny/audit, Trivy, signed commits, semgrep | Pass |
| X. Solid, traceable testing | [test-strategy.md](test-strategy.md); tasks T052–T071 (property, fuzz, mutation, failure injection, traceability) | Pass |

**Complexity Tracking**: no unjustified violations. One recorded exception: a sixth-class crate split (`orcinus-store` contract vs two impls) is required by FR-016, not extra complexity.

## Project Structure

### Documentation (this feature)

```text
specs/001-core-platform-foundation/
├── plan.md
├── research.md
├── data-model.md        # entities + full SQL DDL (Postgres and SQLite)
├── quickstart.md
├── contracts/
│   ├── sandbox-channel.md       # host↔guest protocol, egress rules
│   ├── store-repository.md      # repository traits + contract-suite obligations
│   └── policy-traits.md         # EnterprisePolicyLock, ProviderZdrMetadata, decision matrix
└── tasks.md             # produced later by /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml                       # [workspace] members, shared [workspace.dependencies], lints
rust-toolchain.toml
deny.toml                        # cargo-deny: advisories, licences, bans, sources
clippy.toml / rustfmt.toml
.github/workflows/{ci.yml,release.yml,security.yml}
scripts/{check-no-edition-cfg.sh,build-editions.sh}

crates/
├── orcinus-core/                # ids, Edition, errors, config, policy.rs, zdr.rs, residency.rs
├── orcinus-store/               # repository traits, audit chain logic, migrations list, contract tests (feature "contract")
│   └── src/schema/{pg/001_privacy_audit.sql, sqlite/001_privacy_audit.sql}
├── orcinus-store-pg/            # sqlx Postgres impl, TLS 1.3, RLS session scoping
├── orcinus-store-sqlite/        # sqlx SQLite impl, SQLCipher keying, keychain/Argon2id
├── orcinus-sandbox/             # SandboxDriver trait, protocol types, ContainerDriver (bollard), egress proxy, telemetry scrubber
└── orcinus-guest/               # sandboxd (static binary): channel client, exec/files/screenshot/health handlers

bins/
├── server-hosted/               # wires pg store; edition-hosted (skeleton + health)
├── server-local/                # wires sqlite store; edition-local (skeleton + health)
├── worker/                      # job-claim skeleton (hosted)
└── sandboxd-host/               # host agent: sbm channel listener + proxy launcher

tests/
├── contract/                    # runs store contract suite against both stores
├── security/                    # egress denial, listener scan, telemetry forgery, RLS cross-tenant, wrong-key
└── integration/                 # guest lifecycle, S1 exit scenario scaffold

infra/terraform/
├── envs/{dev,staging,prod}/{main.tf,backend.tf,providers.tf,variables.tf,outputs.tf}
└── modules/
    ├── vpc/        # subnets, SG tiers (edge, app, data, sandbox-pool), endpoints
    ├── kms/        # per-env CMKs: rds, s3, logs, app-kek
    ├── rds/        # Postgres 16, KMS, PITR 35d, force_ssl, TLS1.3, param group
    ├── siem_worm/  # S3 Object Lock buckets: siem-logs, shredded-key-tombstones
    └── iam_jit/    # Identity Center permission sets, session ≤ 1h, CloudTrail → WORM
```

**Structure Decision**: Library-first workspace under `crates/` with thin binaries in `bins/`, matching README's layout restricted to S0–S1 crates. Crates for later stages (vault, llm, tools, approvals, scheduler, mcp, agent, etc.) are created empty-but-compiling only when their stage starts, except that `orcinus-core` reserves their shared types. Terraform lives under `infra/terraform` as in the design.

## Architecture Notes

### Edition wiring
`orcinus-core::Edition` enum is data, not a cfg switch. Each binary constructs `Arc<dyn Store>`, `Arc<dyn SecretsBackend>` (S2), `Arc<dyn SandboxDriver>` and passes them to shared builders. Cargo features `edition-hosted`/`edition-local` on binaries gate dependencies only; a `compile_error!` in `bins/*` fires when both are enabled. `scripts/check-no-edition-cfg.sh` greps domain crates for `cfg(feature = "edition-` and fails CI.

### Store layer
- `orcinus-store` defines async traits: `OrgRepo`, `SubjectKeyRepo`, `ProviderPolicyRepo`, `RetentionRepo`, `AuditRepo`, plus `Store` (transaction scope + `health`). Contract suite is a generic function `run_all<S: Store>(factory)` so both impls call the same tests.
- **Postgres**: pool built with `PgConnectOptions::ssl_mode(VerifyFull)` and rustls config pinned to TLS 1.3 only; every transaction begins with `SELECT set_config('app.org_id', $1, true)` (transaction-local). Application connects as `orcinus_app` (NOLOGIN owner `orcinus_owner` owns tables); tables use `ENABLE` + `FORCE ROW LEVEL SECURITY`; policy `org_id = nullif(current_setting('app.org_id', true), '')::uuid` so absent context yields zero rows and failing inserts.
- **SQLite/SQLCipher**: key = 32 bytes from OS keychain, else Argon2id(passphrase, salt stored in a sidecar header file, m=65536 KiB, t=3, p=4). Supplied to SQLCipher as raw key (`PRAGMA key = "x'…'"`) so `kdf_iter` is moot for the raw-key path; `cipher_page_size=4096` and `kdf_iter=256000` are still set for the passphrase-direct fallback path (see research R3). Verify with `SELECT count(*) FROM sqlite_master` immediately after keying; failure → `StoreError::WrongKey`. Single constant org id. WAL mode.
- **Migrations**: embedded, ordered, checksummed table `schema_migrations`; refuse if DB version > binary's max (FR-024).

### Audit chain
Per org, monotonically increasing `seq`. `row_hash = HMAC-SHA256(chain_key_org, seq ‖ id ‖ actor_uuid ‖ action_class ‖ payload_hmac ‖ prev_hash ‖ created_at)`; `prev_hash` is the previous row's `row_hash` (genesis = 32 zero bytes). `payload_hmac = HMAC-SHA256(subject_or_org_audit_salt, canonical_payload)`. Chain-link verification uses only the per-org chain key, not subject salts, so destroying a subject salt does not break linkage (US3 scenario 3). Append is a single serialisable statement that reads the tail under `UNIQUE (org_id, seq)`; conflicts retry. UPDATE/DELETE blocked by trigger (Postgres) and trigger (SQLite).

### Sandbox channel
Guest dials host: vsock `(CID 2, port 5252)` on VM drivers; for the container driver, host creates a per-sandbox Unix socket on a private bind-mount directory (mode 0600) that the guest connects to — the host is the only listener. Framing: length-prefixed (u32 BE) CBOR messages with request ids; messages: `Hello{version, sandbox_id, nonce}`, `Exec`, `PutFile`/`GetFile`, `Screenshot`, `Health`, `Telemetry`. Auth: one-time token injected at start, HMAC-bound to `Hello`. Egress: container network namespace has no default route except to the host-side proxy (veth + nftables default-drop, allow only proxy addr:port); proxy resolves DNS itself and validates the resolved IP at connect time against deny ranges (RFC1918, loopback, link-local incl. 169.254.169.254, ULA, multicast, IPv4-mapped IPv6). See [contracts/sandbox-channel.md](contracts/sandbox-channel.md).

### Policy & residency
`decide_provider(org: &OrgResidency, meta: Option<&ProviderZdrMetadata>, waiver: Option<&Waiver>, now) -> Decision` is a pure function; every non-matching branch returns `Block(reason)`. `EnterprisePolicyLock` flags only add restrictions (`true` = forcibly disabled; `Default` = no org-level override). Independently, the local-PC and Chrome-extension surfaces are off until a user opts in locally; see [contracts/policy-traits.md](contracts/policy-traits.md).

### AWS `eu-central-1`
- Separate accounts via AWS Organizations (`orcinus-dev`, `-staging`, `-prod`); each env directory has its own S3+DynamoDB(lock) backend in its own account, provider `assume_role` into that account only. Region fixed to `eu-central-1`; SCP denies other regions.
- `vpc`: 3 AZs; subnet/SG tiers `edge`, `app`, `data`, `sandbox`; data tier has no route to internet; VPC endpoints for S3, KMS, STS, Logs. SG rules reference SGs, not CIDRs.
- `kms`: CMKs with rotation enabled and key policies scoped per service/role; no cross-env principals.
- `rds`: Postgres 16 Multi-AZ (prod), `storage_encrypted`, `backup_retention_period = 35`, PITR, `deletion_protection`, parameter group `rds.force_ssl=1`, `ssl_min_protocol_version=TLSv1.3`, IAM auth enabled, private subnets only.
- `siem_worm`: two buckets, Object Lock enabled at creation, default retention COMPLIANCE (siem: 400 d configurable; tombstones: long-lived, no expiry rule), SSE-KMS, versioning, block public access, bucket policy requiring TLS 1.2+ (S3 max) and denying non-KMS puts. Tombstone bucket write-only for the app role, read for restore role.
- `iam_jit`: Identity Center permission sets with 1 h session, approval via account assignment requests; no IAM users; CloudTrail multi-region org trail → siem bucket.

## Phasing

| Phase | Deliverables | Exit gate |
| --- | --- | --- |
| S0-a | Workspace, toolchain, lints, `deny.toml`, edition build script, CI (build both editions, clippy, semgrep, cargo-audit/deny, Trivy, gitleaks) | `cargo check --workspace` + CI green |
| S0-b | Release workflow: attest-build-provenance, SBOMs, signed-commit check | Dry-run release produces attestation + SBOM; seeded CVE blocks |
| S0-c | Terraform modules + 3 envs | `terraform validate`, `tflint`, `checkov` clean; plan on dev |
| S1-a | `orcinus-core` types + decision matrix tests | SC-010 |
| S1-b | Schema, store contract suite, pg + sqlite impls, audit chain | SC-004–SC-007 |
| S1-c | Sandbox trait, protocol, container driver, `sandboxd`, egress proxy, scrubber | SC-009, SC-008 scaffold |

## Risks Specific to This Feature

See [docs/threat-model.md](../../docs/threat-model.md) and [docs/infra-runbook.md](../../docs/infra-runbook.md).

- **Container driver ≠ strong isolation**: mitigated by gating hosted use to staff dogfood; S5 replaces.
- **SQLCipher build on Windows/macOS in CI**: vendored OpenSSL/`bundled-sqlcipher-vendored-openssl` may slow builds; mitigate with cache and an S0 spike.
- **Rootless netns/nftables setup differs across distros**: abstract in `ContainerDriver`, test on Ubuntu LTS first.
- **RLS bypass via owner role or `SECURITY DEFINER`**: CI test connects as app role and asserts `FORCE RLS`, no BYPASSRLS, no definer functions.
- **Audit append contention**: single-writer per org tail; benchmark in S1-b, fall back to per-run chains (spec allows "per run/org scope").
