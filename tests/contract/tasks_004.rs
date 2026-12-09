use orcinus_store::Store;
use orcinus_store::contract::run_all_004_tasks;
use orcinus_store::migrations::{migration_checksum, migrations};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use tempfile::tempdir;
use zeroize::Zeroizing;

#[test]
fn background_task_migration_matches_immutable_fixtures() {
    let m = migrations();
    assert_eq!(m[6].version, 7);
    assert_eq!(m[6].name, "004_background_tasks");
    assert_eq!(
        migration_checksum(m[6].pg_sql),
        migration_checksum(include_str!("../fixtures/schema/v004_pg.sql"))
    );
    assert_eq!(
        migration_checksum(m[6].sqlite_sql),
        migration_checksum(include_str!("../fixtures/schema/v004_sqlite.sql"))
    );
}

#[tokio::test]
async fn sqlite_background_task_contract() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("tasks004.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x41u8; 32])),
        audit_kek: Some([0x42u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    run_all_004_tasks(&store).await;
}

#[tokio::test]
async fn postgres_background_task_contract() {
    let harness = PgTestHarness::start().await;
    harness.store.migrate().await.unwrap();
    run_all_004_tasks(&harness.store).await;
}
