use chrono::Utc;
use orcinus_core::{ActorId, OrgId, OrgResidency, SubjectId};
use orcinus_store::contract::run_all_005;
use orcinus_store::migrations::{MAX_SCHEMA_VERSION, migration_checksum, migrations};
use orcinus_store::{
    BotRecord, BotState, DekEnvelopeRecord, NewAudit, NewSecretRecord, Store, StoreError, audit,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::{PgTestHarness, pg_has_table};
use sqlx::{Executor, Row};
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

const TABLES_005: [&str; 6] = [
    "connector_listings",
    "connector_installs",
    "connector_grants",
    "connector_tool_risk",
    "connector_rate_state",
    "trust_roots",
];

#[test]
fn embedded_v005_migrations_match_immutable_fixtures() {
    let m = migrations();
    assert!(m.len() >= 4);
    assert_eq!(m[3].version, 4);
    assert_eq!(m[3].name, "005_connectors");

    let fixture_pg = include_str!("../fixtures/schema/v005_pg.sql");
    let fixture_sqlite = include_str!("../fixtures/schema/v005_sqlite.sql");

    assert_eq!(
        migration_checksum(m[3].pg_sql),
        migration_checksum(fixture_pg),
        "005_connectors.sql (pg) diverged from immutable v005 fixture"
    );
    assert_eq!(
        migration_checksum(m[3].sqlite_sql),
        migration_checksum(fixture_sqlite),
        "005_connectors.sql (sqlite) diverged from immutable v005 fixture"
    );
}

#[tokio::test]
async fn sqlite_fresh_install_contract_checksum_and_rollback() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("fresh005.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x21u8; 32])),
        audit_kek: Some([0x31u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();

    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    const { assert!(MAX_SCHEMA_VERSION >= 4) };

    for table in TABLES_005 {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1")
                .bind(table)
                .fetch_one(store.pool())
                .await
                .unwrap();
        assert_eq!(count, 1, "missing 005 table {table}");
    }

    let org_a = OrgId::new();
    let org_b = OrgId::new();
    store.ensure_org(org_a, OrgResidency::Eu).await.unwrap();
    store.ensure_org(org_b, OrgResidency::Other).await.unwrap();
    run_all_005(&store, org_a, org_b).await;

    // Failed DDL transaction rolls back atomically (no partial tables)
    let mut fail_tx = store.pool().begin().await.unwrap();
    (&mut *fail_tx)
        .execute("CREATE TABLE rollback_005_probe (id INT);")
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
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='rollback_005_probe'",
    )
    .fetch_one(store.pool())
    .await
    .unwrap();
    assert_eq!(probe_count, 0);

    // Checksum mismatch on v4 (005_connectors) refused
    let orig_sum = migration_checksum(migrations()[3].sqlite_sql);
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 4")
        .bind(vec![0xDDu8; 32])
        .execute(store.pool())
        .await
        .unwrap();
    assert!(matches!(
        store.migrate().await,
        Err(StoreError::Conflict(_))
    ));

    // Restore valid checksum, then insert newer schema version -> SchemaTooNew
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 4")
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
async fn sqlite_upgrade_from_every_prior_schema_with_existing_data() {
    let v1_sql = include_str!("../fixtures/schema/v001_sqlite.sql");
    let v2_sql = include_str!("../fixtures/schema/v002_sqlite.sql");
    let v3_sql = include_str!("../fixtures/schema/v003_sqlite.sql");

    // 1. Upgrade from v001 only
    {
        let dir = tempdir().unwrap();
        let store = SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("up_v1.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x41u8; 32])),
            audit_kek: Some([0x51u8; 32]),
            max_connections: 2,
        })
        .await
        .unwrap();

        let mut tx = store.pool().begin().await.unwrap();
        (&mut *tx).execute(v1_sql).await.unwrap();
        sqlx::query(
            "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (1, ?1, ?2)",
        )
        .bind(migration_checksum(v1_sql).as_slice())
        .bind(audit::format_timestamp_rfc3339(Utc::now()))
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();

        let org_a = OrgId::new();
        let org_b = OrgId::new();
        store.ensure_org(org_a, OrgResidency::Eu).await.unwrap();
        store.migrate().await.unwrap();
        store.ensure_org(org_b, OrgResidency::Other).await.unwrap();
        run_all_005(&store, org_a, org_b).await;
    }

    // 2. Upgrade from v001 + v002
    {
        let dir = tempdir().unwrap();
        let store = SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("up_v2.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x42u8; 32])),
            audit_kek: Some([0x52u8; 32]),
            max_connections: 2,
        })
        .await
        .unwrap();

        let mut tx = store.pool().begin().await.unwrap();
        (&mut *tx).execute(v1_sql).await.unwrap();
        (&mut *tx).execute(v2_sql).await.unwrap();
        for (ver, sql) in [(1i64, v1_sql), (2i64, v2_sql)] {
            sqlx::query(
                "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (?1, ?2, ?3)",
            )
            .bind(ver)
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
        store.migrate().await.unwrap();
        store.ensure_org(org_b, OrgResidency::Other).await.unwrap();
        run_all_005(&store, org_a, org_b).await;
    }

    // 3. Upgrade from v001 + v002 + v003 with existing bot, secret, and audit data
    {
        let dir = tempdir().unwrap();
        let store = SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("up_v3.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x43u8; 32])),
            audit_kek: Some([0x53u8; 32]),
            max_connections: 2,
        })
        .await
        .unwrap();

        let mut tx = store.pool().begin().await.unwrap();
        (&mut *tx).execute(v1_sql).await.unwrap();
        (&mut *tx).execute(v2_sql).await.unwrap();
        (&mut *tx).execute(v3_sql).await.unwrap();
        for (ver, sql) in [(1i64, v1_sql), (2i64, v2_sql), (3i64, v3_sql)] {
            sqlx::query(
                "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (?1, ?2, ?3)",
            )
            .bind(ver)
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
        let scope_a = store.scope(org_a).await.unwrap();
        let now = audit::normalize_timestamp(Utc::now());
        let sub = SubjectId::new();
        let bot_id = Uuid::new_v4();
        scope_a
            .bots()
            .upsert(BotRecord {
                id: bot_id,
                org_id: org_a,
                name: "pre-v5-bot".into(),
                owner_subject: sub,
                config: serde_json::json!({}),
                state: BotState::Active,
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
        let dek_id = Uuid::new_v4();
        scope_a
            .dek_envelopes()
            .upsert(DekEnvelopeRecord {
                key_id: dek_id,
                org_id: org_a,
                scope: "org".into(),
                subject_id: None,
                wrapped_dek: vec![1, 2, 3, 4],
                kek_ref: "local://pre-v5".into(),
                state: "active".into(),
                created_at: now,
                shredded_at: None,
            })
            .await
            .unwrap();
        let sec_id = Uuid::new_v4();
        scope_a
            .secrets()
            .put_sealed(NewSecretRecord {
                id: sec_id,
                org_id: org_a,
                handle: "pre-v5-secret".into(),
                kind: "api_key".into(),
                value_enc: vec![5, 6, 7, 8],
                key_id: dek_id,
                origin_pattern: "https://example.com".into(),
                created_at: now,
            })
            .await
            .unwrap();
        scope_a
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::new(),
                action_class: "pre_v5.event".into(),
                payload_hmac: [0x22u8; 32],
                created_at: Some(now),
            })
            .await
            .unwrap();

        // Upgrade to v005
        store.migrate().await.unwrap();
        store.migrate().await.unwrap();

        for table in TABLES_005 {
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
            )
            .bind(table)
            .fetch_one(store.pool())
            .await
            .unwrap();
            assert_eq!(count, 1, "missing 005 table {table}");
        }

        // Pre-v5 bot, secret, and audit chain survived intact
        assert!(scope_a.bots().get(bot_id).await.unwrap().is_some());
        assert!(
            scope_a
                .secrets()
                .get_sealed_by_id(sec_id)
                .await
                .unwrap()
                .is_some()
        );
        assert!(scope_a.audit().verify(1).await.unwrap().is_valid());

        store.ensure_org(org_b, OrgResidency::Other).await.unwrap();
        run_all_005(&store, org_a, org_b).await;
    }
}

#[tokio::test]
async fn pg_v001_v002_v003_to_v005_upgrade_rls_and_rollback() {
    let pg = PgTestHarness::start().await;
    let prov = pg.store.provisioning_pool();

    let v1_sql = include_str!("../fixtures/schema/v001_pg.sql");
    let v2_sql = include_str!("../fixtures/schema/v002_pg.sql");
    let v3_sql = include_str!("../fixtures/schema/v003_pg.sql");
    let mut tx = prov.begin().await.unwrap();
    (&mut *tx).execute(v1_sql).await.unwrap();
    (&mut *tx).execute(v2_sql).await.unwrap();
    (&mut *tx).execute(v3_sql).await.unwrap();
    for (ver, sql) in [(1i32, v1_sql), (2i32, v2_sql), (3i32, v3_sql)] {
        let sum = migration_checksum(sql);
        sqlx::query("INSERT INTO schema_migrations (version, checksum) VALUES ($1, $2)")
            .bind(ver)
            .bind(sum.as_slice())
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();

    // Upgrade applies version 4 (005_connectors) cleanly and is idempotent
    pg.store.migrate().await.unwrap();
    pg.store.migrate().await.unwrap();

    for table in TABLES_005 {
        assert!(
            pg_has_table(&pg.admin_pool, table).await,
            "missing PG table {table}"
        );
    }

    let rows = sqlx::query("SELECT version FROM schema_migrations ORDER BY version")
        .fetch_all(prov)
        .await
        .unwrap();
    let versions: Vec<i32> = rows.into_iter().map(|r| r.get("version")).collect();
    assert!(versions.starts_with(&[1, 2, 3, 4]));

    let org_a = OrgId::new();
    let org_b = OrgId::new();
    pg.store.ensure_org(org_a, OrgResidency::Eu).await.unwrap();
    pg.store
        .ensure_org(org_b, OrgResidency::Other)
        .await
        .unwrap();
    run_all_005(&pg.store, org_a, org_b).await;

    // Verify RLS is enabled and forced on tenant-scoped 005 tables and fails closed without app.org_id
    let raw_app = pg.connect_raw_app_pool().await;
    for table in [
        "connector_installs",
        "connector_grants",
        "connector_tool_risk",
        "connector_rate_state",
    ] {
        let rls_row = sqlx::query(
            "SELECT c.relrowsecurity, c.relforcerowsecurity
             FROM pg_class c
             JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = 'public' AND c.relname = $1",
        )
        .bind(table)
        .fetch_one(&pg.admin_pool)
        .await
        .unwrap();
        let enabled: bool = rls_row.get("relrowsecurity");
        let forced: bool = rls_row.get("relforcerowsecurity");
        assert!(enabled && forced, "RLS not enabled+forced on {table}");

        let count: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&raw_app)
            .await
            .unwrap();
        assert_eq!(count, 0, "unscoped app query on {table} must see 0 rows");
    }

    // Failed DDL transaction in PG rolls back cleanly
    let mut fail_tx = prov.begin().await.unwrap();
    (&mut *fail_tx)
        .execute("CREATE TABLE pg_rollback_005_probe (id INT)")
        .await
        .unwrap();
    assert!(
        (&mut *fail_tx)
            .execute("CREATE TABLE bad_pg_syntax (")
            .await
            .is_err()
    );
    fail_tx.rollback().await.unwrap();
    assert!(!pg_has_table(&pg.admin_pool, "pg_rollback_005_probe").await);

    // Tamper v4 checksum -> refused
    sqlx::query("UPDATE schema_migrations SET checksum = $1 WHERE version = 4")
        .bind(vec![0xEEu8; 32])
        .execute(prov)
        .await
        .unwrap();
    assert!(matches!(
        pg.store.migrate().await,
        Err(StoreError::Conflict(_))
    ));
}
