use serde::{Deserialize, Serialize};

use crate::error::LlmError;
use crate::types::ProviderKind;
use crate::usage::{FigureKind, LabelledFigure, TokenUsage};

const EMBEDDED_PRICING_V1: &str = include_str!("../pricing/v2026-12-06.json");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceEntry {
    pub provider: ProviderKind,
    pub model: String,
    pub input_micro_eur_per_1k: i64,
    pub output_micro_eur_per_1k: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceTable {
    pub version: String,
    pub entries: Vec<PriceEntry>,
}

impl PriceTable {
    #[must_use]
    pub fn embedded_v1() -> Self {
        Self::from_json(EMBEDDED_PRICING_V1).expect("embedded pricing JSON is valid")
    }

    pub fn from_json(raw: &str) -> Result<Self, LlmError> {
        serde_json::from_str(raw)
            .map_err(|e| LlmError::InvalidConfig(format!("invalid pricing table JSON: {e}")))
    }

    #[must_use]
    pub fn estimate_cost_micro_eur(
        &self,
        provider: ProviderKind,
        model: &str,
        usage: &TokenUsage,
    ) -> Option<LabelledFigure> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.provider == provider && e.model == model)?;

        let in_toks = i64::try_from(usage.input_tokens).ok()?;
        let out_toks = i64::try_from(usage.output_tokens).ok()?;
        let in_cost = in_toks.checked_mul(entry.input_micro_eur_per_1k)? / 1000;
        let out_cost = out_toks.checked_mul(entry.output_micro_eur_per_1k)? / 1000;
        let total = in_cost.checked_add(out_cost)?;

        Some(LabelledFigure {
            kind: FigureKind::Estimated,
            metric: "cost_micro_eur".into(),
            value: total,
            unit: "micro_eur".into(),
            price_table_version: Some(self.version.clone()),
        })
    }
}
