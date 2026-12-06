use std::hint::black_box;
use std::sync::Arc;

use chrono::Utc;
use criterion::{Criterion, criterion_group, criterion_main};
use orcinus_approvals::policy::{InitiatorKind, PolicyInput, RiskClass, evaluate};
use orcinus_core::{ActorId, SubjectId};
use orcinus_llm::budget::BudgetService;
use orcinus_store::{
    BotRecord, BotState, BudgetRecord, PolicyRuleRecord, RunRecord, RunState, SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tools::tokenize::SessionTokenMap;
use orcinus_vault::erasure::ErasureService;
use orcinus_vault::tombstone::InMemoryTombstoneStore;
use orcinus_vault::{DekScope, LocalKeySource, LocalKeychainBackend, VaultService};
use serde_json::json;
use tokio::runtime::Runtime;
use uuid::Uuid;
use zeroize::Zeroizing;

fn bench_vault_policy_and_budgets(c: &mut Criterion) {
    let now = Utc::now();
    let org_id = orcinus_core::LOCAL_ORG_ID;
    let bot_id = Uuid::new_v4();
    let creator = SubjectId::new();

    // 1. Policy evaluation latency across realistic rule set
    let rules: Vec<PolicyRuleRecord> = (0..16)
        .map(|i| PolicyRuleRecord {
            id: Uuid::new_v4(),
            org_id,
            bot_id: Some(bot_id),
            tool_glob: format!("tool_{i}.*"),
            risk_class: "send".into(),
            origin_matcher: Some("https://api.example.com".into()),
            taint_condition: "untainted".into(),
            effect: "allow".into(),
            taint_safe: false,
            scope: "always".into(),
            expires_at: None,
            created_by: creator,
            version: 1,
        })
        .collect();
    let p_input = PolicyInput {
        org_id,
        bot_id,
        tool_name: "tool_15.send".into(),
        risk_class: Some(RiskClass::Send),
        origin: Some("https://api.example.com".into()),
        tainted: false,
        initiator: InitiatorKind::Human,
        now,
    };
    c.bench_function("policy_eval", |b| {
        b.iter(|| black_box(evaluate(black_box(&rules), black_box(&p_input))));
    });

    // 2. Tokenization throughput (email + IBAN + phone + API key)
    let sample_text = "Reach Alice at alice@example.com or +49 30 98765432, IBAN DE89370400440532013000, key sk-proj-abcdefghijklmnopqrstuvwxyz123456.";
    c.bench_function("tokenization_throughput", |b| {
        b.iter(|| {
            let mut map = SessionTokenMap::new();
            black_box(map.tokenize(black_box(sample_text)))
        });
    });

    // DB-backed setup for budget contention and erasure benchmarks
    let rt = Runtime::new().expect("tokio runtime");
    let dir = tempfile::tempdir().expect("tempdir");
    let (store, scope, run_id, budget_id, sub) = rt.block_on(async {
        let s = Arc::new(
            SqliteStore::open(SqliteStoreConfig {
                db_path: dir.path().join("bench003.db"),
                key_source: SqliteKeySource::RawKey(Zeroizing::new([0x71u8; 32])),
                audit_kek: Some([0x77u8; 32]),
                max_connections: 4,
            })
            .await
            .unwrap(),
        );
        s.migrate().await.unwrap();
        let sc = s.local_scope().await.unwrap();
        let sub = SubjectId::new();
        let b_id = Uuid::new_v4();
        sc.bots()
            .upsert(BotRecord {
                id: b_id,
                org_id,
                name: "b003".into(),
                owner_subject: sub,
                config: json!({}),
                state: BotState::Active,
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
        let sess_id = Uuid::new_v4();
        sc.sessions()
            .create(SessionRecord {
                id: sess_id,
                org_id,
                bot_id: b_id,
                subject_id: sub,
                title: None,
                created_at: now,
            })
            .await
            .unwrap();
        let r_id = Uuid::new_v4();
        sc.runs()
            .create(RunRecord {
                id: r_id,
                org_id,
                session_id: sess_id,
                bot_id: b_id,
                state: RunState::Running,
                claimed_by: None,
                claim_expires_at: None,
                tainted: false,
                created_at: now,
                finished_at: None,
            })
            .await
            .unwrap();
        let bud_id = Uuid::new_v4();
        sc.budgets()
            .upsert(BudgetRecord {
                id: bud_id,
                org_id,
                scope: "org".into(),
                scope_id: None,
                period: "monthly".into(),
                cap_micro_eur: 1_000_000_000,
                spent_micro_eur: 0,
                reserved_micro_eur: 0,
                on_cap: "stop".into(),
            })
            .await
            .unwrap();
        (s, sc, r_id, bud_id, sub)
    });

    // 3. Budget reserve + settle roundtrip latency
    c.bench_function("budget_reserve_contention", |b| {
        b.iter(|| {
            rt.block_on(async {
                if let orcinus_llm::budget::ReserveOutcome::Reserved(r) =
                    BudgetService::reserve(&*scope, budget_id, run_id, 10, sub, now)
                        .await
                        .unwrap()
                {
                    let _ = BudgetService::settle(&*scope, r.id, 5).await.unwrap();
                }
            });
        });
    });

    // 4. GDPR sync erasure latency (steps 1-3 O(1) path)
    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x82u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend.clone(), "local://bench-kek");
    let tombstones = InMemoryTombstoneStore::new(org_id);
    c.bench_function("erasure_latency", |b| {
        b.iter(|| {
            rt.block_on(async {
                let s_sub = SubjectId::new();
                let _ = vault
                    .ensure_dek(&*scope, DekScope::Subject(s_sub), now)
                    .await
                    .unwrap();
                let rec = ErasureService::erase_subject(
                    &*scope,
                    &tombstones,
                    backend.as_ref(),
                    s_sub,
                    ActorId::from_uuid(s_sub.as_uuid()),
                    now,
                )
                .await
                .unwrap();
                black_box(rec);
            });
        });
    });

    drop(store);
}

criterion_group!(benches, bench_vault_policy_and_budgets);
criterion_main!(benches);
