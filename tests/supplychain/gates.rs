use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

#[test]
fn ci_workflow_enforces_all_blocking_supply_chain_and_quality_gates() {
    let root = repo_root();
    let ci = fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("read ci.yml");
    let deny = fs::read_to_string(root.join("deny.toml")).expect("read deny.toml");

    for required in [
        "check-no-edition-cfg.sh",
        "cargo fmt --all -- --check",
        "cargo clippy --workspace --all-targets -- -D warnings",
        "edition-hosted",
        "edition-local",
        "cargo test --workspace",
        "cargo-deny-action",
        "audit-check",
        "trivy-action",
        "gitleaks git --redact",
        "semgrep-action",
        "git verify-commit",
        "macos-latest",
        "windows-latest",
        "ubuntu-latest",
    ] {
        assert!(
            ci.contains(required),
            "ci.yml missing required gate `{required}`"
        );
    }

    assert!(deny.contains("yanked = \"deny\""));
    assert!(deny.contains("unknown-registry = \"deny\""));
    assert!(deny.contains("wildcards = \"deny\""));
}
