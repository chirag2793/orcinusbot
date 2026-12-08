#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_teach::recorder::RawTakeControlEvent;
use orcinus_teach::replay::{PageSnapshot, ReplayEngine};

fuzz_target!(|data: &[u8]| {
    let _ = serde_json::from_slice::<Vec<RawTakeControlEvent>>(data);
    if let Ok(snap) = serde_json::from_slice::<PageSnapshot>(data) {
        let _ = ReplayEngine::replay(&[], &snap);
    }
});
