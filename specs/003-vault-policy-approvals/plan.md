# Implementation Plan: Vault, Policy & Approvals

**Branch**: `003-vault-policy-approvals` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 001, 002
**Note**: research, contracts, quickstart, test strategy are §3–§6.

## Summary
Deliver the trust core: envelope-encrypted vault with per-org/per-subject DEKs, handle-only secret use with origin-bound fill, a deny-first policy engine, approvals with suspended runs, structural taint, reversible PII tokenization, fail-closed ZDR routing, budgets, and GDPR Art. 17 erasure with tombstones and reaper.

## Technical Context
**Deps**: `chacha20poly1305`, `argon2`, `keyring`, `zeroize`, `secrecy`, `aws-sdk-kms`, `aws-sdk-s3`, `ed25519-dalek`, `hmac`/`sha2`, `regex` (+ `aho-corasick`) for detectors, `ciborium`. **Storage**: tables in data-model.md; S3 tombstone bucket from 001 infra. **Perf**: approval resolution → run resume ≤ 2 s p95; sync erasure < 1 s.

## Constitution Check (I–X)
I Pass (core). II Pass (taint, fail-closed). III Pass (fill only into sandboxd; sandbox hosts hold no keys). IV Pass (`SecretsBackend` trait: KMS vs keychain). V Pass. VI Pass (XChaCha20-Poly1305, KMS, zeroize). VII Pass (erasure, residency). VIII Pass (all decisions audited). IX Pass. X Pass. **Exception**: none.

## Project Structure
```text
crates/orcinus-vault/      # backend.rs (SecretsBackend), dek.rs, envelope.rs, grants.rs, fill.rs, erasure.rs, tombstone.rs
crates/orcinus-approvals/  # policy/{rules,eval,dryrun}.rs, queue.rs, decision.rs (signed), expiry.rs
crates/orcinus-tools/      # taint.rs, tokenize.rs (detectors, token map), redact.rs, rehydrate.rs
crates/orcinus-scheduler/  # reaper.rs (compaction, TTL purge)
crates/orcinus-llm/        # budget.rs (reserve/settle), fallback.rs
crates/orcinus-store/      # migration 003 (pg+sqlite)
infra/terraform/modules/   # kms (+ erasure role), siem_worm (tombstone put-only policy), iam (restore role)
```

## 3. Research Decisions
- **R1 Key hierarchy**: KEK (KMS CMK / OS keychain) wraps org DEKs and subject DEKs; DEK ids are `key_id`; per-subject DEK also wraps the audit salt (001 `subject_keys.audit_salt_enc`). Local edition: KEK from keychain, Argon2id passphrase fallback; "KMS DEK destroy" = delete wrapped DEK row + tombstone locally.
- **R2 Erasure order (crash-safe)**: (1) write tombstone to S3 Object Lock (put-only; idempotent key `subject/{key_id}`) → (2) delete wrapped DEK + audit salt rows in one DB tx → (3) mark rows tombstoned → (4) reaper hard-deletes. Crash after (1) is safe (replay completes 2–4). DR restore replays tombstones: any resurrected DEK row whose `key_id` is in the bucket is deleted before traffic opens.
- **R3 Chain-key rotation [proposed resolution of NEEDS CLARIFICATION]**: audit rows gain `chain_key_version`; new key row per rotation (annual or on compromise); the previous row's `row_hash` stays under the old key, new epoch's first row carries `prev_hash` as usual; verifier loads keys per version. Old keys retained (wrapped) for verification only. Needs owner confirmation.
- **R4 Fill protocol**: tool layer → policy (origin, taint, grant) → approval → vault `release_for_fill(handle, origin, nonce)` returns value into a `Secret` wrapper sent over the sandboxd channel as a single `FillSecret` message bound to the page's current origin, verified in guest by CDP before typing; value zeroized both sides; model gets `"filled"`.
- **R5 Origin binding**: compare registrable domain + scheme + port against grant; reject IDN homographs by normalising to punycode and requiring exact match; redirects re-checked at fill time.
- **R6 Tokenization**: detector set (email, phone, IBAN, card via Luhn, API-key patterns, names via optional local NER later); per-run token map stored encrypted with the run's subject key, TTL = run end + 24 h; deterministic within a session only.
- **R7 Policy engine**: rule = (tool glob, risk class, bot selector, origin matcher, taint condition) → allow/ask/deny; evaluation: any deny wins; no matching allow ⇒ ask for risky classes, deny for unknown tools; errors ⇒ deny; dry-run returns decisions without effects.
- **R8 Budgets**: reserve estimated max cost atomically (`UPDATE … WHERE spent+reserved+x <= cap`) before each call, settle with actuals; at most one in-flight reservation overshoot on settle.
- **R9 Approvals**: decision is signed by the approver's session key (hosted) or local owner key; stored with request hash to prevent substitution; "always" rules are policy rules with scope and expiry and never apply to tainted runs unless `taint_safe`.

## 4. Contracts (summary)
`SecretsBackend{wrap_dek, unwrap_dek, destroy_key}`; `Vault{put, grant, revoke, release_for_fill}`; `Policy::evaluate(ctx)->Decision`; `Approvals{request, decide, expire, list}`; `Tokenizer{tokenize(session,text), rehydrate(session,text,ctx)}`; `Erasure{erase_subject(subject)->Receipt}`; REST `/v1/approvals`, `/v1/secrets` (handles only), `/v1/budgets`, `/v1/usage/limits`, `/v1/erasure`.

## 5. Quickstart
`cargo test -p orcinus-vault -p orcinus-approvals`; local run `server-local` with keychain; create handle, grant to bot, run fill test site; run `cargo test --test gdpr` for erasure and tombstone replay (needs localstack S3 with Object Lock).

## 6. Test Strategy (delta)
Property: policy evaluation (deny wins, error⇒deny), tokenization round-trip, budget concurrency. Fuzz: origin matcher (10,000 variants), detectors. Canary: secret and PII canaries across prompts/logs/traces/notifications. Failure injection: KMS outage (fail closed), crash at each erasure step, reaper crash mid-batch. DR drill: restore + tombstone replay on staging. Differential: SQLite vs Postgres erasure.

## Complexity Tracking
None.

## 7. Threat Model & Residual Risk Register

- **Threat Model**: See [docs/threat-models/003-vault-policy-approvals.md](../../docs/threat-models/003-vault-policy-approvals.md) (STRIDE across credential vault & fill channel, policy & signed approvals, PII tokenization & ZDR routing, budgets, and GDPR Art. 17 erasure / tombstones / chain-key rotation).

| Risk ID | Area | Residual Risk | Mitigation Until Remediation | Owner | Review Date |
| --- | --- | --- | --- | --- | --- |
| `RR-003-01` | Chain-key rotation (`R3` / `FR-015`) | `chain_key_version` multi-epoch verification and annual default cadence implemented in `orcinus-store`, pending formal owner sign-off (`T027` / `CHK009`) | Enforce `chain_key_version` monotonic rotation, retain wrapped historical keys for verification only, and verify uninterrupted `prev_hash` linkage across epochs | `@chirag2793` | `2027-01-15` |
| `RR-003-02` | KMS / S3 Object Lock staging DR (`T025`) | Local/CI tests validate against in-process mock / testcontainers AWS endpoints when live AWS staging credentials are absent | Run identical `aws-sdk-kms` / `aws-sdk-s3` protocol calls with Object Lock & fail-closed outage tests; schedule live staging DR drill (`T025`, `T033`) before production GA | `@chirag2793` | `2027-02-01` |
| `RR-003-03` | PII detector recall (`R6`) | Regex + Luhn + pattern detectors may miss free-form person/organization names without local NER | Optional local NER deferred to later milestone; tokenize structured PII/secrets pre-egress, fuzz detectors continuously (`T029`), and require explicit ZDR waivers (`FR-009`) | `@chirag2793` | `2027-02-15` |
| `RR-003-04` | Hardware TEE / Nitro Enclaves | Hosted vault unwraps DEKs in control-plane memory (`Zeroizing`) rather than hardware enclave until v0.2 | Strict `Zeroizing` / `ZeroizeOnDrop`, redacted `Debug`, KMS IAM separation, and external cryptography review (`Deferred track`) | `@chirag2793` | `2027-03-15` |
| `RR-003-05` | Multi-channel approval notifications | `003` delivers in-app REST/WS approval queue; push/Slack/email channels land in `005`/`012` | Signed Ed25519 decisions, request-hash binding, and bounded expiry sweeper active from day one | `@chirag2793` | `2027-02-15` |
