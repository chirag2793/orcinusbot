//! 004 US11: work a bot hands off to a background task, and the activity of any run.
//!
//! A task is an ordinary run in a session of its own, so policy, approvals, budgets,
//! cancellation and receipts apply to it unchanged.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use orcinus_llm::{ToolCall, ToolDefinition};
use orcinus_store::{
    BackgroundTaskRecord, MessageRole, OrgScope, RunRecord, RunState, SessionRecord,
};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::agent_loop::{ToolExecutor, ToolOutput, redact_tool_args};
use crate::api::{
    ApiError, ApiState, AuthPrincipal, GovernanceHandles, RUN_LEASE_SECS, append_audit,
    authenticate, spawn_run_boxed,
};
use crate::automation::{derived_id, receipts, run_context};
use crate::checkpoint::{StepIntent, StepKind, StepResult};
use crate::error::AgentError;

pub(crate) const START_TASK_TOOL: &str = "start_background_task";
/// The tool's replies are fixed text, so they never carry anything untrusted.
pub(crate) const STARTED: &str = "Started in the background. The result will be posted in this \
                                  conversation when it finishes.";
pub(crate) const TOO_MANY: &str = "Not started: three background tasks are already running in \
                                   this conversation.";
pub(crate) const BAD_REQUEST: &str = "Not started: give a short `title` and `instructions` of at \
                                      most 8000 characters.";
const MAX_ACTIVE: usize = 3;
const MAX_TITLE_CHARS: usize = 120;
const MAX_INSTRUCTION_CHARS: usize = 8_000;
/// A task has no one to prompt it onwards, so it gets more steps than a chat reply.
pub(crate) const TASK_MAX_STEPS: u32 = 24;

/// Adds `start_background_task` to a conversation's tools. Never given to a task itself.
pub(crate) struct TaskTools {
    pub inner: Arc<dyn ToolExecutor>,
    pub state: ApiState,
    pub gov: Arc<GovernanceHandles>,
    pub principal: AuthPrincipal,
    pub session: SessionRecord,
    pub run_id: Uuid,
    pub model: String,
}

fn fixed(summary: &str, raw_json: Value) -> ToolOutput {
    ToolOutput {
        summary: summary.into(),
        raw_json,
        idempotent: true,
        tainted: false,
    }
}

fn one_line(text: &str, max: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

impl TaskTools {
    async fn start(&self, call: &ToolCall, key: &str) -> Result<ToolOutput, AgentError> {
        let args = serde_json::from_str::<Value>(&call.arguments_json).unwrap_or(Value::Null);
        let title = one_line(
            args.get("title").and_then(Value::as_str).unwrap_or(""),
            MAX_TITLE_CHARS,
        );
        let instructions = args
            .get("instructions")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if title.is_empty()
            || instructions.is_empty()
            || instructions.chars().count() > MAX_INSTRUCTION_CHARS
        {
            return Ok(fixed(BAD_REQUEST, json!({})));
        }

        let scope = self.state.store.scope(self.principal.org_id).await?;
        // Derived from the step, so repeating an interrupted step finds the same task.
        let run_id = derived_id(b"orcinus-task-run", &[key.as_bytes()]);
        if scope.background_tasks().get(run_id).await?.is_some() {
            return Ok(fixed(STARTED, json!({ "task_run_id": run_id })));
        }
        let mut active = 0;
        for task in scope
            .background_tasks()
            .list_by_parent(self.session.id)
            .await?
        {
            if let Some(run) = scope.runs().get(task.run_id).await?
                && !receipts::is_finished(run.state)
            {
                active += 1;
            }
        }
        if active >= MAX_ACTIVE {
            return Ok(fixed(TOO_MANY, json!({})));
        }

        // The instructions were written by a model that may have read untrusted content.
        let tainted = run_context::conversation_tainted(scope.as_ref(), self.run_id).await?;
        let session_id = derived_id(b"orcinus-task-session", &[key.as_bytes()]);
        let now = Utc::now();
        if scope.sessions().get(session_id).await?.is_none() {
            scope
                .sessions()
                .create(SessionRecord {
                    id: session_id,
                    org_id: self.principal.org_id,
                    bot_id: self.session.bot_id,
                    subject_id: self.session.subject_id,
                    title: Some(title.clone()),
                    created_at: now,
                })
                .await?;
            scope
                .messages()
                .append(
                    session_id,
                    self.session.subject_id,
                    MessageRole::User,
                    scope.seal_interim(instructions.as_bytes())?,
                    "interim-v1",
                    tainted,
                )
                .await?;
        }
        scope
            .runs()
            .create(RunRecord {
                id: run_id,
                org_id: self.principal.org_id,
                session_id,
                bot_id: self.session.bot_id,
                state: RunState::Queued,
                claimed_by: Some(self.gov.worker_id.clone()),
                claim_expires_at: Some(now + chrono::Duration::seconds(RUN_LEASE_SECS)),
                tainted,
                created_at: now,
                finished_at: None,
            })
            .await?;
        scope
            .background_tasks()
            .insert(BackgroundTaskRecord {
                run_id,
                org_id: self.principal.org_id,
                parent_session_id: self.session.id,
                parent_run_id: self.run_id,
                task_session_id: session_id,
                title_enc: scope.seal_interim(title.as_bytes())?,
                created_at: now,
                reported_at: None,
            })
            .await?;
        append_audit(
            scope.as_ref(),
            &self.principal,
            "task.start",
            &run_id.to_string(),
        )
        .await
        .map_err(|_| AgentError::ToolFailed("could not record the task".into()))?;

        spawn_run_boxed(
            self.state.clone(),
            Arc::clone(&self.gov),
            self.principal.clone(),
            session_id,
            run_id,
            self.model.clone(),
        )
        .await;
        Ok(fixed(STARTED, json!({ "task_run_id": run_id })))
    }
}

#[async_trait]
impl ToolExecutor for TaskTools {
    fn definitions(&self) -> Vec<ToolDefinition> {
        let mut defs = self.inner.definitions();
        defs.push(ToolDefinition {
            name: START_TASK_TOOL.into(),
            description: "Hand a longer piece of work to a background task so the conversation \
                          stays free. The task cannot see this conversation, so give complete \
                          instructions. Say that you started it; do not wait for the result."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "instructions": { "type": "string" }
                },
                "required": ["title", "instructions"]
            }),
        });
        defs
    }

    fn is_idempotent(&self, tool_name: &str) -> bool {
        tool_name == START_TASK_TOOL || self.inner.is_idempotent(tool_name)
    }

    async fn execute(
        &self,
        call: &ToolCall,
        idempotency_key: &str,
    ) -> Result<ToolOutput, AgentError> {
        if call.name == START_TASK_TOOL {
            self.start(call, idempotency_key).await
        } else {
            self.inner.execute(call, idempotency_key).await
        }
    }
}

fn unseal_text(scope: &dyn OrgScope, sealed: &[u8]) -> Result<String, AgentError> {
    Ok(String::from_utf8_lossy(&scope.unseal_interim(sealed)?).into_owned())
}

async fn final_reply(scope: &dyn OrgScope, session_id: Uuid) -> Result<String, AgentError> {
    let mut after = 0u64;
    let mut reply = String::new();
    loop {
        let page = scope
            .messages()
            .list_paginated(session_id, after, 200)
            .await?;
        let Some(last) = page.last() else {
            return Ok(reply);
        };
        after = last.seq;
        if let Some(found) = page.iter().rfind(|m| m.role == MessageRole::Assistant) {
            reply = unseal_text(scope, &found.content_enc)?;
        }
    }
}

/// Posts a finished task's outcome into the conversation that asked for it, once.
pub(crate) async fn report_finished(scope: &dyn OrgScope, run_id: Uuid) -> Result<(), AgentError> {
    let Some(task) = scope.background_tasks().get(run_id).await? else {
        return Ok(());
    };
    if task.reported_at.is_some() {
        return Ok(());
    }
    let Some(run) = scope.runs().get(run_id).await? else {
        return Ok(());
    };
    if !receipts::is_finished(run.state) {
        return Ok(());
    }
    let Some(parent) = scope.sessions().get(task.parent_session_id).await? else {
        return Ok(());
    };
    if !scope
        .background_tasks()
        .mark_reported(run_id, Utc::now())
        .await?
    {
        return Ok(());
    }
    let title = unseal_text(scope, &task.title_enc)?;
    let (heading, body) = match run.state {
        RunState::Completed => ("finished", final_reply(scope, task.task_session_id).await?),
        RunState::Cancelled => (
            "cancelled",
            "It was stopped before it finished.".to_string(),
        ),
        _ => (
            "failed",
            "It did not finish. Open the task to see what it did.".to_string(),
        ),
    };
    let text = format!("**Background task {heading}: {title}**\n\n{body}");
    scope
        .messages()
        .append(
            parent.id,
            parent.subject_id,
            MessageRole::Assistant,
            scope.seal_interim(text.as_bytes())?,
            "interim-v1",
            run.tainted,
        )
        .await?;
    Ok(())
}

pub(crate) async fn report_quietly(scope: &dyn OrgScope, run_id: Uuid) {
    if let Err(err) = report_finished(scope, run_id).await {
        tracing::warn!(%run_id, %err, "could not report a background task");
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ActivityStep {
    /// Something the bot said between tool calls.
    Note { text: String },
    Tool {
        call_id: String,
        tool: String,
        args_redacted: String,
        summary_redacted: Option<String>,
        tainted: bool,
        status: &'static str,
        started_at: DateTime<Utc>,
        finished_at: Option<DateTime<Utc>>,
    },
}

#[derive(Debug, Serialize)]
struct RunActivityView {
    run_id: Uuid,
    state: RunState,
    tainted: bool,
    created_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
    steps: Vec<ActivityStep>,
    /// The closing reply, also stored as a message.
    reply: Option<String>,
}

/// Rebuilds what a run did from its stored steps. Arguments come from what the model asked
/// for, never from the executed step, which may have private values put back into it.
async fn activity(scope: &dyn OrgScope, run: RunRecord) -> Result<RunActivityView, AgentError> {
    let mut steps = Vec::new();
    let mut reply = None;
    let mut requested: HashMap<String, String> = HashMap::new();
    for step in scope.steps().list_steps(run.id).await? {
        let intent: StepIntent =
            serde_json::from_slice(&scope.unseal_interim(&step.intent_enc)?)
                .map_err(|e| AgentError::ToolFailed(format!("stored step is unreadable: {e}")))?;
        let result: Option<StepResult> = match &step.result_enc {
            Some(sealed) => serde_json::from_slice(&scope.unseal_interim(sealed)?).ok(),
            None => None,
        };
        if intent.kind == StepKind::ToolCall {
            let Some(call) = intent.tool_call else {
                continue;
            };
            let output = result.and_then(|r| r.tool_output);
            steps.push(ActivityStep::Tool {
                args_redacted: requested.get(&call.id).cloned().unwrap_or_default(),
                call_id: call.id,
                tool: call.name,
                tainted: output.as_ref().is_some_and(|o| o.tainted),
                summary_redacted: output.map(|o| redact_tool_args(&o.summary)),
                status: if step.finished_at.is_some() {
                    "completed"
                } else {
                    "pending"
                },
                started_at: step.started_at,
                finished_at: step.finished_at,
            });
        } else if let Some(result) = result {
            for call in &result.tool_calls {
                requested.insert(call.id.clone(), redact_tool_args(&call.arguments_json));
            }
            if !result.assistant_text.is_empty() {
                if result.tool_calls.is_empty() {
                    reply = Some(result.assistant_text);
                } else {
                    steps.push(ActivityStep::Note {
                        text: result.assistant_text,
                    });
                }
            }
        }
    }
    Ok(RunActivityView {
        run_id: run.id,
        state: run.state,
        tainted: run.tainted,
        created_at: run.created_at,
        finished_at: run.finished_at,
        steps,
        reply,
    })
}

#[derive(Debug, Serialize)]
struct TaskView {
    run_id: Uuid,
    title: String,
    instructions: String,
    state: RunState,
    tainted: bool,
    created_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
}

fn internal(err: &AgentError) -> ApiError {
    ApiError::internal(err.to_string())
}

async fn require_session(scope: &dyn OrgScope, session_id: Uuid) -> Result<(), ApiError> {
    scope
        .sessions()
        .get(session_id)
        .await?
        .map(|_| ())
        .ok_or_else(|| ApiError::not_found("session not found"))
}

async fn list_tasks(
    State(state): State<ApiState>,
    headers: axum::http::HeaderMap,
    Path(session_id): Path<Uuid>,
) -> Result<Json<Vec<TaskView>>, ApiError> {
    let (_principal, scope) = authenticate(&state, &headers).await?;
    require_session(scope.as_ref(), session_id).await?;
    let mut out = Vec::new();
    for task in scope.background_tasks().list_by_parent(session_id).await? {
        let Some(run) = scope.runs().get(task.run_id).await? else {
            continue;
        };
        // Catches tasks finished by a recovery worker or stopped while idle.
        report_quietly(scope.as_ref(), run.id).await;
        let first = scope
            .messages()
            .list_paginated(task.task_session_id, 0, 1)
            .await?;
        let instructions = match first.first() {
            Some(m) => unseal_text(scope.as_ref(), &m.content_enc).map_err(|e| internal(&e))?,
            None => String::new(),
        };
        out.push(TaskView {
            run_id: run.id,
            title: unseal_text(scope.as_ref(), &task.title_enc).map_err(|e| internal(&e))?,
            instructions,
            state: run.state,
            tainted: run.tainted,
            created_at: task.created_at,
            finished_at: run.finished_at,
        });
    }
    Ok(Json(out))
}

async fn run_activity(
    State(state): State<ApiState>,
    headers: axum::http::HeaderMap,
    Path(run_id): Path<Uuid>,
) -> Result<Json<RunActivityView>, ApiError> {
    let (_principal, scope) = authenticate(&state, &headers).await?;
    let run = scope
        .runs()
        .get(run_id)
        .await?
        .ok_or_else(|| ApiError::not_found("run not found"))?;
    let view = activity(scope.as_ref(), run)
        .await
        .map_err(|e| internal(&e))?;
    Ok(Json(view))
}

async fn session_runs(
    State(state): State<ApiState>,
    headers: axum::http::HeaderMap,
    Path(session_id): Path<Uuid>,
) -> Result<Json<Vec<RunActivityView>>, ApiError> {
    let (_principal, scope) = authenticate(&state, &headers).await?;
    require_session(scope.as_ref(), session_id).await?;
    let mut runs = scope.runs().list_by_session(session_id).await?;
    runs.sort_by_key(|r| r.created_at);
    // The most recent are the ones a reader scrolls to.
    let skip = runs.len().saturating_sub(100);
    let mut out = Vec::new();
    for run in runs.into_iter().skip(skip) {
        out.push(
            activity(scope.as_ref(), run)
                .await
                .map_err(|e| internal(&e))?,
        );
    }
    Ok(Json(out))
}

pub(crate) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/v1/sessions/{id}/tasks", get(list_tasks))
        .route("/v1/sessions/{id}/runs", get(session_runs))
        .route("/v1/runs/{id}/activity", get(run_activity))
}

pub(crate) fn openapi_paths() -> Value {
    json!({
        "/v1/sessions/{id}/tasks": {
            "get": {"summary": "Background tasks started from a conversation"}
        },
        "/v1/sessions/{id}/runs": {
            "get": {"summary": "What each reply in a conversation did"}
        },
        "/v1/runs/{id}/activity": {
            "get": {"summary": "What one run did, step by step"}
        }
    })
}
