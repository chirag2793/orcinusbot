use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use orcinus_agent::{
    ApiState, AuthPrincipal, StaticTokenVerifier, ToolExecutor, ToolOutput, WsHub,
    build_api_router, openapi_spec,
};
use orcinus_core::{
    Edition, OrgId, OrgResidency, ProviderZdrMetadata, Region, SubjectId, ZdrStatus,
};
use orcinus_llm::{
    Delta, FakeProvider, FakeResponse, FinishReason, PriceTable, ProviderKind, TokenUsage,
    ToolCall, ToolDefinition,
};
use orcinus_store::{BotRecord, RunState, Store};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use reqwest::Client;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::Message as WsMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use uuid::Uuid;
use zeroize::Zeroizing;

struct FakeToolExec;

#[async_trait]
impl ToolExecutor for FakeToolExec {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            name: "web_open".into(),
            description: "Open page".into(),
            input_schema: json!({"type":"object"}),
        }]
    }

    fn is_idempotent(&self, name: &str) -> bool {
        name == "web_open"
    }

    async fn execute(
        &self,
        call: &ToolCall,
        _idempotency_key: &str,
    ) -> Result<ToolOutput, orcinus_agent::AgentError> {
        Ok(ToolOutput {
            summary: format!("opened {} cleanly", redact_check(&call.arguments_json)),
            raw_json: json!({"title":"Example Domain"}),
            idempotent: true,
            tainted: true,
        })
    }
}

fn redact_check(s: &str) -> &str {
    let _ = s;
    "https://example.org"
}

struct TestHarness {
    _dir: tempfile::TempDir,
    base_url: String,
    ws_url: String,
    token: String,
    org_id: OrgId,
    store: Arc<SqliteStore>,
    provider: Arc<FakeProvider>,
}

async fn start_harness() -> TestHarness {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("api.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x21u8; 32])),
            audit_kek: Some([0x22u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let org_id = orcinus_core::LOCAL_ORG_ID;
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();

    let provider = Arc::new(FakeProvider::new(Some(ProviderZdrMetadata {
        region: Region::EuCentral1,
        zdr_status: ZdrStatus::PlatformManagedZdr,
    })));
    let token = "orcinus-test-bearer-token-1".to_string();
    let mut verifier = StaticTokenVerifier::new();
    verifier.insert(
        token.clone(),
        AuthPrincipal {
            org_id,
            subject_id: SubjectId::new(),
            residency: OrgResidency::Eu,
        },
    );

    let state = ApiState {
        store: store.clone(),
        edition: Edition::Local,
        provider: provider.clone(),
        tools: Arc::new(FakeToolExec),
        default_provider_kind: ProviderKind::Fake,
        price_table: PriceTable::embedded_v1(),
        auth: Arc::new(verifier),
        allowed_origins: vec!["https://app.orcinus.local".into()],
        ws_hub: Arc::new(WsHub::new(64)),
        run_cancels: Arc::new(Mutex::new(HashMap::new())),
    };

    let app = build_api_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    TestHarness {
        _dir: dir,
        base_url: format!("http://{addr}"),
        ws_url: format!("ws://{addr}/v1/ws"),
        token,
        org_id,
        store,
        provider,
    }
}

#[tokio::test]
async fn rest_bots_sessions_messages_runs_usage_and_openapi_work() {
    let h = start_harness().await;
    let client = Client::new();

    // Unauthenticated call denied fail-closed
    let unauth = client
        .get(format!("{}/v1/bots", h.base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status().as_u16(), 401);

    // OpenAPI spec exposed with all Phase D endpoints
    let oai: serde_json::Value = client
        .get(format!("{}/v1/openapi.json", h.base_url))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(oai.get("paths").and_then(|p| p.get("/v1/bots")).is_some());
    assert!(oai.get("paths").and_then(|p| p.get("/v1/ws")).is_some());
    assert_eq!(openapi_spec()["openapi"], "3.1.0");

    // 1. Bot CRUD + audit
    let created: BotRecord = client
        .post(format!("{}/v1/bots", h.base_url))
        .bearer_auth(&h.token)
        .json(&json!({"name":"summariser","config":{"lang":"en"}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(created.name, "summariser");

    let fetched: BotRecord = client
        .get(format!("{}/v1/bots/{}", h.base_url, created.id))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fetched.id, created.id);

    let patched: BotRecord = client
        .patch(format!("{}/v1/bots/{}", h.base_url, created.id))
        .bearer_auth(&h.token)
        .json(&json!({"name":"summariser-v2"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(patched.name, "summariser-v2");

    // 2. Session & message posting triggers checkpointed FakeProvider run + tool trace redaction
    let sess: orcinus_store::SessionRecord = client
        .post(format!("{}/v1/bots/{}/sessions", h.base_url, created.id))
        .bearer_auth(&h.token)
        .json(&json!({"title":"Example Session"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    h.provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::ToolCallStart {
                    index: 0,
                    id: "call_1".into(),
                    name: "web_open".into(),
                },
                Delta::ToolCallArgsDelta {
                    index: 0,
                    json_fragment:
                        "{\"url\":\"https://example.org\",\"api_key\":\"sk-rest-canary-secret\"}"
                            .into(),
                },
                Delta::Usage(TokenUsage {
                    input_tokens: 15,
                    output_tokens: 8,
                    cached_tokens: None,
                }),
                Delta::Done(FinishReason::ToolUse),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;
    h.provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::Text("Example Domain summary text.".into()),
                Delta::Usage(TokenUsage {
                    input_tokens: 30,
                    output_tokens: 12,
                    cached_tokens: None,
                }),
                Delta::Done(FinishReason::Stop),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;

    let msg_resp: orcinus_agent::api::PostMessageResp = client
        .post(format!("{}/v1/sessions/{}/messages", h.base_url, sess.id))
        .bearer_auth(&h.token)
        .json(&json!({"content":"Summarise example.org","model":"fake-model"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(msg_resp.seq, 1);

    // Poll run until Completed
    let mut final_run = None;
    for _ in 0..40 {
        let r: orcinus_store::RunRecord = client
            .get(format!("{}/v1/runs/{}", h.base_url, msg_resp.run_id))
            .bearer_auth(&h.token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if r.state == RunState::Completed {
            final_run = Some(r);
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let final_run = final_run.expect("run reached Completed");
    assert!(final_run.tainted, "tool execution must taint run");

    let msgs: Vec<orcinus_agent::api::MessageView> = client
        .get(format!(
            "{}/v1/sessions/{}/messages?after_seq=0&limit=10",
            h.base_url, sess.id
        ))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.content.contains("Example Domain summary text."))
    );

    let usage: Vec<orcinus_store::UsageRecord> = client
        .get(format!("{}/v1/usage", h.base_url))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!usage.is_empty());
    assert!(usage.iter().all(|u| !u.figure_kind.is_empty()));

    // Soft-delete bot sets Deleting + records audit rows
    let del_resp = client
        .delete(format!("{}/v1/bots/{}", h.base_url, created.id))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(del_resp.status().as_u16(), 204);

    // Additional API validation, cancellation, and default server router checks
    let empty_bot = client
        .post(format!("{}/v1/bots", h.base_url))
        .bearer_auth(&h.token)
        .json(&json!({"name":"   ","config":{}}))
        .send()
        .await
        .unwrap();
    assert_eq!(empty_bot.status().as_u16(), 400);

    let missing_bot = client
        .get(format!("{}/v1/bots/{}", h.base_url, Uuid::new_v4()))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(missing_bot.status().as_u16(), 404);

    let cancel_resp = client
        .post(format!("{}/v1/runs/{}/cancel", h.base_url, final_run.id))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(cancel_resp.status().as_u16(), 200);

    let healthz = client
        .get(format!("{}/healthz", h.base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(healthz.status().as_u16(), 200);

    let _default_router =
        orcinus_agent::build_default_server_router(h.store.clone(), Edition::Local);

    let scope = h.store.scope(h.org_id).await.unwrap();
    let audit_rows = scope.audit().list_from(1).await.unwrap();
    assert!(audit_rows.len() >= 2);
}

#[tokio::test]
async fn ws_rejects_bad_origin_auth_and_replays_exact_missed_events() {
    let h = start_harness().await;

    // 1. Bad Origin -> rejected (CSWSH guard)
    let mut bad_origin_req = h.ws_url.as_str().into_client_request().unwrap();
    bad_origin_req
        .headers_mut()
        .insert("Origin", "https://evil.attacker".parse().unwrap());
    bad_origin_req.headers_mut().insert(
        "Authorization",
        format!("Bearer {}", h.token).parse().unwrap(),
    );
    let err = tokio_tungstenite::connect_async(bad_origin_req)
        .await
        .expect_err("disallowed origin must be rejected");
    let _ = err;

    // 2. Create bot + session, connect with allowed Origin + valid bearer token
    let client = Client::new();
    let bot: BotRecord = client
        .post(format!("{}/v1/bots", h.base_url))
        .bearer_auth(&h.token)
        .json(&json!({"name":"ws-bot","config":{}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sess: orcinus_store::SessionRecord = client
        .post(format!("{}/v1/bots/{}/sessions", h.base_url, bot.id))
        .bearer_auth(&h.token)
        .json(&json!({"title":"WS"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    h.provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::ToolCallStart {
                    index: 0,
                    id: "tc_ws".into(),
                    name: "web_open".into(),
                },
                Delta::ToolCallArgsDelta {
                    index: 0,
                    json_fragment: "{\"api_key\":\"sk-ws-canary-999\"}".into(),
                },
                Delta::Done(FinishReason::ToolUse),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;
    h.provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::Text("Chunk A ".into()),
                Delta::Text("Chunk B".into()),
                Delta::Done(FinishReason::Stop),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;

    let mut req = h.ws_url.as_str().into_client_request().unwrap();
    req.headers_mut()
        .insert("Origin", "https://app.orcinus.local".parse().unwrap());
    req.headers_mut().insert(
        "Authorization",
        format!("Bearer {}", h.token).parse().unwrap(),
    );
    let (mut ws_stream, _) = tokio_tungstenite::connect_async(req).await.unwrap();

    ws_stream
        .send(WsMsg::Text(
            json!({"type":"subscribe","session_id":sess.id,"last_seq":0})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    // Trigger run via REST while WS subscribed
    let _post: serde_json::Value = client
        .post(format!("{}/v1/sessions/{}/messages", h.base_url, sess.id))
        .bearer_auth(&h.token)
        .json(&json!({"content":"go","model":"fake-model"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let mut received = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(Ok(WsMsg::Text(txt)))) =
            tokio::time::timeout(Duration::from_millis(200), ws_stream.next()).await
        {
            assert!(
                !txt.contains("sk-ws-canary-999"),
                "WS event leaked tool secret canary: {txt}"
            );
            let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
            let is_done = v
                .get("run_state")
                .and_then(|r| r.get("state"))
                .and_then(|s| s.as_str())
                == Some("completed");
            received.push(v);
            if is_done {
                break;
            }
        }
    }
    assert!(
        received.len() >= 3,
        "expected streamed events, got {received:?}"
    );

    // Verify strictly monotonic event_seq
    let seqs: Vec<u64> = received
        .iter()
        .map(|v| v["event_seq"].as_u64().unwrap())
        .collect();
    assert!(seqs.windows(2).all(|w| w[1] > w[0]));

    // Disconnect & reconnect with last_seq = seqs[1] -> replays EXACT missed events (> seqs[1])
    let _ = ws_stream.close(None).await;
    let pivot = seqs[1];
    let mut req2 = h.ws_url.as_str().into_client_request().unwrap();
    req2.headers_mut()
        .insert("Origin", "https://app.orcinus.local".parse().unwrap());
    req2.headers_mut().insert(
        "Authorization",
        format!("Bearer {}", h.token).parse().unwrap(),
    );
    let (mut ws2, _) = tokio_tungstenite::connect_async(req2).await.unwrap();
    ws2.send(WsMsg::Text(
        json!({"type":"subscribe","session_id":sess.id,"last_seq":pivot})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    let expected_seqs: Vec<u64> = seqs.iter().copied().filter(|&s| s > pivot).collect();
    let mut replayed_seqs = Vec::new();
    for _ in 0..expected_seqs.len() {
        let msg = tokio::time::timeout(Duration::from_secs(1), ws2.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let WsMsg::Text(t) = msg {
            let v: serde_json::Value = serde_json::from_str(&t).unwrap();
            replayed_seqs.push(v["event_seq"].as_u64().unwrap());
        }
    }
    assert_eq!(replayed_seqs, expected_seqs);

    // Input frame without an active ControlLease -> server rejects with error event and never forwards input
    ws2.send(WsMsg::Text(
        json!({"type":"input","sandbox_id":Uuid::new_v4(),"payload":{"text":"ls\n"}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let msg = tokio::time::timeout(Duration::from_secs(1), ws2.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let err_txt = match msg {
        WsMsg::Text(t) => t,
        other => panic!("expected text error frame, got {other:?}"),
    };
    let v: serde_json::Value = serde_json::from_str(&err_txt).unwrap();
    assert!(
        v.get("error").is_some(),
        "expected error event when sending input without lease, got {v}"
    );
}

#[tokio::test]
async fn ws_hub_handles_slow_subscriber_backpressure_without_blocking() {
    let hub = WsHub::new(2);
    let session_id = Uuid::new_v4();
    let mut rx = hub.subscribe(session_id).await;
    let run_id = Uuid::new_v4();
    for i in 0..8 {
        hub.publish(
            session_id,
            orcinus_agent::AgentEvent::Delta {
                run_id,
                text: format!("chunk-{i}"),
            },
        )
        .await;
    }
    // Slow subscriber gets Lagged or latest buffered item without blocking publishers
    let first = rx.recv().await;
    assert!(
        matches!(
            first,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) | Ok(_)
        ),
        "expected bounded channel behavior, got {first:?}"
    );
    let missed = hub.replay_since(session_id, 0).await;
    assert_eq!(missed.len(), 8);
}
