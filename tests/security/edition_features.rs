use std::path::PathBuf;
use std::process::Command;

#[test]
fn dual_edition_guard_macro_fails_to_compile() {
    let t = trybuild::TestCases::new();
    t.compile_fail("security/ui/both_editions.rs");
}

#[test]
fn binaries_reject_both_edition_features() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let target_dir = workspace_root.join("target").join("edition-conflict-check");

    for pkg in ["server-hosted", "server-local"] {
        let output = Command::new(&cargo)
            .current_dir(&workspace_root)
            .args([
                "check",
                "-p",
                pkg,
                "--no-default-features",
                "--features",
                "edition-hosted,edition-local",
                "--target-dir",
            ])
            .arg(&target_dir)
            .output()
            .expect("invoke cargo check");

        assert!(
            !output.status.success(),
            "expected `{pkg}` with both edition features to fail compilation"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("mutually exclusive"),
            "expected mutually exclusive error for `{pkg}`, got:\n{stderr}"
        );
    }
}
