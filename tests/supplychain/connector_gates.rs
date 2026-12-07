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
fn connector_dependencies_are_pinned_in_cargo_lock_and_licenses_allowed_in_deny_toml() {
    let root = repo_root();
    let lock_raw = fs::read_to_string(root.join("Cargo.lock")).expect("read Cargo.lock");
    let lock: toml::Value = toml::from_str(&lock_raw).expect("parse Cargo.lock");
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .expect("Cargo.lock [[package]] array");

    for crate_name in [
        "rmcp",
        "oauth2",
        "ed25519-dalek",
        "governor",
        "jsonschema",
        "toml",
    ] {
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

    let deny_raw = fs::read_to_string(root.join("deny.toml")).expect("read deny.toml");
    let deny: toml::Value = toml::from_str(&deny_raw).expect("parse deny.toml");
    let allowed_licenses: Vec<&str> = deny
        .get("licenses")
        .and_then(|licenses| licenses.get("allow"))
        .and_then(toml::Value::as_array)
        .expect("deny.toml [licenses].allow")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();

    for lic in ["Apache-2.0", "MIT", "BSD-3-Clause"] {
        assert!(
            allowed_licenses.contains(&lic),
            "deny.toml [licenses].allow must include `{lic}`"
        );
    }
}

#[test]
fn connector_crates_forbid_and_contain_zero_unsafe_code() {
    let root = repo_root();
    let root_cargo = fs::read_to_string(root.join("Cargo.toml")).expect("read root Cargo.toml");
    assert!(
        root_cargo.contains("unsafe_code = \"forbid\""),
        "workspace lints must forbid unsafe_code"
    );

    for crate_dir in [
        "crates/orcinus-mcp",
        "crates/orcinus-mcp-first",
        "crates/orcinus-search",
        "crates/orcinus-mcp-kit",
    ] {
        let cargo_path = root.join(crate_dir).join("Cargo.toml");
        let cargo_raw = fs::read_to_string(&cargo_path).expect("read crate Cargo.toml");
        let parsed: toml::Value = toml::from_str(&cargo_raw).expect("parse crate Cargo.toml");
        assert_eq!(
            parsed
                .get("lints")
                .and_then(|lints| lints.get("workspace"))
                .and_then(toml::Value::as_bool),
            Some(true),
            "{crate_dir}/Cargo.toml must inherit [lints] workspace = true"
        );

        let mut rs_files = Vec::new();
        collect_rs_files(&root.join(crate_dir).join("src"), &mut rs_files);
        for file in rs_files {
            let src = fs::read_to_string(&file).expect("read rust source");
            assert!(
                !src.contains("unsafe ") && !src.contains("unsafe{"),
                "unexpected unsafe keyword in {}",
                file.display()
            );
        }
    }
}

#[test]
fn ci_and_nightly_workflows_enforce_005_connector_gates() {
    let root = repo_root();
    let ci = fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("read ci.yml");
    let nightly =
        fs::read_to_string(root.join(".github/workflows/nightly.yml")).expect("read nightly.yml");

    for required_ci in [
        "orcinus-mcp",
        "orcinus-mcp-first",
        "orcinus-search",
        "orcinus-mcp-kit",
        "connector-conformance",
        "fuzz_005",
        "egress_005",
        "leak_canaries_005",
        "failure_injection_005",
    ] {
        assert!(
            ci.contains(required_ci),
            "ci.yml missing 005 connector gate `{required_ci}`"
        );
    }

    for required_nightly in [
        "fuzz-005:",
        "nightly-005-connectors:",
        "deferred-005-tracks:",
        "nightly-005-connectors",
        "@chirag2793",
    ] {
        assert!(
            nightly.contains(required_nightly),
            "nightly.yml missing 005 connector gate `{required_nightly}`"
        );
    }
}
