use async_trait::async_trait;
use http::HeaderValue;
use orcinus_core::ProviderZdrMetadata;
use secrecy::ExposeSecret;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::adapters::{
    AdapterConfig, post_sse_stream, role_str, tls13_http_client, validate_endpoint_url,
};
use crate::error::LlmError;
use crate::pricing::PriceTable;
use crate::types::{
    CompletionRequest, Delta, DeltaStream, FinishReason, LlmProvider, ProviderCapabilities,
    ProviderKind,
};
use crate::usage::{LabelledFigure, TokenUsage, UsageSummary, limits_of, usage_from_response};

pub struct AnthropicAdapter {
    cfg: AdapterConfig,
    base_url: url::Url,
    client: reqwest::Client,
}

impl AnthropicAdapter {
    pub fn new(cfg: AdapterConfig) -> Result<Self, LlmError> {
        let base_url = validate_endpoint_url(&cfg.base_url, cfg.allow_insecure_localhost)?;
        let client = tls13_http_client()?;
        Ok(Self {
            cfg,
            base_url,
            client,
        })
    }
}

pub fn parse_anthropic_sse_event(event_type: &str, data: &str) -> Result<Vec<Delta>, LlmError> {
    if data.trim().is_empty() {
        return Ok(Vec::new());
    }
    let v: Value = serde_json::from_str(data)
        .map_err(|e| LlmError::StreamParse(format!("anthropic json: {e}")))?;
    let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or(event_type);

    let mut out = Vec::new();
    match ty {
        "message_start" => {
            if let Some(u) = v.get("message").and_then(|m| m.get("usage")) {
                out.push(Delta::Usage(TokenUsage {
                    input_tokens: u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                    output_tokens: u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                    cached_tokens: u.get("cache_read_input_tokens").and_then(|x| x.as_u64()),
                }));
            }
        }
        "content_block_start" => {
            let index = v.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
            if let Some(cb) = v.get("content_block")
                && cb.get("type").and_then(|t| t.as_str()) == Some("tool_use")
            {
                let id = cb
                    .get("id")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string();
                let name = cb
                    .get("name")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string();
                out.push(Delta::ToolCallStart { index, id, name });
            }
        }
        "content_block_delta" => {
            let index = v.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
            if let Some(delta) = v.get("delta") {
                match delta.get("type").and_then(|t| t.as_str()) {
                    Some("text_delta") => {
                        if let Some(text) = delta.get("text").and_then(|s| s.as_str())
                            && !text.is_empty()
                        {
                            out.push(Delta::Text(text.to_string()));
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(partial) = delta.get("partial_json").and_then(|s| s.as_str())
                            && !partial.is_empty()
                        {
                            out.push(Delta::ToolCallArgsDelta {
                                index,
                                json_fragment: partial.to_string(),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        "message_delta" => {
            if let Some(u) = v.get("usage") {
                out.push(Delta::Usage(TokenUsage {
                    input_tokens: u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                    output_tokens: u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                    cached_tokens: None,
                }));
            }
            if let Some(reason) = v
                .get("delta")
                .and_then(|d| d.get("stop_reason"))
                .and_then(|s| s.as_str())
            {
                let finish = match reason {
                    "tool_use" => FinishReason::ToolUse,
                    "max_tokens" => FinishReason::Length,
                    _ => FinishReason::Stop,
                };
                out.push(Delta::Done(finish));
            }
        }
        "message_stop" => {}
        _ => {}
    }
    Ok(out)
}

#[async_trait]
impl LlmProvider for AnthropicAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            provider: ProviderKind::Anthropic,
            supports_streaming: true,
            supports_tools: true,
            supports_vision: false,
        }
    }

    fn metadata(&self) -> Option<&ProviderZdrMetadata> {
        self.cfg.zdr_metadata.as_ref()
    }

    async fn stream(
        &self,
        req: CompletionRequest,
        cancel: CancellationToken,
    ) -> Result<DeltaStream, LlmError> {
        req.validate(&self.capabilities())?;
        let key = self
            .cfg
            .api_key
            .as_ref()
            .ok_or_else(|| LlmError::InvalidConfig("anthropic requires api_key".into()))?;
        let mut headers = http::HeaderMap::new();
        headers.insert(
            "x-api-key",
            HeaderValue::from_str(key.expose_secret())
                .map_err(|e| LlmError::InvalidConfig(e.to_string()))?,
        );
        let version = self
            .cfg
            .extra_version_header
            .as_deref()
            .unwrap_or("2023-06-01");
        headers.insert(
            "anthropic-version",
            HeaderValue::from_str(version).map_err(|e| LlmError::InvalidConfig(e.to_string()))?,
        );

        let msgs: Vec<Value> = req
            .messages
            .iter()
            .map(|m| serde_json::json!({ "role": role_str(m.role), "content": m.content }))
            .collect();
        let mut body = serde_json::json!({
            "model": req.model,
            "max_tokens": req.max_tokens.unwrap_or(1024),
            "messages": msgs,
            "stream": true,
        });
        if let Some(sys) = &req.system {
            body["system"] = serde_json::json!(sys);
        }
        if !req.tools.is_empty() {
            let tools: Vec<Value> = req
                .tools
                .iter()
                .map(|t| {
                    serde_json::json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.input_schema,
                    })
                })
                .collect();
            body["tools"] = serde_json::json!(tools);
        }

        let url = format!(
            "{}/v1/messages",
            self.base_url.as_str().trim_end_matches('/')
        );
        post_sse_stream(
            &self.client,
            &url,
            headers,
            body,
            cancel,
            parse_anthropic_sse_event,
        )
        .await
    }

    fn usage_of(&self, response: &Value, model: &str, table: &PriceTable) -> UsageSummary {
        let u = response.get("usage").unwrap_or(response);
        let computed = TokenUsage {
            input_tokens: u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            output_tokens: u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0),
            cached_tokens: u.get("cache_read_input_tokens").and_then(|v| v.as_u64()),
        };
        usage_from_response(ProviderKind::Anthropic, model, Some(u), computed, table)
    }

    fn limits_of(&self, headers: &http::HeaderMap) -> Vec<LabelledFigure> {
        limits_of(ProviderKind::Anthropic, headers)
    }

    async fn list_models(&self) -> Result<Vec<crate::adapters::models::ModelInfo>, LlmError> {
        crate::adapters::models::fetch_models(
            &self.client,
            &self.cfg,
            &self.base_url,
            ProviderKind::Anthropic,
        )
        .await
    }
}
