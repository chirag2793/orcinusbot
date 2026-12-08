use chrono::Utc;
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_store::contract::run_all_006;
use orcinus_store::migrations::{MAX_SCHEMA_VERSION, migration_checksum, migrations};
use orcinus_store::{BotRecord, BotState, Store, StoreError, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::{PgTestHarness, pg_has_table};
use sqlx::Executor;
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

const TABLES_006: [&str; 12] = [
    "routines",
    "routine_fires",
    "webhook_deliveries",
    "memories",
    "skills",
    "skill_versions",
    "bot_skill_allow",
    "receipts",
    "event_subscriptions",
    "event_deliveries",
    "proposals",
    "teach_recordings",
];

#[test]
fn embedded_v006_migrations_match_immutable_fixtures() {
    let m = migrations();
    assert!(m.len() >= 5);
    assert_eq!(m[4].version, 5);
    assert_eq!(m[4].name, "006_routines_memory_skills");

    let fixture_pg = include_str!("../fixtures/schema/v006_pg.sql");
    let fixture_sqlite = include_str!("../fixtures/schema/v006_sqlite.sql");

    assert_eq!(
        migration_checksum(m[4].pg_sql),
        migration_checksum(fixture_pg),
        "006_routines_memory_skills.sql (pg) diverged from immutable v006 fixture"
    );
    assert_eq!(
        migration_checksum(m[4].sqlite_sql),
        migration_checksum(fixture_sqlite),
        "006_routines_memory_skills.sql (sqlite) diverged from immutable v006 fixture"
    );
}

#[tokio::test]
async fn sqlite_fresh_install_contract_immutability_checksum_and_rollback() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("fresh006.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x31u8; 32])),
        audit_kek: Some([0x41u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();

    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    const { assert!(MAX_SCHEMA_VERSION >= 5) };

    for table in TABLES_006 {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1")
                .bind(table)
                .fetch_one(store.pool())
                .await
                .unwrap();
        assert_eq!(count, 1, "missing 006 table {table}");
    }

    let org_a = OrgId::new();
    let org_b = OrgId::new();
    run_all_006(&store, org_a, org_b).await;

    // Immutability triggers on receipts and skill_versions refuse UPDATE/DELETE
    assert!(
        sqlx::query("UPDATE receipts SET key_id = 'tampered'")
            .execute(store.pool())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM receipts")
            .execute(store.pool())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE skill_versions SET content_ref = 'tampered'")
            .execute(store.pool())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM skill_versions")
            .execute(store.pool())
            .await
            .is_err()
    );

    // Failed DDL transaction rolls back cleanly
    let mut fail_tx = store.pool().begin().await.unwrap();
    (&mut *fail_tx)
        .execute("CREATE TABLE rollback_006_probe (id INT);")
        .await
        .unwrap();
    assert!(
        (&mut *fail_tx)
            .execute("CREATE TABLE bad_syntax (;")
            .await
            .is_err()
    );
    fail_tx.rollback().await.unwrap();
    let probe_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='rollback_006_probe'",
    )
    .fetch_one(store.pool())
    .await
    .unwrap();
    assert_eq!(probe_count, 0);

    // Checksum mismatch on v5 refused
    let orig_sum = migration_checksum(migrations()[4].sqlite_sql);
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 5")
        .bind(vec![0xDDu8; 32])
        .execute(store.pool())
        .await
        .unwrap();
    assert!(matches!(
        store.migrate().await,
        Err(StoreError::Conflict(_))
    ));

    // Restore valid checksum, then insert newer schema version -> SchemaTooNew
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 5")
        .bind(orig_sum.as_slice())
        .execute(store.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (?1, ?2, ?3)",
    )
    .bind((MAX_SCHEMA_VERSION + 1) as i64)
    .bind(vec![0u8; 32])
    .bind(audit::format_timestamp_rfc3339(Utc::now()))
    .execute(store.pool())
    .await
    .unwrap();
    assert_eq!(
        store.migrate().await.unwrap_err(),
        StoreError::SchemaTooNew {
            found: MAX_SCHEMA_VERSION + 1,
            max: MAX_SCHEMA_VERSION,
        }
    );
}

#[tokio::test]
async fn sqlite_upgrade_from_prior_schemas_v1_through_v5() {
    let v1_sql = include_str!("../fixtures/schema/v001_sqlite.sql");
    let v2_sql = include_str!("../fixtures/schema/v002_sqlite.sql");
    let v3_sql = include_str!("../fixtures/schema/v003_sqlite.sql");
    let v5_sql = include_str!("../fixtures/schema/v005_sqlite.sql");

    for (idx, fixtures) in [
        vec![(1i64, v1_sql)],
        vec![(1i64, v1_sql), (2i64, v2_sql)],
        vec![(1i64, v1_sql), (2i64, v2_sql), (3i64, v3_sql)],
        vec![
            (1i64, v1_sql),
            (2i64, v2_sql),
            (3i64, v3_sql),
            (4i64, v5_sql),
        ],
    ]
    .into_iter()
    .enumerate()
    {
        let dir = tempdir().unwrap();
        let store = SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join(format!("up_{idx}.db")),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x45u8 + idx as u8; 32])),
            audit_kek: Some([0x55u8 + idx as u8; 32]),
            max_connections: 2,
        })
        .await
        .unwrap();

        let mut tx = store.pool().begin().await.unwrap();
        for (ver, sql) in &fixtures {
            (&mut *tx).execute(*sql).await.unwrap();
            sqlx::query(
                "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (?1, ?2, ?3)",
            )
            .bind(*ver)
            .bind(migration_checksum(sql).as_slice())
            .bind(audit::format_timestamp_rfc3339(Utc::now()))
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();

        let org_a = OrgId::new();
        let org_b = OrgId::new();
        store.ensure_org(org_a, OrgResidency::Eu).await.unwrap();
        if fixtures.len() >= 2 {
            let scope_a = store.scope(org_a).await.unwrap();
            let now = audit::normalize_timestamp(Utc::now());
            scope_a
                .bots()
                .upsert(BotRecord {
                    id: Uuid::new_v4(),
                    org_id: org_a,
                    name: "pre-v6-bot".into(),
                    owner_subject: SubjectId::new(),
                    config: serde_json::json!({}),
                    state: BotState::Active,
                    created_at: now,
                    updated_at: now,
                })
                .await
                .unwrap();
        }

        store.migrate().await.unwrap();
        run_all_006(&store, org_a, org_b).await;
    }
}

#[tokio::test]
async fn postgres_006_contract_rls_immutability_and_differential_behavior() {
    let harness = PgTestHarness::start().await;
    harness.store.migrate().await.unwrap();
    harness.store.migrate().await.unwrap();

    for table in TABLES_006 {
        assert!(
            pg_has_table(&harness.admin_pool, table).await,
            "missing PG 006 table {table}"
        );
        let rls_enabled: bool = sqlx::query_scalar(
            "SELECT relrowsecurity AND relforcerowsecurity FROM pg_class WHERE relname = $1",
        )
        .bind(table)
        .fetch_one(&harness.admin_pool)
        .await
        .unwrap();
        assert!(rls_enabled, "RLS not forced on {table}");
    }

    let org_a = OrgId::new();
    let org_b = OrgId::new();
    run_all_006(&harness.store, org_a, org_b).await;

    // Without app.org_id, unprivileged role sees 0 rows across all 006 tables
    for table in TABLES_006 {
        let q = format!("SELECT COUNT(*) FROM {table}");
        let cnt: i64 = sqlx::query_scalar(&q)
            .fetch_one(harness.store.app_pool())
            .await
            .unwrap();
        assert_eq!(cnt, 0, "unscoped role must see 0 rows in {table}");
    }

    // Immutability triggers on PG receipts and skill_versions reject UPDATE/DELETE
    assert!(
        sqlx::query("UPDATE receipts SET key_id = 'tampered'")
            .execute(&harness.admin_pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM receipts")
            .execute(&harness.admin_pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE skill_versions SET content_ref = 'tampered'")
            .execute(&harness.admin_pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM skill_versions")
            .execute(&harness.admin_pool)
            .await
            .is_err()
    );

    // Verify checksum mismatch fails closed on PG
    let orig_sum = migration_checksum(migrations()[4].pg_sql);
    sqlx::query("UPDATE schema_migrations SET checksum = $1 WHERE version = 5")
        .bind(vec![0xABu8; 32])
        .execute(&harness.admin_pool)
        .await
        .unwrap();
    assert!(matches!(
        harness.store.migrate().await,
        Err(StoreError::Conflict(_))
    ));
    sqlx::query("UPDATE schema_migrations SET checksum = $1 WHERE version = 5")
        .bind(orig_sum.as_slice())
        .execute(&harness.admin_pool)
        .await
        .unwrap();

    // SchemaTooNew refusal on PG
    let next_ver = (MAX_SCHEMA_VERSION + 1) as i32;
    sqlx::query("INSERT INTO schema_migrations (version, checksum) VALUES ($1, $2)")
        .bind(next_ver)
        .bind(vec![0u8; 32])
        .execute(&harness.admin_pool)
        .await
        .unwrap();
    assert_eq!(
        harness.store.migrate().await.unwrap_err(),
        StoreError::SchemaTooNew {
            found: MAX_SCHEMA_VERSION + 1,
            max: MAX_SCHEMA_VERSION,
        }
    );
}
