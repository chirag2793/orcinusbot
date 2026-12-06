use std::hint::black_box;
use std::sync::Arc;

use chrono::Utc;
use criterion::{Criterion, criterion_group, criterion_main};
use orcinus_agent::{AgentEvent, ControlLeaseService, WsHub};
use orcinus_core::{ActorId, OrgResidency, SandboxId, SubjectId};
use orcinus_store::{
    BotRecord, BotState, RunRecord, RunState, RunStepRecord, SandboxRecord, SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use serde_json::json;
use tokio::runtime::Runtime;
use uuid::Uuid;
use zeroize::Zeroizing;

fn bench_agent_core(c: &mut Criterion) {
    let rt = Runtime::new().expect("tokio runtime");
    let dir = tempfile::tempdir().expect("tempdir");
    let store = rt.block_on(async {
        let s = Arc::new(
            SqliteStore::open(SqliteStoreConfig {
                db_path: dir.path().join("bench.db"),
                key_source: SqliteKeySource::RawKey(Zeroizing::new([0x88u8; 32])),
                audit_kek: Some([0x89u8; 32]),
                max_connections: 4,
            })
            .await
            .unwrap(),
        );
        s.migrate().await.unwrap();
        s.ensure_org(orcinus_core::LOCAL_ORG_ID, OrgResidency::Eu)
            .await
            .unwrap();
        s
    });

    let (scope, run_id, sandbox_id, subject) = rt.block_on(async {
        let scope = store.local_scope().await.unwrap();
        let owner = SubjectId::new();
        let now = Utc::now();
        let bot_id = Uuid::new_v4();
        scope
            .bots()
            .upsert(BotRecord {
                id: bot_id,
                org_id: orcinus_core::LOCAL_ORG_ID,
                name: "bench-bot".into(),
                owner_subject: owner,
                config: json!({}),
                state: BotState::Active,
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
        let sbx_id = SandboxId::new();
        scope
            .sandboxes()
            .upsert(SandboxRecord {
                id: sbx_id,
                org_id: orcinus_core::LOCAL_ORG_ID,
                bot_id,
                driver: "container".into(),
                state: "running".into(),
                host_ref: None,
                created_at: now,
            })
            .await
            .unwrap();
        let sess_id = Uuid::new_v4();
        scope
            .sessions()
            .create(SessionRecord {
                id: sess_id,
                org_id: orcinus_core::LOCAL_ORG_ID,
                bot_id,
                subject_id: owner,
                title: None,
                created_at: now,
            })
            .await
            .unwrap();
        let r_id = Uuid::new_v4();
        scope
            .runs()
            .create(RunRecord {
                id: r_id,
                org_id: orcinus_core::LOCAL_ORG_ID,
                session_id: sess_id,
                bot_id,
                state: RunState::Running,
                claimed_by: Some("bench".into()),
                claim_expires_at: None,
                tainted: false,
                created_at: now,
                finished_at: None,
            })
            .await
            .unwrap();
        (scope, r_id, sbx_id, owner)
    });

    // 1. Checkpoint write latency
    let mut step_counter = 1u32;
    c.bench_function("checkpoint_write_latency", |b| {
        b.iter(|| {
            step_counter += 1;
            let s = &scope;
            let n = step_counter;
            rt.block_on(async move {
                let intent_enc = s.seal_interim(b"{\"tool\":\"web_open\"}").unwrap();
                s.steps()
                    .record_intent(RunStepRecord {
                        run_id,
                        org_id: orcinus_core::LOCAL_ORG_ID,
                        step_no: n,
                        kind: "tool".into(),
                        idempotency_key: format!("bench-{n}"),
                        idempotent: true,
                        intent_enc,
                        result_enc: None,
                        started_at: Utc::now(),
                        finished_at: None,
                    })
                    .await
                    .unwrap();
                black_box(n);
            });
        });
    });

    // 2. Stream relay overhead (WsHub monotonic publish + JSON serialization)
    let hub = WsHub::new(256);
    let sess_id = Uuid::new_v4();
    c.bench_function("stream_relay_overhead", |b| {
        b.iter(|| {
            let h = &hub;
            rt.block_on(async move {
                let frame = h
                    .publish(
                        sess_id,
                        AgentEvent::Delta {
                            run_id,
                            text: "benchmark token chunk".into(),
                        },
                    )
                    .await;
                black_box(serde_json::to_string(&frame).unwrap());
            });
        });
    });

    // 3. Lease acquisition + release under single-sandbox contention cycle
    c.bench_function("lease_acquisition_contention", |b| {
        b.iter(|| {
            let s = &scope;
            rt.block_on(async move {
                let lease = ControlLeaseService::acquire(
                    &**s,
                    sandbox_id,
                    subject,
                    ActorId(subject.0),
                    Utc::now(),
                    30,
                )
                .await
                .unwrap();
                ControlLeaseService::release(
                    &**s,
                    lease.id,
                    sandbox_id,
                    subject,
                    ActorId(subject.0),
                    "bench",
                    Utc::now(),
                )
                .await
                .unwrap();
                black_box(lease.id);
            });
        });
    });
}

criterion_group!(benches, bench_agent_core);
criterion_main!(benches);
