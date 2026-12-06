# Test Strategy: Agent Core

Inherits [001 test-strategy](../001-core-platform-foundation/test-strategy.md) and Constitution Principle X. Tests are written first and must fail before implementation. This document lists what is specific to this feature.

## Layers, tools, schedule, pass criteria
| Layer | Scope here | Tooling | Runs | Gate |
| --- | --- | --- | --- | --- |
| Unit | Pure logic of this feature's crates | `cargo nextest` | Every PR | 100% pass; coverage ≥ 85% (≥ 95% security-critical) |
| Property | Core invariants (see tasks Phase Z) | `proptest` | Every PR | No counterexamples |
| Fuzz | provider SSE/stream parsers, WS frames, CDP message handling, element-ref resolver | `cargo-fuzz` | PR 5 min/target; nightly 1 h | No crash/timeout/OOM |
| Contract / integration | Store and API behaviour on both editions where applicable | testcontainers, real services | Every PR | Identical results across stores |
| Security / adversarial | Feature-specific abuse cases from spec edge cases | dedicated `tests/security` suites | Every PR | All pass |
| Failure injection | Dependency outages, crashes, clock skew | toxiproxy, fault VFS, kill -9 | PR (fast set), nightly (full) | No data loss; fail closed |
| Performance | checkpoint write latency, stream relay overhead, lease acquisition under contention | `criterion` | PR vs baseline | ≤ 20% regression |
| Nightly/soak | 1 h soak of 50 concurrent runs on the fake provider (no fd/memory growth); 1 h parser fuzz; chaos kill-worker over 10,000 runs | CI scheduled jobs | Nightly | 3 consecutive clean nights before exit |
| Cross-platform | Portable suites on Linux, macOS, Windows | CI matrix | Every PR | All pass |
| Leak canaries | provider API keys, session tokens | seeded canaries + scanners | Every PR | 0 hits |
| Supply chain | New deps/artifacts | deny, audit/OSV, Trivy, gitleaks, attestation verify | Every PR + release | 0 critical |
| Mutation | Security-critical modules | `cargo-mutants` | Weekly + release | ≥ 80% caught |
| Traceability | Every FR/SC has a test | `scripts/check-traceability.sh` | Every PR | No orphans |

## Environments and data
Synthetic data only; canary values random per run; no production data; live-service tests (where any) run only in throwaway accounts with cost caps; fixtures for historic schemas are committed and immutable.

## Definition of done (per task)
Tests added/updated and passing; traceability row updated; no new `unsafe`/`any` without review; coverage not reduced; docs updated.

## Deferred tracks
weekly real-model E2E against live providers (budget-capped); vision/screenshot accuracy evaluation once the default-model decision (R6) is made.
