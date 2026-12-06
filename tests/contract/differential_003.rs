use std::sync::Arc;

use chrono::Utc;
use orcinus_core::{ActorId, OrgId, OrgResidency, SubjectId};
use orcinus_llm::budget::{BudgetService, OnCapAction, ReserveOutcome};
use orcinus_scheduler::reaper::{NoopObjectPurger, ReaperConfig, ReaperService};
use orcinus_store::{
    BotRecord, BotState, BudgetRecord, ChainStatus, MessageRole, RunRecord, RunState,
    SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use orcinus_vault::erasure::ErasureService;
use orcinus_vault::tombstone::{InMemoryTombstoneStore, TombstoneReplayer};
use orcinus_vault::{DekScope, LocalKeySource, LocalKeychainBackend, SecretBytes, VaultService};
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

async fn run_erasure_and_budget_scenario<S: Store>(store: &S, org_id: OrgId) -> (bool, i64, bool) {
    let scope = store.scope(org_id).await.unwrap();
    let sub = SubjectId::new();
    let now = Utc::now();

    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "diff-bot".into(),
            owner_subject: sub,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    let sess_id = Uuid::new_v4();
    scope
        .sessions()
        .create(SessionRecord {
            id: sess_id,
            org_id,
            bot_id,
            subject_id: sub,
            title: None,
            created_at: now,
        })
        .await
        .unwrap();
    let run_id = Uuid::new_v4();
    scope
        .runs()
        .create(RunRecord {
            id: run_id,
            org_id,
            session_id: sess_id,
            bot_id,
            state: RunState::Running,
            claimed_by: None,
            claim_expires_at: None,
            tainted: false,
            created_at: now,
            finished_at: None,
        })
        .await
        .unwrap();
    scope
        .messages()
        .append(
            sess_id,
            sub,
            MessageRole::User,
            scope.seal_interim(b"diff-erasure-payload").unwrap(),
            "k1",
            false,
        )
        .await
        .unwrap();

    // Budget reserve -> settle -> cap check
    let budget_id = Uuid::new_v4();
    scope
        .budgets()
        .upsert(BudgetRecord {
            id: budget_id,
            org_id,
            scope: "org".into(),
            scope_id: None,
            period: "monthly".into(),
            cap_micro_eur: 150,
            spent_micro_eur: 0,
            reserved_micro_eur: 0,
            on_cap: "stop".into(),
        })
        .await
        .unwrap();

    let r1 = match BudgetService::reserve(&*scope, budget_id, run_id, 100, sub, now)
        .await
        .unwrap()
    {
        ReserveOutcome::Reserved(r) => r,
        other => panic!("expected Reserved, got {other:?}"),
    };
    BudgetService::settle(&*scope, r1.id, 80).await.unwrap();
    let r2 = BudgetService::reserve(&*scope, budget_id, run_id, 100, sub, now)
        .await
        .unwrap();
    assert!(matches!(
        r2,
        ReserveOutcome::CapReached {
            action: OnCapAction::Stop,
            ..
        }
    ));
    let final_b = scope.budgets().get(budget_id).await.unwrap().unwrap();

    // Erasure R2 + Reaper compaction + Tombstone replay
    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x61u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend.clone(), "local://diff-kek");
    let (dek, _) = vault
        .ensure_dek(&*scope, DekScope::Subject(sub), now)
        .await
        .unwrap();
    vault
        .put_secret(
            &*scope,
            "diff-key",
            "token",
            &SecretBytes::from_vec(b"diff-secret-value".to_vec()),
            "https://diff.example.com",
            DekScope::Subject(sub),
            sub,
            now,
        )
        .await
        .unwrap();

    let tombstones = InMemoryTombstoneStore::new(org_id);
    let receipt = ErasureService::erase_subject(
        &*scope,
        &tombstones,
        backend.as_ref(),
        sub,
        ActorId::from_uuid(sub.as_uuid()),
        now,
    )
    .await
    .unwrap();
    assert_eq!(receipt.state, "compacting");

    let reaped = ReaperService::run_once(&*scope, &NoopObjectPurger, &ReaperConfig::default(), now)
        .await
        .unwrap();
    assert_eq!(reaped.completed_erasure_requests, 1);

    let replayed = TombstoneReplayer::replay(&*scope, &tombstones, now)
        .await
        .unwrap();
    assert_eq!(replayed, 0);

    let dek_after = scope
        .dek_envelopes()
        .get(dek.key_id)
        .await
        .unwrap()
        .unwrap();
    let msgs_after = scope
        .messages()
        .list_paginated(sess_id, 0, 100)
        .await
        .unwrap();
    let audit_ok = scope.audit().verify(1).await.unwrap().status == ChainStatus::Valid;
    (
        dek_after.state == "shredded" && dek_after.wrapped_dek.is_empty(),
        final_b.spent_micro_eur,
        audit_ok && msgs_after.is_empty(),
    )
}

#[tokio::test]
async fn differential_sqlite_vs_postgres_erasure_and_budgets() {
    let dir = tempdir().unwrap();
    let sq = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("diff003.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x44u8; 32])),
        audit_kek: Some([0x77u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    sq.migrate().await.unwrap();
    let sq_org = sq.local_scope().await.unwrap().org_id();
    let sq_res = run_erasure_and_budget_scenario(&sq, sq_org).await;

    let pg = PgTestHarness::start().await;
    pg.store.migrate().await.unwrap();
    let pg_org = OrgId::new();
    pg.store.ensure_org(pg_org, OrgResidency::Eu).await.unwrap();
    let pg_res = run_erasure_and_budget_scenario(&pg.store, pg_org).await;

    assert_eq!(sq_res, (true, 80, true));
    assert_eq!(sq_res, pg_res);
}
