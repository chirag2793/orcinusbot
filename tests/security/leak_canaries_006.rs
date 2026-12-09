use std::fmt;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_memory::embed::LocalHashEmbedder;
use orcinus_memory::extract::ExtractionSource;
use orcinus_memory::store::MemoryPipeline;
use orcinus_receipts::chain::{ReceiptEntry, ReceiptRunMetadata};
use orcinus_receipts::sign::{InMemoryReceiptKeyring, ReceiptBuilder, persist_receipt};
use orcinus_store::{BotRecord, BotState, Store, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_teach::recorder::{
    AccessibilityRef, RawTakeControlEvent, RecordedActionKind, TeachRecorder,
};
use orcinus_vault::{LocalKeySource, LocalKeychainBackend, VaultService};
use sqlx::Row;
use tempfile::tempdir;
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Clone, Default)]
struct LogCapture(Arc<Mutex<String>>);

impl<S: Subscriber> Layer<S> for LogCapture {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        struct V<'a>(&'a mut String);
        impl tracing::field::Visit for V<'_> {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
                use std::fmt::Write;
                let _ = write!(self.0, "{}={:?} ", field.name(), value);
            }
        }
        let mut buf = self.0.lock().unwrap();
        event.record(&mut V(&mut buf));
        buf.push('\n');
    }
}

#[tokio::test]
async fn leak_canaries_006_signing_keys_memories_and_teach_secrets_absent_everywhere() {
    let mem_canary = "CANARY_MEMORY_PLAINTEXT_006_PRIVATE_NOTE_9a8b";
    let teach_pw_canary = "CANARY_TEACH_PASSWORD_006_DO_NOT_RECORD_7c6d";
    let key_seed: [u8; 32] = *b"CANARY_RECEIPT_KEY_SEED_006_!!__";
    let key_seed_hex = hex::encode(key_seed);

    let captured = Arc::new(Mutex::new(String::new()));
    let subscriber = tracing_subscriber::registry().with(LogCapture(Arc::clone(&captured)));
    let _guard = tracing::subscriber::set_default(subscriber);

    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("canaries006.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x14u8; 32])),
        audit_kek: Some([0x24u8; 32]),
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
            name: "canary-bot".into(),
            owner_subject: sub,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    // 1. Receipt signing keyring Debug + serialized receipt omit private seed
    let keyring = InMemoryReceiptKeyring::from_secret_seed("k-canary", key_seed);
    tracing::info!(kr = ?keyring, "keyring initialized");
    let receipt = ReceiptBuilder::build_and_sign(
        &keyring,
        ReceiptRunMetadata {
            org_id,
            run_id: Uuid::new_v4(),
            routine_id: None,
            bot_id,
            step_count: 1,
            created_at: now,
        },
        vec![ReceiptEntry {
            step_hash: [0x11u8; 32],
            policy_decision_hash: [0x22u8; 32],
            approval_hash: None,
        }],
    )
    .unwrap();
    let rec = persist_receipt(scope.as_ref(), &receipt).await.unwrap();
    let receipt_json = serde_json::to_string(&receipt).unwrap();
    assert!(!receipt_json.contains(&key_seed_hex));
    assert!(!format!("{rec:?}").contains(&key_seed_hex));

    // 2. Memory stores only encrypted ciphertext; Debug and raw DB column contain zero plaintext
    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x55u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend, "local-kek");
    let mut mem = MemoryPipeline::new(Arc::new(LocalHashEmbedder::new(64)));
    let mem_id = mem
        .extract_and_store(
            scope.as_ref(),
            &vault,
            bot_id,
            Some(sub),
            None,
            mem_canary,
            ExtractionSource::TrustedUser,
            false,
            now,
        )
        .await
        .unwrap();
    let mem_row = scope.memories().get(mem_id).await.unwrap().unwrap();
    let mem_dbg = format!("{mem_row:?}");
    assert!(!mem_dbg.contains(mem_canary));
    assert!(!String::from_utf8_lossy(&mem_row.content_enc).contains(mem_canary));

    let raw_enc: Vec<u8> = sqlx::query("SELECT content_enc FROM memories WHERE id = ?1")
        .bind(mem_id.as_bytes().as_slice())
        .fetch_one(store.pool())
        .await
        .unwrap()
        .get("content_enc");
    assert!(!String::from_utf8_lossy(&raw_enc).contains(mem_canary));

    // 3. Teach recorder omits password input everywhere (draft, proposal, recording, logs)
    let draft = TeachRecorder::record_and_propose(
        scope.as_ref(),
        &vault,
        bot_id,
        sub,
        "canary-teach",
        &[RawTakeControlEvent {
            kind: RecordedActionKind::TypeText,
            accessibility_ref: Some(AccessibilityRef {
                role: "textbox".into(),
                name: "Password".into(),
                ax_path: "/form/password".into(),
            }),
            fallback_coords: None,
            typed_text: Some(teach_pw_canary.into()),
            is_secret_field: true,
            snapshot_diff_summary: "typed".into(),
        }],
        false,
        now,
    )
    .await
    .unwrap();
    tracing::info!(?draft, "draft prepared");
    let prop_row = scope
        .proposals()
        .get_proposal(draft.proposal_id)
        .await
        .unwrap()
        .unwrap();
    let rec_row = scope
        .proposals()
        .get_teach_recording(draft.recording_id)
        .await
        .unwrap()
        .unwrap();
    assert!(!format!("{prop_row:?}").contains(teach_pw_canary));
    assert!(!format!("{rec_row:?}").contains(teach_pw_canary));
    assert!(
        !serde_json::to_string(&draft)
            .unwrap()
            .contains(teach_pw_canary)
    );

    let logs = captured.lock().unwrap().clone();
    assert!(!logs.contains(mem_canary));
    assert!(!logs.contains(teach_pw_canary));
    assert!(!logs.contains(&key_seed_hex));
}
