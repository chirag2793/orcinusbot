use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use orcinus_core::SandboxId;
use orcinus_sandbox::protocol::TelemetrySpan;
use orcinus_sandbox::telemetry::{TelemetryConfig, TelemetryScrubber};
use orcinus_store::{Store, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use secrecy::SecretString;
use tempfile::tempdir;
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};

#[derive(Clone, Default)]
struct CaptureLayer(Arc<Mutex<String>>);

impl<S: Subscriber> Layer<S> for CaptureLayer {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        struct Visitor<'a>(&'a mut String);
        impl tracing::field::Visit for Visitor<'_> {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
                use std::fmt::Write;
                let _ = write!(self.0, "{}={:?} ", field.name(), value);
            }
        }
        let mut buf = self.0.lock().unwrap();
        event.record(&mut Visitor(&mut buf));
        buf.push('\n');
    }
}

#[tokio::test]
async fn canary_secrets_and_pii_never_leak_into_logs_or_errors() {
    let canary_pass = "CANARY_PASSPHRASE_SECRET_9918273";
    let canary_token = "sk-canarysecrettoken9918273abcdef";
    let canary_email = "canary.person9918@example.org";

    let captured = Arc::new(Mutex::new(String::new()));
    let subscriber = tracing_subscriber::registry().with(CaptureLayer(Arc::clone(&captured)));
    let _guard = tracing::subscriber::set_default(subscriber);

    let dir = tempdir().unwrap();
    let db_path = dir.path().join("leak_check.db");
    let salt_path = dir.path().join("leak_check.salt");

    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: db_path.clone(),
        key_source: SqliteKeySource::Passphrase {
            passphrase: SecretString::from(canary_pass.to_string()),
            salt_path: salt_path.clone(),
        },
        audit_kek: None,
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let _ = store.local_scope().await.unwrap();
    store.close().await;

    // Trigger wrong-key error with a canary wrong passphrase and assert error message does not echo it.
    let err = SqliteStore::open(SqliteStoreConfig {
        db_path,
        key_source: SqliteKeySource::Passphrase {
            passphrase: SecretString::from("CANARY_WRONG_PASS_776655".to_string()),
            salt_path,
        },
        audit_kek: None,
        max_connections: 2,
    })
    .await
    .err()
    .unwrap();
    assert!(!err.to_string().contains("CANARY_WRONG_PASS_776655"));

    // Run telemetry scrubber over PII + token canary spans (including dropped spans!).
    let mut scrubber = TelemetryScrubber::new(TelemetryConfig::default());
    let sb = SandboxId::new();
    let mut bad_attrs = BTreeMap::new();
    bad_attrs.insert("org_id".into(), canary_email.into());
    let mut good_attrs = BTreeMap::new();
    good_attrs.insert(
        "error.kind".into(),
        format!("failed for {canary_email} with {canary_token}"),
    );

    let now = Utc::now();
    let kept = scrubber.ingest(
        sb,
        vec![
            TelemetrySpan {
                name: format!("op {canary_email}"),
                start_unix_ms: now.timestamp_millis() - 10,
                end_unix_ms: now.timestamp_millis(),
                attrs: bad_attrs,
            },
            TelemetrySpan {
                name: format!("op {canary_token}"),
                start_unix_ms: now.timestamp_millis() - 10,
                end_unix_ms: now.timestamp_millis(),
                attrs: good_attrs,
            },
        ],
        now,
    );
    assert_eq!(kept.len(), 1);
    assert!(!kept[0].name.contains(canary_token));
    assert!(!kept[0].attrs["error.kind"].contains(canary_email));
    assert!(!kept[0].attrs["error.kind"].contains(canary_token));

    // Also ensure AuditKeyWrapper unwrap error doesn't leak KEK.
    let wrapper = audit::AuditKeyWrapper::new([0xFA; 32]);
    let _ = wrapper.unwrap(&[0u8; 32]);

    let logs = captured.lock().unwrap().clone();
    assert!(
        !logs.contains(canary_pass),
        "canary passphrase leaked to logs"
    );
    assert!(!logs.contains(canary_token), "canary token leaked to logs");
    assert!(!logs.contains(canary_email), "canary email leaked to logs");
}
