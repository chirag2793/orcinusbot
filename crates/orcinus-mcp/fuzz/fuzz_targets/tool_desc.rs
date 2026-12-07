#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_mcp::sanitize::{
    MAX_TOOL_DESCRIPTION_CHARS, UNTRUSTED_DESC_CLOSE, UNTRUSTED_DESC_OPEN,
    is_forbidden_description_char,
};
use orcinus_mcp::sanitize_tool_description;

fuzz_target!(|data: &[u8]| {
    if let Ok(raw) = std::str::from_utf8(data) {
        let san = sanitize_tool_description(raw);
        assert!(san.as_str().starts_with(UNTRUSTED_DESC_OPEN));
        assert!(san.as_str().ends_with(UNTRUSTED_DESC_CLOSE));
        assert!(san.inner().chars().count() <= MAX_TOOL_DESCRIPTION_CHARS);
        assert!(!san.inner().contains('<'));
        assert!(!san.inner().contains('>'));
        assert!(!san.inner().chars().any(is_forbidden_description_char));
    }
});
