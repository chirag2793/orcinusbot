#![no_main]
use ed25519_dalek::SigningKey;
use libfuzzer_sys::fuzz_target;
use orcinus_sandbox::guest_catalog::{GuestCatalog, GuestImageVerifier};

fuzz_target!(|data: &[u8]| {
    let key = SigningKey::from_bytes(&[0x11u8; 32]).verifying_key();
    let verifier = GuestImageVerifier::new(key, "/tmp/orcinus-fuzz-cache");
    if let Ok(catalog) = serde_json::from_slice::<GuestCatalog>(data) {
        let _ = verifier.verify_catalog(&catalog);
    }
});
