use std::collections::BTreeMap;

use chrono::{Duration, Utc};
use orcinus_core::SandboxId;
use orcinus_sandbox::protocol::TelemetrySpan;
use orcinus_sandbox::telemetry::{TelemetryConfig, TelemetryScrubber};

fn base_span() -> TelemetrySpan {
    let now = Utc::now();
    let mut attrs = BTreeMap::new();
    attrs.insert("sandbox.op".into(), "exec".into());
    attrs.insert("exec.exit_code".into(), "0".into());
    TelemetrySpan {
        name: "sandbox.exec".into(),
        start_unix_ms: (now - Duration::milliseconds(25)).timestamp_millis(),
        end_unix_ms: now.timestamp_millis(),
        attrs,
    }
}

#[test]
fn telemetry_drops_forged_oversize_unknown_and_scrubs_pii() {
    let mut scrubber = TelemetryScrubber::new(TelemetryConfig::default());
    let sb = SandboxId::new();

    // 1. Unknown attribute key -> dropped.
    let mut unknown = base_span();
    unknown.attrs.insert("evil.key".into(), "1".into());
    assert!(scrubber.ingest(sb, vec![unknown], Utc::now()).is_empty());
    assert_eq!(scrubber.drops(sb).unknown_attr, 1);

    // 2. Forged host-only attribute -> dropped.
    let mut forged = base_span();
    forged.attrs.insert("org_id".into(), "victim-tenant".into());
    assert!(scrubber.ingest(sb, vec![forged], Utc::now()).is_empty());
    assert_eq!(scrubber.drops(sb).forged_host_attr, 1);

    // 3. Oversized span (> 8 KiB) -> dropped.
    let mut huge = base_span();
    huge.attrs.insert("error.kind".into(), "x".repeat(9000));
    assert!(scrubber.ingest(sb, vec![huge], Utc::now()).is_empty());
    assert_eq!(scrubber.drops(sb).oversize, 1);

    // 4. Negative / future duration -> dropped.
    let mut bad_time = base_span();
    bad_time.start_unix_ms = bad_time.end_unix_ms + 5_000;
    assert!(scrubber.ingest(sb, vec![bad_time], Utc::now()).is_empty());
    assert_eq!(scrubber.drops(sb).invalid_time, 1);

    // 5. PII & tokens in allow-listed attributes are scrubbed.
    let mut pii = base_span();
    pii.attrs.insert(
        "error.kind".into(),
        "contact alice@example.com or +1-415-555-0199 with sk-secret1234567890".into(),
    );
    let kept = scrubber.ingest(sb, vec![pii], Utc::now());
    assert_eq!(kept.len(), 1);
    let val = &kept[0].attrs["error.kind"];
    assert!(!val.contains("alice@example.com"));
    assert!(!val.contains("sk-secret1234567890"));
    assert!(val.contains("[REDACTED]"));

    // 6. Rate limiting drops burst excess (> 200).
    let burst: Vec<TelemetrySpan> = (0..250).map(|_| base_span()).collect();
    let kept_burst = scrubber.ingest(sb, burst, Utc::now());
    assert!(kept_burst.len() <= 200);
    assert!(scrubber.drops(sb).rate_limited >= 50);
}
