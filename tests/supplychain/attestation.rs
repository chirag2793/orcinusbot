use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

#[test]
fn release_workflow_requires_gates_before_attestation_sboms_and_publish() {
    let root = repo_root();
    let release =
        fs::read_to_string(root.join(".github/workflows/release.yml")).expect("read release.yml");
    let signing_doc =
        fs::read_to_string(root.join("docs/release-signing.md")).expect("read release-signing.md");

    assert!(release.contains("actions/attest-build-provenance"));
    assert!(release.contains("cargo sbom --output-format cyclone_dx_json_1_4"));
    assert!(release.contains("spdx-json"));
    assert!(release.contains("needs: [verify-gates]"));
    assert!(
        release.contains("needs: [verify-gates, build-and-attest, desktop-installers, vm-matrix]")
    );
    assert!(release.contains("cosign sign"));
    assert!(signing_doc.contains("gh attestation verify"));
}
