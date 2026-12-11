# Traceability Matrix: Extra Surfaces

Read by `scripts/check-traceability.sh`. Every FR/SC maps to at least one task and verified test/artifact file.

## Functional requirements

| Req | Summary | Tasks | Test / Artifact Location |
| --- | --- | --- | --- |
| FR-001 | `GpuDevice` capability on `SandboxDriver`; scheduler enforces class-to-host eligibility. | T011–T014 | `crates/uggla-sandbox/tests/gpu_placement.rs`, `tests/integration/extra_surfaces_011.rs` |
| FR-002 | Guest images MUST be signed, hash-verified and recorded in `guest_images` with capabilities. | T015–T017 | `tests/contract/migrations_011.rs`, `tests/integration/extra_surfaces_011.rs` |
| FR-003 | Local-PC MUST confine to selected roots (canonicalised, symlink-safe) and route every action through approvals | T004–T006 | `crates/uggla-localpc/tests/localpc_escape_corpus.rs` |
| FR-004 | Extension MUST communicate only with the local host agent over an authenticated channel; revocation immediate | T007–T010 | `crates/uggla-extdriver/tests/extdriver_contract.rs`, `apps/chrome-extension/scripts/build-extension.mjs` |
| FR-005 | No feature in this spec MAY be enabled by default or by remote configuration alone. | T001–T003 | `tests/integration/extra_surfaces_011.rs`, `tests/contract/migrations_011.rs`, `crates/uggla-core/tests/policy_lock.rs` |
| FR-006 | Constitution X: symlink/path-escape fuzzing, extension permission audit, GPU placement tests, lock-enforcement | T001, T004, T007, T011, T020 | `tests/security/fuzz_011.rs`, `tests/props/extra_surfaces_011.rs`, `tests/security/failure_injection_011.rs`, `tests/security/leak_canaries_011.rs`, `tests/supplychain/extra_surfaces_011_gates.rs` |

## Success criteria

| Req | Summary | Tasks | Test / Artifact Location |
| --- | --- | --- | --- |
| SC-001 | GPU job lands only on GPU pool hosts in 100% of placement tests; 0 on Firecracker. | T011 | `crates/uggla-sandbox/tests/gpu_placement.rs` |
| SC-002 | Path-escape corpus: 0 accesses outside granted roots. | T004 | `crates/uggla-localpc/tests/localpc_escape_corpus.rs` |
| SC-003 | Revoke stops actions ≤ 1 s; locks block 100% of enable attempts. | T001, T006, T007 | `tests/integration/extra_surfaces_011.rs`, `tests/security/failure_injection_011.rs`, `crates/uggla-localpc/tests/localpc_escape_corpus.rs`, `crates/uggla-extdriver/tests/extdriver_contract.rs` |
| SC-004 | Windows and macOS guests pass the sandboxd conformance suite. | T017 | `tests/integration/extra_surfaces_011.rs` |

## Added by Phase Z (test hardening)
Tasks T021–T031 apply cross-cutting to all rows: fuzz/property (`tests/security/fuzz_011.rs`, `tests/props/extra_surfaces_011.rs`), migrations (`tests/contract/migrations_011.rs`), performance (`crates/uggla-agent/benches/extra_surfaces_011_bench.rs`), failure injection (`tests/security/failure_injection_011.rs`), nightly (`.github/workflows/nightly.yml`), cross-platform (`.github/workflows/ci.yml`), leak canaries (`tests/security/leak_canaries_011.rs`), supply chain (`tests/supplychain/extra_surfaces_011_gates.rs`), quality gates, traceability (`scripts/check-traceability.sh`), and deferred tracks (`.github/workflows/nightly.yml`).
