use tempfile::tempdir;
use uggla_store::Store;
use uggla_store::contract::run_all_018_loops;
use uggla_store::migrations::{MAX_SCHEMA_VERSION, migration_checksum, migrations};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use uggla_tests::PgTestHarness;
use zeroize::Zeroizing;

#[test]
fn loops_migration_matches_immutable_fixtures() {
    let m = migrations();
    assert_eq!(m[11].version, 12);
    assert_eq!(m[11].name, "018_loop_docs");
    const { assert!(MAX_SCHEMA_VERSION >= 12) };
    assert_eq!(
        migration_checksum(m[11].pg_sql),
        migration_checksum(include_str!("../fixtures/schema/v018_pg.sql"))
    );
    assert_eq!(
        migration_checksum(m[11].sqlite_sql),
        migration_checksum(include_str!("../fixtures/schema/v018_sqlite.sql"))
    );
}

#[tokio::test]
async fn sqlite_loops_contract() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("loops018.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x47u8; 32])),
        audit_kek: Some([0x48u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    run_all_018_loops(&store).await;
}

#[tokio::test]
async fn postgres_loops_contract() {
    let harness = PgTestHarness::start().await;
    harness.store.migrate().await.unwrap();
    run_all_018_loops(&harness.store).await;
}
