#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_tools::tokenize::{SessionTokenMap, detect_pii_spans};

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = detect_pii_spans(s);
        let mut map = SessionTokenMap::new();
        let tok = map.tokenize(s);
        let _ = map.rehydrate(&tok);
    }
});
