---
description: "Dependency-ordered tasks for Core Platform Foundation (S0–S1)"
---

# Tasks: Core Platform Foundation (S0–S1)

**Input**: `/specs/001-core-platform-foundation/` — plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: Included (spec SC-001–SC-011 and constitution require them). Within each story, write tests first and see them fail.

**Format**: `[ID] [P?] [Story] Description` — **[P]** = parallel (different files, no unmet dependency). Paths are repo-root relative.

**Story map**: US1 workspace/supply chain · US2 dual-store · US3 audit chain · US4 sandbox channel · US5 policy/ZDR traits · US6 AWS foundation.

## Phase 0: Prerequisites (blocks signed-commit CI)

- [ ] T001 Initialise git repository at repo root, add GitHub remote, enable branch protection with "require signed commits" and required status checks (research R11) *(local `git init -b 001-core-platform-foundation` completed; GitHub remote/branch protection skipped per user)*
- [X] T002 [P] Create `.gitignore` (target/, *.tfstate, .terraform/, secrets patterns) and `SECURITY.md` (disclosure contact placeholder)

---

## Phase 1: S0-a — Workspace & CI (US1)

**Goal**: both editions build; gates run on every PR.

- [X] T003 [US1] Create `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, and root `Cargo.toml` (`[workspace]` resolver 3, shared `[workspace.dependencies]`, `[workspace.lints]` with `unsafe_code = "forbid"` except where overridden)
- [X] T004 [P] [US1] Scaffold empty-compiling crates: `crates/orcinus-core`, `orcinus-store`, `orcinus-store-pg`, `orcinus-store-sqlite`, `orcinus-sandbox`, `orcinus-guest`
- [X] T005 [P] [US1] Scaffold binaries `bins/server-hosted`, `bins/server-local`, `bins/worker`, `bins/sandboxd-host` with `edition-hosted` / `edition-local` features and `compile_error!` when both enabled (`server-*`)
- [X] T006 [P] [US1] `deny.toml` (advisories deny, licence allow-list, banned duplicates, sources = crates.io only)
- [X] T007 [P] [US1] `scripts/check-no-edition-cfg.sh` (fails if `cfg(feature = "edition-` appears under `crates/`) and `scripts/build-editions.sh`
- [ ] T008 [US1] `.github/workflows/ci.yml`: ephemeral runners; matrix Linux/macOS/Windows for portable crates; jobs: fmt, `cargo clippy -- -D warnings`, build hosted, build local, `cargo test --workspace`, `cargo deny check`, `cargo audit`, semgrep, gitleaks, edition-cfg lint, signed-commit verification, Trivy fs scan *(workflow authored; remote PR execution pending push)*
- [X] T009 [P] [US1] Test: `tests/security/edition_features.rs` — building with both edition features fails (compile-fail test via `trybuild`)
- [ ] T010 [P] [US1] Spike (timeboxed, record in research.md): `bundled-sqlcipher` builds on Linux/macOS/Windows in CI; Tauri+axum compile compatibility deferred (S4) *(Linux build verified & recorded in research.md R13; macOS/Windows pending CI)*

**Gate S0-a**: `cargo check --workspace` passes; CI green on a trivial PR on 3 OSes; seeded advisory (`cargo-deny` fixture branch) fails CI; edition-cfg lint passes. *(SC-001, SC-002)*

---

## Phase 2: S0-b — Release provenance (US1)

- [X] T011 [US1] `.github/workflows/release.yml`: depends on CI success; builds artifacts; `actions/attest-build-provenance`; SBOMs via `cargo-sbom` (CycloneDX) and Syft (SPDX); publish step guarded by `needs:` all gates
- [X] T012 [P] [US1] Document signing key handling placeholder in `docs/release-signing.md` (cosign/keyless; real installer signing is S4)
- [ ] T013 [US1] Dry-run release on a test tag; verify attestation with `gh attestation verify` and SBOM presence; run with seeded CVE and confirm no artifact published *(pending GitHub remote push)*

**Gate S0-b**: dry-run produces attestation + both SBOMs; failed-gate run publishes nothing. *(SC-003)*

---

## Phase 3: S0-c — AWS eu-central-1 foundation (US6)

**Goal**: three isolated environments validate cleanly. No `apply` to prod in this feature.

- [X] T014 [P] [US6] `infra/terraform/modules/kms` (CMKs: rds, s3, logs, app-kek; rotation on; key policies per service/role)
- [X] T015 [P] [US6] `infra/terraform/modules/vpc` (3 AZ; tiers edge/app/data/sandbox; SG-to-SG rules; no internet route for data tier; VPC endpoints S3/KMS/STS/Logs)
- [X] T016 [P] [US6] `infra/terraform/modules/siem_worm` (buckets `siem-logs`, `shredded-key-tombstones`; Object Lock at creation, COMPLIANCE in staging/prod and GOVERNANCE in dev; SSE-KMS; versioning; public access blocked; TLS-only and KMS-only policies)
- [X] T017 [US6] `infra/terraform/modules/rds` (Postgres 16; encrypted; PITR 35 d; Multi-AZ in prod; `rds.force_ssl=1`, `ssl_min_protocol_version=TLSv1.3` — verify support, else document client-side-only fallback; private subnets; deletion protection) — depends on T014, T015
- [X] T018 [P] [US6] `infra/terraform/modules/iam_jit` (Identity Center permission sets ≤1 h, no IAM users, org CloudTrail → siem bucket)
- [X] T019 [US6] `infra/terraform/envs/{dev,staging,prod}/{backend,providers,main,variables,outputs}.tf` — per-account backend and `assume_role`; SCP region-lock policy file — depends on T014–T018
- [X] T020 [P] [US6] CI job `terraform.yml`: `fmt -check`, `validate`, `tflint`, `checkov` (fail on high) for all envs
- [X] T021 [P] [US6] Test: `tests/infra/check_isolation.sh` — asserts no shared account IDs, backends, or KMS ARNs across env directories; asserts Object Lock and `storage_encrypted` in rendered plan JSON

**Gate S0-c**: `terraform validate` + tflint + checkov clean for dev/staging/prod; isolation script passes; `terraform plan` on dev succeeds in a sandbox account. *(SC-011)* **S0 exit** = Gates S0-a, S0-b, S0-c.

---

## Phase 4: S1-a — Core policy & residency types (US5)

- [X] T022 [P] [US5] Tests first: `crates/orcinus-core/tests/residency_matrix.rs` (full matrix from contracts/policy-traits.md), `policy_lock.rs`, proptest "no Allow when metadata None"
- [X] T023 [US5] `crates/orcinus-core/src/{lib,ids,error,config}.rs`: `OrgId`, `SubjectId`, `Edition` enum, errors
- [X] T024 [US5] `crates/orcinus-core/src/zdr.rs`, `residency.rs`: `Region`, `ZdrStatus`, `ProviderZdrMetadata`, `Waiver`, `Decision`, `decide_provider` — depends on T022 tests existing
- [X] T025 [US5] `crates/orcinus-core/src/policy.rs`: `EnterprisePolicyLock`, `Surface`, `may_enable`; local-PC / extension surfaces off by default

**Gate S1-a**: `cargo test -p orcinus-core` passes 100% of matrix and properties; no I/O dependencies in crate (`cargo tree` check). *(SC-010)*

---

## Phase 5: S1-b — Dual-store & audit chain (US2, US3)

**Depends on**: T023. Foundational for everything after.

- [X] T026 [P] [US2] Tests first: `crates/orcinus-store/src/contract/` — generic `run_all` suite per contracts/store-repository.md items 1–7
- [X] T027 [US2] `crates/orcinus-store/src/lib.rs`: traits `Store`, `OrgScope`, repos, `StoreError`; migration list and checksum logic with `SchemaTooNew`
- [X] T028 [P] [US2] `crates/orcinus-store/src/schema/pg/001_privacy_audit.sql` from data-model.md
- [X] T029 [P] [US2] `crates/orcinus-store/src/schema/sqlite/001_privacy_audit.sql` (type mappings + triggers)
- [X] T030 [US3] `crates/orcinus-store/src/audit.rs`: canonical CBOR payload, `payload_hmac`, `row_hash`, `verify` — unit tests with 10k-row chain and mutation cases (SC-007)
- [X] T031 [US2] `crates/orcinus-store-pg`: pool with `verify-full`, rustls TLS 1.3 only, `scope()` setting `app.org_id` per transaction, role bootstrap script `scripts/pg-bootstrap.sql` (owner vs `orcinus_app`, NOBYPASSRLS) — depends on T027, T028
- [X] T032 [US2] `crates/orcinus-store-sqlite`: SQLCipher keying (keychain → Argon2id fallback, m=65536 t=3 p=4), `cipher_page_size=4096`, WAL, wrong-key detection, single constant org — depends on T027, T029, T010
- [X] T033 [P] [US2] Tests: `tests/contract/{pg,sqlite}.rs` invoking `run_all`; pg via testcontainers
- [X] T034 [P] [US2] Tests: `tests/security/store_security.rs` — wrong key rejected; raw-file marker scan; pg without `app.org_id` returns 0 rows and rejects insert; app role has no BYPASSRLS and tables have FORCE RLS; TLS < 1.3 refused; two-tenant isolation on every table (SC-005, SC-006)
- [X] T035 [US3] Tests: concurrent append (N tasks) yields no forks on both stores; UPDATE/DELETE/TRUNCATE on `audit` rejected; destroying a subject salt leaves chain-link verification passing (US3.3)
- [X] T036 [US2] `bins/server-hosted` and `bins/server-local` main: construct store, run `migrate`, expose `/healthz` (skeleton)

**Gate S1-b**: `cargo test -p orcinus-store-pg -p orcinus-store-sqlite` and `cargo test --test contract --test security` pass; identical contract results on both stores (SC-004); chain verify of 10k rows < 5 s; clippy/semgrep clean. **Required before S1-c merges store-dependent code.**

---

## Phase 6: S1-c — Outbound-only sandbox channel (US4)

**Depends on**: T023 (types). Can run in parallel with Phase 5 after Gate S1-a.

- [X] T037 [P] [US4] Tests first (`tests/security/sandbox_*.rs`): listener scan, inbound-connect failure, egress deny matrix (each range in contracts/sandbox-channel.md), DNS rebinding fixture, forged/oversize telemetry dropped, exec round-trip, mid-Exec kill handling
- [X] T038 [US4] `crates/orcinus-sandbox/src/protocol.rs`: CBOR messages, length framing, version negotiation, HMAC `Hello`; fuzz target for frame decoder (`cargo-fuzz`)
- [X] T039 [US4] `crates/orcinus-sandbox/src/driver.rs`: `SandboxDriver` trait (create/start/stop/destroy/exec/put/get/screenshot/health), quota types
- [X] T040 [US4] `crates/orcinus-sandbox/src/container.rs`: `ContainerDriver` via `bollard` — rootless Podman/Docker, non-root, cap-drop ALL, no-new-privileges, seccomp, RO rootfs + per-bot volume, quotas, private channel dir, netns default-drop — depends on T038, T039
- [X] T041 [US4] `crates/orcinus-sandbox/src/egress.rs`: policy proxy, own DNS resolution + logging, deny-range check at resolve and connect, allowlists, rate limits — depends on T039
- [X] T042 [US4] `crates/orcinus-sandbox/src/telemetry.rs`: allow-list, size caps, token bucket, PII scrub, drop counters
- [X] T043 [US4] `crates/orcinus-guest`: `sandboxd` static binary (musl): connects outward, Hello/MAC, handlers for exec, file ops confined to workspace root, health, screenshot stub, telemetry emit — depends on T038
- [X] T044 [US4] `bins/sandboxd-host`: sbm listener on channel socket, proxy launcher, lifecycle wiring
- [X] T045 [P] [US4] Guest image build: minimal rootfs/OCI containing `sandboxd` (+ Xvfb/Chromium deferred stub for S1 exit) with image signing step in release workflow
- [X] T046 [US4] Test: `tests/integration/s1_exit.rs` scaffold — bot-style flow: start guest, open a page, return summary text stub; kill worker mid-run and resume (agent loop is minimal harness; full loop is later work) (SC-008)

**Gate S1-c**: all `tests/security/sandbox_*` pass (SC-009: 0 reachable listeners, 100% deny); fuzz target runs 5 min with no crash in CI; guest contains no key material (env/filesystem scan test).

---

## Phase 7: Polish & Cross-cutting

- [X] T047 [P] Add `tests/security/prompt_injection_ssrf.rs` placeholder suite wired into CI (populated in S2); SAST/DAST jobs green
- [X] T048 [P] Update `.specify/templates/plan-template.md` Constitution Check to list principles I–IX
- [X] T049 [P] Docs: `docs/architecture-s0-s1.md` (generated from plan.md diagrams), update README.md phase section to match final crate names
- [ ] T050 Run `quickstart.md` end-to-end on clean Linux, macOS, Windows (portable crates); fix drift *(Linux Rust/quickstart commands passed; macOS/Windows and missing local linters pending CI)*
- [X] T051 Final Constitution Check re-run against implemented code; record any exceptions with owner and expiry

---

## Phase 8: Verification, Hardening & Traceability (Constitution X, FR-031–033, SC-012)

- [X] T052 [P] Property tests for audit canonical CBOR, payload HMAC, and tamper/deletion detection in `crates/orcinus-store/tests/audit_props.rs`
- [X] T053 [P] Property tests for egress IP classifier & domain allowlist in `crates/orcinus-sandbox/tests/egress_props.rs`
- [X] T054 [P] Fuzz targets & seed corpora for `frame_decoder`, `path_confine`, `telemetry_ingest` (`crates/orcinus-sandbox/fuzz/`) and `region_parse` (`crates/orcinus-core/fuzz/`) *(PR/nightly execution via `.github/workflows/{ci,nightly}.yml` pending CI)*
- [X] T055 [P] Protocol round-trip & fuzz-safe framing tests in `crates/orcinus-sandbox/tests/protocol.rs`
- [X] T056 [P] Immutable v001 schema fixtures (`tests/fixtures/schema/v001_{pg,sqlite}.sql`) and forward-only migration contract tests in `tests/contract/migrations.rs`
- [X] T057 [P] 10k-row audit verification benchmark & mutation assertions (`crates/orcinus-store/src/audit.rs`, `crates/orcinus-store/tests/audit_props.rs`)
- [X] T058 [P] High-concurrency N-task audit append test across SQLite and Postgres in `tests/contract/audit_concurrency.rs`
- [X] T059 [P] Keying fault-injection tests (missing/corrupt salt, unavailable keychain, corrupt DB header, no plaintext fallback) in `tests/security/failure_injection.rs`
- [X] T060 [P] Sandbox hardening, admission rule, listener isolation, secret rejection, and channel fault tests in `tests/security/sandbox_{listeners,no_keys,hardening,faults}.rs`
- [ ] T061 [P] Nightly soak & TSan stress run in `.github/workflows/nightly.yml` *(workflow configured; 3 clean nights pending CI)*
- [ ] T062 [P] Cross-OS SQLCipher & keychain verification on macOS/Windows (`portable-matrix` in `.github/workflows/ci.yml`) *(pending CI)*
- [ ] T063 [P] Cross-OS workspace quickstart verification (`ci.yml`) *(pending CI)*
- [X] T064 [P] OPA/Conftest policies in `policy/{network,rds,s3_worm,isolation}.rego` wired into `.github/workflows/terraform.yml`
- [ ] T065 [P] Live-infra Terratest suite in dedicated dev sandbox AWS account *(pending AWS sandbox account)*
- [X] T066 [P] Supply-chain gate & release attestation policy tests in `tests/supplychain/{gates,attestation}.rs`
- [X] T067 [P] Canary secret/PII log-leak & error-leak test in `tests/security/log_leaks.rs`
- [X] T068 [P] Redacted `Debug` & `Zeroizing` hygiene probe in `tests/security/zeroize_probe.rs`
- [X] T069 [P] FR/SC traceability gate script `scripts/check-traceability.sh` wired into `.github/workflows/ci.yml` and `Makefile`
- [X] T070 [P] Line coverage (`cargo-llvm-cov` >= 85% / >= 95% security) and mutation (`cargo-mutants` >= 80%) gates *(verified locally across workspace + security crates + core/audit/egress mutants; scheduled nightly execution configured in `.github/workflows/nightly.yml`)*
- [X] T071 [P] Open checklist follow-ups documented & enforced: `docs/threat-model.md`, `docs/infra-runbook.md`, `check_driver_admission`, `.config/nextest.toml`, `.github/workflows/nightly.yml`

---

## Phase 9: Deferred Test Tracks (S2–S8, outside S1 exit)

- [ ] T072–T083 Deferred tracks (adversarial prompt injection/SSRF LLM loop in S2, GDPR crypto-shredding & DR restore drills in S2/S5, DAST, signed installers, mobile farm, firecracker/Kata external pentest in S5, chaos days) — stubbed via `tests/security/prompt_injection_ssrf.rs` and tracked in `test-strategy.md`.

**Gate S1 exit**: all prior gates green; Quickstart passes; spec acceptance scenarios US1–US6 each demonstrated; checklist `checklists/requirements.md` updated.

---

## Dependencies & Execution Order

```text
Phase 0 → Phase 1 (S0-a) → Phase 2 (S0-b)
                         ↘ Phase 3 (S0-c)        [parallel with Phase 2]
Phase 1 → Phase 4 (S1-a, needs T003–T005)
Phase 4 → Phase 5 (S1-b)  ┐ parallel after Gate S1-a
Phase 4 → Phase 6 (S1-c)  ┘
Phases 2,3,5,6 → Phase 7
```

- Inside Phase 3: T014/T015/T016/T018 parallel → T017 → T019 → T020/T021.
- Inside Phase 5: T026–T029 parallel → T027 before T031/T032 → T033–T035 → T036.
- Inside Phase 6: T037 first; T038, T039 → T040/T041 parallel → T043 → T044 → T046.
- S1-b store is not required by S1-c except T046's resume scenario (needs T036).

## Parallel Example

After Gate S1-a: engineer A takes T026–T036 (store); engineer B takes T037–T045 (sandbox); engineer C takes T014–T021 (infra) if S0-c not finished.

## Implementation Strategy

1. **MVP slice**: Phases 0, 1, 4, then T026–T033 (stores pass contract) — demonstrates US1, US2, US5.
2. Add US3 audit chain, then US4 sandbox channel.
3. US6 infra can trail but must finish before hosted dogfood (end of S3).
4. Do not start S2 (vault/tokenization) until Gate S1-b passes — they depend on the schema.

## Notes

- Commit after each task or logical group; commits must be signed.
- Any spec/plan drift discovered during implementation is fixed in the docs in the same PR.
- Gate failure blocks merge; do not weaken a gate to hold a date (constitution, Delivery Workflow).
