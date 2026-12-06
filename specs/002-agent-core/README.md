# 002-agent-core — Feature Status & Open Items

Implementation status: Pre-Phase, Phases **A–G** (`T001–T030`, `T032`), and Phase **Z** (`T070–T074`, `T076–T081`) are implemented and verified on `002-agent-core` (commit `dbbf9e8`).

The items below remain open and must be resolved to close `002-agent-core` exit gates completely:

## 1. `T031` / `CHK009` (`RR-002-05`) — R6 Default Model & Vision Decision (`FR-016`)

- **Current behavior**:
  - **No hardcoded default model**: `CompletionRequest::validate` (`crates/orcinus-llm/src/types.rs`) and `start_session_run` (`crates/orcinus-agent/src/api.rs`) require an explicit non-empty `model`.
  - **Non-default model catalog**: `crates/orcinus-llm/config/recommended_models.json` lists suggested provider models for configuration tooling only.
  - **Vision disabled by default**: `supports_vision` is `false` across all provider adapters in `crates/orcinus-llm/src/adapters/` and `CompletionRequest::enable_vision` defaults to `false`; enabling vision when unsupported returns `LlmError::VisionNotEnabled`.
- **Action needed to close**:
  1. Owner decision (`@chirag2793`, target review date `2026-12-20`) confirming whether:
     - `supports_vision` remains disabled for `v0.1.0` (recommended unless screenshot-to-LLM flows are enabled now), and
     - `crates/orcinus-llm/config/recommended_models.json` reflects the approved initial provider/model list.
  2. Update `specs/002-agent-core/plan.md` (decision R6 & `RR-002-05`) and tick `T031` in `specs/002-agent-core/tasks.md` and `CHK009` in `specs/002-agent-core/checklists/security.md`.
  3. If vision is enabled later, add the deferred vision/screenshot accuracy evaluation suite (`T081` / `.github/workflows/nightly.yml` `deferred-002-tracks`).

## 2. `T075` — Nightly CI 3-Consecutive-Clean-Nights Gate

- **Current behavior**:
  - Nightly jobs `soak-and-chaos-002` (`ORCINUS_CHAOS_RUNS=10000` + `ORCINUS_SOAK_SECS=3600 soak_50`) and `fuzz-002` (`sse_anthropic`, `sse_openai`, `sse_gemini`, `sse_deepseek`, `ws_frame`, `cdp_msg`, `element_ref` over a 1h total budget) are configured in `.github/workflows/nightly.yml` with owner `@chirag2793` and failure issue route `nightly-failure`.
  - Locally, both `chaos_worker_kill_over_1000_runs_zero_duplicate_side_effects_and_high_resume` (1,000 runs) and `soak_50_concurrent_runs_on_fake_provider_completes_without_leaks` pass in `tests/chaos/worker_kill.rs`.
- **Action needed to close**:
  1. Observe **3 consecutive clean scheduled runs** of `.github/workflows/nightly.yml` (specifically `coverage-and-mutation`, `soak-and-chaos-002`, and `fuzz-002`) in GitHub Actions with zero `nightly-failure` issues.
  2. Tick `T075` `[X]` in `specs/002-agent-core/tasks.md` once the 3-night streak is recorded.
