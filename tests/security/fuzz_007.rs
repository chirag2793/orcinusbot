use ed25519_dalek::SigningKey;
use orcinus_desktop::ipc::{IpcAuthGuard, IpcRequest};
use orcinus_desktop::updater::UpdateManifest;
use orcinus_import::reference_mode::scrub_cli_stderr;
use orcinus_sandbox::guest_catalog::{GuestCatalog, GuestImageVerifier};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

fn mutate_bytes(rng: &mut StdRng, seed: &[u8]) -> Vec<u8> {
    let mut out = seed.to_vec();
    for _ in 0..rng.gen_range(1..=6) {
        if out.is_empty() || rng.gen_bool(0.25) {
            out.push(rng.r#gen());
        } else {
            let idx = rng.gen_range(0..out.len());
            out[idx] ^= rng.r#gen::<u8>().max(1);
        }
    }
    out
}

#[test]
fn fuzz_007_targets_never_panic_on_malformed_inputs() {
    let mut rng = StdRng::seed_from_u64(0x0007_F022);
    let key = SigningKey::from_bytes(&[0x44u8; 32]).verifying_key();
    let verifier = GuestImageVerifier::new(key, "/tmp/orcinus-fuzz-007");
    let guard = IpcAuthGuard::new([0x99u8; 32]);

    let manifest_seed = br#"{"version":"0.7.1","channel":"stable","pub_date":"2026-06-01T00:00:00Z","url":"https://releases.orcinus.io/x","sha256":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],"signature":[]}"#;
    let catalog_seed = br#"{"version":1,"images":[],"signature":[]}"#;
    let ipc_seed = br#"{"command":"get_health","origin":"tauri://localhost","host":"tauri.localhost","bearer_token":"bad","payload":{}}"#;
    let cli_seed =
        br#"error: auth failed for sk-ant-canary1234567890abcdef and op://Vault/Item/pw"#;

    for _ in 0..512 {
        let m_bytes = mutate_bytes(&mut rng, manifest_seed);
        let _ = serde_json::from_slice::<UpdateManifest>(&m_bytes);

        let c_bytes = mutate_bytes(&mut rng, catalog_seed);
        if let Ok(cat) = serde_json::from_slice::<GuestCatalog>(&c_bytes) {
            assert!(verifier.verify_catalog(&cat).is_err());
        }

        let i_bytes = mutate_bytes(&mut rng, ipc_seed);
        if let Ok(req) = serde_json::from_slice::<IpcRequest>(&i_bytes) {
            let _ = guard.dispatch(&req);
        }

        let s_bytes = mutate_bytes(&mut rng, cli_seed);
        let lossy = String::from_utf8_lossy(&s_bytes);
        let _ = scrub_cli_stderr(&lossy);
    }
}

/// A stale seed would silently leave the fuzzers exploring only parse errors.
#[test]
fn fuzz_007_corpus_seeds_still_parse() {
    serde_json::from_str::<UpdateManifest>(include_str!(
        "../../apps/desktop/fuzz/corpus/update_manifest/seed_stable.json"
    ))
    .unwrap();
    serde_json::from_str::<GuestCatalog>(include_str!(
        "../../apps/desktop/fuzz/corpus/guest_catalog/seed_one_image.json"
    ))
    .unwrap();
    let request = serde_json::from_str::<IpcRequest>(include_str!(
        "../../apps/desktop/fuzz/corpus/ipc_message/seed_health.json"
    ))
    .unwrap();
    assert!(IpcAuthGuard::new([0x22u8; 32]).authorize(&request).is_ok());
}
