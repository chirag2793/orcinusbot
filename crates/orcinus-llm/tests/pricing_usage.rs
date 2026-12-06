use http::HeaderMap;
use orcinus_llm::{
    FigureKind, PriceTable, ProviderKind, TokenUsage, limits_of, usage_from_response,
};
use serde_json::json;

#[test]
fn pricing_table_loads_and_computes_estimated_micro_eur() {
    let table = PriceTable::embedded_v1();
    assert_eq!(table.version, "2026-12-06.v1");

    let usage = TokenUsage {
        input_tokens: 1_000,
        output_tokens: 500,
        cached_tokens: None,
    };
    let est = table
        .estimate_cost_micro_eur(ProviderKind::OpenAi, "gpt-4o", &usage)
        .expect("gpt-4o price entry exists");
    assert_eq!(est.kind, FigureKind::Estimated);
    assert_eq!(est.unit, "micro_eur");
    assert_eq!(est.price_table_version.as_deref(), Some("2026-12-06.v1"));
    // 1000 * 2300 / 1000 + 500 * 9200 / 1000 = 2300 + 4600 = 6900
    assert_eq!(est.value, 6_900);

    // Unknown model returns None rather than inventing zero or wrong figure
    assert!(
        table
            .estimate_cost_micro_eur(ProviderKind::OpenAi, "unknown-model-xyz", &usage)
            .is_none()
    );
}

#[test]
fn usage_and_limits_preserve_100_percent_figure_labels() {
    let table = PriceTable::embedded_v1();
    let reported = json!({"input_tokens": 200, "output_tokens": 100});
    let summary = usage_from_response(
        ProviderKind::Anthropic,
        "claude-sonnet-4-5",
        Some(&reported),
        TokenUsage {
            input_tokens: 200,
            output_tokens: 100,
            cached_tokens: Some(50),
        },
        &table,
    );

    assert!(!summary.figures.is_empty());
    assert!(
        summary
            .figures
            .iter()
            .any(|f| f.metric == "input_tokens" && f.kind == FigureKind::Computed)
    );
    assert!(
        summary
            .figures
            .iter()
            .any(|f| f.metric == "cost_micro_eur" && f.kind == FigureKind::Estimated)
    );
    assert_eq!(summary.cost_micro_eur, Some(1960));

    // Rate-limit headers become ProviderReported figures
    let mut headers = HeaderMap::new();
    headers.insert(
        "anthropic-ratelimit-requests-remaining",
        "42".parse().unwrap(),
    );
    headers.insert(
        "anthropic-ratelimit-tokens-remaining",
        "9000".parse().unwrap(),
    );
    headers.insert("x-ratelimit-remaining-requests", "19".parse().unwrap());

    let anth_limits = limits_of(ProviderKind::Anthropic, &headers);
    assert!(
        anth_limits
            .iter()
            .all(|f| f.kind == FigureKind::ProviderReported)
    );
    assert!(
        anth_limits
            .iter()
            .any(|f| f.metric == "requests_remaining" && f.value == 42)
    );
    assert!(
        anth_limits
            .iter()
            .any(|f| f.metric == "tokens_remaining" && f.value == 9000)
    );

    let oai_limits = limits_of(ProviderKind::OpenAi, &headers);
    assert!(
        oai_limits
            .iter()
            .all(|f| f.kind == FigureKind::ProviderReported)
    );
    assert!(
        oai_limits
            .iter()
            .any(|f| f.metric == "requests_remaining" && f.value == 19)
    );
}
