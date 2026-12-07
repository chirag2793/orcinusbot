use std::fmt;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use chrono::Utc;
use orcinus_core::{Edition, EnterprisePolicyLock, OrgId, OrgResidency, SubjectId};
use orcinus_mcp::manifest::{
    AuthKind, ConnectorManifest, ConnectorMetadata, ManifestAuth, ManifestEgress,
    ManifestPermissions, ManifestTool, ManifestTransport, SignedManifestEnvelope, TransportKind,
};
use orcinus_mcp::marketplace::install_connector;
use orcinus_mcp::{
    ByoOAuthConfig, ConnectorContext, ConnectorEgressGuard, OAuthCallback, OAuthPendingAuth,
    OAuthTokenBundle, load_oauth_tokens, publish_listing, refresh_oauth_token, store_oauth_tokens,
    verify_oauth_callback,
};
use orcinus_store::{ConnectorVisibility, Store};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_vault::{DekScope, LocalKeySource, LocalKeychainBackend, SecretBytes, VaultService};
use serde_json::json;
use sqlx::Row;
use tempfile::tempdir;
use tokio::net::TcpListener;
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
async fn leak_canaries_005_oauth_tokens_and_client_secrets_absent_from_debug_db_logs_and_errors() {
    let access_canary = "CANARY_OAUTH_ACCESS_TOKEN_005_9f8e7d";
    let refresh_canary = "CANARY_OAUTH_REFRESH_TOKEN_005_1a2b3c";
    let client_secret_canary = "CANARY_OAUTH_CLIENT_SECRET_005_xyz789";
    let auth_code_canary = "CANARY_OAUTH_AUTH_CODE_005_code456";

    let captured = Arc::new(Mutex::new(String::new()));
    let subscriber = tracing_subscriber::registry().with(LogCapture(Arc::clone(&captured)));
    let _guard = tracing::subscriber::set_default(subscriber);

    let mut observed_surfaces = Vec::new();
    let now = Utc::now();

    // 1. OAuthTokenBundle, ConnectorContext, OAuthPendingAuth, OAuthCallback Debug formatting
    let bundle = OAuthTokenBundle {
        access_token: access_canary.to_string(),
        refresh_token: Some(refresh_canary.to_string()),
        expires_at: Some(now),
        scope: vec!["repo:status".into()],
    };
    observed_surfaces.push(format!("{bundle:?}"));

    let ctx = ConnectorContext {
        org_id: OrgId::new(),
        bot_id: Uuid::new_v4(),
        run_id: Uuid::new_v4(),
        subject_id: SubjectId::new(),
        edition: Edition::Local,
        oauth_token: Some(SecretBytes::from_vec(access_canary.as_bytes().to_vec())),
    };
    observed_surfaces.push(format!("{ctx:?}"));

    let pending = OAuthPendingAuth::new(
        "https://app.orcinus.dev/oauth/callback",
        vec!["read".into()],
        now,
    )
    .unwrap();
    observed_surfaces.push(format!("{pending:?}"));

    let bad_callback = OAuthCallback {
        code: auth_code_canary.to_string().into(),
        state: "wrong-state".into(),
        redirect_uri: "https://evil.example/cb".into(),
    };
    observed_surfaces.push(format!("{bad_callback:?}"));
    let cb_err = verify_oauth_callback(&pending, &bad_callback).unwrap_err();
    observed_surfaces.push(format!("{cb_err} {cb_err:?}"));

    // 2. VaultService::put_secret / open_secret_by_id + ByoOAuthConfig + DB rows + refresh error path
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("canary005.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x41u8; 32])),
        audit_kek: Some([0x77u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org_id = OrgId::new();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let actor = SubjectId::new();

    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x51u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend, "local://canary005-kek");

    let client_secret_meta = vault
        .put_secret(
            &*scope,
            "byo-oauth-client-secret",
            "oauth_client_secret",
            &SecretBytes::from_vec(client_secret_canary.as_bytes().to_vec()),
            "https://127.0.0.1",
            DekScope::Org,
            actor,
            now,
        )
        .await
        .unwrap();
    observed_surfaces.push(format!("{client_secret_meta:?}"));

    let byo = ByoOAuthConfig {
        client_id: "byo-client-123".into(),
        client_secret_id: Some(client_secret_meta.id),
        redirect_uri: "https://app.orcinus.dev/oauth/callback".into(),
    };
    observed_surfaces.push(format!("{byo:?}"));
    observed_surfaces.push(serde_json::to_string(&byo).unwrap());

    // Open secret and verify only expose_bytes() contains the canary, never Debug of metadata/SecretBytes
    let (opened_meta, opened_bytes) = vault
        .open_secret_by_id(&*scope, client_secret_meta.id, actor, now)
        .await
        .unwrap();
    observed_surfaces.push(format!("{opened_meta:?}"));
    observed_surfaces.push(format!("{opened_bytes:?}"));
    assert_eq!(opened_bytes.expose_bytes(), client_secret_canary.as_bytes());

    let app = Router::new().route("/token", post(|| async { StatusCode::UNAUTHORIZED }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let token_url = format!("http://{addr}/token");

    let manifest = ConnectorManifest {
        connector: ConnectorMetadata {
            id: "canary-conn".into(),
            name: "Canary Conn".into(),
            publisher: "Orcinus".into(),
            version: "1.0.0".into(),
            category: "wave1".into(),
            visibility: ConnectorVisibility::Public,
        },
        transport: ManifestTransport {
            kind: TransportKind::RemoteMcp,
            endpoint: Some(format!("http://{addr}/mcp")),
            command: None,
            args: Vec::new(),
        },
        auth: ManifestAuth {
            kind: AuthKind::Oauth2Pkce,
            scopes: vec!["read".into()],
            authorization_url: Some(format!("http://{addr}/auth")),
            token_url: Some(token_url.clone()),
            resource_metadata_url: None,
            cimd_supported: false,
            byo_oauth_supported: true,
        },
        egress: ManifestEgress {
            domains: vec!["127.0.0.1".into()],
        },
        permissions: ManifestPermissions {
            scopes: vec!["read".into()],
            data_access: "read_only".into(),
            requires_user_approval_for_writes: true,
        },
        tool: vec![ManifestTool {
            name: "read_item".into(),
            description: "Read item".into(),
            risk_class: "read".into(),
            idempotent: true,
            read_only_hint: Some(true),
            input_schema: Some(json!({})),
        }],
    };
    let env = SignedManifestEnvelope {
        manifest_toml: String::from_utf8(manifest.canonical_bytes().unwrap()).unwrap(),
        digest: manifest.manifest_digest().unwrap(),
        signature: None,
        countersignature: None,
    };
    let listing = publish_listing(
        &*scope,
        &manifest,
        &env,
        ConnectorVisibility::Public,
        &[],
        now,
    )
    .await
    .unwrap();
    let install = install_connector(
        &*scope,
        Edition::Local,
        &EnterprisePolicyLock::default(),
        &listing,
        &[],
        actor,
        now,
    )
    .await
    .unwrap();

    store_oauth_tokens(
        &vault,
        &*scope,
        install.id,
        "canary-conn",
        "https://127.0.0.1",
        &bundle,
        DekScope::Org,
        actor,
        now,
    )
    .await
    .unwrap();

    let connected = scope
        .connector_installs()
        .get_install(install.id)
        .await
        .unwrap()
        .unwrap();
    observed_surfaces.push(format!("{connected:?}"));

    // Roundtrip from vault still works via explicit load_oauth_tokens
    let loaded = load_oauth_tokens(&vault, &*scope, &connected, actor, now)
        .await
        .unwrap();
    assert_eq!(loaded.access_token, access_canary);
    observed_surfaces.push(format!("{loaded:?}"));

    // Trigger refresh failure path and inspect error + audit + DB rows
    let egress = ConnectorEgressGuard::from_manifest(&manifest).with_allow_loopback_for_test(true);
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::new();
    let refresh_err = refresh_oauth_token(
        &vault,
        &*scope,
        &client,
        &egress,
        &connected,
        "canary-conn",
        "https://127.0.0.1",
        &token_url,
        &byo.client_id,
        byo.client_secret_id,
        DekScope::Org,
        actor,
        now,
    )
    .await
    .unwrap_err();
    observed_surfaces.push(format!("{refresh_err} {refresh_err:?}"));

    let audit_rows = scope.audit().list_from(0).await.unwrap();
    observed_surfaces.push(format!("{audit_rows:?}"));

    // Inspect raw SQLite columns in connector_installs and secrets to ensure zero plaintext leaks
    let rows =
        sqlx::query("SELECT id, state, oauth_app_ref, token_secret_id FROM connector_installs")
            .fetch_all(store.pool())
            .await
            .unwrap();
    for r in rows {
        let state: String = r.get("state");
        let app_ref: Option<String> = r.get("oauth_app_ref");
        observed_surfaces.push(format!("{state} {app_ref:?}"));
    }

    let secret_rows = sqlx::query("SELECT handle, kind, origin_pattern, value_enc FROM secrets")
        .fetch_all(store.pool())
        .await
        .unwrap();
    for r in secret_rows {
        let handle: String = r.get("handle");
        let kind: String = r.get("kind");
        let origin: String = r.get("origin_pattern");
        let ct: Vec<u8> = r.get("value_enc");
        observed_surfaces.push(format!("{handle} {kind} {origin}"));
        let ct_lossy = String::from_utf8_lossy(&ct).into_owned();
        observed_surfaces.push(ct_lossy);
    }

    observed_surfaces.push(captured.lock().unwrap().clone());

    for surface in &observed_surfaces {
        for canary in [
            access_canary,
            refresh_canary,
            client_secret_canary,
            auth_code_canary,
        ] {
            assert!(
                !surface.contains(canary),
                "canary `{canary}` leaked in observed surface: {surface}"
            );
        }
    }
}
