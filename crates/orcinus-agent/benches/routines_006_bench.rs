use std::sync::Arc;

use chrono::{Duration, Utc};
use criterion::{Criterion, criterion_group, criterion_main};
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_memory::{Embedder, LocalHashEmbedder, MemoryPipeline, encode_embedding};
use orcinus_receipts::chain::{ReceiptEntry, ReceiptRunMetadata};
use orcinus_receipts::sign::{InMemoryReceiptKeyring, ReceiptBuilder, verify_signed_receipt};
use orcinus_store::{
    BotRecord, BotState, MemoryRecord, MemoryStatus, RoutineAutonomy, RoutineCatchup,
    RoutineFireRecord, RoutineFireState, RoutineRecord, Store, audit,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_vault::{DekScope, LocalKeySource, LocalKeychainBackend, VaultService, seal_with_dek};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::runtime::Runtime;
use uuid::Uuid;
use zeroize::Zeroizing;

fn bench_receipt_verify(c: &mut Criterion) {
    let kr = InMemoryReceiptKeyring::generate("bench-k");
    let pk = kr.verifying_key_bytes("bench-k").unwrap();
    let entries: Vec<ReceiptEntry> = (0..10)
        .map(|i| ReceiptEntry {
            step_hash: Sha256::digest(format!("step-{i}").as_bytes()).into(),
            policy_decision_hash: Sha256::digest(b"allow").into(),
            approval_hash: None,
        })
        .collect();
    let receipt = ReceiptBuilder::build_and_sign(
        &kr,
        ReceiptRunMetadata {
            org_id: OrgId::new(),
            run_id: Uuid::new_v4(),
            routine_id: Some(Uuid::new_v4()),
            bot_id: Uuid::new_v4(),
            step_count: 10,
            created_at: Utc::now(),
        },
        entries,
    )
    .unwrap();

    c.bench_function("receipt_verify", |b| {
        b.iter(|| {
            verify_signed_receipt(&receipt, &pk).unwrap();
        });
    });
}

/// The whole recall a run pays for: read the bot's memories, decrypt them, rank them.
fn bench_memory_recall(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    for (name, count) in [
        ("memory_recall_10k", 10_000),
        ("memory_recall_100k", 100_000),
    ] {
        // Criterion filters by name, but the setup is costly, so skip it here too.
        if !wanted(name) {
            continue;
        }
        let dir = tempdir().unwrap();
        let (store, org_id, bot_id, vault, mut pipeline) =
            rt.block_on(seed_memories(dir.path(), count));
        c.bench_function(name, |b| {
            b.iter(|| {
                rt.block_on(async {
                    let scope = store.scope(org_id).await.unwrap();
                    let found = pipeline
                        .recall(scope.as_ref(), &vault, bot_id, "weekly report 42", 5)
                        .await
                        .unwrap();
                    assert_eq!(found.len(), 5);
                });
            });
        });
    }
}

fn wanted(name: &str) -> bool {
    // nosemgrep: rust.lang.security.args.args -- benchmark name filters, not a security decision.
    let filters: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .collect();
    filters.is_empty() || filters.iter().any(|f| name.contains(f.as_str()))
}

async fn seed_memories(
    dir: &std::path::Path,
    count: usize,
) -> (SqliteStore, OrgId, Uuid, VaultService, MemoryPipeline) {
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.join("recall_bench.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x33u8; 32])),
        audit_kek: Some([0x44u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org_id = OrgId::new();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let now = audit::normalize_timestamp(Utc::now());
    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "recall-bench".into(),
            owner_subject: SubjectId::new(),
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    let backend =
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x55u8; 32]))).unwrap();
    let vault = VaultService::new(Arc::new(backend), "bench-kek");
    let (envelope, dek) = vault
        .ensure_dek(scope.as_ref(), DekScope::Org, now)
        .await
        .unwrap();
    let embedder = Arc::new(LocalHashEmbedder::new(256));
    // Written straight to the table: adding them one by one would also deduplicate each.
    for i in 0..count {
        let text = format!("Memory {i}: report number {} is due weekly.", i % 97);
        let sealed = seal_with_dek(&dek, envelope.key_id, b"memory", text.as_bytes()).unwrap();
        scope
            .memories()
            .insert(MemoryRecord {
                id: Uuid::new_v4(),
                org_id,
                bot_id,
                subject_id: None,
                content_enc: sealed.to_bytes(),
                key_id: envelope.key_id,
                embedding: Some(encode_embedding(&embedder.embed(&text).await.unwrap())),
                status: MemoryStatus::Active,
                source_run: None,
                tainted_source: false,
                version: 1,
                created_at: now,
                tombstoned: false,
            })
            .await
            .unwrap();
    }
    (store, org_id, bot_id, vault, MemoryPipeline::new(embedder))
}

fn bench_routine_claim_throughput(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    let dir = tempdir().unwrap();
    let (store, org_id, routine_id) = rt.block_on(async {
        let store = SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("claim_bench.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x11u8; 32])),
            audit_kek: Some([0x22u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap();
        store.migrate().await.unwrap();
        let org_id = OrgId::new();
        store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
        let scope = store.scope(org_id).await.unwrap();
        let now = audit::normalize_timestamp(Utc::now());
        let bot_id = Uuid::new_v4();
        scope
            .bots()
            .upsert(BotRecord {
                id: bot_id,
                org_id,
                name: "bench-bot".into(),
                owner_subject: SubjectId::new(),
                config: serde_json::json!({}),
                state: BotState::Active,
                created_at: now,
                updated_at: now,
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
                name: "bench-r".into(),
                trigger: serde_json::json!({"kind": "cron", "expr": "* * * * *"}),
                tz: "UTC".into(),
                prompt: "Run".into(),
                skill_ids: vec![],
                autonomy: RoutineAutonomy::Supervised,
                catchup: RoutineCatchup::RunOnce,
                catchup_max: 1,
                max_concurrent: 1,
                retry: serde_json::json!({"max": 1, "backoff_s": [10]}),
                budget_id: None,
                enabled: true,
                version: 1,
                created_at: now,
            })
            .await
            .unwrap();
        (store, org_id, routine_id)
    });

    let mut counter = 0i64;
    c.bench_function("routine_claim_cycle", |b| {
        b.iter(|| {
            counter += 1;
            let base = Utc::now() - Duration::days(365) + Duration::seconds(counter);
            rt.block_on(async {
                let scope = store.scope(org_id).await.unwrap();
                scope
                    .routines()
                    .record_fire(RoutineFireRecord {
                        routine_id,
                        org_id,
                        due_at: base,
                        run_id: None,
                        state: RoutineFireState::Pending,
                        attempt: 0,
                        claimed_by: None,
                        claim_expires_at: None,
                        next_attempt_at: None,
                    })
                    .await
                    .unwrap();
                let claimed = scope
                    .routines()
                    .claim_next_fire("bench-w", Utc::now(), 60)
                    .await
                    .unwrap();
                if let Some(f) = claimed {
                    scope
                        .routines()
                        .mark_fire_skipped(f.routine_id, f.due_at)
                        .await
                        .unwrap();
                }
            });
        });
    });
}

criterion_group! {
    name = benches;
    // Recall over 100k memories takes seconds, so keep the sample count at the minimum.
    config = Criterion::default().sample_size(10);
    targets = bench_receipt_verify, bench_memory_recall, bench_routine_claim_throughput
}
criterion_main!(benches);
