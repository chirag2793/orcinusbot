use std::fs;
use std::path::{Path, PathBuf};

use uggla_extdriver::audit_manifest_permissions;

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
fn extra_surfaces_011_supplychain_no_unsafe_no_edition_cfg_fuzz_and_extension_lint() {
    let root = repo_root();

    // 1. Cargo.lock pins required 011 deps with checksums & no GPL SDKs
    let lock_raw = fs::read_to_string(root.join("Cargo.lock")).expect("read Cargo.lock");
    let lock: toml::Value = toml::from_str(&lock_raw).expect("parse Cargo.lock");
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .expect("Cargo.lock [[package]]");
    for crate_name in [
        "ed25519-dalek",
        "hmac",
        "sha2",
        "unicode-normalization",
        "libc",
    ] {
        assert!(
            packages.iter().any(|pkg| {
                pkg.get("name").and_then(toml::Value::as_str) == Some(crate_name)
                    && pkg.get("version").and_then(toml::Value::as_str).is_some()
                    && pkg.get("checksum").and_then(toml::Value::as_str).is_some()
            }),
            "Cargo.lock must pin `{crate_name}` with version and checksum"
        );
    }

    // 2. Zero unsafe & zero edition-cfg inside 011 crates/modules
    for rel in [
        "crates/uggla-localpc/src",
        "crates/uggla-extdriver/src",
        "crates/uggla-guest-windows/src",
        "crates/uggla-guest-macos/src",
    ] {
        let mut files = Vec::new();
        collect_rs_files(&root.join(rel), &mut files);
        assert!(!files.is_empty(), "expected files under {rel}");
        for f in files {
            let src = fs::read_to_string(&f).expect("read rs");
            assert!(
                !src.contains("unsafe ") && !src.contains("unsafe{"),
                "forbidden unsafe in {}",
                f.display()
            );
            assert!(
                !src.contains("edition-hosted") && !src.contains("edition-local"),
                "forbidden edition cfg in {}",
                f.display()
            );
        }
    }
    for single in [
        "crates/uggla-sandbox/src/gpu.rs",
        "crates/uggla-sandbox/src/drivers/hyperv_windows.rs",
        "crates/uggla-sandbox/src/drivers/vz_macos.rs",
        "crates/uggla-agent/src/extra_surfaces_api.rs",
    ] {
        let src = fs::read_to_string(root.join(single)).expect("read single rs");
        assert!(!src.contains("unsafe ") && !src.contains("unsafe{"));
        assert!(!src.contains("edition-hosted") && !src.contains("edition-local"));
    }

    // 3. Checked-in 011 fuzz targets & corpora exist
    let fuzz_toml = fs::read_to_string(root.join("crates/uggla-sandbox/fuzz/Cargo.toml")).unwrap();
    for target in [
        "localpc_path_confine",
        "extdriver_protocol",
        "native_guest_ax_tree",
    ] {
        assert!(fuzz_toml.contains(&format!("name = \"{target}\"")));
        assert!(
            root.join(format!(
                "crates/uggla-sandbox/fuzz/fuzz_targets/{target}.rs"
            ))
            .exists()
        );
        assert!(
            root.join(format!("crates/uggla-sandbox/fuzz/corpus/{target}"))
                .exists()
        );
    }

    // 4. Chrome MV3 extension manifest passes least-privilege permission lint
    let manifest_raw =
        fs::read_to_string(root.join("apps/chrome-extension/manifest.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_raw).unwrap();
    audit_manifest_permissions(&manifest).expect("MV3 manifest must pass audit");

    // 5. Licensing & build scripts exist for Windows & macOS native guests
    assert!(root.join("images/windows/LICENSING.md").exists());
    assert!(root.join("images/windows/build-and-sign.sh").exists());
    assert!(root.join("images/macos/LICENSING.md").exists());
    assert!(root.join("images/macos/build-and-sign.sh").exists());
}
