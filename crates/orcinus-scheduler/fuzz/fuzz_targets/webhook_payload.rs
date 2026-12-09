#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_scheduler::triggers::webhook::verify_webhook_signature;

fuzz_target!(|data: &[u8]| {
    if let Ok(sig) = std::str::from_utf8(data) {
        let _ = verify_webhook_signature(b"fuzz-secret", 1_700_000_000, data, sig, 1_700_000_010, 300);
    }
});
