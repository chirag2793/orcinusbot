use std::fs;
use std::path::{Path, PathBuf};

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
fn desktop_007_supplychain_pins_no_gpl_no_unsafe_and_checked_in_fuzz_targets() {
    let root = repo_root();
    let lock_raw = fs::read_to_string(root.join("Cargo.lock")).expect("read Cargo.lock");
    let lock: toml::Value = toml::from_str(&lock_raw).expect("parse Cargo.lock");
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .expect("Cargo.lock [[package]]");

    for crate_name in ["ed25519-dalek", "sha2", "subtle", "zeroize", "regex"] {
        let found = packages.iter().find(|pkg| {
            pkg.get("name").and_then(toml::Value::as_str) == Some(crate_name)
                && pkg.get("version").and_then(toml::Value::as_str).is_some()
                && pkg.get("checksum").and_then(toml::Value::as_str).is_some()
        });
        assert!(
            found.is_some(),
            "Cargo.lock must pin `{crate_name}` with version and checksum"
        );
    }

    // Zero GPL password-manager SDK crates linked into workspace
    for pkg in packages {
        let name = pkg.get("name").and_then(toml::Value::as_str).unwrap_or("");
        assert!(
            !name.contains("bitwarden-sdk") && !name.contains("1password-sdk"),
            "forbidden third-party password manager SDK linked: {name}"
        );
    }

    // Zero unsafe blocks in 007 crates & desktop shell
    for rel in [
        "apps/desktop/src-tauri/src",
        "crates/orcinus-stt/src",
        "crates/orcinus-import/src",
        "crates/orcinus-redactor/src",
        "crates/orcinus-sandbox/src/drivers",
    ] {
        let mut files = Vec::new();
        collect_rs_files(&root.join(rel), &mut files);
        assert!(!files.is_empty(), "expected files under {rel}");
        for f in files {
            let src = fs::read_to_string(&f).expect("read rs");
            assert!(
                !src.contains("unsafe ") && !src.contains("unsafe{"),
                "unexpected unsafe block in {}",
                f.display()
            );
        }
    }

    // Zero edition-hosted/edition-local cfgs under crates/
    for rel in [
        "crates/orcinus-stt/src",
        "crates/orcinus-import/src",
        "crates/orcinus-redactor/src",
        "crates/orcinus-sandbox/src/drivers",
    ] {
        let mut files = Vec::new();
        collect_rs_files(&root.join(rel), &mut files);
        for f in files {
            let src = fs::read_to_string(&f).expect("read rs");
            assert!(
                !src.contains("edition-hosted") && !src.contains("edition-local"),
                "forbidden edition cfg inside {}",
                f.display()
            );
        }
    }

    // Checked-in fuzz targets exist (T038)
    let fuzz_toml = fs::read_to_string(root.join("apps/desktop/fuzz/Cargo.toml")).unwrap();
    for target in [
        "update_manifest",
        "guest_catalog",
        "import_cli",
        "ipc_message",
    ] {
        assert!(
            fuzz_toml.contains(target),
            "missing fuzz target {target} in apps/desktop/fuzz/Cargo.toml"
        );
        assert!(
            root.join(format!("apps/desktop/fuzz/fuzz_targets/{target}.rs"))
                .exists(),
            "missing fuzz_targets/{target}.rs"
        );
    }

    // Least-privilege desktop capability file refuses unrestricted shell/fs grants
    let cap =
        fs::read_to_string(root.join("apps/desktop/src-tauri/capabilities/default.json")).unwrap();
    assert!(!cap.contains("shell:allow-execute"));
    assert!(!cap.contains("fs:allow-read-all"));
}
