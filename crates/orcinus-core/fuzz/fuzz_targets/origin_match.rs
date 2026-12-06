#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_core::origin::{normalize_origin, origin_matches};

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let mut parts = s.splitn(2, '\n');
        let bound = parts.next().unwrap_or("");
        let cand = parts.next().unwrap_or(bound);
        let _ = normalize_origin(bound);
        let _ = origin_matches(bound, cand);
    }
});
