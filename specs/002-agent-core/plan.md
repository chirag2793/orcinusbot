# Implementation Plan: Agent Core

**Branch**: `002-agent-core` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 001
**Note**: research, contracts, quickstart and test strategy are sections of this file (§3–§6) to keep the set compact.

## Summary
Add the durable agent loop on top of 001: bots, sessions, checkpointed runs, a provider-agnostic LLM layer (API keys only), chat over REST/WebSocket, live view with an exclusive ControlLease, accessibility-ref browsing, terminal view, idle/cap management, and the S1 exit scenario.

## Technical Context
**Language**: Rust (001 toolchain). **New deps**: `reqwest` (rustls, TLS 1.3 only), `eventsource-stream`, `axum` WS, `tokio-tungstenite`, `chromiumoxide` or raw CDP over `tokio-tungstenite` (decision R5), `portable-pty` (guest), `webrtc` deferred to 012.
**Storage**: existing stores + tables in data-model.md. **Testing**: 001 strategy + chaos harness for worker kill.
**Perf**: first-token relay overhead ≤ 500 ms p95 (SC-005); checkpoint write ≤ 20 ms p95.

## Constitution Check (I–X)
| Principle | Status | Note |
| --- | --- | --- |
| I | Pass | LLM calls only in control plane; keys never to guest (FR-014); minimal key store until 003 vault |
| II | Pass | Tool output tagged untrusted now (FR-015); enforcement 003 |
| III | Pass | Container driver, dogfood only |
| IV | Pass | Store traits extended; contract suite grows |
| V | Pass | Leases and sessions org-scoped under RLS |
| VI | Pass | TLS 1.3 to providers; keys encrypted at rest in interim store |
| VII | Pass | Messages subject-keyed; provider routing via 001 `decide_provider` |
| VIII | Pass | Lease grants/releases, run starts, provider selection audited |
| IX | Pass | New deps through deny/audit gates |
| X | Pass | Chaos, fuzz and property tests planned |

## Project Structure
```text
crates/uggla-llm/        # LlmProvider trait, adapters/{anthropic,openai,gemini,deepseek,openai_compat}.rs, pricing.rs, usage.rs, fake.rs
crates/uggla-agent/      # loop.rs, checkpoint.rs, context.rs, lease.rs, scheduler_hooks.rs
crates/uggla-store/      # + repos: bots, sessions, messages, runs, steps, usage, leases (+ pg/sqlite migrations 002)
crates/uggla-sandbox/    # + cdp.rs (snapshot/refs), term.rs, stream.rs (live view proxy)
crates/uggla-guest/      # + cdp bridge, pty handler
bins/server-*/             # api/{bots,sessions,messages,runs,ws,lease,usage}.rs
bins/worker/               # run claimer
tests/{contract,integration,security,chaos}/
```

## 3. Research Decisions
- **R1 Checkpoint model**: a run is a sequence of steps; each step writes `intent` (step id, kind, idempotency key) **before** executing and `result` after, in one transaction with the next-step pointer. On resume: step with intent but no result → if tool is flagged `idempotent` retry with same key; else mark run `needs_attention` and ask the human (spec US2.2).
- **R2 Lease exclusivity**: single row per sandbox in `control_leases` with `UNIQUE(sandbox_id) WHERE released_at IS NULL` (partial unique index; SQLite supports partial indexes). Acquire = insert; renew heartbeat every 10 s; expiry 30 s; grants audited. Agent loop checks lease at each step boundary and on tool dispatch.
- **R3 Streaming**: provider SSE → normalized `Delta` events → persisted in batches → fan-out via WS with monotonic `event_seq`; reconnect with `last_seq` replays from DB.
- **R4 Providers**: one trait; adapters translate tool schemas and usage. Provider-reported = rate-limit headers/usage fields; computed = token counts from responses; estimated = price table × counts. No mid-call fallback; chain applied between calls.
- **R5 CDP**: speak raw CDP via guest bridge (no Playwright in guest) to keep the guest image small; AX tree via `Accessibility.getFullAXTree`; refs = `(frame_id, backend_node_id, snapshot_version)`; any action re-resolves and rejects if version/frame changed.
- **R6 Default model and vision [DECIDED 2026-12-10, owner]**: as built — no hard-coded default; the default is `UGGLA_LLM_MODEL` if set, otherwise the first model the configured provider lists (`GET /v1/models`); each bot stores its own model. Vision stays off (`supports_vision: false` on every adapter). Original proposal — no hard-coded default; org admin picks per provider; ship a recommended-list config file (data, not code). Vision off by default; screenshots usable when the selected model advertises image input; AX tree remains the primary page representation. Needs owner confirmation (README Q2).
- **R7 Interim key store**: provider keys encrypted with a per-install/org key (OS keychain or KMS) in a `provider_connections` table; migrated to the 003 vault later; never logged (FR-031 of 001).
- **R8 Idle suspend**: layered timers (UI idle → tab idle → sandbox pause → hibernate) from config; admission control counts browsers per host.

## 4. Contracts (summary)
- REST: `POST/GET/PATCH/DELETE /v1/bots`, `POST /v1/bots/{id}/sessions`, `POST /v1/sessions/{id}/messages` (returns run id), `GET /v1/runs/{id}`, `POST /v1/runs/{id}/cancel`, `POST /v1/sandboxes/{id}/lease` (acquire), `DELETE …/lease` (release), `GET /v1/usage`.
- WS `/v1/ws`: client→server `subscribe{session,last_seq}`, `message`, `cancel`, `lease.*`, `input` (needs lease); server→client `delta`, `tool_call`, `tool_result`, `run_state`, `lease_state`, `usage`.
- Provider trait: `stream(req) -> Stream<Delta>`, `capabilities()`, `usage_of(response)`, `limits_of(headers) -> Vec<LabelledFigure>`.
- OpenAPI generated from axum handlers; breaking changes bump `/v2`.

## 5. Quickstart
`cargo run -p server-local` → create bot via REST → run fake-provider flow → switch to a local OpenAI-compatible endpoint → run S1 exit test `cargo test --test s1_exit -- --ignored` (needs Docker).

## 6. Test Strategy (delta to 001)
Unit: delta normalizer, price math, lease state machine. Property: lease exclusivity under random interleavings; checkpoint replay equivalence. Fuzz: SSE/provider stream parsers, WS frame handling. Chaos: kill worker at random step over 1,000 runs, assert no duplicate side effects. Security: keys-not-in-guest scan, WS auth/origin tests. Integration: S1 exit on hosted-fake and local model.

## Complexity Tracking
None. Interim key store is a recorded temporary exception (removed by 003).

## 7. Threat Model & Residual Risk Register

- **Threat Model**: See [docs/threat-models/002-agent-core.md](../../docs/threat-models/002-agent-core.md) (STRIDE across REST/WebSocket API, `ControlLease`, `uggla-llm` provider layer + R7 interim encrypted key store, and guest CDP bridge / PTY / live-view proxy).

| Risk ID | Area | Residual Risk | Mitigation Until Remediation | Owner | Review Date |
| --- | --- | --- | --- | --- | --- |
| `RR-002-01` | Interim key store (`R7`) | Provider keys & message ciphertext use org/install KEK + `provider_connections` rather than full Vault & per-subject DEKs | Envelope XChaCha20-Poly1305 encryption, `Zeroizing`/`SecretString`, redacted `Debug`, leak canaries; full migration to Vault + subject DEK in `003` | `@chirag2793` | `2027-01-15` |
| `RR-002-02` | Sandbox isolation (`001` carryover) | Hosted S1 runs on rootless containers (`ContainerDriver`, dogfood only) until Firecracker/Kata microVMs | `check_driver_admission` blocks `UntrustedPublic` on containers; egress proxy + non-root/no-keys enforced; microVM cutover + pentest in `S5` | `@chirag2793` | `2027-03-01` |
| `RR-002-03` | Tool taint & approvals | Tool output sets `tainted = true` in DB without interactive approval gates yet (`003` scope) | Dogfood temporary allow-list only; no autonomous external writes or secret fills exposed until `003` approvals engine lands | `@chirag2793` | `2027-01-15` |
| `RR-002-04` | Live view & WebRTC | S1 stream gateway relays frames over authenticated TLS 1.3 WS/stream proxy rather than P2P WebRTC | Org-scoped auth, view-only vs `ControlLease`-gated input split; WebRTC upgrade scheduled in `012` | `@chirag2793` | `2027-04-01` |
| `RR-002-05` | Model & vision defaults (`R6`) | Default model list & v0.1.0 screenshot/vision toggle awaiting owner confirmation (`T031`) | Never hard-code defaults; require explicit model per request and `supports_vision` capability flag off by default | `@chirag2793` | `2026-12-20` |
