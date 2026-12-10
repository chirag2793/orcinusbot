use std::fs;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use tempfile::tempdir;
use uggla_extdriver::{ExtMessage, decode_native_frame, encode_native_frame};
use uggla_guest_macos::parse_accessibility_tree_json;
use uggla_guest_windows::parse_uia_tree_json;
use uggla_localpc::resolve_confined_path;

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
fn fuzz_011_targets_never_panic_on_malformed_inputs() {
    let mut rng = StdRng::seed_from_u64(0x0011_F022);
    let dir = tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();

    let path_seed =
        include_bytes!("../../crates/uggla-sandbox/fuzz/corpus/localpc_path_confine/seed_ok.txt");
    let ext_seed =
        include_bytes!("../../crates/uggla-sandbox/fuzz/corpus/extdriver_protocol/seed_act.json");
    let uia_seed =
        include_bytes!("../../crates/uggla-sandbox/fuzz/corpus/native_guest_ax_tree/seed_uia.json");
    let ax_seed =
        include_bytes!("../../crates/uggla-sandbox/fuzz/corpus/native_guest_ax_tree/seed_ax.json");

    for _ in 0..512 {
        let p = mutate_bytes(&mut rng, path_seed);
        if let Ok(s) = std::str::from_utf8(&p)
            && let Ok(resolved) = resolve_confined_path(&root, s, false)
        {
            assert!(resolved.starts_with(&root));
        }

        let e = mutate_bytes(&mut rng, ext_seed);
        let _ = decode_native_frame(&e);
        let _ = serde_json::from_slice::<ExtMessage>(&e);

        let u = mutate_bytes(&mut rng, uia_seed);
        let _ = parse_uia_tree_json(&u);

        let a = mutate_bytes(&mut rng, ax_seed);
        let _ = parse_accessibility_tree_json(&a);
    }
}

#[test]
fn fuzz_011_corpus_seeds_still_parse() {
    let dir = tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    let rel =
        include_str!("../../crates/uggla-sandbox/fuzz/corpus/localpc_path_confine/seed_ok.txt");
    assert!(resolve_confined_path(&root, rel, false).is_ok());

    let msg: ExtMessage = serde_json::from_str(include_str!(
        "../../crates/uggla-sandbox/fuzz/corpus/extdriver_protocol/seed_act.json"
    ))
    .unwrap();
    let framed = encode_native_frame(&msg).unwrap();
    assert!(decode_native_frame(&framed).is_ok());

    assert!(
        parse_uia_tree_json(include_bytes!(
            "../../crates/uggla-sandbox/fuzz/corpus/native_guest_ax_tree/seed_uia.json"
        ))
        .is_ok()
    );
    assert!(
        parse_accessibility_tree_json(include_bytes!(
            "../../crates/uggla-sandbox/fuzz/corpus/native_guest_ax_tree/seed_ax.json"
        ))
        .is_ok()
    );
}
