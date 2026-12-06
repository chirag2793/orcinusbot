#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_sandbox::cdp::parse_cdp_ax_tree;

fuzz_target!(|data: &[u8]| {
    let _ = parse_cdp_ax_tree("page-fuzz", &["frame-main".into()], 1, data);
});
