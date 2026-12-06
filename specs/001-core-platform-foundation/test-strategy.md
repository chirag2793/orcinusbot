# Test Strategy: Core Platform Foundation (S0–S1)

Principles: tests written first and seen failing; every FR/SC traces to at least one test (T069); security properties are tested adversarially, not just by example; flaky tests are defects.

## Test pyramid and gates

| Layer | Tooling | Scope | Runs | Gate |
| --- | --- | --- | --- | --- |
| Unit | `cargo nextest` | Pure logic: residency matrix, policy lock, audit hashing, protocol framing | Every PR, 3 OSes | 100% pass; line cov ≥ 85% (≥ 95% security-critical modules) |
| Property | `proptest` | Audit chain, egress IP classifier, residency, framing round-trip | Every PR | No counterexamples; seeds logged |
| Fuzz | `cargo-fuzz` + checked-in corpus | Decoders and parsers of untrusted input | PR (5 min/target) + nightly (1 h) | No crashes/timeouts/OOM |
| Mutation | `cargo-mutants` | `orcinus-core`, audit, egress | Weekly + release | ≥ 80% caught |
| Contract | shared `run_all` | Both stores identical behaviour; migrations | Every PR; pg 15/16 | Zero divergence |
| Integration | testcontainers, real Podman/Docker | Store+TLS, guest lifecycle, proxy, channel | Every PR (Linux) | All pass |
| Security | `tests/security` | RLS, wrong-key, listener scan, egress denial, telemetry forgery, secret leaks, TLS floor | Every PR | All pass |
| Failure injection | toxiproxy, tmpfs/fault VFS | Network/disk/keychain/guest faults | Every PR (fast set), nightly (full) | No data loss, no plaintext fallback |
| Concurrency/perf | `criterion`, stress, TSan | Audit contention, verify speed | PR (benchmarks vs baseline), nightly (stress) | ≤ 20% regression; SC-007 |
| Soak | custom harness | 1 h guest traffic | Nightly | No leaks/growth > 5% |
| Cross-platform | CI matrix | SQLCipher/keychain on macOS/Windows | Every PR | Pass |
| Infrastructure | tflint, checkov, conftest, terratest | Terraform policy + live assertions | PR (static), nightly (live, dev acct) | Zero high findings |
| Supply chain | deny/audit/Trivy/gitleaks/attest-verify | Dependencies, artifacts, commits | Every PR and release | Zero critical; attestation verifies |
| Traceability | `check-traceability.sh` | FR/SC ↔ tests | Every PR | No orphan requirement |

## Environments
- Local: Podman/Docker for pg + guests; `make test-fast` (unit+property+contract on SQLite) < 2 min.
- CI: ephemeral runners; privileged nested-virt only for nightly jobs.
- Live-infra tests: dedicated throwaway account (never staging/prod), auto-destroy, cost cap.

## Test data & secrets
Synthetic data only; canary secrets for leak tests are random per run; no production data in any environment; fixtures for historic schemas are committed and immutable.

## Definition of done (per task)
Tests added or updated and passing; traceability entry updated; no new `unsafe` without review; coverage not decreased; docs updated.

## Deferred tracks
See tasks.md Phase 9 (T072–T083): adversarial injection/SSRF, erasure and DR drills, real E2E, DAST, installers/accessibility, mobile device farm, external pentest, chaos days. Each has a CI stub or tracking issue created at S1 exit.
