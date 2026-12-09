use async_trait::async_trait;
use http::HeaderValue;
use orcinus_core::ProviderZdrMetadata;
use secrecy::ExposeSecret;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::adapters::{AdapterConfig, post_sse_stream, tls13_http_client, validate_endpoint_url};
use crate::error::LlmError;
use crate::pricing::PriceTable;
use crate::types::{
    CompletionRequest, Delta, DeltaStream, FinishReason, LlmProvider, ProviderCapabilities,
    ProviderKind, Role,
};
use crate::usage::{LabelledFigure, TokenUsage, UsageSummary, limits_of, usage_from_response};

pub struct GeminiAdapter {
    cfg: AdapterConfig,
    base_url: url::Url,
    client: reqwest::Client,
}

impl GeminiAdapter {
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

pub fn parse_gemini_sse_data(data: &str) -> Result<Vec<Delta>, LlmError> {
    let trimmed = data.trim();
    if trimmed.is_empty() || trimmed == "[DONE]" {
        return Ok(Vec::new());
    }
    let v: Value = serde_json::from_str(trimmed)
        .map_err(|e| LlmError::StreamParse(format!("gemini json: {e}")))?;

    let mut out = Vec::new();
    if let Some(cands) = v.get("candidates").and_then(|c| c.as_array()) {
        for cand in cands {
            if let Some(parts) = cand
                .get("content")
                .and_then(|c| c.get("parts"))
                .and_then(|p| p.as_array())
            {
                for (idx, part) in parts.iter().enumerate() {
                    if let Some(text) = part.get("text").and_then(|t| t.as_str())
                        && !text.is_empty()
                    {
                        out.push(Delta::Text(text.to_string()));
                    }
                    if let Some(fc) = part.get("functionCall") {
                        let name = fc
                            .get("name")
                            .and_then(|n| n.as_str())
                            .unwrap_or("")
                            .to_string();
                        out.push(Delta::ToolCallStart {
                            index: idx,
                            id: format!("gem_call_{idx}"),
                            name,
                        });
                        if let Some(args) = fc.get("args") {
                            out.push(Delta::ToolCallArgsDelta {
                                index: idx,
                                json_fragment: args.to_string(),
                            });
                        }
                    }
                }
            }
            if let Some(reason) = cand.get("finishReason").and_then(|r| r.as_str()) {
                let finish = match reason {
                    "MAX_TOKENS" => FinishReason::Length,
                    _ => FinishReason::Stop,
                };
                out.push(Delta::Done(finish));
            }
        }
    }

    if let Some(u) = v.get("usageMetadata") {
        out.push(Delta::Usage(TokenUsage {
            input_tokens: u
                .get("promptTokenCount")
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            output_tokens: u
                .get("candidatesTokenCount")
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            cached_tokens: u.get("cachedContentTokenCount").and_then(|x| x.as_u64()),
        }));
    }

    Ok(out)
}

#[async_trait]
impl LlmProvider for GeminiAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Gemini
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            provider: ProviderKind::Gemini,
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
            .ok_or_else(|| LlmError::InvalidConfig("gemini requires api_key".into()))?;
        let mut headers = http::HeaderMap::new();
        // API key passes strictly via header so request URLs never leak credentials into logs.
        headers.insert(
            "x-goog-api-key",
            HeaderValue::from_str(key.expose_secret())
                .map_err(|e| LlmError::InvalidConfig(e.to_string()))?,
        );

        let contents: Vec<Value> = req
            .messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::Assistant => "model",
                    _ => "user",
                };
                serde_json::json!({ "role": role, "parts": [{ "text": m.content }] })
            })
            .collect();
        let body = serde_json::json!({ "contents": contents });
        let url = format!(
            "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
            self.base_url.as_str().trim_end_matches('/'),
            req.model
        );
        post_sse_stream(&self.client, &url, headers, body, cancel, |_, data| {
            parse_gemini_sse_data(data)
        })
        .await
    }

    fn usage_of(&self, response: &Value, model: &str, table: &PriceTable) -> UsageSummary {
        let u = response.get("usageMetadata").unwrap_or(response);
        let computed = TokenUsage {
            input_tokens: u
                .get("promptTokenCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(0),
            output_tokens: u
                .get("candidatesTokenCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(0),
            cached_tokens: u.get("cachedContentTokenCount").and_then(|v| v.as_u64()),
        };
        usage_from_response(ProviderKind::Gemini, model, Some(u), computed, table)
    }

    fn limits_of(&self, headers: &http::HeaderMap) -> Vec<LabelledFigure> {
        limits_of(ProviderKind::Gemini, headers)
    }

    async fn list_models(&self) -> Result<Vec<crate::adapters::models::ModelInfo>, LlmError> {
        crate::adapters::models::fetch_models(
            &self.client,
            &self.cfg,
            &self.base_url,
            ProviderKind::Gemini,
        )
        .await
    }
}
