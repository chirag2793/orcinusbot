use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::Router;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::post;
use futures_util::{SinkExt, StreamExt, stream};
use orcinus_agent::{
    AgentError, ApiState, AuthPrincipal, StaticTokenVerifier, ToolExecutor, ToolOutput, WsHub,
    build_api_router,
};
use orcinus_core::{
    Edition, OrgResidency, ProviderZdrMetadata, Region, SandboxId, SubjectId, ZdrStatus,
};
use orcinus_guest::{GuestConfig, serve_channel};
use orcinus_llm::adapters::AdapterConfig;
use orcinus_llm::adapters::openai_compat::OpenAiCompatAdapter;
use orcinus_llm::{
    Delta, FakeProvider, FakeResponse, FinishReason, PriceTable, ProviderKind, TokenUsage,
    ToolCall, ToolDefinition,
};
use orcinus_sandbox::cdp::CdpActionKind;
use orcinus_sandbox::protocol::{
    Frame, Message, PROTO_VERSION, read_frame, verify_hello_mac, write_frame,
};
use orcinus_store::{BotRecord, RunRecord, RunState, SessionRecord, Store};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use reqwest::Client;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::Message as WsMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use zeroize::Zeroizing;

struct GuestCdpToolExecutor {
    host_io: Arc<Mutex<tokio::io::DuplexStream>>,
    next_id: Arc<Mutex<u64>>,
}

impl GuestCdpToolExecutor {
    async fn start_with_guest(dir: &tempfile::TempDir) -> Self {
        let sandbox_id = SandboxId::new();
        let start_token = [0x52u8; 32];
        let (mut host_io, guest_io) = tokio::io::duplex(64 * 1024);
        let root = dir.path().to_path_buf();
        tokio::spawn(async move {
            let _ = serve_channel(
                guest_io,
                GuestConfig {
                    sandbox_id,
                    start_token,
                    channel_socket: PathBuf::from("/unused"),
                    workspace_root: root,
                },
            )
            .await;
        });
        let hello = read_frame(&mut host_io).await.unwrap();
        if let Message::Hello {
            sandbox_id: gid,
            nonce,
            mac,
            ..
        } = hello.message
        {
            assert!(verify_hello_mac(&start_token, gid, &nonce, &mac));
        }
        write_frame(
            &mut host_io,
            &Frame {
                id: 0,
                message: Message::HelloAck {
                    proto_version: PROTO_VERSION,
                },
            },
        )
        .await
        .unwrap();
        Self {
            host_io: Arc::new(Mutex::new(host_io)),
            next_id: Arc::new(Mutex::new(1)),
        }
    }
}

#[async_trait]
impl ToolExecutor for GuestCdpToolExecutor {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            name: "open_and_click".into(),
            description: "Inspect page via CDP AX snapshot and act".into(),
            input_schema: json!({"type":"object"}),
        }]
    }

    fn is_idempotent(&self, name: &str) -> bool {
        name == "open_and_click"
    }

    async fn execute(&self, _call: &ToolCall, _key: &str) -> Result<ToolOutput, AgentError> {
        let mut io = self.host_io.lock().await;
        let mut id_guard = self.next_id.lock().await;
        let id1 = *id_guard;
        *id_guard += 1;

        let ax_payload = json!({
            "nodes": [{
                "nodeId": "1",
                "backendDOMNodeId": 42,
                "frameId": "frame-main",
                "role": {"type": "role", "value": "button"},
                "name": {"type": "computedString", "value": "Read Summary"}
            }]
        })
        .to_string()
        .into_bytes();

        write_frame(
            &mut *io,
            &Frame {
                id: id1,
                message: Message::CdpSnapshot {
                    page_id: "https://example.org".into(),
                    raw_cdp_ax_json: ax_payload,
                },
            },
        )
        .await
        .map_err(|e| AgentError::ToolFailed(e.to_string()))?;
        let snap = match read_frame(&mut *io)
            .await
            .map_err(|e| AgentError::ToolFailed(e.to_string()))?
            .message
        {
            Message::CdpSnapshotResult(s) => s,
            other => {
                return Err(AgentError::ToolFailed(format!(
                    "unexpected frame: {other:?}"
                )));
            }
        };
        let btn = snap.nodes[0].element_ref.clone();

        let id2 = *id_guard;
        *id_guard += 1;
        write_frame(
            &mut *io,
            &Frame {
                id: id2,
                message: Message::CdpAct {
                    element_ref: btn,
                    action: CdpActionKind::Click,
                },
            },
        )
        .await
        .map_err(|e| AgentError::ToolFailed(e.to_string()))?;
        let act_res = read_frame(&mut *io)
            .await
            .map_err(|e| AgentError::ToolFailed(e.to_string()))?
            .message;
        let msg = match act_res {
            Message::CdpActResult { ok: true, message } => message,
            other => return Err(AgentError::ToolFailed(format!("cdp act failed: {other:?}"))),
        };

        Ok(ToolOutput {
            summary: format!("Page 'Example Domain': {msg}"),
            raw_json: json!({"title": "Example Domain", "action": msg}),
            idempotent: true,
            tainted: true,
        })
    }
}

#[tokio::test]
async fn s1_exit_hosted_fake_meets_end_to_end_summary_and_sc005_p95_latency() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("s1_fake.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x51u8; 32])),
            audit_kek: Some([0x52u8; 32]),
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
    let tools = Arc::new(GuestCdpToolExecutor::start_with_guest(&dir).await);
    let token = "s1-exit-bearer-token".to_string();
    let mut verifier = StaticTokenVerifier::new();
    verifier.insert(
        token.clone(),
        AuthPrincipal {
            org_id,
            subject_id: SubjectId::new(),
            residency: OrgResidency::Eu,
        },
    );

    let app = build_api_router(ApiState {
        store: store.clone(),
        edition: Edition::Hosted,
        provider: provider.clone(),
        tools,
        default_provider_kind: ProviderKind::Fake,
        price_table: PriceTable::embedded_v1(),
        auth: Arc::new(verifier),
        allowed_origins: vec!["https://app.orcinus.local".into()],
        ws_hub: Arc::new(WsHub::new(256)),
        run_cancels: Arc::new(Mutex::new(HashMap::new())),
    });

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = Client::new();
    let bot: BotRecord = client
        .post(format!("http://{addr}/v1/bots"))
        .bearer_auth(&token)
        .json(&json!({"name":"s1-bot","config":{}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sess: SessionRecord = client
        .post(format!("http://{addr}/v1/bots/{}/sessions", bot.id))
        .bearer_auth(&token)
        .json(&json!({"title":"S1 Exit"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    // Connect WS subscriber first to measure SC-005 first-token relay latency
    let mut ws_req = format!("ws://{addr}/v1/ws").into_client_request().unwrap();
    ws_req
        .headers_mut()
        .insert("Origin", "https://app.orcinus.local".parse().unwrap());
    ws_req
        .headers_mut()
        .insert("Authorization", format!("Bearer {token}").parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(ws_req).await.unwrap();
    ws.send(WsMsg::Text(
        json!({"type":"subscribe","session_id":sess.id,"last_seq":0})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    // Run 1: tool call + guest CDP + summary (SC-001)
    provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::ToolCallStart {
                    index: 0,
                    id: "tc_1".into(),
                    name: "open_and_click".into(),
                },
                Delta::ToolCallArgsDelta {
                    index: 0,
                    json_fragment: "{\"url\":\"https://example.org\"}".into(),
                },
                Delta::Usage(TokenUsage {
                    input_tokens: 20,
                    output_tokens: 10,
                    cached_tokens: None,
                }),
                Delta::Done(FinishReason::ToolUse),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;
    provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::Text("Example Domain summary via guest CDP.".into()),
                Delta::Usage(TokenUsage {
                    input_tokens: 45,
                    output_tokens: 16,
                    cached_tokens: None,
                }),
                Delta::Done(FinishReason::Stop),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;

    let msg_resp: orcinus_agent::api::PostMessageResp = client
        .post(format!("http://{addr}/v1/sessions/{}/messages", sess.id))
        .bearer_auth(&token)
        .json(&json!({"content":"Open example.org and summarise","model":"fake-model"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let mut saw_tool_call = false;
    let mut saw_completed = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(Ok(WsMsg::Text(txt)))) =
            tokio::time::timeout(Duration::from_millis(200), ws.next()).await
        {
            let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
            if v.get("tool_call").is_some() {
                saw_tool_call = true;
            }
            if v.get("run_state")
                .and_then(|r| r.get("state"))
                .and_then(|s| s.as_str())
                == Some("completed")
                && v["run_state"]["run_id"].as_str() == Some(&msg_resp.run_id.to_string())
            {
                saw_completed = true;
                break;
            }
        }
    }
    assert!(saw_tool_call);
    assert!(saw_completed);

    let run: RunRecord = client
        .get(format!("http://{addr}/v1/runs/{}", msg_resp.run_id))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(run.state, RunState::Completed);
    assert!(run.tainted);

    // SC-005: Measure 20 iterations of first-token delivery latency (must have p95 <= 500ms)
    let mut latencies_ms = Vec::with_capacity(20);
    for _ in 0..20 {
        provider
            .push_response(FakeResponse::Stream {
                deltas: vec![
                    Delta::Text("fast-token".into()),
                    Delta::Done(FinishReason::Stop),
                ],
                per_delta_delay: Duration::from_millis(0),
            })
            .await;
        let t0 = Instant::now();
        let _: serde_json::Value = client
            .post(format!("http://{addr}/v1/sessions/{}/messages", sess.id))
            .bearer_auth(&token)
            .json(&json!({"content":"ping","model":"fake-model"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        loop {
            if let Ok(Some(Ok(WsMsg::Text(txt)))) =
                tokio::time::timeout(Duration::from_secs(2), ws.next()).await
            {
                let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
                if v.get("delta").is_some() {
                    latencies_ms.push(t0.elapsed().as_millis());
                    break;
                }
            } else {
                panic!("timed out waiting for streamed delta");
            }
        }
        // Drain RunState::Completed
        while let Ok(Some(Ok(WsMsg::Text(txt)))) =
            tokio::time::timeout(Duration::from_millis(200), ws.next()).await
        {
            let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
            if v.get("run_state")
                .and_then(|r| r.get("state"))
                .and_then(|s| s.as_str())
                == Some("completed")
            {
                break;
            }
        }
    }
    latencies_ms.sort_unstable();
    let p95 = latencies_ms[((latencies_ms.len() * 95) / 100).min(latencies_ms.len() - 1)];
    assert!(
        p95 <= 500,
        "SC-005 p95 first-token latency exceeded 500ms: {p95}ms (samples: {latencies_ms:?})"
    );
}

#[tokio::test]
async fn s1_exit_local_openai_compatible_mock_server_runs_tool_and_summary() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("s1_local.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x53u8; 32])),
            audit_kek: Some([0x54u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let org_id = orcinus_core::LOCAL_ORG_ID;
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();

    // Start local OpenAI-compatible HTTP SSE server (representing Ollama/llama.cpp wire protocol)
    let call_num = Arc::new(tokio::sync::Mutex::new(0usize));
    let call_num_srv = Arc::clone(&call_num);
    let mock_oai = Router::new().route(
        "/v1/chat/completions",
        post(move || {
            let count = Arc::clone(&call_num_srv);
            async move {
                let mut guard = count.lock().await;
                let step = *guard;
                *guard += 1;
                let events = if step == 0 {
                    vec![
                        Event::default().data(
                            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_oai_1","function":{"name":"open_and_click","arguments":"{\"url\":\"https://example.org\"}"}}]},"finish_reason":null}]}"#,
                        ),
                        Event::default().data(
                            r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":18,"completion_tokens":7}}"#,
                        ),
                        Event::default().data("[DONE]"),
                    ]
                } else {
                    vec![
                        Event::default().data(
                            r#"{"choices":[{"delta":{"content":"Local OpenAI-compatible summary ready."},"finish_reason":null}]}"#,
                        ),
                        Event::default().data(
                            r#"{"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":42,"completion_tokens":9}}"#,
                        ),
                        Event::default().data("[DONE]"),
                    ]
                };
                Sse::new(stream::iter(events.into_iter().map(Ok::<_, std::convert::Infallible>)))
                    .keep_alive(KeepAlive::default())
            }
        }),
    );
    let oai_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let oai_addr = oai_listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(oai_listener, mock_oai).await;
    });

    let adapter = Arc::new(
        OpenAiCompatAdapter::new(AdapterConfig {
            api_key: None,
            base_url: format!("http://{oai_addr}/v1"),
            zdr_metadata: Some(ProviderZdrMetadata {
                region: Region::EuCentral1,
                zdr_status: ZdrStatus::PlatformManagedZdr,
            }),
            allow_insecure_localhost: true,
            extra_version_header: None,
        })
        .unwrap(),
    );
    let tools = Arc::new(GuestCdpToolExecutor::start_with_guest(&dir).await);
    let token = "s1-local-oai-token".to_string();
    let mut verifier = StaticTokenVerifier::new();
    verifier.insert(
        token.clone(),
        AuthPrincipal {
            org_id,
            subject_id: SubjectId::new(),
            residency: OrgResidency::Eu,
        },
    );

    let app = build_api_router(ApiState {
        store: store.clone(),
        edition: Edition::Local,
        provider: adapter,
        tools,
        default_provider_kind: ProviderKind::OpenAiCompat,
        price_table: PriceTable::embedded_v1(),
        auth: Arc::new(verifier),
        allowed_origins: vec!["http://127.0.0.1".into()],
        ws_hub: Arc::new(WsHub::new(64)),
        run_cancels: Arc::new(Mutex::new(HashMap::new())),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = Client::new();
    let bot: BotRecord = client
        .post(format!("http://{addr}/v1/bots"))
        .bearer_auth(&token)
        .json(&json!({"name":"local-oai-bot","config":{}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sess: SessionRecord = client
        .post(format!("http://{addr}/v1/bots/{}/sessions", bot.id))
        .bearer_auth(&token)
        .json(&json!({"title":"Local OAI"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let msg_resp: orcinus_agent::api::PostMessageResp = client
        .post(format!("http://{addr}/v1/sessions/{}/messages", sess.id))
        .bearer_auth(&token)
        .json(&json!({"content":"Summarise local page","model":"qwen2.5-7b-instruct"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let mut completed = false;
    for _ in 0..40 {
        let run: RunRecord = client
            .get(format!("http://{addr}/v1/runs/{}", msg_resp.run_id))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if run.state == RunState::Completed {
            completed = true;
            assert!(run.tainted);
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        completed,
        "local OpenAI-compat S1 exit run did not complete"
    );

    let msgs: Vec<orcinus_agent::api::MessageView> = client
        .get(format!(
            "http://{addr}/v1/sessions/{}/messages?after_seq=0&limit=10",
            sess.id
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.content.contains("Local OpenAI-compatible summary ready."))
    );
}
