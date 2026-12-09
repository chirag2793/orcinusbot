use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, TimeZone, Utc};
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_memory::MemoryError;
use orcinus_memory::embed::Embedder;
use orcinus_memory::extract::ExtractionSource;
use orcinus_memory::store::MemoryPipeline;
use orcinus_receipts::chain::{ReceiptEntry, ReceiptRunMetadata};
use orcinus_receipts::sign::{InMemoryReceiptKeyring, ReceiptBuilder};
use orcinus_scheduler::claim::{ClaimEngine, ConcurrencyPolicy, DispatchOutcome};
use orcinus_scheduler::cron::CronSchedule;
use orcinus_store::{
    BotRecord, BotState, RoutineAutonomy, RoutineCatchup, RoutineFireRecord, RoutineFireState,
    RoutineRecord, SessionRecord, Store, audit,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_vault::{LocalKeySource, LocalKeychainBackend, VaultService};
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

struct FailingEmbedder;

#[async_trait]
impl Embedder for FailingEmbedder {
    fn model_id(&self) -> &str {
        "failing-embedder"
    }

    fn dim(&self) -> usize {
        128
    }

    async fn embed(&self, _text: &str) -> Result<Vec<f32>, MemoryError> {
        Err(MemoryError::InvalidEmbedding(
            "simulated embedder outage".into(),
        ))
    }
}

struct FailingKeyring;

impl orcinus_receipts::sign::ReceiptSignerBackend for FailingKeyring {
    fn active_key_id(&self) -> &str {
        "missing-kms-key"
    }

    fn sign_digest(
        &self,
        key_id: &str,
        _msg: &[u8],
    ) -> Result<Vec<u8>, orcinus_receipts::ReceiptError> {
        Err(orcinus_receipts::ReceiptError::UnknownKey(key_id.into()))
    }

    fn verifying_key_bytes(
        &self,
        key_id: &str,
    ) -> Result<[u8; 32], orcinus_receipts::ReceiptError> {
        Err(orcinus_receipts::ReceiptError::UnknownKey(key_id.into()))
    }
}

#[tokio::test]
async fn failure_injection_006_fail_closed_on_embedder_kms_worker_crash_and_clock_jump() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("fi_006.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x22u8; 32])),
        audit_kek: Some([0x33u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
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
            name: "fi-bot".into(),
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
            title: Some("fi".into()),
            created_at: now,
        })
        .await
        .unwrap();

    // 1. Embedder outage fails closed and stores NO plaintext or unindexed row
    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x44u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend, "local-kek");
    let mut failing_mem = MemoryPipeline::new(Arc::new(FailingEmbedder));
    assert!(
        failing_mem
            .extract_and_store(
                scope.as_ref(),
                &vault,
                bot_id,
                Some(sub),
                None,
                "secret-free fact",
                ExtractionSource::TrustedUser,
                false,
                now,
            )
            .await
            .is_err()
    );
    assert!(
        scope
            .memories()
            .list_by_bot(bot_id, None)
            .await
            .unwrap()
            .is_empty()
    );

    // 2. KMS / receipt signer unavailable fails closed (never emits unsigned receipt)
    let meta = ReceiptRunMetadata {
        org_id,
        run_id: Uuid::new_v4(),
        routine_id: None,
        bot_id,
        step_count: 1,
        created_at: now,
    };
    assert!(
        ReceiptBuilder::build_and_sign(
            &FailingKeyring,
            meta,
            vec![ReceiptEntry {
                step_hash: [1u8; 32],
                policy_decision_hash: [2u8; 32],
                approval_hash: None,
            }],
        )
        .is_err()
    );
    let _good_kr = InMemoryReceiptKeyring::generate("ok");

    // 3. Worker crash mid-fire: lease expiry lets another worker recover without losing or duplicating
    let routine_id = Uuid::new_v4();
    scope
        .routines()
        .upsert(RoutineRecord {
            id: routine_id,
            org_id,
            bot_id,
            name: "crash-recovery".into(),
            trigger: serde_json::json!({"kind": "cron", "expr": "* * * * *"}),
            tz: "UTC".into(),
            prompt: "Run".into(),
            skill_ids: vec![],
            autonomy: RoutineAutonomy::Supervised,
            catchup: RoutineCatchup::RunOnce,
            catchup_max: 1,
            max_concurrent: 1,
            retry: serde_json::json!({"max": 2, "backoff_s": [5]}),
            budget_id: None,
            enabled: true,
            version: 1,
            created_at: now,
        })
        .await
        .unwrap();
    let due = now - Duration::seconds(10);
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
    let _crashed = scope
        .routines()
        .claim_next_fire("dead-worker", now, 1)
        .await
        .unwrap()
        .expect("initial claim");
    // Before expiry, healthy worker cannot steal
    assert!(
        ClaimEngine::claim_and_dispatch(
            scope.as_ref(),
            "healthy-worker",
            sess_id,
            now,
            30,
            ConcurrencyPolicy::SkipWhenFull,
        )
        .await
        .unwrap()
        .is_none()
    );
    // After expiry (+2s), healthy worker recovers the exact fire once
    let recovered = ClaimEngine::claim_and_dispatch(
        scope.as_ref(),
        "healthy-worker",
        sess_id,
        now + Duration::seconds(2),
        30,
        ConcurrencyPolicy::SkipWhenFull,
    )
    .await
    .unwrap();
    assert!(matches!(recovered, Some(DispatchOutcome::Started { .. })));

    // 4. Sudden backward/forward clock jump on cron stays valid and monotonic
    let sched = CronSchedule::parse("*/15 * * * *", "Europe/Berlin").unwrap();
    let t_future = Utc.with_ymd_and_hms(2026, 10, 25, 0, 50, 0).unwrap();
    let d_future = sched.next_due(t_future).unwrap().unwrap();
    assert!(d_future > t_future);
    let t_backward = t_future - Duration::hours(6);
    let d_back = sched.next_due(t_backward).unwrap().unwrap();
    assert!(d_back > t_backward && d_back < d_future);
}
