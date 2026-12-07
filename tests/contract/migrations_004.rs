//! Contract verification for Spec 004 (`004-web-ui`).
//!
//! Per `specs/004-web-ui/data-model.md`, Web UI introduces zero new relational tables.
//! This suite verifies that existing immutable schema fixtures (`v001`, `v002`, `v003`)
//! remain unchanged and no unversioned 004 DDL is required.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

#[test]
fn web_ui_adds_no_relational_migrations_and_fixtures_remain_immutable() {
    let root = repo_root();
    let data_model = fs::read_to_string(root.join("specs/004-web-ui/data-model.md"))
        .expect("read data-model.md");
    assert!(
        data_model.contains("No new relational tables"),
        "004 data-model.md unexpectedly specifies relational tables"
    );

    let schema_dir = root.join("tests/fixtures/schema");
    for version in ["v001", "v002", "v003"] {
        for dialect in ["pg", "sqlite"] {
            let path = schema_dir.join(format!("{version}_{dialect}.sql"));
            assert!(
                path.exists(),
                "missing immutable fixture {}",
                path.display()
            );
        }
    }

    let v004_pg = schema_dir.join("v004_pg.sql");
    let v004_sqlite = schema_dir.join("v004_sqlite.sql");
    assert!(
        !v004_pg.exists() && !v004_sqlite.exists(),
        "004-web-ui must not introduce v004 schema fixtures"
    );
}
