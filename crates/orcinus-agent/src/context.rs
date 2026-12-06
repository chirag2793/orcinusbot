use orcinus_llm::{ChatMessage, CompletionRequest, Role, ToolDefinition, UsageSummary};
use orcinus_store::{MessageRole, OrgScope, RunState};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AgentError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentEvent {
    Delta {
        run_id: Uuid,
        text: String,
    },
    ToolCall {
        run_id: Uuid,
        call_id: String,
        tool: String,
        args_redacted: String,
    },
    ToolResult {
        run_id: Uuid,
        call_id: String,
        tool: String,
        summary_redacted: String,
        tainted: bool,
    },
    RunState {
        run_id: Uuid,
        state: RunState,
        reason: Option<String>,
    },
    LeaseState {
        sandbox_id: Uuid,
        lease_id: Option<Uuid>,
        holder_subject: Option<Uuid>,
        expires_at: Option<String>,
    },
    Usage {
        run_id: Uuid,
        summary: UsageSummary,
    },
    Error {
        run_id: Uuid,
        message: String,
    },
}

fn map_role(role: MessageRole) -> Role {
    match role {
        MessageRole::User => Role::User,
        MessageRole::Assistant => Role::Assistant,
        MessageRole::Tool => Role::Tool,
        MessageRole::System => Role::System,
    }
}

pub async fn build_completion_request(
    scope: &dyn OrgScope,
    session_id: Uuid,
    model: String,
    system: Option<String>,
    tools: Vec<ToolDefinition>,
    extra_messages: &[ChatMessage],
) -> Result<CompletionRequest, AgentError> {
    let mut persisted = Vec::new();
    let mut after_seq = 0u64;
    loop {
        let page = scope
            .messages()
            .list_paginated(session_id, after_seq, 200)
            .await?;
        if page.is_empty() {
            break;
        }
        after_seq = page.last().map_or(after_seq, |m| m.seq);
        for m in page {
            let plain = scope.unseal_interim(&m.content_enc)?;
            let text = String::from_utf8_lossy(&plain).to_string();
            persisted.push(ChatMessage {
                role: map_role(m.role),
                content: text,
                tool_call_id: None,
                tool_calls: Vec::new(),
            });
        }
    }
    persisted.extend_from_slice(extra_messages);
    Ok(CompletionRequest {
        model,
        system,
        messages: persisted,
        tools,
        max_tokens: Some(2048),
        temperature: Some(0.0),
        enable_vision: false,
    })
}
