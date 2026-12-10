use orcinus_store::Store;
use orcinus_store::contract::run_all_016_pages;
use orcinus_store::migrations::{migration_checksum, migrations};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use tempfile::tempdir;
use zeroize::Zeroizing;

#[test]
fn pages_migration_matches_immutable_fixtures() {
    let m = migrations();
    assert_eq!(m[8].version, 9);
    assert_eq!(m[8].name, "016_pages");
    assert_eq!(
        migration_checksum(m[8].pg_sql),
        migration_checksum(include_str!("../fixtures/schema/v016_pg.sql"))
    );
    assert_eq!(
        migration_checksum(m[8].sqlite_sql),
        migration_checksum(include_str!("../fixtures/schema/v016_sqlite.sql"))
    );
}

#[tokio::test]
async fn sqlite_pages_contract() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("pages016.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x43u8; 32])),
        audit_kek: Some([0x44u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    run_all_016_pages(&store).await;
}

#[tokio::test]
async fn postgres_pages_contract() {
    let harness = PgTestHarness::start().await;
    harness.store.migrate().await.unwrap();
    run_all_016_pages(&harness.store).await;
}
