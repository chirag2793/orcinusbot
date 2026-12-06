# Threat Model: Agent Core (`002-agent-core`)

**Scope**: Builds on [001 Threat Model](../threat-model.md). Covers control-plane REST/WebSocket chat API, `ControlLease`, LLM provider layer + interim encrypted credential store, and guest CDP/PTY/live-view bridge.

## 1. Trust Boundaries & Data Flows

1. **Client Browser / SDK ↔ Control Plane REST & WebSocket (`/v1/*`, `/v1/ws`)**: TLS 1.3 ingress (`rustls`). Strict Origin validation + OIDC/session-token auth on upgrade; org context resolved strictly from verified session claims (never client headers) and pinned via `org_id` + PostgreSQL RLS (`FORCE ROW LEVEL SECURITY`).
2. **Worker (`worker`) ↔ ControlLease & Agent Loop (`control_leases`, `runs`, `run_steps`)**: Coordination boundary over transactional Postgres (`SKIP LOCKED` / partial unique index `UNIQUE(sandbox_id) WHERE released_at IS NULL`) or encrypted local SQLite.
3. **Control Plane (`orcinus-llm`) ↔ External LLM APIs & `provider_connections`**: Strictly control-plane egress over HTTPS/TLS 1.3 minimum (`rustls`) gated by `001` `decide_provider` residency/ZDR verification. Sandboxes hold zero provider credentials (`FR-014`).
4. **Control Plane ↔ Sandbox Guest (`orcinus-sandbox` ↔ `orcinus-guest` CDP / PTY / Stream Proxy)**: Outbound-only guest channel (Unix domain socket `0600` / vsock CID 2). Guest opens no public network ports; raw CDP speaks only to local headless Chromium inside the guest, exposed solely via host-mediated AX snapshot refs and lease-gated input injection.

---

## 2. STRIDE Analysis

### 2.1 WebSocket & REST Chat API (`/v1/*`, `/v1/ws`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Cross-site WebSocket hijacking (`CSWSH`) or forged `org_id`/`subject_id` in message frames | Enforce Origin allowlist + bearer/session auth on WS handshake; derive `org_id` & `subject_id` server-side from verified principal; enforce RLS per org | `tests/security/` WS auth & origin suite (Phase D T016) |
| **Tampering** | Crafted `subscribe{last_seq}` or malformed WS frames mutating another session or skipping trace redaction | Authorize session ownership under org scope before replay; schema-validate frames with bounded size; server writes immutable redacted tool-call traces | Fuzz WS frames (T018/T071); trace redaction test (T019) |
| **Repudiation** | Denying run start, cancellation, or tool-call sequence | Persist `runs`, `run_steps`, and audit hash-chain entries (`001`) with `actor_uuid` and monotonic `event_seq` | Contract tests (T007, T016) |
| **Information Disclosure** | Replay stream leaking secrets via tool arguments/errors, or reading another tenant's `last_seq` | Apply secret scrubbing before persisting/broadcasting `tool_call`/`tool_result` trace deltas; filter replay queries by verified `org_id` & `session_id` | Trace redaction & leak canary tests (T019, T077) |
| **Denial of Service** | Slow consumer stalling WS broadcast hub, unbounded replay catch-up, or frame bomb | Per-connection bounded send channel with lag/disconnect semantics; max frame payload cap; paginated replay limits | WS backpressure & fuzz suite (T018, T071) |
| **Elevation of Privilege** | Sending WS `input` control frames without holding `ControlLease` | Reject WS `input` frames unless caller subject currently holds an unexpired active `ControlLease` for that sandbox | Lease & WS auth tests (T016, T020–T023) |

### 2.2 ControlLease (`control_leases`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | User B sending release/heartbeat/input packets claiming User A's lease | Bind lease check to verified `holder_subject` and `lease_id` inside transaction; fail closed on mismatch | Lease state machine & concurrency tests (T020) |
| **Tampering** | Race condition creating two concurrent active leases or bypassed heartbeat expiry | Enforce partial unique index `UNIQUE(sandbox_id) WHERE released_at IS NULL` in both PG and SQLite; single atomic acquisition transaction | 100-contender exclusivity test & property interleaving test (T020) |
| **Repudiation** | Disputed pause/control handover between agent and human operator | Write zero-PII audit rows (`001` hash chain) for every `lease.acquired`, `lease.renewed`, `lease.released`, and `lease.expired` | Lease audit test (T021) |
| **Information Disclosure** | Lease state leakage across orgs | Enforce `org_id` + PostgreSQL `FORCE ROW LEVEL SECURITY` on `control_leases` | RLS isolation suite (T009) |
| **Denial of Service** | Abandoned lease permanently locking out sandbox | 10 s heartbeat interval with fail-closed 30 s TTL expiry (`expires_at <= now()`), allowing atomic expiry reclaim | Lease expiry tests with mock/controllable clock (T021, T026) |
| **Elevation of Privilege** | Agent executing tool side-effect while human holds lease, or terminal typing without lease | Agent loop checks active lease at step boundary and pre-tool dispatch (`paused_lease` state); PTY/stream input path requires valid held lease | Lease pause/resume & PTY auth integration tests (T021, T023) |

### 2.3 LLM Provider Layer & Interim Key Store (`orcinus-llm`, `provider_connections`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing / Rogue Endpoint** | SSRF or downgrade via custom `base_url` or MITM to unverified endpoint | Require HTTPS + TLS 1.3 minimum (`rustls`) for non-local providers; validate provider region/ZDR status via `001 decide_provider` before every call | `decide_provider` block/waiver tests (T006); failure injection (T074) |
| **Tampering** | Prompt/tool injection hidden in provider SSE stream or spoofed usage/limit headers | Typed SSE/JSON parsers with `cargo-fuzz` targets; tool outputs flagged `tainted = true` on `messages`/`runs` (ready for `003` policy engine); explicit `ProviderReported`/`Computed`/`Estimated` source labels on every figure | Parser fuzz targets (T004, T071); usage labelling tests (T005); taint tagging (T019) |
| **Repudiation** | Unaccounted LLM spend or unrecorded fallback provider switch | Record `provider`, `model`, `figure_kind`, `price_table_version`, and tokens in `usage_records`; audit provider selection; forbid mid-call silent fallback | Usage metering tests & fallback chain tests (T005, T006) |
| **Information Disclosure** | Provider API key leakage into sandbox env/fs, logs, `Debug` output, errors, or DB dumps | Encrypt `key_enc` using XChaCha20-Poly1305 under org/install KEK; wrap keys in `Zeroizing`/`SecretString` with redacted `Debug`; run `LlmProvider` strictly in control plane; never pass provider keys into sandbox specs | Canary leak tests (T010, T077); no-keys-in-sandbox scan (T029) |
| **Denial of Service** | Provider hang, rate limit exhaustion, or infinite retry loop | Request cancellation tokens wired cleanly; configurable retry/backoff policies; user-approved inter-call fallback chain; stream frame limits | Provider contract tests (T001–T003); stream drop failure injection (T030) |
| **Elevation of Privilege** | EU org routing PII to non-EU or `ByoKeyUnverified` provider without waiver | Invoke `001` `decide_provider` fail-closed before every request; block immediately when metadata missing or waiver invalid | Residency/ZDR enforcement tests (T006) |

### 2.4 CDP Bridge, Live View & Derived Credentials (`orcinus-sandbox`, `orcinus-guest`)
| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Untrusted webpage spoofing AX tree elements or replaying a stale/cross-tab element reference | Bind each ref to `(page_id, frame_id, backend_node_id, snapshot_version)`; re-resolve and validate version/frame on host/guest before every action; reject stale/foreign refs fail-closed | Stale/foreign ref corpus tests (T024, SC-006) |
| **Tampering** | Malicious web page crafting oversized or malformed CDP JSON payloads | Strictly typed CDP message structs with `cargo-fuzz` target covering `cdp` & `element_ref` parsing; cap snapshot node count/payload size | CDP & ref fuzz targets (T071) |
| **Repudiation** | Unattributed interactive terminal/browser input during human takeover | Require `ControlLease` and log operator takeover lifecycle + tool/action audit rows with initiator kind (`human` vs `bot`) | Lease/PTY audit tests (T021, T023) |
| **Information Disclosure** | Unauthenticated live-view frame snooping, view-only user typing into PTY/browser, or guest obtaining platform secrets | Authenticate live-view & terminal proxy connections over TLS 1.3; separate view-only permission from lease-gated input; issue strictly scoped, short-TTL `DerivedCredential`s (never LLM/KMS keys) | Stream proxy & terminal auth tests (T022, T023); derived cred tests (T027) |
| **Denial of Service** | Runaway tabs/Chromium processes or unbounded idle sandboxes exhausting host | Enforce configurable per-bot/per-host browser & tab caps, host admission limits, and layered idle-suspend timers (UI → tab → pause → hibernate) | Caps, admission, and fake-clock idle tests (T026) |
| **Elevation of Privilege** | Escape from headless browser/PTY inside guest to host or LAN | Preserve all `001` sandbox guarantees (non-root, `CapDrop::ALL`, RO rootfs, outbound-only UDS/vsock, `EgressProxy` SSRF filter, zero LLM keys in guest) | `001` hardening suite + no-keys scan (T029) |

---

## 3. Verification Mapping
- Cross-referenced from [specs/002-agent-core/plan.md](../../specs/002-agent-core/plan.md) and tracked by `T070` in [specs/002-agent-core/tasks.md](../../specs/002-agent-core/tasks.md).
- Satisfies `checklists/security.md` items `CHK001`–`CHK008`.
