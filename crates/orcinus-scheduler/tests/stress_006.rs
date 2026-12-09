use std::collections::HashSet;
use std::sync::Arc;

use chrono::{Duration, Utc};
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_scheduler::claim::{ClaimEngine, ConcurrencyPolicy, DispatchOutcome};
use orcinus_store::{
    BotRecord, BotState, RoutineAutonomy, RoutineCatchup, RoutineFireRecord, RoutineFireState,
    RoutineRecord, SessionRecord, Store, audit,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

#[tokio::test]
async fn sc001_stress_fires_across_8_workers_produce_exact_runs_no_duplicates() {
    // Uses 1,000 fires in fast unit profile or 10,000 when ORCINUS_STRESS_10K=1
    let total_fires: usize = if std::env::var("ORCINUS_STRESS_10K").as_deref() == Ok("1") {
        10_000
    } else {
        1_000
    };

    let dir = tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("stress.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x81u8; 32])),
            audit_kek: Some([0x91u8; 32]),
            max_connections: 16,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let org_id = OrgId::new();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let now = audit::normalize_timestamp(Utc::now());
    let sub = SubjectId::new();
    let bot_id = Uuid::new_v4();

    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "stress-bot".into(),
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
            title: Some("stress".into()),
            created_at: now,
        })
        .await
        .unwrap();

    let routine_id = Uuid::new_v4();
    scope
        .routines()
        .upsert(RoutineRecord {
            id: routine_id,
            org_id,
            bot_id,
            name: "stress-routine".into(),
            trigger: serde_json::json!({"kind": "cron", "expr": "* * * * *"}),
            tz: "UTC".into(),
            prompt: "Run".into(),
            skill_ids: vec![],
            autonomy: RoutineAutonomy::Supervised,
            catchup: RoutineCatchup::RunAll,
            catchup_max: total_fires as i32,
            max_concurrent: (total_fires + 10) as i32,
            retry: serde_json::json!({"max": 3, "backoff_s": [1]}),
            budget_id: None,
            enabled: true,
            version: 1,
            created_at: now,
        })
        .await
        .unwrap();

    let base_due = now - Duration::seconds((total_fires as i64) + 60);
    for i in 0..total_fires {
        let due = base_due + Duration::seconds(i as i64);
        assert!(
            scope
                .routines()
                .record_fire(RoutineFireRecord {
                    routine_id,
                    org_id,
                    due_at: due,
                    run_id: None,
                    state: RoutineFireState::Pending,
                    attempt: 0,
                    claimed_by: None,
                    claim_expires_at: None,
                    next_attempt_at: None,
                })
                .await
                .unwrap()
        );
    }

    // Spawn 8 workers racing to claim & dispatch all fires.
    let mut handles = Vec::new();
    for w in 0..8 {
        let s = store.clone();
        handles.push(tokio::spawn(async move {
            let wscope = s.scope(org_id).await.unwrap();
            let mut my_runs = Vec::new();
            let mut my_dues = Vec::new();
            let worker_id = format!("worker-{w}");
            let mut killed_once = false;
            loop {
                let claim_now = Utc::now();
                // Simulate one mid-claim worker crash per worker (claim lease expires quickly / abandoned)
                if !killed_once
                    && w % 3 == 0
                    && let Some(f) = wscope
                        .routines()
                        .claim_next_fire(&format!("{worker_id}-crashed"), claim_now, -1)
                        .await
                        .unwrap()
                {
                    let _ = f;
                    killed_once = true;
                    continue;
                }
                match ClaimEngine::claim_and_dispatch(
                    wscope.as_ref(),
                    &worker_id,
                    sess_id,
                    claim_now,
                    30,
                    ConcurrencyPolicy::QueueWhenFull,
                )
                .await
                .unwrap()
                {
                    Some(DispatchOutcome::Started { run_id, due_at }) => {
                        my_runs.push(run_id);
                        my_dues.push(due_at);
                    }
                    Some(DispatchOutcome::QueuedConcurrency { .. }) => {
                        tokio::task::yield_now().await;
                    }
                    Some(DispatchOutcome::SkippedConcurrency { .. }) => {}
                    None => break,
                }
            }
            (my_runs, my_dues)
        }));
    }

    let mut all_runs = HashSet::new();
    let mut all_dues = HashSet::new();
    let mut total_started = 0usize;
    for h in handles {
        let (runs, dues) = h.await.unwrap();
        total_started += runs.len();
        all_runs.extend(runs);
        all_dues.extend(dues);
    }

    assert_eq!(total_started, total_fires);
    assert_eq!(all_runs.len(), total_fires);
    assert_eq!(all_dues.len(), total_fires);
}
