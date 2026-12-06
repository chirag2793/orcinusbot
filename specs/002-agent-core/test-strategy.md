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

## Ownership, Notifications & Flaky-Test Quarantine Mechanics
- **Nightly job owners**: `@chirag2793` (Security & Platform Lead) owns `coverage-and-mutation`, `nightly-fuzz`, `nightly-stress-and-tsan`, and `002` jobs (`soak-002`, `fuzz-002`, `chaos-002`) in [.github/workflows/nightly.yml](../../.github/workflows/nightly.yml).
- **Failure-notification route**: Any failure in scheduled nightly jobs triggers `notify-on-failure` in `.github/workflows/nightly.yml`, which creates/updates a GitHub issue labeled `nightly-failure` + `security` assigned to `@chirag2793` with the workflow run URL and failing job list.
- **Flaky-test quarantine CI mechanics**:
  - Zero automatic retries on merge gates (`.config/nextest.toml` `[profile.ci]` `retries = 0`).
  - Known flaky tests may only be isolated temporarily by adding `<filter> | <owner> | <YYYY-MM-DD> | <issue>` to [`.config/quarantine.txt`](../../.config/quarantine.txt).
  - `scripts/check-quarantine.sh` runs in `.github/workflows/ci.yml` on every PR: fails the build if any quarantine entry is expired (`> 3 days`), passes `--filter-expr "$(./scripts/check-quarantine.sh exclude-filter)"` to PR `ci` profile runs, and executes quarantined tests visibly in the `flaky-quarantine` job under `--profile quarantine`.
