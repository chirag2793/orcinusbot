# OrcinusBot S0–S1 Core Platform Architecture

This document summarizes the implemented S0–S1 trust foundation across the workspace, data stores, outbound-only sandbox channel, policy/residency layer, and EU cloud foundation.

## Two-Edition Wiring

```mermaid
flowchart LR
  subgraph Binaries["Binary Entry Points (bins/*)"]
    SH["server-hosted\n(edition-hosted)"]
    SL["server-local\n(edition-local)"]
    WK["worker\n(edition-hosted)"]
    SDH["sandboxd-host"]
  end

  subgraph Domain["Shared Domain Crates (no edition cfg)"]
    CORE["orcinus-core\n(ids, Edition, policy, ZDR)"]
    STORE["orcinus-store\n(traits, migrations, audit chain, contract suite)"]
    SBX["orcinus-sandbox\n(SandboxDriver, protocol, egress, telemetry)"]
  end

  subgraph Impls["Edition Trait Implementations"]
    PG["orcinus-store-pg\n(TLS 1.3 + FORCE RLS)"]
    SQL["orcinus-store-sqlite\n(SQLCipher + Argon2id/Keychain)"]
  end

  SH --> PG
  WK --> PG
  SL --> SQL
  PG --> STORE
  SQL --> STORE
  STORE --> CORE
  SBX --> CORE
  SDH --> SBX
```

## Dual-Store & Audit Hash Chain

- **Hosted (`orcinus-store-pg`)**: `PgStore` enforces `sslmode=verify-full` + a TLS 1.3-only `rustls` handshake preflight and `pg_stat_ssl` session check. Every transaction runs `SELECT set_config('app.org_id', $1, true)` as `orcinus_app` (`NOBYPASSRLS`) against tables with `ENABLE` + `FORCE ROW LEVEL SECURITY`.
- **Local (`orcinus-store-sqlite`)**: `SqliteStore` resolves a 256-bit key from OS keychain or Argon2id (`m=65536`, `t=3`, `p=4`), enforces `PRAGMA cipher_page_size=4096` and WAL mode, probes `sqlite_master` immediately to return `StoreError::WrongKey`, and binds `LOCAL_ORG_ID`.
- **Audit Chain (`orcinus-store::audit`)**: `payload_hmac` uses a per-subject/org audit salt (`HMAC-SHA256(salt, canonical_cbor)`), while `row_hash` uses a per-org `chain_key` wrapped with XChaCha20-Poly1305 in `org_audit_keys`. Trigger enforcement (`audit_no_update`, `audit_no_delete`, `audit_no_truncate`) prevents mutation; shredding a subject salt preserves chain linkage verification.

## Outbound-Only Sandbox Channel & Egress

```mermaid
sequenceDiagram
  participant Host as Host (sandboxd-host / ContainerDriver)
  participant Proxy as EgressProxy (Host)
  participant Guest as sandboxd (orcinus-guest)

  Host->>Host: Bind private chan.sock (0600) + start EgressProxy
  Host->>Guest: Start rootless container (cap-drop ALL, RO rootfs, netns none/proxy)
  Guest->>Host: Connect outward on chan.sock
  Guest->>Host: Hello(proto_version, sandbox_id, nonce, HMAC)
  Host->>Guest: HelloAck
  Host->>Guest: Exec / PutFile / GetFile / Screenshot / Health
  Guest-->>Host: Telemetry spans (scrubbed, allow-listed, rate-limited at host)
  Guest->>Proxy: HTTP CONNECT / HTTP proxy
  Proxy->>Proxy: Resolve DNS + verify IP not private/loopback/metadata + re-check at connect()
```

## AWS `eu-central-1` Foundation (`infra/terraform`)

- Isolated `dev`, `staging`, and `prod` environment stacks with distinct AWS account IDs, S3+DynamoDB state backends, VPC CIDRs, and `eu-central-1` SCP region lock.
- Modules: `kms` (per-service CMKs with rotation), `vpc` (3 AZs, segregated `edge`/`app`/`data`/`sandbox` tiers, VPC endpoints), `rds` (Postgres 16 encrypted, 35-day PITR, TLS parameters, private data subnets), `siem_worm` (`siem-logs` and `shredded-key-tombstones` Object Lock WORM buckets), and `iam_jit` (Identity Center `PT1H` JIT permission sets + CloudTrail).
- Threat model & runbooks: see [threat-model.md](threat-model.md) and [infra-runbook.md](infra-runbook.md).

## Final Constitution Check (T051)

| Principle | Verification against S0–S1 Code | Status |
| --- | --- | --- |
| I. Model never holds secrets | `ContainerDriver::validate_no_secret_env` rejects secret-like env keys; `sandboxd` receives only `ORCINUS_CHAN_SOCK`, `ORCINUS_SANDBOX_ID`, `ORCINUS_START_TOKEN_HEX`, `ORCINUS_WORKSPACE` | Pass |
| II. Untrusted = data; fail-closed | `decide_provider` blocks missing/ambiguous metadata and invalid waivers; `LocalSurfaceSettings` defaults risky surfaces to `false` | Pass |
| III. Hardware isolation | Non-root `65534:65534`, `CapDrop: ALL`, `no-new-privileges`, RO rootfs, outbound-only channel, egress proxy IP/rebinding deny; **Scoped exception (Owner: Chirag, Expiry: S5)**: `ContainerDriver` is dogfood-only until Firecracker/Kata microVM driver lands in S5 | Pass with exception |
| IV. Two editions behind traits | `scripts/check-no-edition-cfg.sh` enforces zero `edition-*` `cfg` in `crates/`; both `server-hosted` and `server-local` build independently and pass the shared `orcinus-store` contract suite | Pass |
| V. Zero trust / least privilege | Postgres `orcinus_app` (`NOBYPASSRLS`) + `FORCE ROW LEVEL SECURITY` verified by `store_security`; Terraform separates dev/staging/prod accounts and uses `PT1H` Identity Center JIT | Pass |
| VI. Encryption by default | `PgStore` enforces TLS 1.3 preflight + `pg_stat_ssl`; `SqliteStore` uses SQLCipher (`cipher_page_size=4096`) + Argon2id (`65536` KiB, `3`, `4`) / OS keychain; `org_audit_keys` wrapped with XChaCha20-Poly1305 | Pass |
| VII. Privacy & EU GDPR | `eu-central-1` pinning + SCP; `subject_keys` + `retention_policies` + `shredded-key-tombstones` WORM bucket; `TelemetryScrubber` strips PII/secrets | Pass |
| VIII. Auditable | Append-only triggers on `audit` (`UPDATE`/`DELETE`/`TRUNCATE` blocked); HMAC-SHA256 `row_hash` chain verifies 10k rows in <1s and survives subject-salt deletion | Pass |
| IX. Supply chain | `deny.toml`, `.github/workflows/{ci,release,terraform}.yml`, `gitleaks` clean (`0` leaks), `cargo clippy -- -D warnings` clean | Pass (remote CI/release gates await GitHub push) |

