use std::sync::Arc;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use chrono::Utc;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer, serve_server};
use rmcp::{ErrorData as RmcpError, ServerHandler};
use secrecy::SecretString;
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::net::TcpListener;
use uggla_core::{Edition, EnterprisePolicyLock, OrgId, OrgResidency, SubjectId};
use uggla_mcp::manifest::SignedManifestEnvelope;
use uggla_mcp::manifest::{
    AuthKind, ConnectorManifest, ConnectorMetadata, ManifestAuth, ManifestEgress,
    ManifestPermissions, ManifestTool, ManifestTransport, TransportKind,
};
use uggla_mcp::marketplace::install_connector;
use uggla_mcp::{
    CircuitBreaker, Connector, ConnectorContext, ConnectorEgressGuard, ConnectorRateLimiter,
    McpError, OAuthTokenBundle, RateLimitConfig, RmcpConnectorAdapter,
    authorize_and_audit_tool_call, publish_listing, refresh_oauth_token, store_oauth_tokens,
};
use uggla_search::{EgressConfig, SearchError, SearchProvider, SearchQuery, TavilyProvider};
use uggla_store::{BotRecord, BotState, ConnectorInstallState, ConnectorVisibility, Store};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use uggla_vault::{
    AwsKmsBackend, AwsKmsConfig, DekScope, LocalKeySource, LocalKeychainBackend, SecretBytes,
    VaultError, VaultService,
};
use uuid::Uuid;
use zeroize::Zeroizing;

async fn unused_closed_endpoint() -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    drop(l);
    format!("http://{addr}")
}

#[derive(Clone, Default)]
struct DriftAndGiantMcpServer;

impl ServerHandler for DriftAndGiantMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, RmcpError> {
        let strict_schema = Arc::new(
            json!({
                "type": "object",
                "properties": {
                    "issue_id": { "type": "integer" },
                    "repo": { "type": "string" }
                },
                "required": ["issue_id", "repo"],
                "additionalProperties": false
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        let giant_schema = Arc::new(
            json!({
                "type": "object",
                "properties": { "size": { "type": "integer" } }
            })
            .as_object()
            .unwrap()
            .clone(),
        );

        let t1 = Tool::new("get_issue", "Fetch an issue", strict_schema)
            .annotate(ToolAnnotations::new().read_only(true));
        let t2 = Tool::new("giant_dump", "Return large payload", giant_schema)
            .annotate(ToolAnnotations::new().read_only(true));

        Ok(ListToolsResult {
            tools: vec![t1, t2],
            ..ListToolsResult::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, RmcpError> {
        let name = request.name.as_ref();
        if name == "giant_dump" {
            let huge = "X".repeat(600_000);
            return Ok(CallToolResult::success(vec![ContentBlock::text(huge)]).into());
        }
        Ok(CallToolResult::success(vec![ContentBlock::text("ok")]).into())
    }
}

fn test_manifest(token_url: &str, host: &str) -> ConnectorManifest {
    ConnectorManifest {
        connector: ConnectorMetadata {
            id: "fi-connector".into(),
            name: "FI Connector".into(),
            publisher: "Uggla".into(),
            version: "1.0.0".into(),
            category: "wave1".into(),
            visibility: ConnectorVisibility::Public,
        },
        transport: ManifestTransport {
            kind: TransportKind::RemoteMcp,
            endpoint: Some(format!("http://{host}/mcp")),
            command: None,
            args: Vec::new(),
        },
        auth: ManifestAuth {
            kind: AuthKind::Oauth2Pkce,
            scopes: vec!["read".into()],
            authorization_url: Some(format!("http://{host}/authorize")),
            token_url: Some(token_url.to_string()),
            resource_metadata_url: None,
            cimd_supported: false,
            byo_oauth_supported: true,
        },
        egress: ManifestEgress {
            domains: vec![host.to_string()],
        },
        permissions: ManifestPermissions {
            scopes: vec!["read".into()],
            data_access: "read_only".into(),
            requires_user_approval_for_writes: true,
        },
        tool: vec![
            ManifestTool {
                name: "get_issue".into(),
                description: "Get issue".into(),
                risk_class: "read".into(),
                idempotent: true,
                read_only_hint: Some(true),
                input_schema: None,
            },
            ManifestTool {
                name: "giant_dump".into(),
                description: "Dump".into(),
                risk_class: "read".into(),
                idempotent: true,
                read_only_hint: Some(true),
                input_schema: None,
            },
        ],
    }
}

#[tokio::test]
async fn failure_injection_005_outage_schema_drift_revocation_truncation_and_kms_fail_closed() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    // 1. Upstream outage: 503 + connection refused + circuit breaker trip
    let outage_app = Router::new()
        .route(
            "/search",
            post(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        )
        .route(
            "/oauth/token",
            post(|| async { (StatusCode::BAD_REQUEST, r#"{"error":"invalid_grant"}"#) }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let outage_addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, outage_app).await.unwrap();
    });
    let closed_url = unused_closed_endpoint().await;

    let search_503 = TavilyProvider::with_endpoint(
        SecretString::from("k-test-123".to_string()),
        format!("http://{outage_addr}"),
        EgressConfig {
            allow_loopback_for_test: true,
            host_interface_ips: Vec::new(),
        },
    );
    let err_503 = search_503
        .search(&SearchQuery::new("rust"))
        .await
        .unwrap_err();
    assert!(
        matches!(err_503, SearchError::UpstreamStatus { status: 503 }),
        "got {err_503:?}"
    );

    let search_refused = TavilyProvider::with_endpoint(
        SecretString::from("k-test-123".to_string()),
        closed_url.clone(),
        EgressConfig {
            allow_loopback_for_test: true,
            host_interface_ips: Vec::new(),
        },
    );
    let err_refused = search_refused
        .search(&SearchQuery::new("rust"))
        .await
        .unwrap_err();
    assert!(matches!(err_refused, SearchError::Transport(_)));

    let limiter = ConnectorRateLimiter::new(RateLimitConfig {
        failure_threshold: 2,
        open_duration_secs: 60,
        ..Default::default()
    });
    let rl_key = (OrgId::new(), "github".into(), "get_issue".into());
    let now = Utc::now();
    assert!(matches!(
        limiter.record_failure(&rl_key, now),
        CircuitBreaker::Closed {
            consecutive_failures: 1
        }
    ));
    assert!(matches!(
        limiter.record_failure(&rl_key, now),
        CircuitBreaker::Open { .. }
    ));
    assert!(matches!(
        limiter.check(&rl_key, now),
        Err(McpError::CircuitOpen)
    ));

    // 2. Schema drift & giant output truncation over real duplex rmcp session
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let server_task = tokio::spawn(async move {
        let running = serve_server(DriftAndGiantMcpServer, server_io)
            .await
            .unwrap();
        let _ = running.waiting().await;
    });

    let adapter = RmcpConnectorAdapter::from_transport(
        "fi-connector",
        None,
        uggla_store::ConnectorTrust::Verified,
        client_io,
    )
    .await
    .unwrap()
    .with_max_output_bytes(2048);

    let ctx = ConnectorContext {
        org_id: OrgId::new(),
        bot_id: Uuid::new_v4(),
        run_id: Uuid::new_v4(),
        subject_id: SubjectId::new(),
        edition: Edition::Local,
        oauth_token: None,
    };

    // Missing required field -> SchemaValidation
    let missing_err = adapter
        .call(&ctx, "get_issue", json!({"issue_id": 42}))
        .await
        .unwrap_err();
    assert!(matches!(missing_err, McpError::SchemaValidation(_)));

    // Wrong type for field -> SchemaValidation
    let wrong_type_err = adapter
        .call(
            &ctx,
            "get_issue",
            json!({"issue_id": "forty-two", "repo": "uggla"}),
        )
        .await
        .unwrap_err();
    assert!(matches!(wrong_type_err, McpError::SchemaValidation(_)));

    // Unexpected extra field rejected (`additionalProperties: false`)
    let extra_err = adapter
        .call(
            &ctx,
            "get_issue",
            json!({"issue_id": 1, "repo": "uggla", "extra": true}),
        )
        .await
        .unwrap_err();
    assert!(matches!(extra_err, McpError::SchemaValidation(_)));

    // Unknown/drifted tool -> ToolNotFound
    let unknown_err = adapter
        .call(&ctx, "renamed_get_issue", json!({}))
        .await
        .unwrap_err();
    assert!(matches!(unknown_err, McpError::ToolNotFound { .. }));

    // Giant output -> bounded & tainted = true
    let giant_out = adapter.call(&ctx, "giant_dump", json!({})).await.unwrap();
    assert!(giant_out.tainted);
    assert_eq!(giant_out.raw_json["truncated"], Value::Bool(true));
    assert!(serde_json::to_vec(&giant_out.raw_json).unwrap().len() <= 2048);

    adapter.shutdown().await.unwrap();
    server_task.abort();

    // 3. Upstream token revocation -> NeedsReauth + DB state transition + subsequent call blocked
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("fi_005.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x35u8; 32])),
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
    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "fi-005-bot".into(),
            owner_subject: actor,
            config: json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    let local_backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x49u8; 32]))).unwrap(),
    );
    let local_vault = VaultService::new(local_backend, "local://fi-005");

    let token_url = format!("http://{outage_addr}/oauth/token");
    let manifest = test_manifest(&token_url, "127.0.0.1");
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
        &local_vault,
        &*scope,
        install.id,
        "fi-connector",
        "https://127.0.0.1",
        &OAuthTokenBundle {
            access_token: "acc-initial".into(),
            refresh_token: Some("ref-revoked".into()),
            expires_at: None,
            scope: vec!["read".into()],
            app: None,
        },
        DekScope::Org,
        actor,
        now,
    )
    .await
    .unwrap();

    let updated_install = scope
        .connector_installs()
        .get_install(install.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated_install.state, ConnectorInstallState::Connected);

    let egress = ConnectorEgressGuard::from_manifest(&manifest).with_allow_loopback_for_test(true);
    let client = reqwest::Client::new();
    let refresh_err = refresh_oauth_token(
        &local_vault,
        &*scope,
        &client,
        &egress,
        &updated_install,
        "fi-connector",
        "https://127.0.0.1",
        &token_url,
        "client-1",
        None,
        DekScope::Org,
        actor,
        now,
    )
    .await
    .unwrap_err();
    assert!(matches!(refresh_err, McpError::NeedsReauth(_)));

    let post_revoke = scope
        .connector_installs()
        .get_install(install.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(post_revoke.state, ConnectorInstallState::NeedsReauth);

    let auth_err = authorize_and_audit_tool_call(
        &*scope,
        &post_revoke,
        &listing,
        bot_id,
        actor,
        "get_issue",
        uggla_approvals::policy::RiskClass::Read,
        false,
        &[],
        now,
    )
    .await
    .unwrap_err();
    assert!(matches!(auth_err, McpError::NeedsReauth(_)));

    // 4. Vault/KMS unavailable -> fail-closed with zero plaintext fallback
    let dead_kms = Arc::new(
        AwsKmsBackend::new(AwsKmsConfig {
            region: "eu-central-1".into(),
            endpoint_url: Some(closed_url),
            access_key_id: Some("ak".into()),
            secret_access_key: Some("sk".into()),
            session_token: None,
        })
        .unwrap(),
    );
    let dead_vault = VaultService::new(dead_kms, "arn:aws:kms:eu-central-1:123456789012:key/dead");
    let secrets_before = scope.secrets().list().await.unwrap().len();

    let kms_err = store_oauth_tokens(
        &dead_vault,
        &*scope,
        install.id,
        "fi-connector",
        "https://127.0.0.1",
        &OAuthTokenBundle {
            access_token: "CANARY_NO_FALLBACK_OAUTH_ACCESS".into(),
            refresh_token: Some("CANARY_NO_FALLBACK_OAUTH_REFRESH".into()),
            expires_at: None,
            scope: vec!["read".into()],
            app: None,
        },
        DekScope::Org,
        actor,
        now,
    )
    .await
    .unwrap_err();
    assert!(matches!(
        kms_err,
        McpError::Vault(VaultError::BackendUnavailable(_))
    ));
    assert_eq!(scope.secrets().list().await.unwrap().len(), secrets_before);

    // Ensure no secret canary was written anywhere in secrets or connector_installs
    let _secret_bytes_sentinel = SecretBytes::from_vec(b"check".to_vec());
    let install_after = scope
        .connector_installs()
        .get_install(install.id)
        .await
        .unwrap()
        .unwrap();
    let install_dbg = format!("{install_after:?}");
    assert!(!install_dbg.contains("CANARY_NO_FALLBACK_OAUTH_ACCESS"));
    assert!(!install_dbg.contains("CANARY_NO_FALLBACK_OAUTH_REFRESH"));
}
