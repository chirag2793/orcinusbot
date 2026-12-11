//! Spec 011 US3 end to end: the person switches on folder access, shares a folder with a bot,
//! and the bot reads and changes files there only with approval.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use reqwest::StatusCode;
use tempfile::tempdir;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use uggla_agent::{
    AgentError, ApiState, AuthPrincipal, GovernanceHandles, StaticTokenVerifier, ToolExecutor,
    ToolOutput, WsHub, build_governed_api_router,
};
use uggla_core::{Edition, OrgResidency, ProviderZdrMetadata, Region, SubjectId, ZdrStatus};
use uggla_llm::{
    Delta, FakeProvider, FakeResponse, FinishReason, PriceTable, ProviderKind, TokenUsage,
    ToolCall, ToolDefinition,
};
use uggla_store::{BotRecord, BotState, RunState, Store};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use uuid::Uuid;
use zeroize::Zeroizing;

struct NoTools;

#[async_trait]
impl ToolExecutor for NoTools {
    fn definitions(&self) -> Vec<ToolDefinition> {
        Vec::new()
    }
    fn is_idempotent(&self, _tool_name: &str) -> bool {
        false
    }
    async fn execute(&self, call: &ToolCall, _key: &str) -> Result<ToolOutput, AgentError> {
        Err(AgentError::PolicyDenied(format!(
            "unexpected tool {}",
            call.name
        )))
    }
}

fn tool_call(id: &str, name: &str, args: &str) -> FakeResponse {
    FakeResponse::Stream {
        deltas: vec![
            Delta::ToolCallStart {
                index: 0,
                id: id.into(),
                name: name.into(),
            },
            Delta::ToolCallArgsDelta {
                index: 0,
                json_fragment: args.into(),
            },
            Delta::Usage(TokenUsage {
                input_tokens: 10,
                output_tokens: 5,
                cached_tokens: None,
            }),
            Delta::Done(FinishReason::ToolUse),
        ],
        per_delta_delay: Duration::ZERO,
    }
}

fn text(reply: &str) -> FakeResponse {
    FakeResponse::Stream {
        deltas: vec![
            Delta::Text(reply.into()),
            Delta::Usage(TokenUsage {
                input_tokens: 8,
                output_tokens: 4,
                cached_tokens: None,
            }),
            Delta::Done(FinishReason::Stop),
        ],
        per_delta_delay: Duration::ZERO,
    }
}

struct Server {
    base: String,
    client: reqwest::Client,
}

impl Server {
    async fn post(&self, path: &str, body: serde_json::Value) -> reqwest::Response {
        self.client
            .post(format!("{}{path}", self.base))
            .bearer_auth("tok-011")
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    async fn get(&self, path: &str) -> serde_json::Value {
        self.client
            .get(format!("{}{path}", self.base))
            .bearer_auth("tok-011")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }
}

async fn serve(
    store: Arc<SqliteStore>,
    provider: Arc<FakeProvider>,
    principal: AuthPrincipal,
) -> Server {
    let mut verifier = StaticTokenVerifier::new();
    verifier.insert("tok-011", principal);
    let app = build_governed_api_router(
        ApiState {
            store,
            edition: Edition::Local,
            provider,
            tools: Arc::new(NoTools),
            default_provider_kind: ProviderKind::OpenAiCompat,
            price_table: PriceTable::embedded_v1(),
            auth: Arc::new(verifier),
            allowed_origins: vec!["http://127.0.0.1".into()],
            ws_hub: Arc::new(WsHub::default()),
            run_cancels: Arc::new(Mutex::new(HashMap::new())),
        },
        Arc::new(GovernanceHandles::new(true)),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    Server {
        base: format!("http://{addr}"),
        client: uggla_llm::adapters::tls13_http_client().unwrap(),
    }
}

async fn wait_for(store: &SqliteStore, run_id: Uuid, want: RunState) {
    let scope = store.local_scope().await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let run = scope.runs().get(run_id).await.unwrap().unwrap();
        if run.state == want {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "waiting for {want:?}; state={:?}",
            run.state
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn pending_approval(server: &Server) -> (String, String, String) {
    let pending = server.get("/v1/approvals").await;
    let list = pending.as_array().unwrap();
    assert_eq!(list.len(), 1, "{pending}");
    (
        list[0]["id"].as_str().unwrap().to_string(),
        list[0]["request_hash_hex"].as_str().unwrap().to_string(),
        list[0]["risk_class"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    )
}

#[tokio::test]
async fn a_shared_folder_is_read_and_changed_only_with_approval() {
    let dir = tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("local_files.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x31u8; 32])),
            audit_kek: Some([0x71u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let scope = store.local_scope().await.unwrap();
    let org_id = scope.org_id();
    let subject = SubjectId::new();
    let bot_id = Uuid::new_v4();
    let now = Utc::now();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "files-bot".into(),
            owner_subject: subject,
            config: serde_json::json!({"model": "fake-eu"}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("notes.txt"), "hello from the person").unwrap();

    let provider = Arc::new(FakeProvider::new(Some(ProviderZdrMetadata {
        region: Region::parse("eu-central-1"),
        zdr_status: ZdrStatus::PlatformManagedZdr,
    })));
    let principal = AuthPrincipal {
        org_id,
        subject_id: subject,
        residency: OrgResidency::Eu,
    };
    let server = serve(Arc::clone(&store), Arc::clone(&provider), principal.clone()).await;
    let roots = format!("/v1/bots/{bot_id}/local-pc/roots");

    // Off by default: no folder can be shared.
    let refused = server
        .post(
            &roots,
            serde_json::json!({"root_path": project, "mode": "read_write"}),
        )
        .await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);

    let on = server
        .post(
            "/v1/surfaces/enable",
            serde_json::json!({"surface": "local_pc", "enabled": true}),
        )
        .await;
    assert_eq!(on.status(), StatusCode::OK);

    // The whole disk is never shared.
    let broad = server
        .post(
            &roots,
            serde_json::json!({"root_path": "/", "mode": "read"}),
        )
        .await;
    assert_eq!(broad.status(), StatusCode::BAD_REQUEST);

    let granted = server
        .post(
            &roots,
            serde_json::json!({"root_path": project, "mode": "read_write"}),
        )
        .await;
    assert_eq!(granted.status(), StatusCode::CREATED);
    let grant: serde_json::Value = granted.json().await.unwrap();
    let again = server
        .post(
            &roots,
            serde_json::json!({"root_path": project, "mode": "read"}),
        )
        .await;
    assert_eq!(again.status(), StatusCode::CONFLICT, "shared twice");

    // The bot reads the file, then replaces it, then answers.
    provider
        .push_response(tool_call(
            "c1",
            "local_files_read",
            r#"{"path":"notes.txt"}"#,
        ))
        .await;
    provider
        .push_response(tool_call(
            "c2",
            "local_files_write",
            r#"{"path":"notes.txt","content":"changed by the bot"}"#,
        ))
        .await;
    provider.push_response(text("done")).await;

    let session: serde_json::Value = server
        .post(
            &format!("/v1/bots/{bot_id}/sessions"),
            serde_json::json!({"title": "files"}),
        )
        .await
        .json()
        .await
        .unwrap();
    let session_id = session["id"].as_str().unwrap();
    let sent: serde_json::Value = server
        .post(
            &format!("/v1/sessions/{session_id}/messages"),
            serde_json::json!({"content": "tidy my notes", "model": "fake-eu"}),
        )
        .await
        .json()
        .await
        .unwrap();
    let run_id = Uuid::parse_str(sent["run_id"].as_str().unwrap()).unwrap();

    // Even a read asks first.
    wait_for(&store, run_id, RunState::SuspendedApproval).await;
    let (approval, hash, risk) = pending_approval(&server).await;
    assert_eq!(risk, "read");
    let ok = server
        .post(
            &format!("/v1/approvals/{approval}/decide"),
            serde_json::json!({"approve": true, "scope": "once", "request_hash_hex": hash}),
        )
        .await;
    assert_eq!(ok.status(), StatusCode::OK);

    // Replacing a file that exists cannot be allowed for good, only once.
    wait_for(&store, run_id, RunState::SuspendedApproval).await;
    let (approval, hash, risk) = pending_approval(&server).await;
    assert_eq!(risk, "irreversible");
    assert_eq!(
        std::fs::read_to_string(project.join("notes.txt")).unwrap(),
        "hello from the person",
        "nothing written before approval"
    );
    for scope in ["always", "run"] {
        let wide = server
            .post(
                &format!("/v1/approvals/{approval}/decide"),
                serde_json::json!({"approve": true, "scope": scope, "request_hash_hex": hash}),
            )
            .await;
        assert_eq!(wide.status(), StatusCode::BAD_REQUEST, "scope {scope}");
    }
    let once = server
        .post(
            &format!("/v1/approvals/{approval}/decide"),
            serde_json::json!({"approve": true, "scope": "once", "request_hash_hex": hash}),
        )
        .await;
    assert_eq!(once.status(), StatusCode::OK);
    wait_for(&store, run_id, RunState::Completed).await;
    assert_eq!(
        std::fs::read_to_string(project.join("notes.txt")).unwrap(),
        "changed by the bot"
    );

    // The read went to the bot: its stored steps carry the file's text.
    let runs = server
        .get(&format!("/v1/sessions/{session_id}/runs"))
        .await
        .to_string();
    assert!(runs.contains("hello from the person"), "{runs}");

    // The switch survives a restart: a fresh server on the same data still reports it on.
    let restarted = serve(Arc::clone(&store), provider, principal).await;
    let policy = restarted.get("/v1/policy/lock").await;
    assert_eq!(policy["settings"]["local_pc_enabled"], true, "{policy}");

    // Revoking: the folder is no longer listed as shared.
    let grant_id = grant["id"].as_str().unwrap();
    let revoked = restarted
        .client
        .delete(format!("{}{roots}/{grant_id}", restarted.base))
        .bearer_auth("tok-011")
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), StatusCode::NO_CONTENT);
    let listed = restarted.get(&roots).await;
    assert!(listed[0]["revoked_at"].is_string(), "{listed}");
}
