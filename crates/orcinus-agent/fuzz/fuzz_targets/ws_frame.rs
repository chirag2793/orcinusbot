#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_agent::parse_ws_client_frame;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = parse_ws_client_frame(text);
    }
});
