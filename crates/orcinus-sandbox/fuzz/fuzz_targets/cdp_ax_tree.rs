#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_guest::browser::devtools::build_cdp_ax_json;
use orcinus_sandbox::cdp::{CdpBridge, parse_cdp_ax_tree};

fuzz_target!(|data: &[u8]| {
    let _ = parse_cdp_ax_tree("page-1", &["main-frame".into()], 1, data);
    let html = String::from_utf8_lossy(data);
    let raw = build_cdp_ax_json(&html, "main-frame");
    let mut bridge = CdpBridge::new();
    let _ = bridge.ingest_snapshot("page-1", &["main-frame".into()], &raw);
});
