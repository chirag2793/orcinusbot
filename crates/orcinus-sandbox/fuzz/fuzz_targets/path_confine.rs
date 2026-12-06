#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;
use orcinus_guest::confine_path;

fuzz_target!(|data: &[u8]| {
    if let Ok(rel) = std::str::from_utf8(data) {
        let root = Path::new("/workspace");
        if let Ok(resolved) = confine_path(root, rel) {
            assert!(resolved.starts_with(root));
        }
    }
});
