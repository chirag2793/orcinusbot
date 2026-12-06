# Threat Model: Vault, Policy & Approvals (`003-vault-policy-approvals`)

**Scope**: Builds on [001 Threat Model](../threat-model.md) and [002 Threat Model](002-agent-core.md). Covers the envelope-encrypted credential vault (`orcinus-vault`), origin-bound secret fill channel (`orcinus-sandbox` / `orcinus-guest`), deny-first policy engine & signed approvals (`orcinus-approvals`), structural taint & PII tokenization (`orcinus-tools`), fail-closed ZDR routing & budgets (`orcinus-llm`), and GDPR Art. 17 erasure, WORM tombstones, reaper, and audit chain-key rotation (`orcinus-scheduler`, `orcinus-store`, `infra/terraform`).

## 1. Trust Boundaries & Data Flows

1. **Control Plane (`orcinus-vault`) ↔ KEK Backend (AWS KMS CMK / OS Keychain + Argon2id)**: Envelope encryption uses 256-bit DEKs (per-org and per-subject) wrapped by the edition's KEK (`SecretsBackend`). Plaintext DEKs and secrets exist only transiently inside `Zeroizing` buffers in the control plane and are never persisted or serialized.
2. **Control Plane Vault ↔ Sandbox Guest (`Message::FillSecret` over UDS/vsock)**: Models see only opaque handles (`secret://...`). Only after grant verification, origin matching (`R5`), policy evaluation, and approval (if required) does `Vault::release_for_fill` unwrap the secret for a single fill and transmit `FillSecret` over the authenticated host-guest channel. The guest re-verifies the active browser origin via CDP before typing, zeroizes the buffer on both sides, and returns `"filled"` to the model.
3. **Policy Engine & Approvals (`orcinus-approvals`, `orcinus-agent`) ↔ Human Approvers (`/v1/approvals`)**: Untrusted tool outputs apply structural taint to the run (`RunRecord.tainted`). Approvals bind a SHA-256 `request_hash` over `(run_id, step_no, tool, args_hash, origin, tainted)` and carry an Ed25519 signature (`decision_sig`). Suspended runs persist checkpoint state (`RunState::SuspendedApproval`) and hold zero worker slots.
4. **LLM Egress Boundary (`orcinus-tools` ↔ `orcinus-llm`)**: Before any non-local LLM call, PII/secret detectors replace sensitive spans with session-scoped tokens (`[EMAIL_1]`, `[IBAN_1]`, etc.) backed by an encrypted, ephemeral `token_maps` row (`expires_at = run end + 24h`). Re-hydration occurs strictly at policy-approved tool execution. `decide_provider` enforces `provider_zdr_policies` + signed waivers fail-closed before every request.
5. **Erasure & WORM Tombstone Boundary (`orcinus-vault` ↔ S3 Object Lock ↔ DB ↔ `orcinus-scheduler`)**: Subject erasure executes in crash-safe R2 order: (1) write idempotent WORM tombstone `subject/{key_id}` to S3 Object Lock (`s3:PutObject` only on app role), (2) delete wrapped DEK + audit salt in one DB transaction, (3) mark rows `tombstoned = true`, (4) async reaper hard-deletes/compacts rows, indexes, and expired media.

---

## 2. STRIDE Analysis

### 2.1 Credential Vault, DEK Hierarchy & Fill Channel (`orcinus-vault`, `orcinus-sandbox`, `orcinus-guest`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Redirect/homograph/subdomain spoof (`evil-example.com`, IDN punycode lookalike, `http://` downgrade) tricking `FillSecret` into typing credentials on an attacker page | Normalize via `idna` UTS-46 punycode, require exact `(scheme, registrable_host, port)` match against grant `origin_pattern`, and re-verify active CDP page origin inside `orcinus-guest` before fill | 10,000-variant origin fuzzer & property suite (`T012`, `SC-005`) |
| **Tampering** | Cross-tenant DEK swap, nonce reuse under XChaCha20-Poly1305, or tampering with `secrets.value_enc` | 192-bit random XNonce per encryption, AAD binding `(org_id, key_id, scope)`, strict `org_id` RLS, and `secrets.value_enc` never exposed by any store repo method outside vault `release_for_fill` | Crypto unit tests (`T001`), repo isolation tests (`T005`), `SC-001` |
| **Repudiation** | Unrecorded secret grant, revocation, or fill release | Append zero-PII audit events (`vault.secret.put`, `vault.grant.create`, `vault.grant.revoke`, `vault.fill.release`, `vault.fill.denied`) to `001` hash chain | Fill & grant audit tests (`T013`, `T014`) |
| **Information Disclosure** | Secret or DEK leakage via prompts, logs, traces, errors, notifications, `Debug` impls, or heap residue | `Zeroizing` + `ZeroizeOnDrop` on DEKs/secrets, `[REDACTED]` `Debug` impls, model receives handles / `"filled"` only, canary scans across all output sinks + `gitleaks` | Zeroize probe (`T001`), canary scans (`T015`, `T035`, `SC-001`) |
| **Denial of Service** | AWS KMS outage or local keychain lock causing silent fallback to plaintext or unbounded hang | Fail closed (`VaultError::BackendUnavailable`) on KMS/keychain errors or timeouts; never fall back to unencrypted storage | KMS outage & fault-injection tests (`T003`, `T032`) |
| **Elevation of Privilege** | Bot without grant or guest process extracting raw secrets for unrelated sites or arbitrary `Exec` | Per-bot, per-origin revocable `secret_grants`; `Message::FillSecret` delivered strictly for a single fill; `orcinus-guest` never persists or returns secret bytes | Grant enforcement & no-keys-in-guest checks (`T013`, `T014`) |

### 2.2 Policy Engine, Structural Taint & Signed Approvals (`orcinus-approvals`, `orcinus-tools`, `orcinus-agent`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Forged approval decision or substituting approved tool arguments after approval (`TOCTOU` substitution) | Bind approval to SHA-256 `request_hash` over canonical action request; verify Ed25519 `decision_sig` against registered approver/session public key | Signature & request-hash substitution tests (`T010`) |
| **Tampering** | Prompt injection in untrusted web/tool output clearing taint or triggering an `"always"` allow rule | Structural taint flag on `ToolOutput` propagates monotonically to `RunRecord.tainted`; `"always"` rules never match tainted runs unless explicitly `taint_safe = true` | Taint adversarial suite (`T009`, `SC-002`) |
| **Repudiation** | Approver or bot disputing policy outcome or approval decision | Append `policy.evaluate`, `approval.requested`, `approval.decided`, `approval.expired` to `001` audit chain (zero PII) | Approval audit tests (`T010`) |
| **Information Disclosure** | Policy error or misconfiguration leaking tool arguments or accidentally allowing unknown tool | Deny-first evaluation (`any deny wins`), unknown tool ⇒ `Deny`, evaluation error ⇒ `Deny`, dry-run executes zero side effects | Property tests (`T007`) |
| **Denial of Service** | Pending approvals pinning worker slots and exhausting worker capacity, or stale pending approvals never expiring | Checkpoint run as `RunState::SuspendedApproval` holding 0 worker slots; background sweeper marks expired approvals and fails closed; resume latency ≤ 2 s p95 | Suspend/resume latency & expiry tests (`T010`, `T011`, `SC-007`) |
| **Elevation of Privilege** | Credential-change tool auto-approved or tainted run executing outward write without approval | Default risk-class table marks `CredentialChange` as human-only (`Deny` autonomous execution) and outward writes/fills as `Ask` (mandatory approval when tainted) | Risk-class matrix & `SC-002` tests (`T008`, `T009`) |

### 2.3 PII Tokenization, ZDR Routing & Budgets (`orcinus-tools`, `orcinus-llm`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing / Bypass** | Non-local provider called without tokenization or bypassing `provider_zdr_policies` / revoked waiver | Tokenization runs inside egress pipeline before every non-local `LlmProvider` call; `decide_provider` checks live `provider_zdr_policies` + signed waiver before every call; revocation takes effect immediately | Tokenization egress & ZDR revocation tests (`T017`, `T018`) |
| **Tampering** | Tainted run attempting to re-hydrate PII tokens into an unapproved tool/egress sink, or concurrent runs bypassing budget caps | Re-hydration requires approved policy decision (tainted runs require explicit approval); budgets use atomic `UPDATE ... WHERE spent + reserved + x <= cap` | Tainted re-hydration (`T017`), 100-run budget contention (`T019`, `SC-006`) |
| **Repudiation** | Disputed spend figures or unattributed ZDR waiver usage | Label every usage figure (`provider_reported`/`computed`/`estimated`); audit waiver grants/revocations and budget cap events | Usage labelling (`T020`) & ZDR audit tests (`T018`) |
| **Information Disclosure** | Raw PII/secret canary escaping to non-local LLM payload, or stale `token_maps` persisting indefinitely | Detectors (email, phone, IBAN, Luhn card, API keys) tokenize pre-egress; `token_maps` encrypted under subject/session DEK with `expires_at = run end + 24h` reaped automatically | Golden detector corpus + fuzz + Gate E canary scan (`T016`, `T017`) |
| **Denial of Service** | Provider rate limit / spend cap causing silent infinite loop or uncontrolled spend | Enforce `on_cap` (`stop`/`ask`/`degrade`) and user-approved inter-call fallback chain; reserve-then-settle limits concurrent overshoot to ≤ 1 reservation | Fallback & concurrency tests (`T019`, `T020`, `SC-006`) |

### 2.4 GDPR Erasure, Tombstones, Reaper & Chain-Key Rotation (`orcinus-vault`, `orcinus-scheduler`, `orcinus-store`, `infra/terraform`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing / Replay** | Restoring a PITR/RDS snapshot resurrecting an erased subject's wrapped DEK | Tombstone written to S3 Object Lock (`COMPLIANCE` in staging/prod) **before** DB shredding; DR restore procedure replays all S3 tombstones to purge resurrected DEKs before opening traffic | Tombstone replay & PITR DR test (`T022`, `T025`, `SC-003`) |
| **Tampering** | App role deleting S3 tombstones or tampering with audit rows across chain-key rotation epochs | App IAM role granted `s3:PutObject` only (no `DeleteObject`/bypass) on tombstone bucket; audit rows record `chain_key_version`, preserving `prev_hash` linkage across epochs | Terraform/OPA checks (`T024`), multi-epoch chain property test (`T006`) |
| **Repudiation** | Disputed GDPR erasure completion or chain-key rotation | Emit zero-PII `erasure.tombstoned`, `erasure.shredded`, `erasure.completed`, and `audit.key_rotated` events; audit chain continues verifying across erased subjects and key epochs | Erasure + audit verification tests (`T006`, `T021`, `SC-003`) |
| **Information Disclosure** | Crash mid-erasure leaving readable DEK/audit salt, or expired media surviving past TTL | R2 step ordering ensures crash after step (1) is idempotently completed by replay; `dek_envelopes.wrapped_dek` zeroed and deleted; reaper purges rows, FTS/vector entries, S3 prefixes, and media exceeding `retention_policies` (default 7d) | Crash-at-each-step matrix (`T021`), reaper TTL tests (`T023`) |
| **Denial of Service** | Erasure latency scaling linearly with subject message/memory volume | Synchronous O(1) path writes tombstone + shreds 1 DEK/salt + sets `tombstoned` flags (< 1 s); heavy compaction runs asynchronously in idempotent reaper batches | Sync erasure benchmark (`T022`, `T031`, `SC-004`) |

---

## 3. Verification Mapping
- Cross-referenced from [specs/003-vault-policy-approvals/plan.md](../../specs/003-vault-policy-approvals/plan.md) §7 and tracked in [specs/003-vault-policy-approvals/tasks.md](../../specs/003-vault-policy-approvals/tasks.md).
- Satisfies `specs/003-vault-policy-approvals/checklists/security.md` items `CHK001`–`CHK008`.
