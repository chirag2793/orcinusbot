use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::LlmError;
use crate::pricing::PriceTable;
use crate::residency::{ProviderCallContext, stream_with_guard};
use crate::types::{CompletionRequest, DeltaStream, LlmProvider, ProviderKind};
use crate::usage::TokenUsage;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFallbackEntry {
    pub provider: ProviderKind,
    pub model: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFallbackChain {
    pub user_approved: bool,
    pub chain: Vec<StoredFallbackEntry>,
    /// Try the cheapest approved model first instead of going down the list in order.
    #[serde(default)]
    pub cheapest_first: bool,
}

impl StoredFallbackChain {
    /// The models to try, one after another, when `current` keeps failing on `provider` before
    /// it has answered. Only models the person approved, only on the same provider (so the
    /// residency and retention checks already made still hold), never `current` itself. In the
    /// order listed, or cheapest first when asked; a model with no known price goes last.
    /// `sample` sets the size of call the prices are compared on.
    #[must_use]
    pub fn models_after(
        &self,
        provider: ProviderKind,
        current: &str,
        prices: &PriceTable,
        sample: &TokenUsage,
    ) -> Vec<String> {
        if !self.user_approved {
            return Vec::new();
        }
        let mut models: Vec<String> = Vec::new();
        for entry in &self.chain {
            if entry.provider == provider
                && entry.model != current
                && !models.contains(&entry.model)
            {
                models.push(entry.model.clone());
            }
        }
        if self.cheapest_first {
            // A stable sort keeps the listed order between equally priced models.
            models.sort_by_key(|model| {
                prices
                    .estimate_cost_micro_eur(provider, model, sample)
                    .map_or(i64::MAX, |figure| figure.value)
            });
        }
        models
    }
}

#[derive(Clone)]
pub struct FallbackEntry {
    pub provider: ProviderKind,
    pub model: String,
    pub provider_impl: Arc<dyn LlmProvider>,
}

#[derive(Clone)]
pub struct FallbackPlan {
    pub user_approved: bool,
    pub entries: Vec<FallbackEntry>,
}

pub struct ApprovedFallbackOutcome {
    pub selected_provider: ProviderKind,
    pub selected_model: String,
    pub stream: DeltaStream,
    pub failover_count: usize,
}

/// Evaluates an explicitly user-approved fallback chain strictly *between* calls (`FR-014`).
/// Unapproved or empty chains fail closed; residency-blocked providers are never bypassed.
pub async fn stream_with_approved_fallback(
    plan: &FallbackPlan,
    ctx: &ProviderCallContext,
    req: CompletionRequest,
    cancel: CancellationToken,
) -> Result<ApprovedFallbackOutcome, LlmError> {
    if !plan.user_approved {
        return Err(LlmError::InvalidConfig(
            "fallback chain is not user-approved".into(),
        ));
    }
    if plan.entries.is_empty() {
        return Err(LlmError::InvalidConfig(
            "empty approved fallback chain".into(),
        ));
    }

    let mut last_err = None;
    for (idx, entry) in plan.entries.iter().enumerate() {
        let mut entry_req = req.clone();
        entry_req.model = entry.model.clone();
        match stream_with_guard(entry.provider_impl.as_ref(), ctx, entry_req, cancel.clone()).await
        {
            Ok(stream) => {
                return Ok(ApprovedFallbackOutcome {
                    selected_provider: entry.provider,
                    selected_model: entry.model.clone(),
                    stream,
                    failover_count: idx,
                });
            }
            Err(err) if err.is_retryable() => {
                tracing::warn!(
                    provider = ?entry.provider,
                    model = %entry.model,
                    failover_index = idx,
                    %err,
                    "pre-call provider failure; failing over to next approved entry"
                );
                last_err = Some(err);
            }
            Err(err) => return Err(err),
        }
    }

    Err(last_err.unwrap_or_else(|| LlmError::InvalidConfig("all fallback entries failed".into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::PriceEntry;

    const P: ProviderKind = ProviderKind::OpenAiCompat;

    fn entry(provider: ProviderKind, model: &str) -> StoredFallbackEntry {
        StoredFallbackEntry {
            provider,
            model: model.into(),
        }
    }

    fn chain(
        models: &[(ProviderKind, &str)],
        approved: bool,
        cheapest_first: bool,
    ) -> StoredFallbackChain {
        StoredFallbackChain {
            user_approved: approved,
            cheapest_first,
            chain: models.iter().map(|(p, m)| entry(*p, m)).collect(),
        }
    }

    fn prices(rows: &[(&str, i64)]) -> PriceTable {
        PriceTable {
            version: "test".into(),
            entries: rows
                .iter()
                .map(|(model, per_1k)| PriceEntry {
                    provider: P,
                    model: (*model).into(),
                    input_micro_eur_per_1k: *per_1k,
                    output_micro_eur_per_1k: *per_1k,
                })
                .collect(),
        }
    }

    fn sample() -> TokenUsage {
        TokenUsage {
            input_tokens: 1000,
            output_tokens: 1000,
            cached_tokens: None,
        }
    }

    #[test]
    fn nothing_is_tried_unless_the_person_approved_the_chain() {
        let c = chain(&[(P, "m")], false, false);
        assert!(c.models_after(P, "x", &prices(&[]), &sample()).is_empty());
    }

    #[test]
    fn only_other_models_on_the_same_provider_are_offered_in_listed_order() {
        let c = chain(
            &[
                (P, "current"),
                (ProviderKind::Gemini, "other-provider"),
                (P, "b"),
                (P, "a"),
                (P, "b"),
            ],
            true,
            false,
        );
        assert_eq!(
            c.models_after(P, "current", &prices(&[]), &sample()),
            ["b", "a"]
        );
    }

    #[test]
    fn cheapest_first_orders_by_price_and_puts_unpriced_models_last() {
        let c = chain(
            &[(P, "unknown"), (P, "dear"), (P, "cheap"), (P, "mid")],
            true,
            true,
        );
        let table = prices(&[("dear", 900), ("cheap", 10), ("mid", 100)]);
        assert_eq!(
            c.models_after(P, "none", &table, &sample()),
            ["cheap", "mid", "dear", "unknown"]
        );
    }

    #[test]
    fn a_chain_saved_before_cheapest_first_existed_still_loads_in_listed_order() {
        let old: StoredFallbackChain = serde_json::from_str(
            r#"{"user_approved":true,"chain":[{"provider":"openai_compat","model":"m"}]}"#,
        )
        .unwrap();
        assert!(!old.cheapest_first);
        let on: StoredFallbackChain =
            serde_json::from_str(r#"{"user_approved":true,"chain":[],"cheapest_first":true}"#)
                .unwrap();
        assert!(on.cheapest_first);
    }

    #[test]
    fn equally_priced_models_keep_their_listed_order() {
        let c = chain(&[(P, "x"), (P, "y"), (P, "z")], true, true);
        let table = prices(&[("x", 5), ("y", 5), ("z", 5)]);
        assert_eq!(
            c.models_after(P, "none", &table, &sample()),
            ["x", "y", "z"]
        );
    }
}
