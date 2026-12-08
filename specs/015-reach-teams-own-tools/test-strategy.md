# Test Strategy: Reach: Chat Apps, Group Chats & Your Own Tools

Inherits [001 test-strategy](../001-core-platform-foundation/test-strategy.md) and Constitution Principle X. Tests are written first and must fail before implementation. This document lists what is specific to this feature.

## Layers, tools, schedule, pass criteria
| Layer | Scope here | Tooling | Runs | Gate |
| --- | --- | --- | --- | --- |
| Unit | Pure logic of this feature's crates | `cargo nextest` | Every PR | 100% pass; coverage ≥ 85% (≥ 95% security-critical) |
| Property | Core invariants (see tasks Phase Z) | `proptest` | Every PR | No counterexamples |
| Fuzz | inbound chat-app events, account-link codes, MCP server responses and tool descriptions, group-chat routing | `cargo-fuzz` | PR 5 min/target; nightly 1 h | No crash/timeout/OOM |
| Contract / integration | Store and API behaviour on both editions where applicable | testcontainers, real services | Every PR | Identical results across stores |
| End to end | Link an account, message a bot, approve; add an MCP server; two-bot group chat | Playwright against the real server | Every PR | All pass |
| Security / adversarial | Feature-specific abuse cases from spec edge cases | dedicated `tests/security` suites | Every PR | All pass |
| Failure injection | Dependency outages, crashes, clock skew | toxiproxy, fault VFS, kill -9 | PR (fast set), nightly (full) | No data loss; fail closed |
| Performance | chat-app reply latency, group-chat routing | `criterion` | PR vs baseline | ≤ 20% regression |
| Nightly/soak | chat-app reconnect soak; group-chat loop and budget stress | CI scheduled jobs | Nightly | 3 consecutive clean nights before exit |
| Leak canaries | chat-app tokens, MCP server credentials, message content in logs | seeded canaries + scanners | Every PR | 0 hits |
| Supply chain | New deps/artifacts | deny, audit/OSV, Trivy, gitleaks, attestation verify | Every PR + release | 0 critical |
| Mutation | Security-critical modules | `cargo-mutants` | Weekly + release | ≥ 80% caught |
| Traceability | Every FR/SC has a test | `scripts/check-traceability.sh` | Every PR | No orphans |

The end-to-end layer must run against a shipped server binary, not a mock server: earlier features passed their tests while the binaries were not wired.

## Environments and data
Synthetic data only; canary values random per run; no production data; live-service tests (where any) run only in throwaway accounts with cost caps; fixtures for historic schemas are committed and immutable.

## Definition of done (per task)
Tests added/updated and passing; traceability row updated; the capability is reachable from a shipped binary; no new `unsafe`/`any` without review; coverage not reduced; docs updated.

## Deferred tracks
Microsoft Teams live-tenant test; other chat apps.
