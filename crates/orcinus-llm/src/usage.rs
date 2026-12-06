use serde::{Deserialize, Serialize};

use crate::types::ProviderKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FigureKind {
    ProviderReported,
    Computed,
    Estimated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelledFigure {
    pub kind: FigureKind,
    pub metric: String,
    pub value: i64,
    pub unit: String,
    pub price_table_version: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSummary {
    pub provider: ProviderKind,
    pub model: String,
    pub usage: TokenUsage,
    pub cost_micro_eur: Option<i64>,
    pub price_table_version: Option<String>,
    pub figures: Vec<LabelledFigure>,
}

fn header_i64(headers: &http::HeaderMap, name: &str) -> Option<i64> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<i64>().ok())
}

#[must_use]
pub fn limits_of(provider: ProviderKind, headers: &http::HeaderMap) -> Vec<LabelledFigure> {
    let mapping: &[(&str, &str, &str)] = match provider {
        ProviderKind::Anthropic => &[
            (
                "anthropic-ratelimit-requests-remaining",
                "requests_remaining",
                "requests",
            ),
            (
                "anthropic-ratelimit-requests-limit",
                "requests_limit",
                "requests",
            ),
            (
                "anthropic-ratelimit-tokens-remaining",
                "tokens_remaining",
                "tokens",
            ),
            ("anthropic-ratelimit-tokens-limit", "tokens_limit", "tokens"),
        ],
        ProviderKind::OpenAi | ProviderKind::DeepSeek | ProviderKind::OpenAiCompat => &[
            (
                "x-ratelimit-remaining-requests",
                "requests_remaining",
                "requests",
            ),
            ("x-ratelimit-limit-requests", "requests_limit", "requests"),
            ("x-ratelimit-remaining-tokens", "tokens_remaining", "tokens"),
            ("x-ratelimit-limit-tokens", "tokens_limit", "tokens"),
        ],
        ProviderKind::Gemini | ProviderKind::Fake => &[],
    };

    let mut out = Vec::new();
    for (hdr, metric, unit) in mapping {
        if let Some(val) = header_i64(headers, hdr) {
            out.push(LabelledFigure {
                kind: FigureKind::ProviderReported,
                metric: (*metric).to_string(),
                value: val,
                unit: (*unit).to_string(),
                price_table_version: None,
            });
        }
    }
    out
}

#[must_use]
pub fn usage_from_response(
    provider: ProviderKind,
    model: &str,
    reported: Option<&serde_json::Value>,
    computed: TokenUsage,
    table: &crate::pricing::PriceTable,
) -> UsageSummary {
    let mut figures = vec![
        LabelledFigure {
            kind: FigureKind::Computed,
            metric: "input_tokens".into(),
            value: computed.input_tokens.min(i64::MAX as u64) as i64,
            unit: "tokens".into(),
            price_table_version: None,
        },
        LabelledFigure {
            kind: FigureKind::Computed,
            metric: "output_tokens".into(),
            value: computed.output_tokens.min(i64::MAX as u64) as i64,
            unit: "tokens".into(),
            price_table_version: None,
        },
    ];
    if let Some(cached) = computed.cached_tokens {
        figures.push(LabelledFigure {
            kind: FigureKind::Computed,
            metric: "cached_tokens".into(),
            value: cached.min(i64::MAX as u64) as i64,
            unit: "tokens".into(),
            price_table_version: None,
        });
    }

    if let Some(obj) = reported.and_then(|v| v.as_object()) {
        for (k, metric) in [
            ("input_tokens", "provider_input_tokens"),
            ("prompt_tokens", "provider_input_tokens"),
            ("promptTokenCount", "provider_input_tokens"),
            ("output_tokens", "provider_output_tokens"),
            ("completion_tokens", "provider_output_tokens"),
            ("candidatesTokenCount", "provider_output_tokens"),
        ] {
            if let Some(val) = obj.get(k).and_then(|v| v.as_i64()) {
                figures.push(LabelledFigure {
                    kind: FigureKind::ProviderReported,
                    metric: metric.into(),
                    value: val,
                    unit: "tokens".into(),
                    price_table_version: None,
                });
            }
        }
    }

    let est = table.estimate_cost_micro_eur(provider, model, &computed);
    let (cost_micro_eur, price_table_version) = match est {
        Some(fig) => {
            let cost = fig.value;
            let ver = fig.price_table_version.clone();
            figures.push(fig);
            (Some(cost), ver)
        }
        None => (None, None),
    };

    UsageSummary {
        provider,
        model: model.to_string(),
        usage: computed,
        cost_micro_eur,
        price_table_version,
        figures,
    }
}
