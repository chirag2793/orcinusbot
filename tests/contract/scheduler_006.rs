use std::collections::HashSet;
use std::sync::Arc;

use chrono::{Duration, Utc};
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_scheduler::claim::{ClaimEngine, ConcurrencyPolicy, DispatchOutcome};
use orcinus_store::{
    BotRecord, BotState, RoutineAutonomy, RoutineCatchup, RoutineFireRecord, RoutineFireState,
    RoutineRecord, SessionRecord, Store, audit,
};
use orcinus_tests::PgTestHarness;
use uuid::Uuid;

#[tokio::test]
async fn postgres_8_worker_skip_locked_fires_produce_exact_runs_without_duplicates() {
    let total_fires: usize = if std::env::var("ORCINUS_STRESS_10K").as_deref() == Ok("1") {
        10_000
    } else {
        400
    };

    let harness = Arc::new(PgTestHarness::start().await);
    harness.store.migrate().await.unwrap();
    let org_id = OrgId::new();
    harness
        .store
        .ensure_org(org_id, OrgResidency::Eu)
        .await
        .unwrap();
    let scope = harness.store.scope(org_id).await.unwrap();
    let now = audit::normalize_timestamp(Utc::now());
    let sub = SubjectId::new();
    let bot_id = Uuid::new_v4();

    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "pg-stress-bot".into(),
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
            title: Some("pg-stress".into()),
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
            name: "pg-stress".into(),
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

    let mut handles = Vec::new();
    for w in 0..8 {
        let h = harness.clone();
        handles.push(tokio::spawn(async move {
            let wscope = h.store.scope(org_id).await.unwrap();
            let worker_id = format!("pg-worker-{w}");
            let mut my_runs = Vec::new();
            let mut my_dues = Vec::new();
            let mut crashed_once = false;
            loop {
                let claim_now = Utc::now();
                if !crashed_once
                    && w % 4 == 0
                    && let Some(_abandoned) = wscope
                        .routines()
                        .claim_next_fire(&format!("{worker_id}-crash"), claim_now, -1)
                        .await
                        .unwrap()
                {
                    crashed_once = true;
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

    let mut runs = HashSet::new();
    let mut dues = HashSet::new();
    let mut total_started = 0usize;
    for handle in handles {
        let (r, d) = handle.await.unwrap();
        total_started += r.len();
        runs.extend(r);
        dues.extend(d);
    }

    assert_eq!(total_started, total_fires);
    assert_eq!(runs.len(), total_fires);
    assert_eq!(dues.len(), total_fires);
}
