#![no_main]

use chrono::Utc;
use libfuzzer_sys::fuzz_target;
use orcinus_core::SandboxId;
use orcinus_sandbox::protocol::TelemetrySpan;
use orcinus_sandbox::telemetry::{TelemetryConfig, TelemetryScrubber};

fuzz_target!(|data: &[u8]| {
    if let Ok(spans) = ciborium::de::from_reader::<Vec<TelemetrySpan>, _>(data) {
        let mut scrubber = TelemetryScrubber::new(TelemetryConfig::default());
        let _ = scrubber.ingest(SandboxId::new(), spans, Utc::now());
    }
});
