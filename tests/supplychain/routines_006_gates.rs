use std::fs;
use std::path::{Path, PathBuf};

use orcinus_receipts::SignedReceipt;
use orcinus_receipts::sign::verify_signed_receipt;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }
    for entry in fs::read_dir(dir).expect("read_dir") {
        let entry = entry.expect("dir entry");
        let p = entry.path();
        if p.is_dir() {
            collect_rs_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

#[test]
fn routines_006_deps_pinned_in_cargo_lock_and_no_unsafe_or_edition_cfg() {
    let root = repo_root();
    let lock_raw = fs::read_to_string(root.join("Cargo.lock")).expect("read Cargo.lock");
    let lock: toml::Value = toml::from_str(&lock_raw).expect("parse Cargo.lock");
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .expect("Cargo.lock [[package]]");

    for crate_name in ["croner", "jiff", "ed25519-dalek", "ciborium", "hmac"] {
        let found = packages.iter().find(|pkg| {
            pkg.get("name").and_then(toml::Value::as_str) == Some(crate_name)
                && pkg.get("version").and_then(toml::Value::as_str).is_some()
                && pkg.get("checksum").and_then(toml::Value::as_str).is_some()
        });
        assert!(
            found.is_some(),
            "Cargo.lock must pin `{crate_name}` with explicit version and checksum"
        );
    }

    for krate in [
        "orcinus-scheduler",
        "orcinus-receipts",
        "orcinus-memory",
        "orcinus-skills",
        "orcinus-forecast",
        "orcinus-teach",
    ] {
        let src_dir = root.join("crates").join(krate).join("src");
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        assert!(!files.is_empty(), "empty src for {krate}");
        for f in files {
            let body = fs::read_to_string(&f).expect("read src");
            assert!(
                !body.contains("edition-hosted") && !body.contains("edition-local"),
                "forbidden edition cfg in {}",
                f.display()
            );
            assert!(
                !body.contains("unsafe {"),
                "unexpected unsafe block in {}",
                f.display()
            );
        }
    }
}

#[test]
fn tampered_receipt_and_forged_signature_fail_closed() {
    let bad_receipt = serde_json::json!({
        "version": 1,
        "id": uuid::Uuid::new_v4(),
        "entries_hash": "00".repeat(32),
        "final_hash": "00".repeat(32),
        "key_id": "forged",
        "algo": "ed25519",
        "signature_b64": "AAAA",
        "metadata": {
            "org_id": orcinus_core::OrgId::new(),
            "run_id": uuid::Uuid::new_v4(),
            "routine_id": null,
            "bot_id": uuid::Uuid::new_v4(),
            "step_count": 0,
            "created_at": "2026-12-08T12:00:00Z"
        },
        "entries": [],
        "created_at": "2026-12-08T12:00:00Z"
    });
    let r: SignedReceipt = serde_json::from_value(bad_receipt).unwrap();
    assert!(verify_signed_receipt(&r, &[0u8; 32]).is_err());
}
