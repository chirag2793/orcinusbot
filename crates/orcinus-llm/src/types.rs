use std::pin::Pin;

use async_trait::async_trait;
use futures_util::Stream;
use orcinus_core::ProviderZdrMetadata;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::LlmError;
use crate::pricing::PriceTable;
use crate::usage::{LabelledFigure, TokenUsage, UsageSummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
    Gemini,
    #[serde(rename = "deepseek")]
    DeepSeek,
    #[serde(rename = "openai_compat")]
    OpenAiCompat,
    Fake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
    pub tool_call_id: Option<String>,
    pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    #[serde(default)]
    pub enable_vision: bool,
}

impl CompletionRequest {
    pub fn validate(&self, caps: &ProviderCapabilities) -> Result<(), LlmError> {
        if self.model.trim().is_empty() {
            return Err(LlmError::MissingModel);
        }
        if self.enable_vision && !caps.supports_vision {
            return Err(LlmError::VisionNotEnabled);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub provider: ProviderKind,
    pub supports_streaming: bool,
    pub supports_tools: bool,
    pub supports_vision: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    ToolUse,
    Length,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delta {
    Text(String),
    ToolCallStart {
        index: usize,
        id: String,
        name: String,
    },
    ToolCallArgsDelta {
        index: usize,
        json_fragment: String,
    },
    Usage(TokenUsage),
    Done(FinishReason),
}

pub type DeltaStream = Pin<Box<dyn Stream<Item = Result<Delta, LlmError>> + Send>>;

/// Normalizes arbitrary raw provider deltas into canonical non-empty chunks with
/// a single terminal `Delta::Done`.
#[derive(Debug, Default)]
pub struct DeltaNormalizer {
    finished: bool,
}

impl DeltaNormalizer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, delta: Delta) -> Vec<Delta> {
        if self.finished {
            return Vec::new();
        }
        match delta {
            Delta::Text(s) if s.is_empty() => Vec::new(),
            Delta::ToolCallArgsDelta {
                ref json_fragment, ..
            } if json_fragment.is_empty() => Vec::new(),
            Delta::Done(reason) => {
                self.finished = true;
                vec![Delta::Done(reason)]
            }
            other => vec![other],
        }
    }

    pub fn finish(&mut self) -> Option<Delta> {
        if self.finished {
            None
        } else {
            self.finished = true;
            Some(Delta::Done(FinishReason::Stop))
        }
    }
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    fn capabilities(&self) -> ProviderCapabilities;
    fn metadata(&self) -> Option<&ProviderZdrMetadata>;
    async fn stream(
        &self,
        req: CompletionRequest,
        cancel: CancellationToken,
    ) -> Result<DeltaStream, LlmError>;
    fn usage_of(
        &self,
        response: &serde_json::Value,
        model: &str,
        table: &PriceTable,
    ) -> UsageSummary;
    fn limits_of(&self, headers: &http::HeaderMap) -> Vec<LabelledFigure>;

    /// The models the configured key can use. Providers that cannot say return an empty list.
    async fn list_models(&self) -> Result<Vec<crate::adapters::models::ModelInfo>, LlmError> {
        Ok(Vec::new())
    }
}
