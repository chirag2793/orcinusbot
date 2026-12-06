#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_llm::adapters::anthropic::parse_anthropic_sse_event;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let mut lines = text.splitn(2, '\n');
        let ev = lines.next().unwrap_or("");
        let body = lines.next().unwrap_or(text);
        let _ = parse_anthropic_sse_event(ev, body);
    }
});
