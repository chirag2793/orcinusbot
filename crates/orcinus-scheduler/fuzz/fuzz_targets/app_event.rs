#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_memory::extract::{ExtractionSource, extract_candidate_fact};
use orcinus_scheduler::events::AppEvent;

fuzz_target!(|data: &[u8]| {
    if let Ok(ev) = serde_json::from_slice::<AppEvent>(data) {
        let fact = extract_candidate_fact(&ev.summary, ExtractionSource::ExternalEvent, true);
        assert!(fact.quarantined);
    }
});
