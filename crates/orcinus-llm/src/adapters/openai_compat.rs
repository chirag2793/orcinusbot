use async_trait::async_trait;
use http::HeaderValue;
use orcinus_core::ProviderZdrMetadata;
use secrecy::ExposeSecret;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::adapters::openai::parse_openai_sse_data;
use crate::adapters::{
    AdapterConfig, build_openai_chat_request_body, openai_chat_usage_summary, post_sse_stream,
    tls13_http_client, validate_endpoint_url,
};
use crate::error::LlmError;
use crate::pricing::PriceTable;
use crate::types::{
    CompletionRequest, DeltaStream, LlmProvider, ProviderCapabilities, ProviderKind,
};
use crate::usage::{LabelledFigure, UsageSummary, limits_of};

pub struct OpenAiCompatAdapter {
    cfg: AdapterConfig,
    base_url: url::Url,
    client: reqwest::Client,
}

impl OpenAiCompatAdapter {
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

#[async_trait]
impl LlmProvider for OpenAiCompatAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenAiCompat
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            provider: ProviderKind::OpenAiCompat,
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
        let mut headers = http::HeaderMap::new();
        if let Some(key) = &self.cfg.api_key {
            headers.insert(
                http::header::AUTHORIZATION,
                HeaderValue::from_str(&format!("Bearer {}", key.expose_secret()))
                    .map_err(|e| LlmError::InvalidConfig(e.to_string()))?,
            );
        }
        let url = format!(
            "{}/chat/completions",
            self.base_url.as_str().trim_end_matches('/')
        );
        post_sse_stream(
            &self.client,
            &url,
            headers,
            build_openai_chat_request_body(&req),
            cancel,
            |_, data| parse_openai_sse_data(data),
        )
        .await
    }

    fn usage_of(&self, response: &Value, model: &str, table: &PriceTable) -> UsageSummary {
        openai_chat_usage_summary(ProviderKind::OpenAiCompat, response, model, table)
    }

    fn limits_of(&self, headers: &http::HeaderMap) -> Vec<LabelledFigure> {
        limits_of(ProviderKind::OpenAiCompat, headers)
    }

    async fn list_models(&self) -> Result<Vec<crate::adapters::models::ModelInfo>, LlmError> {
        crate::adapters::models::fetch_models(
            &self.client,
            &self.cfg,
            &self.base_url,
            ProviderKind::OpenAiCompat,
        )
        .await
    }
}
