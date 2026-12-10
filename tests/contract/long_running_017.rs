use tempfile::tempdir;
use uggla_store::Store;
use uggla_store::contract::run_all_017_long_running;
use uggla_store::migrations::{migration_checksum, migrations};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use uggla_tests::PgTestHarness;
use zeroize::Zeroizing;

#[test]
fn long_running_migration_matches_immutable_fixtures() {
    let m = migrations();
    assert_eq!(m[9].version, 10);
    assert_eq!(m[9].name, "017_long_running");
    assert_eq!(
        migration_checksum(m[9].pg_sql),
        migration_checksum(include_str!("../fixtures/schema/v017_pg.sql"))
    );
    assert_eq!(
        migration_checksum(m[9].sqlite_sql),
        migration_checksum(include_str!("../fixtures/schema/v017_sqlite.sql"))
    );
}

#[tokio::test]
async fn sqlite_long_running_contract() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("long017.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x45u8; 32])),
        audit_kek: Some([0x46u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    run_all_017_long_running(&store).await;
}

#[tokio::test]
async fn postgres_long_running_contract() {
    let harness = PgTestHarness::start().await;
    harness.store.migrate().await.unwrap();
    run_all_017_long_running(&harness.store).await;
}
