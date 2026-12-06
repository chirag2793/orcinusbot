#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_llm::adapters::gemini::parse_gemini_sse_data;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = parse_gemini_sse_data(text);
    }
});
