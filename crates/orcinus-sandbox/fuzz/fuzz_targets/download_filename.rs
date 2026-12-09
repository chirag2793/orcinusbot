#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_guest::browser::files::{sanitize_file_name, validate_file_size};

fuzz_target!(|data: &[u8]| {
    let name = String::from_utf8_lossy(data);
    let _ = sanitize_file_name(&name);
    let _ = validate_file_size(data);
});
