//! The execution lease on a run: one holder at a time, taken over only once it lapses.

use chrono::{Duration, Utc};
use orcinus_core::{OrgId, OrgResidency, SandboxId, SubjectId};
use orcinus_store::{
    BotRecord, BotState, RunRecord, RunState, SandboxRecord, SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

async fn lease_scenario<S: Store>(store: &S, org_id: OrgId) {
    let scope = store.scope(org_id).await.unwrap();
    let now = Utc::now();
    let (bot_id, session_id, run_id) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let subject = SubjectId::new();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "lease".into(),
            owner_subject: subject,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    scope
        .sessions()
        .create(SessionRecord {
            id: session_id,
            org_id,
            bot_id,
            subject_id: subject,
            title: None,
            created_at: now,
        })
        .await
        .unwrap();
    scope
        .runs()
        .create(RunRecord {
            id: run_id,
            org_id,
            session_id,
            bot_id,
            state: RunState::Queued,
            claimed_by: Some("a".into()),
            claim_expires_at: Some(now + Duration::seconds(30)),
            tainted: false,
            created_at: now,
            finished_at: None,
        })
        .await
        .unwrap();
    let runs = scope.runs();

    assert!(runs.claim_next("b", now, 30).await.unwrap().is_none());
    assert!(!runs.claim(run_id, "b", now, 30).await.unwrap());
    assert!(runs.claim(run_id, "a", now, 30).await.unwrap());

    let lapsed = now + Duration::seconds(31);
    let taken = runs.claim_next("b", lapsed, 30).await.unwrap().unwrap();
    assert_eq!(taken.id, run_id);
    assert!(!runs.claim(run_id, "a", lapsed, 30).await.unwrap());

    // Paused for human control: claimable again once no lease is active.
    runs.update_state(run_id, RunState::PausedLease, false, None)
        .await
        .unwrap();
    scope
        .sandboxes()
        .upsert(SandboxRecord {
            id: SandboxId(bot_id),
            org_id,
            bot_id,
            driver: "container".into(),
            state: "active".into(),
            host_ref: None,
            created_at: now,
        })
        .await
        .unwrap();
    scope
        .leases()
        .try_acquire(SandboxId(bot_id), subject, lapsed, 60)
        .await
        .unwrap();
    assert!(runs.claim_next("b", lapsed, 30).await.unwrap().is_none());
    let expired = lapsed + Duration::seconds(61);
    assert!(runs.claim_next("b", expired, 30).await.unwrap().is_some());

    runs.update_state(run_id, RunState::Completed, false, Some(lapsed))
        .await
        .unwrap();
    assert!(!runs.claim(run_id, "b", lapsed, 30).await.unwrap());
}

#[tokio::test]
async fn sqlite_and_postgres_run_leases_agree() {
    let dir = tempdir().unwrap();
    let sqlite = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("lease.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x21u8; 32])),
        audit_kek: Some([0x22u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    sqlite.migrate().await.unwrap();
    let org = sqlite.local_scope().await.unwrap().org_id();
    lease_scenario(&sqlite, org).await;

    let pg = PgTestHarness::start().await;
    pg.store.migrate().await.unwrap();
    let org = OrgId::new();
    pg.store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    lease_scenario(&pg.store, org).await;
}
