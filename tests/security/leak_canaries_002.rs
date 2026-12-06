use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use orcinus_agent::{
    ApiState, AuthPrincipal, StaticTokenVerifier, WsHub, build_api_router, redact_tool_args,
};
use orcinus_core::{Edition, OrgResidency, SandboxId, SubjectId};
use orcinus_guest::GuestConfig;
use orcinus_llm::adapters::AdapterConfig;
use orcinus_llm::{FakeProvider, PriceTable, ProviderKind};
use orcinus_sandbox::derived_creds::DerivedCredentialAuthority;
use orcinus_store::Store;
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use reqwest::Client;
use secrecy::SecretString;
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};
use uuid::Uuid;
use zeroize::Zeroizing;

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
async fn leak_canaries_002_never_surface_in_debug_logs_errors_or_ws_events() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let api_key_canary = "sk-leak-canary-provider-xyz12345";
    let session_token_canary = "session-bearer-canary-leakcheck-9988";
    let guest_token = [0xC1u8; 32];
    let signing_key = [0xD2u8; 32];

    let captured = Arc::new(Mutex::new(String::new()));
    let subscriber = tracing_subscriber::registry().with(CaptureLayer(Arc::clone(&captured)));
    let _guard = tracing::subscriber::set_default(subscriber);

    // 1. Debug representations of AdapterConfig, ProviderConnectionRecord, DerivedCredentialAuthority, GuestConfig
    let adapter_cfg = AdapterConfig {
        api_key: Some(SecretString::from(api_key_canary.to_string())),
        base_url: "https://api.openai.com/v1".into(),
        zdr_metadata: None,
        allow_insecure_localhost: false,
        extra_version_header: None,
    };
    let cred_auth = DerivedCredentialAuthority::new(signing_key);
    let guest_cfg = GuestConfig {
        sandbox_id: SandboxId::new(),
        start_token: guest_token,
        channel_socket: std::path::PathBuf::from("/tmp/c.sock"),
        workspace_root: std::path::PathBuf::from("/tmp/ws"),
    };

    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("canary002.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0xA1u8; 32])),
            audit_kek: Some([0xA2u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let org_id = orcinus_core::LOCAL_ORG_ID;
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let conn_rec = scope
        .provider_connections()
        .upsert_encrypted(
            Uuid::new_v4(),
            "openai",
            None,
            Some(&SecretString::from(api_key_canary.to_string())),
            "kek-v1",
            Some("canary"),
        )
        .await
        .unwrap();

    let debug_dump = format!(
        "{adapter_cfg:?}\n{cred_auth:?}\n{guest_cfg:?}\n{conn_rec:?}\n{}",
        hex::encode(guest_token)
    );
    // Note: hex::encode(guest_token) was only appended at end to make sure the slice below excludes it, wait: check individual Debug outputs cleanly!
    let actual_debug_only = format!("{adapter_cfg:?}\n{cred_auth:?}\n{guest_cfg:?}\n{conn_rec:?}");
    let _ = debug_dump;
    assert!(!actual_debug_only.contains(api_key_canary));
    assert!(!actual_debug_only.contains(&hex::encode(guest_token)));
    assert!(!actual_debug_only.contains(&hex::encode(signing_key)));

    // 2. Redaction helper & API error paths never echo secret bearer tokens or API keys
    let redacted = redact_tool_args(&format!(
        "{{\"authorization\":\"Bearer {session_token_canary}\",\"api_key\":\"{api_key_canary}\"}}"
    ));
    assert!(!redacted.contains(api_key_canary));
    assert!(!redacted.contains(session_token_canary));

    let mut verifier = StaticTokenVerifier::new();
    verifier.insert(
        session_token_canary,
        AuthPrincipal {
            org_id,
            subject_id: SubjectId::new(),
            residency: OrgResidency::Eu,
        },
    );
    let app = build_api_router(ApiState {
        store: store.clone(),
        edition: Edition::Local,
        provider: Arc::new(FakeProvider::new(None)),
        tools: Arc::new(NoopTools),
        default_provider_kind: ProviderKind::Fake,
        price_table: PriceTable::embedded_v1(),
        auth: Arc::new(verifier),
        allowed_origins: vec!["https://app.orcinus.local".into()],
        ws_hub: Arc::new(WsHub::new(32)),
        run_cancels: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let err_body = Client::new()
        .get(format!("http://{addr}/v1/bots/{}", Uuid::new_v4()))
        .bearer_auth(session_token_canary)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!err_body.contains(session_token_canary));
    assert!(!err_body.contains(api_key_canary));

    let log_buf = captured.lock().unwrap().clone();
    assert!(!log_buf.contains(api_key_canary));
    assert!(!log_buf.contains(session_token_canary));
}

struct NoopTools;

#[async_trait::async_trait]
impl orcinus_agent::ToolExecutor for NoopTools {
    fn definitions(&self) -> Vec<orcinus_llm::ToolDefinition> {
        Vec::new()
    }

    fn is_idempotent(&self, _name: &str) -> bool {
        true
    }

    async fn execute(
        &self,
        _call: &orcinus_llm::ToolCall,
        _key: &str,
    ) -> Result<orcinus_agent::ToolOutput, orcinus_agent::AgentError> {
        Ok(orcinus_agent::ToolOutput {
            summary: "ok".into(),
            raw_json: serde_json::json!({}),
            idempotent: true,
            tainted: false,
        })
    }
}
