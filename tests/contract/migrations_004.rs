//! Contract verification for Spec 004 (`004-web-ui`).
//!
//! The web UI added no tables until background tasks (US11), which own the single `v004`
//! migration. This suite verifies the data model says so and that older fixtures remain.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

#[test]
fn web_ui_owns_only_the_background_task_table_and_fixtures_remain_immutable() {
    let root = repo_root();
    let data_model = fs::read_to_string(root.join("specs/004-web-ui/data-model.md"))
        .expect("read data-model.md");
    assert!(
        data_model.contains("One relational table: `background_tasks`"),
        "004 data-model.md unexpectedly specifies other tables"
    );

    let schema_dir = root.join("tests/fixtures/schema");
    for version in ["v001", "v002", "v003", "v004"] {
        for dialect in ["pg", "sqlite"] {
            let path = schema_dir.join(format!("{version}_{dialect}.sql"));
            assert!(
                path.exists(),
                "missing immutable fixture {}",
                path.display()
            );
        }
    }
    for dialect in ["pg", "sqlite"] {
        let sql = fs::read_to_string(schema_dir.join(format!("v004_{dialect}.sql")))
            .expect("read v004 fixture");
        assert_eq!(sql.matches("CREATE TABLE").count(), 1);
    }
}
