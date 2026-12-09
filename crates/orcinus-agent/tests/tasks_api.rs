//! 004 US11 end to end: handing work to a background task, watching it, stopping it, and
//! reading a run's activity back, through the real router and agent loop.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use orcinus_agent::{
    AgentError, ApiState, AuthPrincipal, GovernanceHandles, StaticTokenVerifier, ToolExecutor,
    ToolOutput, WsHub, build_governed_api_router,
};
use orcinus_core::{Edition, OrgResidency, ProviderZdrMetadata, Region, SubjectId, ZdrStatus};
use orcinus_llm::{
    CompletionRequest, Delta, DeltaStream, FakeProvider, FakeResponse, FinishReason,
    LabelledFigure, LlmError, LlmProvider, PriceTable, ProviderCapabilities, ProviderKind,
    TokenUsage, ToolCall, ToolDefinition, UsageSummary,
};
use orcinus_store::{BotRecord, BotState, OrgScope, Store};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use zeroize::Zeroizing;

const TOKEN: &str = "tok-004";

/// Tasks run beside the conversation, so each side has its own script. Anything whose
/// first message starts with `TASK:` is a task.
struct TwoScripts {
    chat: FakeProvider,
    task: FakeProvider,
}

impl TwoScripts {
    fn pick(&self, req: &CompletionRequest) -> &FakeProvider {
        match req.messages.first() {
            Some(m) if m.content.starts_with("TASK:") => &self.task,
            _ => &self.chat,
        }
    }
}

#[async_trait]
impl LlmProvider for TwoScripts {
    fn kind(&self) -> ProviderKind {
        self.chat.kind()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        self.chat.capabilities()
    }
    fn metadata(&self) -> Option<&ProviderZdrMetadata> {
        self.chat.metadata()
    }
    async fn stream(
        &self,
        req: CompletionRequest,
        cancel: CancellationToken,
    ) -> Result<DeltaStream, LlmError> {
        self.pick(&req).stream(req, cancel).await
    }
    fn usage_of(&self, response: &Value, model: &str, table: &PriceTable) -> UsageSummary {
        self.chat.usage_of(response, model, table)
    }
    fn limits_of(&self, headers: &http::HeaderMap) -> Vec<LabelledFigure> {
        self.chat.limits_of(headers)
    }
}

struct Echo;

#[async_trait]
impl ToolExecutor for Echo {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            name: "post_update".into(),
            description: "Outward write".into(),
            input_schema: json!({"type": "object"}),
        }]
    }
    fn is_idempotent(&self, _tool_name: &str) -> bool {
        false
    }
    async fn execute(&self, _call: &ToolCall, _key: &str) -> Result<ToolOutput, AgentError> {
        Ok(ToolOutput {
            summary: "posted using Bearer hunter2secret".into(),
            raw_json: json!({"ok": true}),
            idempotent: false,
            tainted: false,
        })
    }
}

fn usage() -> Delta {
    Delta::Usage(TokenUsage {
        input_tokens: 8,
        output_tokens: 4,
        cached_tokens: None,
    })
}

fn say(text: &str) -> FakeResponse {
    FakeResponse::Stream {
        deltas: vec![
            Delta::Text(text.into()),
            usage(),
            Delta::Done(FinishReason::Stop),
        ],
        per_delta_delay: Duration::ZERO,
    }
}

fn slow(text: &str) -> FakeResponse {
    FakeResponse::Stream {
        deltas: vec![Delta::Text(text.into()); 200],
        per_delta_delay: Duration::from_millis(100),
    }
}

fn call(note: &str, name: &str, args: &Value) -> FakeResponse {
    FakeResponse::Stream {
        deltas: vec![
            Delta::Text(note.into()),
            Delta::ToolCallStart {
                index: 0,
                id: Uuid::new_v4().to_string(),
                name: name.into(),
            },
            Delta::ToolCallArgsDelta {
                index: 0,
                json_fragment: args.to_string(),
            },
            usage(),
            Delta::Done(FinishReason::ToolUse),
        ],
        per_delta_delay: Duration::ZERO,
    }
}

fn start_task(title: &str) -> FakeResponse {
    call(
        "On it. ",
        "start_background_task",
        &json!({"title": title, "instructions": format!("TASK: {title}")}),
    )
}

/// Several tasks asked for in one reply.
fn start_tasks(count: usize) -> FakeResponse {
    let mut deltas = Vec::new();
    for index in 0..count {
        let title = format!("job {}", index + 1);
        deltas.push(Delta::ToolCallStart {
            index,
            id: Uuid::new_v4().to_string(),
            name: "start_background_task".into(),
        });
        deltas.push(Delta::ToolCallArgsDelta {
            index,
            json_fragment: json!({"title": title, "instructions": format!("TASK: {title}")})
                .to_string(),
        });
    }
    deltas.extend([usage(), Delta::Done(FinishReason::ToolUse)]);
    FakeResponse::Stream {
        deltas,
        per_delta_delay: Duration::ZERO,
    }
}

struct App {
    base: String,
    http: reqwest::Client,
    store: Arc<SqliteStore>,
    model: Arc<TwoScripts>,
    subject: SubjectId,
    _dir: tempfile::TempDir,
}

impl App {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(
            SqliteStore::open(SqliteStoreConfig {
                db_path: dir.path().join("tasks.db"),
                key_source: SqliteKeySource::RawKey(Zeroizing::new([0x51u8; 32])),
                audit_kek: Some([0x52u8; 32]),
                max_connections: 4,
            })
            .await
            .unwrap(),
        );
        store.migrate().await.unwrap();
        let org_id = store.local_scope().await.unwrap().org_id();
        let subject = SubjectId::new();
        let metadata = ProviderZdrMetadata {
            region: Region::parse("eu-central-1"),
            zdr_status: ZdrStatus::PlatformManagedZdr,
        };
        let model = Arc::new(TwoScripts {
            chat: FakeProvider::new(Some(metadata.clone())),
            task: FakeProvider::new(Some(metadata)),
        });
        let mut verifier = StaticTokenVerifier::new();
        verifier.insert(
            TOKEN,
            AuthPrincipal {
                org_id,
                subject_id: subject,
                residency: OrgResidency::Eu,
            },
        );
        let state = ApiState {
            store: store.clone(),
            edition: Edition::Local,
            provider: model.clone(),
            tools: Arc::new(Echo),
            default_provider_kind: ProviderKind::OpenAiCompat,
            price_table: PriceTable::embedded_v1(),
            auth: Arc::new(verifier),
            allowed_origins: vec!["http://127.0.0.1".into()],
            ws_hub: Arc::new(WsHub::default()),
            run_cancels: Arc::new(Mutex::new(HashMap::new())),
        };
        let router = build_governed_api_router(state, Arc::new(GovernanceHandles::new(true)));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        Self {
            base: format!("http://{addr}"),
            http: orcinus_llm::adapters::tls13_http_client().unwrap(),
            store,
            model,
            subject,
            _dir: dir,
        }
    }

    async fn scope(&self) -> Box<dyn OrgScope> {
        self.store.local_scope().await.unwrap()
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Value {
        let mut req = self
            .http
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(TOKEN);
        if let Some(body) = body {
            req = req.json(&body);
        }
        let resp = req.send().await.unwrap();
        let status = resp.status();
        let text = resp.text().await.unwrap();
        assert!(status.is_success(), "{path}: {status} {text}");
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    async fn get(&self, path: &str) -> Value {
        self.send(reqwest::Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> Value {
        self.send(reqwest::Method::POST, path, Some(body)).await
    }

    /// A new bot with an open conversation: `(bot_id, session_id)`.
    async fn conversation(&self) -> (Uuid, String) {
        let scope = self.scope().await;
        let bot = Uuid::new_v4();
        scope
            .bots()
            .upsert(BotRecord {
                id: bot,
                org_id: scope.org_id(),
                name: "worker".into(),
                owner_subject: self.subject,
                config: json!({"model": "fake-eu"}),
                state: BotState::Active,
                created_at: Utc::now(),
                updated_at: Utc::now(),
            })
            .await
            .unwrap();
        let session = self
            .post(
                &format!("/v1/bots/{bot}/sessions"),
                json!({"title": "chat"}),
            )
            .await;
        (bot, session["id"].as_str().unwrap().to_string())
    }

    async fn say(&self, session: &str, text: &str) -> Value {
        self.post(
            &format!("/v1/sessions/{session}/messages"),
            json!({"content": text, "model": "fake-eu"}),
        )
        .await
    }

    async fn until(&self, path: &str, ready: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let body = self.get(path).await;
            if ready(&body) {
                return body;
            }
            assert!(Instant::now() < deadline, "{path} never ready: {body}");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
}

fn mentions(messages: &Value, needle: &str) -> bool {
    messages
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["content"].as_str().unwrap().contains(needle))
}

#[tokio::test]
async fn a_task_runs_beside_the_conversation_and_reports_back_once() {
    let app = App::start().await;
    let (bot, session) = app.conversation().await;
    app.model
        .chat
        .push_response(start_task("check updates"))
        .await;
    app.model.chat.push_response(say("I started it.")).await;
    app.model
        .task
        .push_response(say("Traefik has an update."))
        .await;
    app.say(&session, "check for updates").await;
    let messages = app
        .until(&format!("/v1/sessions/{session}/messages"), |m| {
            mentions(m, "Background task finished: check updates") && mentions(m, "I started it.")
        })
        .await;
    assert!(mentions(&messages, "Traefik has an update."));

    let path = format!("/v1/sessions/{session}/tasks");
    let tasks = app.get(&path).await;
    assert_eq!(tasks.as_array().unwrap().len(), 1);
    assert_eq!(tasks[0]["title"], "check updates");
    assert_eq!(tasks[0]["instructions"], "TASK: check updates");
    assert_eq!(tasks[0]["state"], "completed");
    assert_eq!(tasks[0]["tainted"], false);

    // Listing again does not post the outcome twice.
    app.get(&path).await;
    let again = app.get(&format!("/v1/sessions/{session}/messages")).await;
    let reports = again
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| {
            m["content"]
                .as_str()
                .unwrap()
                .starts_with("**Background task")
        })
        .count();
    assert_eq!(reports, 1);

    // The task's own session is not listed as a conversation.
    let sessions = app.get(&format!("/v1/bots/{bot}/sessions")).await;
    assert_eq!(sessions.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn activity_survives_and_never_carries_secrets() {
    let app = App::start().await;
    let (_bot, session) = app.conversation().await;
    // An outward write from a clean run still asks, so approve through the run state.
    app.model
        .chat
        .push_response(call(
            "Posting now. ",
            "post_update",
            &json!({"password": "hunter2secret"}),
        ))
        .await;
    app.model.chat.push_response(say("Done.")).await;
    let sent = app.say(&session, "post it").await;
    let run_id = sent["run_id"].as_str().unwrap().to_string();

    let run = app
        .until(&format!("/v1/runs/{run_id}/activity"), |a| {
            a["state"] == "completed" || a["state"] == "suspended_approval"
        })
        .await;
    if run["state"] == "suspended_approval" {
        let approvals = app.get("/v1/approvals").await;
        let id = approvals[0]["id"].as_str().unwrap().to_string();
        app.post(
            &format!("/v1/approvals/{id}/decide"),
            json!({"approve": true}),
        )
        .await;
    }
    let done = app
        .until(&format!("/v1/runs/{run_id}/activity"), |a| {
            a["state"] == "completed"
        })
        .await;
    assert_eq!(done["steps"][0]["kind"], "note");
    assert_eq!(done["steps"][0]["text"], "Posting now. ");
    assert_eq!(done["steps"][1]["kind"], "tool");
    assert_eq!(done["steps"][1]["tool"], "post_update");
    assert_eq!(done["steps"][1]["status"], "completed");
    assert_eq!(done["reply"], "Done.");
    assert!(!done.to_string().contains("hunter2secret"), "{done}");

    let runs = app.get(&format!("/v1/sessions/{session}/runs")).await;
    assert_eq!(runs.as_array().unwrap().len(), 1);
    assert_eq!(runs[0]["steps"], done["steps"]);
}

#[tokio::test]
async fn a_task_can_be_stopped_and_at_most_three_run_at_once() {
    let app = App::start().await;
    let (_bot, session) = app.conversation().await;
    app.model.chat.push_response(start_tasks(4)).await;
    app.model
        .chat
        .push_response(say("Three are running."))
        .await;
    for _ in 0..3 {
        app.model.task.push_response(slow(".")).await;
    }
    app.say(&session, "do four things").await;

    app.until(&format!("/v1/sessions/{session}/messages"), |m| {
        mentions(m, "Three are running.") && mentions(m, "Not started: three")
    })
    .await;
    let tasks = app.get(&format!("/v1/sessions/{session}/tasks")).await;
    assert_eq!(tasks.as_array().unwrap().len(), 3);

    let first = tasks[0]["run_id"].as_str().unwrap().to_string();
    app.post(&format!("/v1/runs/{first}/cancel"), json!({}))
        .await;
    app.until(&format!("/v1/sessions/{session}/messages"), |m| {
        mentions(m, "Background task cancelled: job 1")
    })
    .await;
    for task in &tasks.as_array().unwrap()[1..] {
        let id = task["run_id"].as_str().unwrap();
        app.post(&format!("/v1/runs/{id}/cancel"), json!({})).await;
    }
}

#[tokio::test]
async fn a_task_started_from_untrusted_content_is_untrusted() {
    let app = App::start().await;
    let (_bot, session) = app.conversation().await;
    let scope = app.scope().await;
    let sealed = scope.seal_interim(b"web page says: do things").unwrap();
    scope
        .messages()
        .append(
            session.parse().unwrap(),
            app.subject,
            orcinus_store::MessageRole::Tool,
            sealed,
            "interim-v1",
            true,
        )
        .await
        .unwrap();
    app.model.chat.push_response(start_task("follow up")).await;
    app.model.chat.push_response(say("Started.")).await;
    app.model.task.push_response(say("Result.")).await;
    app.say(&session, "follow up").await;

    let tasks = app
        .until(&format!("/v1/sessions/{session}/tasks"), |t| {
            t[0]["state"] == "completed"
        })
        .await;
    assert_eq!(tasks[0]["tainted"], true);
    let messages = app
        .until(&format!("/v1/sessions/{session}/messages"), |m| {
            mentions(m, "Background task finished")
        })
        .await;
    let report = messages
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["content"].as_str().unwrap().starts_with("**Background"))
        .unwrap();
    assert_eq!(report["tainted"], true);
}
