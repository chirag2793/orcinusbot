# Research & Decisions: Core Platform Foundation

Format: Decision / Rationale / Alternatives. No open NEEDS CLARIFICATION items remain.

**R1 – Audit hash: chain key vs subject salt.**
Decision: two keyed hashes. `payload_hmac` uses the subject/org audit salt (destroyed on erasure so payloads can't be brute-forced). `row_hash` uses a per-org chain key (never shredded per subject) so linkage stays verifiable after erasure.
Rationale: design_draft only names one HMAC; using the subject salt for the chain would make erasure break verification (violating US3.3). Alternatives: unkeyed SHA-256 chain (brute-forceable payload hashes), mutable audit (rejected in design Alt. D).

**R2 – Per-org chain with `seq`.**
Decision: add `seq BIGINT` and `row_hash` columns to the audit DDL beyond the design's column list, with `UNIQUE(org_id, seq)`.
Rationale: needed for deterministic ordering, concurrent-append conflict detection and reorder detection. Alternatives: order by `created_at` (clock skew, ties).

**R3 – SQLCipher keying.**
Decision: derive a 32-byte key (OS keychain stored, or Argon2id from passphrase) and pass as raw hex key. Set `cipher_page_size=4096`; set `kdf_iter=256000` only for the passphrase-direct fallback (SQLCipher PBKDF2) so the setting is never silently inconsistent.
Rationale: Argon2id is the memory-hard KDF the spec requires; SQLCipher's internal PBKDF2 is bypassed for raw keys. Alternatives: let SQLCipher derive from passphrase (weaker KDF). Needs validation spike in S0 that `bundled-sqlcipher` builds on all 3 OSes.

**R4 – RLS mechanics.**
Decision: transaction-local `set_config('app.org_id', …, true)`, FORCE RLS, non-owner non-BYPASSRLS app role, missing context → no rows.
Rationale: survives pooled connections (no session leakage). Alternatives: schema-per-tenant (ops cost), app-side filtering only (rejected by FR-020).

**R5 – TLS 1.3 to RDS.**
Decision: `ssl_mode=verify-full` with RDS CA bundle, rustls restricted to TLS 1.3, server parameter `ssl_min_protocol_version=TLSv1.3`.
Rationale: both ends enforce. Check RDS Postgres 16 supports the parameter at implementation time; if not, client-side enforcement + SG isolation is the documented fallback.

**R6 – Channel transport for container driver.**
Decision: host-created Unix socket in a private bind mount; guest connects. VM drivers use vsock.
Rationale: satisfies "guest has no listener, host doesn't expose on LAN". Alternatives: TCP over veth (rejected: network-reachable), gRPC (extra deps; CBOR framing is sufficient).

**R7 – Egress enforcement.**
Decision: default-drop netns + host-side proxy that does its own DNS and checks the final connect IP.
Rationale: defeats DNS rebinding and metadata access. Alternative: iptables allow lists by hostname (unreliable).

**R8 – Telemetry scrubbing location.**
Decision: validate/scrub at host `sbm` boundary only; guest telemetry is untrusted. Schema allow-list of attribute keys, max size 8 KiB/span, token-bucket rate limit per sandbox.

**R9 – Terraform account isolation.**
Decision: one AWS account per env, separate state backends, SCP region lock. Alternative: workspaces in one account (rejected, violates env isolation).

**R10 – Object Lock mode.**
Decision: COMPLIANCE mode for siem and tombstone buckets in staging/prod; GOVERNANCE in dev to allow teardown.

**R11 – CI signed-commit enforcement.**
Decision: branch protection "require signed commits" plus a CI job verifying `git verify-commit` for PR commits. Requires a git repository and GitHub remote (the workspace is currently not a git repo — prerequisite task).

**R12 – Rust toolchain/edition.**
Decision: pin stable via `rust-toolchain.toml`; confirm exact version at scaffolding time rather than hard-coding here.

**R13 – S0 Spike: `bundled-sqlcipher` build (T010).**
Finding (2026-12-06, Linux x86_64): `sqlx v0.8.6` (`sqlite` feature) resolves `libsqlite3-sys v0.30.1`. Adding `libsqlite3-sys = { version = "0.30", features = ["bundled-sqlcipher-vendored-openssl"] }` in `orcinus-store-sqlite` compiles cleanly alongside `sqlx` using `perl`/`make`/`gcc` (tested via `cargo build -p server-local`). macOS and Windows builds are wired into `.github/workflows/ci.yml` (`portable-matrix`) for CI validation. Tauri + axum compile compatibility is deferred to S4 per scope.
