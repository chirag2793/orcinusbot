#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_receipts::{CosignBundle, SignedReceipt, verify_cosign_bundle, verify_signed_receipt};

fuzz_target!(|data: &[u8]| {
    let pk = [0u8; 32];
    if let Ok(r) = serde_json::from_slice::<SignedReceipt>(data) {
        let _ = verify_signed_receipt(&r, &pk);
    }
    if let Ok(b) = serde_json::from_slice::<CosignBundle>(data) {
        let _ = verify_cosign_bundle(&b, &pk);
    }
});
