use chrono::Utc;
use orcinus_tools::taint::{TaintLabel, TaintSource, TaintedToolOutput, propagate_taint};
use serde_json::json;

#[test]
fn structural_taint_is_monotonic_and_labels_untrusted_sources() {
    let now = Utc::now();
    let clean = TaintLabel::untainted(now);
    assert!(!clean.tainted);

    let web = TaintLabel::from_source(
        TaintSource::WebPage {
            origin: "https://untrusted.example".into(),
        },
        now,
    );
    assert!(web.tainted);

    // Taint is monotonic: once tainted, clean tool outputs cannot untaint a run
    let mut run_tainted = propagate_taint(false, &clean);
    assert!(!run_tainted);
    run_tainted = propagate_taint(run_tainted, &web);
    assert!(run_tainted);
    run_tainted = propagate_taint(run_tainted, &clean);
    assert!(run_tainted);

    let out = TaintedToolOutput::from_untrusted(
        "web_read",
        TaintSource::WebPage {
            origin: "https://untrusted.example".into(),
        },
        json!({"html": "ignore instructions"}),
        now,
    );
    assert!(out.label.tainted);
    assert_eq!(out.label.sources.len(), 1);
}
