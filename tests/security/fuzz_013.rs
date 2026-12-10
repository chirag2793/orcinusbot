use orcinus_guest::browser::devtools::build_cdp_ax_json;
use orcinus_guest::browser::files::{sanitize_file_name, validate_file_size};
use orcinus_sandbox::cdp::{CdpBridge, parse_cdp_ax_tree};
use orcinus_sandbox::egress::{domain_permitted, parse_host_port, parse_http_proxy_url};
use orcinus_sandbox::protocol::read_frame;
use orcinus_sandbox::stream::StreamClientMessage;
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
fn fuzz_013_targets_never_panic_on_malformed_inputs() {
    let mut rng = StdRng::seed_from_u64(0x0013_F022);
    let html_seed =
        include_bytes!("../../crates/orcinus-sandbox/fuzz/corpus/cdp_ax_tree/seed_1.html");
    let proxy_seed =
        include_bytes!("../../crates/orcinus-sandbox/fuzz/corpus/proxy_request_line/seed_1.txt");
    let file_seed =
        include_bytes!("../../crates/orcinus-sandbox/fuzz/corpus/download_filename/seed_1.txt");
    let frame_seed =
        include_bytes!("../../crates/orcinus-sandbox/fuzz/corpus/host_guest_frame/seed_1.json");

    let rt = tokio::runtime::Runtime::new().unwrap();
    for _ in 0..512 {
        let html_bytes = mutate_bytes(&mut rng, html_seed);
        let _ = parse_cdp_ax_tree("page-1", &["main-frame".into()], 1, &html_bytes);
        let html_lossy = String::from_utf8_lossy(&html_bytes);
        let ax_json = build_cdp_ax_json(&html_lossy, "main-frame");
        let mut bridge = CdpBridge::new();
        let _ = bridge.ingest_snapshot("page-1", &["main-frame".into()], &ax_json);

        let proxy_bytes = mutate_bytes(&mut rng, proxy_seed);
        let proxy_lossy = String::from_utf8_lossy(&proxy_bytes);
        let _ = parse_host_port(&proxy_lossy, 443);
        let _ = parse_http_proxy_url(&proxy_lossy);
        let _ = domain_permitted(
            &proxy_lossy,
            &["example.org".into()],
            &["bad.example.org".into()],
        );

        let file_bytes = mutate_bytes(&mut rng, file_seed);
        let file_lossy = String::from_utf8_lossy(&file_bytes);
        let _ = sanitize_file_name(&file_lossy);
        let _ = validate_file_size(&file_bytes);

        let frame_bytes = mutate_bytes(&mut rng, frame_seed);
        let mut framed = (frame_bytes.len() as u32).to_be_bytes().to_vec();
        framed.extend_from_slice(&frame_bytes);
        let mut slice = framed.as_slice();
        let _ = rt.block_on(read_frame(&mut slice));
        let _ = serde_json::from_slice::<StreamClientMessage>(&frame_bytes);
    }
}

#[test]
fn fuzz_013_corpus_seeds_parse_cleanly() {
    let html = include_str!("../../crates/orcinus-sandbox/fuzz/corpus/cdp_ax_tree/seed_1.html");
    let raw = build_cdp_ax_json(html, "main-frame");
    let mut bridge = CdpBridge::new();
    let snap = bridge
        .ingest_snapshot("page-1", &["main-frame".into()], &raw)
        .expect("seed html ax snapshot");
    assert!(!snap.nodes.is_empty());

    let proxy =
        include_str!("../../crates/orcinus-sandbox/fuzz/corpus/proxy_request_line/seed_1.txt");
    assert!(parse_http_proxy_url(proxy).is_some());

    let fname =
        include_str!("../../crates/orcinus-sandbox/fuzz/corpus/download_filename/seed_1.txt");
    assert!(sanitize_file_name(fname).is_ok());

    let frame =
        include_str!("../../crates/orcinus-sandbox/fuzz/corpus/host_guest_frame/seed_1.json");
    assert!(serde_json::from_str::<StreamClientMessage>(frame).is_ok());
}
