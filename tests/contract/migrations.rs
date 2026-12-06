use orcinus_core::OrgId;
use orcinus_store::migrations::{MAX_SCHEMA_VERSION, migration_checksum, migrations};
use orcinus_store::{Store, StoreError, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use tempfile::tempdir;
use zeroize::Zeroizing;

#[test]
fn embedded_migrations_match_immutable_historic_v001_fixtures() {
    let m = migrations();
    assert!(!m.is_empty());
    assert_eq!(m[0].version, 1);

    let fixture_pg = include_str!("../fixtures/schema/v001_pg.sql");
    let fixture_sqlite = include_str!("../fixtures/schema/v001_sqlite.sql");

    assert_eq!(
        migration_checksum(m[0].pg_sql),
        migration_checksum(fixture_pg),
        "001_privacy_audit.sql (pg) diverged from immutable v001 fixture"
    );
    assert_eq!(
        migration_checksum(m[0].sqlite_sql),
        migration_checksum(fixture_sqlite),
        "001_privacy_audit.sql (sqlite) diverged from immutable v001 fixture"
    );
}

#[tokio::test]
async fn sqlite_migrations_are_forward_only_and_create_all_required_tables() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("mig.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x12u8; 32])),
        audit_kek: None,
        max_connections: 2,
    })
    .await
    .unwrap();

    store.migrate().await.unwrap();
    store.migrate().await.unwrap();

    for table in [
        "schema_migrations",
        "organizations",
        "subject_keys",
        "provider_zdr_policies",
        "retention_policies",
        "org_audit_keys",
        "audit",
    ] {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1")
                .bind(table)
                .fetch_one(store.pool())
                .await
                .unwrap();
        assert_eq!(count, 1, "missing table {table}");
    }

    // Tamper checksum in schema_migrations -> migrate() refuses with Conflict.
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 1")
        .bind(vec![0xFFu8; 32])
        .execute(store.pool())
        .await
        .unwrap();
    let mismatch = store
        .migrate()
        .await
        .expect_err("checksum mismatch must fail");
    assert!(matches!(mismatch, StoreError::Conflict(_)));

    // Restore valid checksum and insert future version -> SchemaTooNew.
    let valid_sum = migration_checksum(migrations()[0].sqlite_sql);
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 1")
        .bind(valid_sum.as_slice())
        .execute(store.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (?1, ?2, ?3)",
    )
    .bind((MAX_SCHEMA_VERSION + 1) as i64)
    .bind(vec![0u8; 32])
    .bind(audit::format_timestamp_rfc3339(chrono::Utc::now()))
    .execute(store.pool())
    .await
    .unwrap();

    let too_new = store.migrate().await.expect_err("newer schema must fail");
    assert_eq!(
        too_new,
        StoreError::SchemaTooNew {
            found: MAX_SCHEMA_VERSION + 1,
            max: MAX_SCHEMA_VERSION
        }
    );

    // Local single-org convenience binds constant LOCAL_ORG_ID.
    let local_scope = store.local_scope().await.unwrap();
    assert_eq!(local_scope.org_id(), orcinus_core::LOCAL_ORG_ID);
    assert_ne!(local_scope.org_id(), OrgId::new());
}
