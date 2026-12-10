//! Asking a provider which models the configured key can use, so a person picks from a list
//! instead of typing a model id from memory.

use http::HeaderValue;
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::adapters::AdapterConfig;
use crate::error::LlmError;
use crate::types::ProviderKind;

/// One model a provider offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    /// A friendlier name, when the provider gives one.
    pub name: Option<String>,
}

/// Extracts the chat-capable models from a provider's list response. Pure, so each provider's
/// shape is covered by tests without a network.
#[must_use]
pub fn parse_models(kind: ProviderKind, body: &Value) -> Vec<ModelInfo> {
    let mut out: Vec<ModelInfo> = match kind {
        ProviderKind::Gemini => body
            .get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|m| {
                // Embedding and other non-chat models are not offered.
                m.get("supportedGenerationMethods")
                    .and_then(Value::as_array)
                    .is_none_or(|methods| {
                        methods
                            .iter()
                            .any(|x| x.as_str() == Some("generateContent"))
                    })
            })
            .filter_map(|m| {
                let id = m
                    .get("name")?
                    .as_str()?
                    .trim_start_matches("models/")
                    .to_string();
                let name = m
                    .get("displayName")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                Some(ModelInfo { id, name })
            })
            .collect(),
        _ => body
            .get("data")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let id = m.get("id")?.as_str()?.to_string();
                let name = m
                    .get("display_name")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                Some(ModelInfo { id, name })
            })
            .filter(|m| kind != ProviderKind::OpenAi || is_openai_chat_model(&m.id))
            .collect(),
    };
    out.retain(|m| !m.id.trim().is_empty() && !m.id.chars().any(char::is_control));
    // Anthropic lists newest first, which is the order worth keeping; the others are unordered.
    if kind != ProviderKind::Anthropic {
        out.sort_by(|a, b| a.id.cmp(&b.id));
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|m| seen.insert(m.id.clone()));
    out
}

/// OpenAI's list also holds embeddings, speech, image and moderation models.
fn is_openai_chat_model(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    let chat = id.starts_with("gpt-")
        || id.starts_with("chatgpt-")
        || id.starts_with("o1")
        || id.starts_with("o3")
        || id.starts_with("o4")
        || id.starts_with("o5");
    let other = [
        "embedding",
        "whisper",
        "tts",
        "dall-e",
        "moderation",
        "image",
        "audio",
        "realtime",
        "transcribe",
        "search",
    ];
    chat && !other.iter().any(|w| id.contains(w))
}

/// Calls the provider's model-list endpoint with the configured key.
pub async fn fetch_models(
    client: &reqwest::Client,
    cfg: &AdapterConfig,
    base_url: &url::Url,
    kind: ProviderKind,
) -> Result<Vec<ModelInfo>, LlmError> {
    let base = base_url.as_str().trim_end_matches('/');
    let mut headers = http::HeaderMap::new();
    let key = cfg.api_key.as_ref();
    let bad = |e: http::header::InvalidHeaderValue| LlmError::InvalidConfig(e.to_string());
    let url = match kind {
        ProviderKind::Anthropic => {
            if let Some(key) = key {
                headers.insert(
                    "x-api-key",
                    HeaderValue::from_str(key.expose_secret()).map_err(bad)?,
                );
            }
            let version = cfg.extra_version_header.as_deref().unwrap_or("2023-06-01");
            headers.insert(
                "anthropic-version",
                HeaderValue::from_str(version).map_err(bad)?,
            );
            format!("{base}/v1/models?limit=1000")
        }
        ProviderKind::Gemini => {
            if let Some(key) = key {
                headers.insert(
                    "x-goog-api-key",
                    HeaderValue::from_str(key.expose_secret()).map_err(bad)?,
                );
            }
            format!("{base}/v1beta/models?pageSize=1000")
        }
        _ => {
            if let Some(key) = key {
                headers.insert(
                    http::header::AUTHORIZATION,
                    HeaderValue::from_str(&format!("Bearer {}", key.expose_secret()))
                        .map_err(bad)?,
                );
            }
            format!("{base}/models")
        }
    };
    let resp = client
        .get(url)
        .headers(headers)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| LlmError::Transport(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(LlmError::HttpStatus {
            status: status.as_u16(),
            // The body can echo request details; only the status is surfaced.
            body: String::new(),
        });
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| LlmError::Transport(format!("model list was not JSON: {e}")))?;
    Ok(parse_models(kind, &body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn openai_style_lists_are_read_and_sorted() {
        let body = json!({"data": [{"id": "deepseek-reasoner"}, {"id": "deepseek-chat"}, {"id": "deepseek-chat"}]});
        let ids: Vec<_> = parse_models(ProviderKind::DeepSeek, &body)
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["deepseek-chat", "deepseek-reasoner"]);
    }

    #[test]
    fn openai_drops_non_chat_models() {
        let body = json!({"data": [
            {"id": "gpt-4o"}, {"id": "text-embedding-3-small"}, {"id": "whisper-1"},
            {"id": "o3-mini"}, {"id": "dall-e-3"}, {"id": "gpt-4o-realtime-preview"}
        ]});
        let ids: Vec<_> = parse_models(ProviderKind::OpenAi, &body)
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["gpt-4o", "o3-mini"]);
    }

    #[test]
    fn compatible_servers_keep_every_model() {
        let body = json!({"data": [{"id": "llama3.1:8b"}, {"id": "qwen2.5"}]});
        assert_eq!(parse_models(ProviderKind::OpenAiCompat, &body).len(), 2);
    }

    #[test]
    fn anthropic_names_come_through() {
        let body =
            json!({"data": [{"id": "claude-sonnet-4-5", "display_name": "Claude Sonnet 4.5"}]});
        let models = parse_models(ProviderKind::Anthropic, &body);
        assert_eq!(models[0].name.as_deref(), Some("Claude Sonnet 4.5"));
    }

    #[test]
    fn gemini_keeps_only_chat_models_and_strips_the_prefix() {
        let body = json!({"models": [
            {"name": "models/gemini-2.0-flash", "displayName": "Gemini 2.0 Flash", "supportedGenerationMethods": ["generateContent"]},
            {"name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"]}
        ]});
        let models = parse_models(ProviderKind::Gemini, &body);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "gemini-2.0-flash");
    }

    #[test]
    fn malformed_bodies_give_an_empty_list() {
        assert!(parse_models(ProviderKind::OpenAi, &json!({"oops": 1})).is_empty());
        assert!(parse_models(ProviderKind::Gemini, &json!("x")).is_empty());
    }
}
