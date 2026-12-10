#![no_main]

use libfuzzer_sys::fuzz_target;
use uggla_guest_macos::parse_accessibility_tree_json;
use uggla_guest_windows::parse_uia_tree_json;

fuzz_target!(|data: &[u8]| {
    let _ = parse_uia_tree_json(data);
    let _ = parse_accessibility_tree_json(data);
});
