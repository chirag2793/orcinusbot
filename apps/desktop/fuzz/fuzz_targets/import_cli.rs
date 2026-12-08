#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_import::reference_mode::scrub_cli_stderr;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = scrub_cli_stderr(text);
        let _ = serde_json::from_str::<Vec<serde_json::Value>>(text);
    }
});
