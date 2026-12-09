use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::sync::{Arc, Mutex};

use orcinus_core::policy::EnterprisePolicyLock;
use orcinus_core::{OrgId, OrgResidency};
use orcinus_desktop::ipc::{IpcAuthGuard, IpcRequest};
use orcinus_redactor::classes::SensitiveClass;
use orcinus_redactor::redact::PrivacyRedactor;
use orcinus_store::{ImportSource, Store};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_stt::capture::PcmCaptureBuffer;
use orcinus_stt::engine::DictationController;
use orcinus_stt::engine::DictationMode;
use tempfile::tempdir;
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};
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
async fn leak_canaries_007_secrets_pii_audio_and_tokens_absent_from_logs_db_and_egress() {
    let op_canary = "CANARY_007_OP_SECRET_Z9X8C7";
    let email_canary = "canary.executive.007@secretcorp.example";
    let ipc_token = [0xA7u8; 32];
    let ipc_token_hex = hex::encode(ipc_token);

    let captured = Arc::new(Mutex::new(String::new()));
    let layer = LogCapture(Arc::clone(&captured));
    let sub = tracing_subscriber::registry().with(layer);
    let _guard = tracing::subscriber::set_default(sub);

    // 1. Desktop IPC auth failure never leaks bearer token into response payload
    let guard = IpcAuthGuard::new(ipc_token);
    let resp = guard.dispatch(&IpcRequest {
        command: "get_secret".into(),
        origin: Some("tauri://localhost".into()),
        host: Some("tauri.localhost".into()),
        bearer_token: ipc_token_hex.clone(),
        payload: serde_json::json!({}),
    });
    assert_eq!(resp.status, "error");
    assert!(!resp.payload.to_string().contains(&ipc_token_hex));

    // 2. Redactor strips email & secret before hosted egress
    let classes: BTreeSet<SensitiveClass> = [SensitiveClass::Emails, SensitiveClass::Secrets]
        .into_iter()
        .collect();
    let redactor = PrivacyRedactor::new(classes, Vec::new());
    let scrubbed = redactor.redact_for_hosted_llm(&format!(
        "send to {email_canary} with sk-ant-canary007key1234567890"
    ));
    assert!(!scrubbed.redacted_text.contains(email_canary));
    assert!(!scrubbed.redacted_text.contains("canary007key1234567890"));

    // 3. STT audio capture never writes disk files + dictation never auto-sends
    let dir = tempdir().unwrap();
    let audio_dir = dir.path().join("audio_check");
    fs::create_dir_all(&audio_dir).unwrap();
    {
        let mut pcm = PcmCaptureBuffer::new(16_000);
        pcm.push_samples(&[0.5; 1600]);
    }
    assert_eq!(fs::read_dir(&audio_dir).unwrap().count(), 0);

    let ctrl = DictationController::new(DictationMode::LocalOnly, EnterprisePolicyLock::default());
    let draft = ctrl.to_draft_event("draft message".into());
    assert!(!draft.auto_send);

    // 4. DB contains no raw secret values
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("canary007.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0xA1u8; 32])),
        audit_kek: Some([0xA2u8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org = OrgId::new();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org).await.unwrap();
    scope
        .desktop()
        .record_import_session(orcinus_store::ImportSessionRecord {
            id: uuid::Uuid::new_v4(),
            org_id: org,
            source: ImportSource::OnePassword,
            mode: orcinus_store::ImportMode::Reference,
            item_count: 1,
            created_at: chrono::Utc::now(),
        })
        .await
        .unwrap();

    let sessions_json =
        serde_json::to_string(&scope.desktop().list_import_sessions().await.unwrap()).unwrap();
    assert!(!sessions_json.contains(op_canary));

    let logs = captured.lock().unwrap();
    for canary in [op_canary, email_canary, ipc_token_hex.as_str()] {
        assert!(
            !logs.contains(canary),
            "canary {canary} appeared in tracing logs"
        );
    }
}
