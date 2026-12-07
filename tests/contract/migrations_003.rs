use chrono::Utc;
use orcinus_core::{ActorId, OrgId, OrgResidency, SandboxId, SubjectId};
use orcinus_store::migrations::{MAX_SCHEMA_VERSION, migration_checksum, migrations};
use orcinus_store::{
    BotRecord, BotState, RunRecord, RunState, RunStepRecord, SandboxRecord, SessionRecord, Store,
    StoreError, audit,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use sqlx::{Executor, Row};
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

#[test]
fn embedded_v003_migrations_match_immutable_fixtures() {
    let m = migrations();
    assert!(m.len() >= 3);
    assert_eq!(m[2].version, 3);

    let fixture_pg = include_str!("../fixtures/schema/v003_pg.sql");
    let fixture_sqlite = include_str!("../fixtures/schema/v003_sqlite.sql");

    assert_eq!(
        migration_checksum(m[2].pg_sql),
        migration_checksum(fixture_pg),
        "003_vault_policy_approvals.sql (pg) diverged from immutable v003 fixture"
    );
    assert_eq!(
        migration_checksum(m[2].sqlite_sql),
        migration_checksum(fixture_sqlite),
        "003_vault_policy_approvals.sql (sqlite) diverged from immutable v003 fixture"
    );
}

#[tokio::test]
async fn sqlite_upgrade_from_v002_with_existing_runs_and_rollback_safety() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("upgrade003.db");
    let key = Zeroizing::new([0x44u8; 32]);

    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: db_path.clone(),
        key_source: SqliteKeySource::RawKey(key),
        audit_kek: Some([0x77u8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();

    // Seed v001 + v002 schemas manually (simulating an existing 002 install)
    let v1_sql = include_str!("../fixtures/schema/v001_sqlite.sql");
    let v2_sql = include_str!("../fixtures/schema/v002_sqlite.sql");
    let mut tx = store.pool().begin().await.unwrap();
    (&mut *tx).execute(v1_sql).await.unwrap();
    (&mut *tx).execute(v2_sql).await.unwrap();
    for (ver, sql) in [(1i64, v1_sql), (2i64, v2_sql)] {
        let sum = migration_checksum(sql);
        sqlx::query(
            "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (?1, ?2, ?3)",
        )
        .bind(ver)
        .bind(sum.as_slice())
        .bind(audit::format_timestamp_rfc3339(Utc::now()))
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();

    // Seed existing v002 data (org, bot, session, run, run_step, audit row)
    let org = OrgId::new();
    let sub = SubjectId::new();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org).await.unwrap();
    let now = audit::normalize_timestamp(Utc::now());
    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id: org,
            name: "v2-bot".into(),
            owner_subject: sub,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    let sbx = SandboxRecord {
        id: SandboxId::new(),
        org_id: org,
        bot_id,
        driver: "container".into(),
        state: "running".into(),
        host_ref: None,
        created_at: now,
    };
    scope.sandboxes().upsert(sbx).await.unwrap();
    let sess_id = Uuid::new_v4();
    scope
        .sessions()
        .create(SessionRecord {
            id: sess_id,
            org_id: org,
            bot_id,
            subject_id: sub,
            title: Some("pre-v3".into()),
            created_at: now,
        })
        .await
        .unwrap();
    let run_id = Uuid::new_v4();
    scope
        .runs()
        .create(RunRecord {
            id: run_id,
            org_id: org,
            session_id: sess_id,
            bot_id,
            state: RunState::Running,
            claimed_by: Some("w1".into()),
            claim_expires_at: Some(now),
            tainted: false,
            created_at: now,
            finished_at: None,
        })
        .await
        .unwrap();
    scope
        .steps()
        .record_intent(RunStepRecord {
            run_id,
            org_id: org,
            step_no: 1,
            kind: "llm_call".into(),
            idempotency_key: "k1".into(),
            idempotent: true,
            intent_enc: scope.seal_interim(b"{}").unwrap(),
            result_enc: None,
            started_at: now,
            finished_at: None,
        })
        .await
        .unwrap();

    // Seed pre-003 org_audit_keys + audit row using v002 columns
    let wrapper = audit::AuditKeyWrapper::new([0x77u8; 32]);
    let (chain_key, wrapped_ck) = wrapper.generate_wrapped_key().unwrap();
    let now_str = audit::format_timestamp_rfc3339(now);
    sqlx::query(
        "INSERT INTO org_audit_keys (org_id, chain_key_enc, created_at) VALUES (?1, ?2, ?3)",
    )
    .bind(org.as_uuid().as_bytes().as_slice())
    .bind(&wrapped_ck)
    .bind(&now_str)
    .execute(store.pool())
    .await
    .unwrap();
    let row_id = Uuid::new_v4();
    let actor = ActorId::new();
    let phmac = [0x11u8; 32];
    let prev = audit::GENESIS_PREV_HASH;
    let rhash = audit::compute_row_hash(
        &chain_key,
        1,
        row_id,
        actor,
        "pre_v3.event",
        &phmac,
        &prev,
        now,
    );
    sqlx::query(
        "INSERT INTO audit (id, org_id, seq, actor_uuid, action_class, payload_hmac, prev_hash, row_hash, created_at)
         VALUES (?1, ?2, 1, ?3, 'pre_v3.event', ?4, ?5, ?6, ?7)",
    )
    .bind(row_id.as_bytes().as_slice())
    .bind(org.as_uuid().as_bytes().as_slice())
    .bind(actor.as_uuid().as_bytes().as_slice())
    .bind(phmac.as_slice())
    .bind(prev.as_slice())
    .bind(rhash.as_slice())
    .bind(&now_str)
    .execute(store.pool())
    .await
    .unwrap();

    // Upgrade to v003
    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    const { assert!(MAX_SCHEMA_VERSION >= 3) };

    for table in [
        "dek_envelopes",
        "secrets",
        "secret_grants",
        "policy_rules",
        "approvals",
        "token_maps",
        "budgets",
        "budget_reservations",
        "erasure_requests",
        "media_artifacts",
    ] {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1")
                .bind(table)
                .fetch_one(store.pool())
                .await
                .unwrap();
        assert_eq!(count, 1, "missing 003 table {table}");
    }

    // Pre-v3 run + audit chain survived and verify
    assert!(scope.runs().get(run_id).await.unwrap().is_some());
    assert!(scope.audit().verify(1).await.unwrap().is_valid());

    // Tamper v003 checksum -> refused
    sqlx::query("UPDATE schema_migrations SET checksum = ?1 WHERE version = 3")
        .bind(vec![0xBBu8; 32])
        .execute(store.pool())
        .await
        .unwrap();
    assert!(matches!(
        store.migrate().await,
        Err(StoreError::Conflict(_))
    ));

    // Newer schema version -> SchemaTooNew
    sqlx::query("UPDATE schema_migrations SET version = 99 WHERE version = 3")
        .execute(store.pool())
        .await
        .unwrap();
    assert!(matches!(
        store.migrate().await,
        Err(StoreError::SchemaTooNew {
            found: 99,
            max: MAX_SCHEMA_VERSION
        })
    ));
}

#[tokio::test]
async fn pg_v001_v002_to_v003_upgrade_and_checksum_refusal() {
    let pg = PgTestHarness::start().await;
    let prov = pg.store.provisioning_pool();

    let v1_sql = include_str!("../fixtures/schema/v001_pg.sql");
    let v2_sql = include_str!("../fixtures/schema/v002_pg.sql");
    let mut tx = prov.begin().await.unwrap();
    (&mut *tx).execute(v1_sql).await.unwrap();
    (&mut *tx).execute(v2_sql).await.unwrap();
    for (ver, sql) in [(1i32, v1_sql), (2i32, v2_sql)] {
        let sum = migration_checksum(sql);
        sqlx::query("INSERT INTO schema_migrations (version, checksum) VALUES ($1, $2)")
            .bind(ver)
            .bind(sum.as_slice())
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();

    pg.store.migrate().await.unwrap();
    pg.store.migrate().await.unwrap();

    let rows = sqlx::query("SELECT version FROM schema_migrations ORDER BY version")
        .fetch_all(prov)
        .await
        .unwrap();
    let versions: Vec<i32> = rows.into_iter().map(|r| r.get("version")).collect();
    assert!(versions.starts_with(&[1, 2, 3]));

    // Tamper v003 checksum -> refused
    sqlx::query("UPDATE schema_migrations SET checksum = $1 WHERE version = 3")
        .bind(vec![0xCCu8; 32])
        .execute(prov)
        .await
        .unwrap();
    assert!(matches!(
        pg.store.migrate().await,
        Err(StoreError::Conflict(_))
    ));
}
