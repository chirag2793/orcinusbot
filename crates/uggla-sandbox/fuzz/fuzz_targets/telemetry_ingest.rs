#![no_main]

use chrono::Utc;
use libfuzzer_sys::fuzz_target;
use uggla_core::SandboxId;
use uggla_sandbox::protocol::TelemetrySpan;
use uggla_sandbox::telemetry::{TelemetryConfig, TelemetryScrubber};

fuzz_target!(|data: &[u8]| {
    if let Ok(spans) = ciborium::de::from_reader::<Vec<TelemetrySpan>, _>(data) {
        let mut scrubber = TelemetryScrubber::new(TelemetryConfig::default());
        let _ = scrubber.ingest(SandboxId::new(), spans, Utc::now());
    }
});
