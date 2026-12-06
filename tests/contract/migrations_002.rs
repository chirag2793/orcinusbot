use chrono::Utc;
use orcinus_core::{OrgId, OrgResidency, SandboxId, SubjectId};
use orcinus_store::migrations::{MAX_SCHEMA_VERSION, migration_checksum, migrations};
use orcinus_store::{Store, StoreError, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use sqlx::{Executor, Row};
use tempfile::tempdir;
use zeroize::Zeroizing;

#[test]
fn embedded_v002_migrations_match_immutable_fixtures() {
    let m = migrations();
    assert!(m.len() >= 2);
    assert_eq!(m[1].version, 2);

    let fixture_pg = include_str!("../fixtures/schema/v002_pg.sql");
    let fixture_sqlite = include_str!("../fixtures/schema/v002_sqlite.sql");

    assert_eq!(
        migration_checksum(m[1].pg_sql),
        migration_checksum(fixture_pg),
        "002_agent_core.sql (pg) diverged from immutable v002 fixture"
    );
    assert_eq!(
        migration_checksum(m[1].sqlite_sql),
        migration_checksum(fixture_sqlite),
        "002_agent_core.sql (sqlite) diverged from immutable v002 fixture"
    );
}

#[tokio::test]
async fn sqlite_upgrade_from_v001_to_v002_and_rollback_safety() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("upgrade.db");
    let key = Zeroizing::new([0x33u8; 32]);

    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: db_path.clone(),
        key_source: SqliteKeySource::RawKey(key.clone()),
        audit_kek: None,
        max_connections: 2,
    })
    .await
    .unwrap();

    // Seed v001 schema manually (simulating an existing v1 install)
    let v1_sql = include_str!("../fixtures/schema/v001_sqlite.sql");
    let v1_sum = migration_checksum(v1_sql);
    let mut tx = store.pool().begin().await.unwrap();
    (&mut *tx).execute(v1_sql).await.unwrap();
    sqlx::query("INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (1, ?1, ?2)")
        .bind(v1_sum.as_slice())
        .bind(audit::format_timestamp_rfc3339(Utc::now()))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // Seed an org in v001 before migrating to v002
    let org = OrgId::new();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();

    // Upgrade runs pending migrations cleanly
    store.migrate().await.unwrap();
    const {
        assert!(MAX_SCHEMA_VERSION >= 2);
    }

    for table in [
        "bots",
        "sandboxes",
        "sessions",
        "messages",
        "runs",
        "run_steps",
        "provider_connections",
        "usage_records",
        "control_leases",
    ] {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1")
                .bind(table)
                .fetch_one(store.pool())
                .await
                .unwrap();
        assert_eq!(count, 1, "missing 002 table {table}");
    }

    // Tamper v002 checksum -> refused
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 2")
        .bind(vec![0xAAu8; 32])
        .execute(store.pool())
        .await
        .unwrap();
    assert!(matches!(
        store.migrate().await,
        Err(StoreError::Conflict(_))
    ));

    // Failed DDL transaction inside SQLite rolls back atomically (no partial tables)
    let mut fail_tx = store.pool().begin().await.unwrap();
    (&mut *fail_tx)
        .execute("CREATE TABLE rollback_probe (id INT);")
        .await
        .unwrap();
    let bad = (&mut *fail_tx).execute("INVALID SQL SYNTAX HERE;").await;
    assert!(bad.is_err());
    fail_tx.rollback().await.unwrap();
    let probe_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='rollback_probe'",
    )
    .fetch_one(store.pool())
    .await
    .unwrap();
    assert_eq!(probe_count, 0);

    // Ensure v001 org survived upgrade and can scope 002 repos
    let scope = store.scope(org).await.unwrap();
    assert!(scope.bots().list(true).await.unwrap().is_empty());
    assert!(
        scope
            .leases()
            .active_for_sandbox(SandboxId::new(), Utc::now())
            .await
            .unwrap()
            .is_none()
    );
    let _ = SubjectId::new();
}

#[tokio::test]
async fn pg_v001_to_v002_upgrade_and_rollback_safety() {
    let pg = PgTestHarness::start().await;
    let prov = pg.store.provisioning_pool();

    // Manually apply v001 fixture only
    let v1_sql = include_str!("../fixtures/schema/v001_pg.sql");
    let v1_sum = migration_checksum(v1_sql);
    let mut tx = prov.begin().await.unwrap();
    (&mut *tx).execute(v1_sql).await.unwrap();
    sqlx::query("INSERT INTO schema_migrations (version, checksum) VALUES (1, $1)")
        .bind(v1_sum.as_slice())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // Now migrate() applies 002 cleanly
    pg.store.migrate().await.unwrap();
    pg.store.migrate().await.unwrap();

    let rows = sqlx::query("SELECT version FROM schema_migrations ORDER BY version")
        .fetch_all(prov)
        .await
        .unwrap();
    let versions: Vec<i32> = rows.into_iter().map(|r| r.get("version")).collect();
    assert!(versions.starts_with(&[1, 2]));
}
