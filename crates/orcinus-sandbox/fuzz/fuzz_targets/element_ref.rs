#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_sandbox::cdp::parse_element_ref_json;

fuzz_target!(|data: &[u8]| {
    let _ = parse_element_ref_json(data);
});
