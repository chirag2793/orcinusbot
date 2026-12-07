# Threat Model: Web UI (`004-web-ui`)

**Scope**: Builds on [001 Threat Model](../threat-model.md), [002 Threat Model](002-agent-core.md), and [003 Threat Model](003-vault-policy-approvals.md). Covers the React/TypeScript SPA (`apps/web/`), BFF/session auth UI flows (hosted OIDC PKCE + local owner login), WebSocket multiplexing & replay (`/v1/ws`), sandbox live view & control-lease input gating (`/v1/sandboxes/{id}/stream`, `/v1/sandboxes/{id}/terminal`), approvals inbox & Ed25519 decision display, vault handle browsing (zero secret values), connector catalog & grants, `EnterprisePolicyLock` indicators, CSP/security headers, and `platform.ts` desktop/mobile embedding boundary (`007`, `012`).

## 1. Trust Boundaries & Data Flows

1. **Browser Origin ↔ BFF / Control Plane (`/auth/*`, `/v1/*`, `/v1/ws`)**:
   - Hosted edition authenticates via OIDC Authorization Code + PKCE on the server, issuing `HttpOnly; Secure; SameSite=Lax` device-bound session cookies plus double-submit CSRF tokens (`X-CSRF-Token`) and strict `Origin` header allowlisting (`api.rs::authenticate_ws`).
   - Local edition authenticates via local owner token/passphrase over loopback (`127.0.0.1`) or UDS, keeping tokens out of URLs and `localStorage`.
2. **Untrusted Agent / Tool Output ↔ Browser DOM (`SafeMarkdown`, `ToolTrace`)**:
   - All LLM markdown, tool-call arguments, tool results, connector metadata, and approval summaries are untrusted data (Constitution II).
   - Output renders exclusively through `SafeMarkdown` (strict `DOMPurify` allowlist, forbidding `<script>`, `<iframe>`, `javascript:` URLs, inline event handlers, and SVG script vectors). Raw `dangerouslySetInnerHTML` is blocked by ESLint everywhere else.
3. **Browser Live View & Terminal ↔ Sandbox Stream Gateway**:
   - View-only mode (`mode=view_only`) never binds keyboard/pointer capture handlers.
   - Control mode (`mode=control&lease_id=...`) requires an active `ControlLease` held by the authenticated subject; input frames without a lease are blocked in the UI and rejected fail-closed by `StreamGateway::authorize_input`.
4. **Control Plane Vault ↔ Web UI (`/v1/secrets`)**:
   - API responses return `SecretMetadataRecord` only (never `value_enc` or plaintext). TypeScript schemas omit any `value` field; Web UI has zero reveal flows in v0.1.0 (FR-001, SC-004).
5. **SPA Core ↔ Desktop/Mobile Host Shells (`platform.ts`)**:
   - Voice transcripts insert into the composer draft only (never auto-send). Tauri/mobile capability hooks validate payload schemas and never bypass server authorization.

---

## 2. STRIDE Analysis

| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Cross-Site WebSocket Hijacking (CSWSH), CSRF on state-changing routes, or spoofed OIDC state | Strict `Origin` check on WS upgrade (`authenticate_ws`), `SameSite=Lax` `HttpOnly` cookies + `X-CSRF-Token`, OIDC `state` + PKCE `code_verifier`, no tokens in URL query/hash | `csp.test.ts`, auth E2E (`auth.spec.ts`), failure-injection tests |
| **Tampering** | XSS via malicious markdown/tool trace/route params, or UI state corruption from duplicate/out-of-order WS frames | Strict `DOMPurify` sanitiser in `SafeMarkdown`, CSP blocking inline scripts (`script-src 'self'`), Trusted Types where supported, idempotent `eventReducer` keyed on `(session_id, event_seq)` | XSS corpus fuzzer (`fuzz/`), `fast-check` property tests, `eventReducer.test.ts` |
| **Repudiation** | User claiming they did not approve a risky action, grant a secret, or trigger a routine | Risky actions require explicit confirmation dialog; approvals/erasures/receipts display server-issued `audit_ref` / `request_hash_hex` and Ed25519 signature verification status | Approvals & routines E2E (`approvals.spec.ts`, `routines.spec.ts`) |
| **Information Disclosure** | Secret values, OIDC tokens, or PII leaking into DOM, `localStorage`/`sessionStorage`, network responses, logs, or URLs | No `value` field in UI secret types; `localStorage` restricted to theme/locale/density; canary-secret scanner checks DOM, storage, network responses, and console logs | Canary E2E (`canary.spec.ts`), `canary.test.ts`, `gitleaks` |
| **Denial of Service** | WS disconnect/server restart dropping streamed output, unbounded timeline DOM nodes, or malformed frames crashing UI | Exponential backoff with jitter + `Subscribe { last_seq }` replay; virtualised chat timeline; strict WS frame schema parser ignoring invalid frames without throwing | WS chaos E2E (`chaos.spec.ts`), WS decoder fuzzer, Lighthouse/frame-time bench |
| **Elevation of Privilege** | Bypassing `EnterprisePolicyLock`, interacting with sandbox without lease, or trusting client-side disabled buttons | Disabled controls carry explanation badges (`PolicyLock`) as UI courtesy while backend enforces policy & lease authorization fail-closed | Policy-lock & live-view E2E (`liveview.spec.ts`, `governance.spec.ts`) |

---

## 3. Residual Risks & Review Schedule

| ID | Residual Risk | Mitigation / Rationale | Owner | Review Date |
| --- | --- | --- | --- | --- |
| RR-004-01 | Browser extensions or compromised host OS can inspect DOM/memory of any web app | Strict CSP (`frame-ancestors 'none'`, `script-src 'self'`), zero secret values ever sent to web UI (`FR-001`), and zero tokens in `localStorage` | `@chirag2793` | 2027-03-01 |
| RR-004-02 | Third-party npm supply-chain compromise in frontend build | Pinned `pnpm-lock.yaml`, `pnpm audit` + OSV scan + licence gate in CI, CycloneDX SBOM generation, minimal dependency surface | `@chirag2793` | 2027-03-01 |
| RR-004-03 | External WCAG 2.2 AA & localisation QA deferred until post-alpha external audit | Automated `axe-core` on every route + Storybook + keyboard-only E2E + reduced-motion/high-contrast enforced on every PR | `@chirag2793` | 2027-03-01 |
