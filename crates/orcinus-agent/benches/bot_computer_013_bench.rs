use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use orcinus_sandbox::cdp::{CdpBridge, parse_cdp_ax_tree};
use orcinus_sandbox::egress::{domain_permitted, parse_http_proxy_url};

fn bench_computer_ax_snapshot_extract(c: &mut Criterion) {
    let raw_ax = serde_json::to_vec(&serde_json::json!({
        "nodes": [
            {"backendDOMNodeId": 10, "frameId": "main-frame", "role": {"value": "textbox"}, "name": {"value": "Search"}, "ignored": false},
            {"backendDOMNodeId": 11, "frameId": "main-frame", "role": {"value": "button"}, "name": {"value": "Go"}, "ignored": false},
            {"backendDOMNodeId": 12, "frameId": "main-frame", "role": {"value": "link"}, "name": {"value": "Docs"}, "ignored": false}
        ]
    }))
    .unwrap();
    let mut bridge = CdpBridge::new();

    c.bench_function("computer_ax_snapshot_extract", |b| {
        b.iter(|| {
            let parsed = parse_cdp_ax_tree("page-1", &["main-frame".into()], 1, black_box(&raw_ax))
                .expect("ax parse");
            let ingested = bridge
                .ingest_snapshot("page-1", &["main-frame".into()], black_box(&raw_ax))
                .expect("ingest");
            black_box((parsed.nodes.len(), ingested.version));
        });
    });
}

fn bench_computer_egress_policy_check(c: &mut Criterion) {
    let allowed = vec!["example.org".to_string(), "docs.rs".to_string()];
    let blocked = vec!["evil.example.org".to_string()];
    c.bench_function("computer_egress_policy_check", |b| {
        b.iter(|| {
            let parsed = parse_http_proxy_url(black_box("http://api.example.org:8080/v1/items"));
            let ok = domain_permitted(black_box("api.example.org"), &allowed, &blocked);
            black_box((parsed.is_some(), ok));
        });
    });
}

criterion_group!(
    benches,
    bench_computer_ax_snapshot_extract,
    bench_computer_egress_policy_check
);
criterion_main!(benches);
