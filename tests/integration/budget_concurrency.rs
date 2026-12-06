use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::Utc;
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_llm::budget::{BudgetService, ReserveOutcome};
use orcinus_store::{
    BotRecord, BotState, BudgetRecord, RunRecord, RunState, SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

async fn run_100_concurrent_budget_contention<S: Store + Sync + 'static>(
    store: Arc<S>,
    org_id: OrgId,
) {
    let scope = store.scope(org_id).await.unwrap();
    let sub = SubjectId::new();
    let now = Utc::now();
    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "conc-bot".into(),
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

    // Cap = 1,000 micro-EUR; each of 100 concurrent runs tries to reserve 100 micro-EUR.
    // Maximum allowed reservations = 10; settle with actual <= 110 (overshoot <= 1 reservation).
    let cap = 1_000i64;
    let res_amt = 100i64;
    let budget_id = Uuid::new_v4();
    scope
        .budgets()
        .upsert(BudgetRecord {
            id: budget_id,
            org_id,
            scope: "org".into(),
            scope_id: None,
            period: "monthly".into(),
            cap_micro_eur: cap,
            spent_micro_eur: 0,
            reserved_micro_eur: 0,
            on_cap: "stop".into(),
        })
        .await
        .unwrap();

    let mut run_ids = Vec::with_capacity(100);
    for _ in 0..100 {
        let run_id = Uuid::new_v4();
        scope
            .runs()
            .create(RunRecord {
                id: run_id,
                org_id,
                session_id: sess_id,
                bot_id,
                state: RunState::Queued,
                claimed_by: None,
                claim_expires_at: None,
                tainted: false,
                created_at: now,
                finished_at: None,
            })
            .await
            .unwrap();
        run_ids.push(run_id);
    }

    let granted = Arc::new(AtomicUsize::new(0));
    let rejected = Arc::new(AtomicUsize::new(0));
    let mut tasks = Vec::with_capacity(100);

    for run_id in run_ids {
        let st = Arc::clone(&store);
        let gr = Arc::clone(&granted);
        let rj = Arc::clone(&rejected);
        tasks.push(tokio::spawn(async move {
            let sc = st.scope(org_id).await.unwrap();
            match BudgetService::reserve(sc.as_ref(), budget_id, run_id, res_amt, sub, now)
                .await
                .unwrap()
            {
                ReserveOutcome::Reserved(r) => {
                    gr.fetch_add(1, Ordering::SeqCst);
                    // Simulate actual spend <= reservation + small delta on settle
                    BudgetService::settle(sc.as_ref(), r.id, 100)
                        .await
                        .unwrap();
                }
                ReserveOutcome::CapReached { .. } => {
                    rj.fetch_add(1, Ordering::SeqCst);
                }
            }
        }));
    }

    for t in tasks {
        t.await.unwrap();
    }

    let g = granted.load(Ordering::SeqCst);
    let r = rejected.load(Ordering::SeqCst);
    assert_eq!(g + r, 100);
    assert_eq!(g, 10, "expected exactly 10 reservations for cap 1000 / 100");
    let final_b = scope.budgets().get(budget_id).await.unwrap().unwrap();
    assert!(
        final_b.spent_micro_eur <= cap + res_amt,
        "SC-006 overshoot exceeded 1 reservation: spent={} cap={}",
        final_b.spent_micro_eur,
        cap
    );
    assert_eq!(final_b.reserved_micro_eur, 0);
}

#[tokio::test]
async fn budget_100_concurrent_runs_overshoot_at_most_one_reservation_sqlite_and_pg() {
    // 1. SQLite
    let dir = tempdir().unwrap();
    let sq = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("bud_conc.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x37u8; 32])),
            audit_kek: Some([0x77u8; 32]),
            max_connections: 8,
        })
        .await
        .unwrap(),
    );
    sq.migrate().await.unwrap();
    let local_sc = sq.local_scope().await.unwrap();
    let local_org = local_sc.org_id();
    drop(local_sc);
    run_100_concurrent_budget_contention(sq, local_org).await;

    // 2. Postgres
    let pg = PgTestHarness::start().await;
    pg.store.migrate().await.unwrap();
    let pg_org = OrgId::new();
    pg.store.ensure_org(pg_org, OrgResidency::Eu).await.unwrap();
    run_100_concurrent_budget_contention(Arc::new(pg.store), pg_org).await;
}
