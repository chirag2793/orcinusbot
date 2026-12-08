use std::collections::BTreeMap;

use orcinus_store::{OrgScope, StoreError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum ForecastError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPrice {
    pub input_micro_eur_per_1k: i64,
    pub output_micro_eur_per_1k: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceTable {
    pub version: String,
    pub models: BTreeMap<String, ModelPrice>,
    pub default_model: ModelPrice,
}

impl PriceTable {
    #[must_use]
    pub fn default_v2026_12() -> Self {
        let mut models = BTreeMap::new();
        models.insert(
            "claude-sonnet".into(),
            ModelPrice {
                input_micro_eur_per_1k: 2_800,
                output_micro_eur_per_1k: 14_000,
            },
        );
        models.insert(
            "gpt-4o".into(),
            ModelPrice {
                input_micro_eur_per_1k: 2_400,
                output_micro_eur_per_1k: 9_600,
            },
        );
        Self {
            version: "2026-12-01".into(),
            models,
            default_model: ModelPrice {
                input_micro_eur_per_1k: 3_000,
                output_micro_eur_per_1k: 12_000,
            },
        }
    }

    #[must_use]
    pub fn price_for(&self, model: &str) -> ModelPrice {
        self.models
            .get(model)
            .copied()
            .unwrap_or(self.default_model)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForecastUncertainty {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastResult {
    pub routine_id: Uuid,
    pub estimated_micro_eur: i64,
    pub p90_micro_eur: i64,
    pub low_micro_eur: i64,
    pub high_micro_eur: i64,
    pub uncertainty: ForecastUncertainty,
    pub sample_count: usize,
    pub price_table_version: String,
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BudgetCheckOutcome {
    WithinBudget,
    ExceedsCap {
        on_cap: String,
        remaining_micro_eur: i64,
    },
}

pub struct RoutineCostForecaster;

impl RoutineCostForecaster {
    /// Estimates cost before execution (`FR-008`, `SC-005`) from historical routine runs
    /// with fallback to model + step heuristics when fewer than 2 runs exist.
    pub async fn forecast_routine(
        scope: &dyn OrgScope,
        routine_id: Uuid,
        model: &str,
        estimated_steps: usize,
        price_table: &PriceTable,
    ) -> Result<ForecastResult, ForecastError> {
        let fires = scope.routines().list_fires(routine_id).await?;
        let mut historical_costs = Vec::new();
        for fire in fires {
            if let Some(run_id) = fire.run_id {
                let usage = scope.usage().list_by_run(run_id).await?;
                let sum: i64 = usage.iter().filter_map(|u| u.cost_micro_eur).sum();
                if sum > 0 {
                    historical_costs.push(sum);
                }
            }
        }
        Ok(compute_forecast_from_samples(
            routine_id,
            model,
            estimated_steps,
            &historical_costs,
            price_table,
        ))
    }
}

#[must_use]
pub fn compute_forecast_from_samples(
    routine_id: Uuid,
    model: &str,
    estimated_steps: usize,
    samples: &[i64],
    price_table: &PriceTable,
) -> ForecastResult {
    if samples.len() >= 2 {
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        let median = sorted[sorted.len() / 2];
        let p90_idx = ((sorted.len() as f64) * 0.9).ceil() as usize;
        let p90 = sorted[p90_idx.saturating_sub(1).min(sorted.len() - 1)];
        let min_v = sorted[0];
        let max_v = sorted[sorted.len() - 1];
        let uncertainty = if sorted.len() >= 5 {
            ForecastUncertainty::Low
        } else {
            ForecastUncertainty::Medium
        };
        return ForecastResult {
            routine_id,
            estimated_micro_eur: median,
            p90_micro_eur: p90,
            low_micro_eur: min_v,
            high_micro_eur: max_v,
            uncertainty,
            sample_count: sorted.len(),
            price_table_version: price_table.version.clone(),
            basis: "historical_median_p90".into(),
        };
    }

    let rate = price_table.price_for(model);
    let steps = (estimated_steps.max(1)) as i64;
    // Heuristic: ~1,500 input tokens and ~350 output tokens per step
    let per_step = (1_500 * rate.input_micro_eur_per_1k) / 1_000
        + (350 * rate.output_micro_eur_per_1k) / 1_000;
    let est = (per_step * steps).max(1);
    ForecastResult {
        routine_id,
        estimated_micro_eur: est,
        p90_micro_eur: (est * 15) / 10,
        low_micro_eur: (est * 5) / 10,
        high_micro_eur: est * 2,
        uncertainty: ForecastUncertainty::High,
        sample_count: samples.len(),
        price_table_version: price_table.version.clone(),
        basis: "model_step_heuristic".into(),
    }
}

/// Checks 003 budget enforcement against forecasted spend (`US5` acceptance).
pub async fn check_budget_for_forecast(
    scope: &dyn OrgScope,
    budget_id: Uuid,
    projected_micro_eur: i64,
) -> Result<BudgetCheckOutcome, ForecastError> {
    let Some(budget) = scope.budgets().get(budget_id).await? else {
        return Ok(BudgetCheckOutcome::WithinBudget);
    };
    let remaining = budget.cap_micro_eur - budget.spent_micro_eur - budget.reserved_micro_eur;
    if projected_micro_eur > remaining {
        Ok(BudgetCheckOutcome::ExceedsCap {
            on_cap: budget.on_cap,
            remaining_micro_eur: remaining,
        })
    } else {
        Ok(BudgetCheckOutcome::WithinBudget)
    }
}
