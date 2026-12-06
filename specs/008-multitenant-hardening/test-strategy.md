# Test Strategy: Multi-Tenant Hardening

Inherits [001 test-strategy](../001-core-platform-foundation/test-strategy.md) and Constitution Principle X. Tests are written first and must fail before implementation. This document lists what is specific to this feature.

## Layers, tools, schedule, pass criteria
| Layer | Scope here | Tooling | Runs | Gate |
| --- | --- | --- | --- | --- |
| Unit | Pure logic of this feature's crates | `cargo nextest` | Every PR | 100% pass; coverage ≥ 85% (≥ 95% security-critical) |
| Property | Core invariants (see tasks Phase Z) | `proptest` | Every PR | No counterexamples |
| Fuzz | host-agent API, snapshot metadata, WAL records, metering events | `cargo-fuzz` | PR 5 min/target; nightly 1 h | No crash/timeout/OOM |
| Contract / integration | Store and API behaviour on both editions where applicable | testcontainers, real services | Every PR | Identical results across stores |
| Security / adversarial | Feature-specific abuse cases from spec edge cases | dedicated `tests/security` suites | Every PR | All pass |
| Failure injection | Dependency outages, crashes, clock skew | toxiproxy, fault VFS, kill -9 | PR (fast set), nightly (full) | No data loss; fail closed |
| Performance | microVM cold start/restore, shipper throughput, RLS query overhead | `criterion` | PR vs baseline | ≤ 20% regression |
| Nightly/soak | full RLS suite; red-team smoke; SIEM outage chaos; DR drill automation (monthly full drill) | CI scheduled jobs | Nightly | 3 consecutive clean nights before exit |
| Cross-platform | Portable suites on Linux, macOS, Windows | CI matrix | Every PR | All pass |
| Leak canaries | tenant canary data across pools and snapshots; PII scan of audit/telemetry | seeded canaries + scanners | Every PR | 0 hits |
| Supply chain | New deps/artifacts | deny, audit/OSV, Trivy, gitleaks, attestation verify | Every PR + release | 0 critical |
| Mutation | Security-critical modules | `cargo-mutants` | Weekly + release | ≥ 80% caught |
| Traceability | Every FR/SC has a test | `scripts/check-traceability.sh` | Every PR | No orphans |

## Environments and data
Synthetic data only; canary values random per run; no production data; live-service tests (where any) run only in throwaway accounts with cost caps; fixtures for historic schemas are committed and immutable.

## Definition of done (per task)
Tests added/updated and passing; traceability row updated; no new `unsafe`/`any` without review; coverage not reduced; docs updated.

## Deferred tracks
external pentest and retest (launch gate); load test at target tenant counts; quarterly chaos game-days.
