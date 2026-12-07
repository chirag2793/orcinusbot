//! Criterion benchmarks for `orcinus-mcp` (`T027`: connector call overhead & rate limiter throughput).

use std::hint::black_box;

use chrono::Utc;
use criterion::{Criterion, criterion_group, criterion_main};
use orcinus_approvals::policy::{InitiatorKind, PolicyInput, RiskClass, evaluate};
use orcinus_core::OrgId;
use orcinus_mcp::{
    ConnectorEgressGuard, ConnectorManifest, ConnectorRateLimiter, RateLimitConfig,
    classify_tool_risk, sanitize_tool_description,
};
use orcinus_store::ConnectorTrust;
use uuid::Uuid;

fn bench_connector_call_overhead(c: &mut Criterion) {
    let manifest_toml = include_str!("../../../connectors/github.toml");
    let manifest = ConnectorManifest::from_toml_str(manifest_toml).expect("valid github manifest");
    let egress = ConnectorEgressGuard::from_manifest(&manifest);
    let limiter = ConnectorRateLimiter::new(RateLimitConfig {
        requests_per_minute: 100_000,
        burst: 100_000,
        ..Default::default()
    });
    let org = OrgId::new();
    let bot = Uuid::new_v4();
    let key = (org, "github".to_string(), "get_issue".to_string());
    let now = Utc::now();
    let mt = manifest.find_tool("get_issue");

    c.bench_function("connector_call_overhead", |b| {
        b.iter(|| {
            let desc = sanitize_tool_description(black_box("Fetch details for a GitHub issue."));
            let risk = classify_tool_risk(mt, Some(true), ConnectorTrust::Verified);
            egress.check_host("api.githubcopilot.com").unwrap();
            let _ = limiter.check(&key, now);
            let decision = evaluate(
                &[],
                &PolicyInput {
                    org_id: org,
                    bot_id: bot,
                    tool_name: "get_issue".into(),
                    risk_class: Some(risk.risk_class),
                    origin: Some("https://api.githubcopilot.com/mcp/".into()),
                    tainted: true,
                    initiator: InitiatorKind::Bot,
                    now,
                },
            );
            black_box((desc, decision, RiskClass::Read));
        });
    });
}

fn bench_rate_limiter_throughput(c: &mut Criterion) {
    let limiter = ConnectorRateLimiter::new(RateLimitConfig {
        requests_per_minute: 10_000_000,
        burst: 10_000_000,
        ..Default::default()
    });
    let key = (
        OrgId::new(),
        "slack".to_string(),
        "list_channels".to_string(),
    );
    let now = Utc::now();

    c.bench_function("rate_limiter_throughput", |b| {
        b.iter(|| {
            let res = limiter.check(black_box(&key), now);
            let _ = black_box(res);
        });
    });
}

criterion_group!(
    benches,
    bench_connector_call_overhead,
    bench_rate_limiter_throughput
);
criterion_main!(benches);
