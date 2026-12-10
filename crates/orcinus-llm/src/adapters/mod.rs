pub mod anthropic;
pub mod deepseek;
pub mod gemini;
pub mod models;
pub mod openai;
pub mod openai_compat;

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;

use eventsource_stream::Eventsource;
use futures_util::{StreamExt, stream};
use orcinus_core::ProviderZdrMetadata;
use rustls::ClientConfig;
use secrecy::SecretString;
use tokio_util::sync::CancellationToken;

use crate::error::LlmError;
use crate::types::{CompletionRequest, Delta, DeltaStream, ProviderKind, Role};
use crate::usage::{TokenUsage, UsageSummary, usage_from_response};

#[derive(Clone)]
pub struct AdapterConfig {
    pub api_key: Option<SecretString>,
    pub base_url: String,
    pub zdr_metadata: Option<ProviderZdrMetadata>,
    pub allow_insecure_localhost: bool,
    pub extra_version_header: Option<String>,
}

impl fmt::Debug for AdapterConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdapterConfig")
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("base_url", &self.base_url)
            .field("zdr_metadata", &self.zdr_metadata)
            .field("allow_insecure_localhost", &self.allow_insecure_localhost)
            .finish()
    }
}

pub fn tls13_http_client() -> Result<reqwest::Client, LlmError> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls_cfg = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| LlmError::InvalidConfig(format!("tls13 config: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();

    reqwest::Client::builder()
        .use_preconfigured_tls(tls_cfg)
        .build()
        .map_err(|e| LlmError::Transport(e.to_string()))
}

pub fn validate_endpoint_url(
    base_url: &str,
    allow_insecure_localhost: bool,
) -> Result<url::Url, LlmError> {
    let parsed = url::Url::parse(base_url)
        .map_err(|e| LlmError::InvalidConfig(format!("invalid base_url `{base_url}`: {e}")))?;
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if allow_insecure_localhost => {
            let host = parsed.host_str().unwrap_or_default();
            if host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]" {
                Ok(parsed)
            } else {
                Err(LlmError::InvalidConfig(
                    "insecure http:// permitted only on localhost".into(),
                ))
            }
        }
        _ => Err(LlmError::InvalidConfig(
            "HTTPS (TLS 1.3) required for provider endpoints".into(),
        )),
    }
}

pub fn role_str(role: Role) -> &'static str {
    match role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

/// Executes an SSE streaming POST and maps parsed SSE events into a cancellable `DeltaStream`.
pub async fn post_sse_stream<F>(
    client: &reqwest::Client,
    url: &str,
    headers: http::HeaderMap,
    body: serde_json::Value,
    cancel: CancellationToken,
    parser: F,
) -> Result<DeltaStream, LlmError>
where
    F: Fn(&str, &str) -> Result<Vec<Delta>, LlmError> + Send + Sync + 'static,
{
    let req_fut = client.post(url).headers(headers).json(&body).send();
    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(LlmError::Cancelled),
        r = req_fut => r.map_err(|e| LlmError::Transport(e.to_string()))?,
    };

    let status = resp.status();
    if !status.is_success() {
        if status.as_u16() == 429 {
            let retry_after_secs = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok());
            return Err(LlmError::RateLimited { retry_after_secs });
        }
        let err_body = resp.text().await.unwrap_or_default();
        return Err(LlmError::HttpStatus {
            status: status.as_u16(),
            body: err_body,
        });
    }

    let es = Box::pin(resp.bytes_stream().eventsource());
    let parser = Arc::new(parser);

    let delta_stream = stream::unfold(
        (
            es,
            VecDeque::<Result<Delta, LlmError>>::new(),
            cancel,
            parser,
            false,
        ),
        |(mut es, mut queue, cancel, parser, done)| async move {
            loop {
                if let Some(item) = queue.pop_front() {
                    return Some((item, (es, queue, cancel, parser, done)));
                }
                if done {
                    return None;
                }
                if cancel.is_cancelled() {
                    return Some((Err(LlmError::Cancelled), (es, queue, cancel, parser, true)));
                }
                let next_ev = tokio::select! {
                    _ = cancel.cancelled() => {
                        return Some((Err(LlmError::Cancelled), (es, queue, cancel, parser, true)));
                    }
                    ev = es.next() => ev,
                };
                match next_ev {
                    Some(Ok(ev)) => match parser(&ev.event, &ev.data) {
                        Ok(deltas) => {
                            for d in deltas {
                                queue.push_back(Ok(d));
                            }
                        }
                        Err(e) => {
                            queue.push_back(Err(e));
                            return Some((
                                queue.pop_front().unwrap(),
                                (es, queue, cancel, parser, true),
                            ));
                        }
                    },
                    Some(Err(e)) => {
                        return Some((
                            Err(LlmError::StreamParse(e.to_string())),
                            (es, queue, cancel, parser, true),
                        ));
                    }
                    None => return None,
                }
            }
        },
    );

    Ok(Box::pin(delta_stream))
}

pub fn openai_chat_usage_summary(
    kind: ProviderKind,
    response: &serde_json::Value,
    model: &str,
    table: &crate::pricing::PriceTable,
) -> UsageSummary {
    let usage_obj = response.get("usage").unwrap_or(response);
    let computed = TokenUsage {
        input_tokens: usage_obj
            .get("prompt_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        output_tokens: usage_obj
            .get("completion_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        cached_tokens: usage_obj
            .get("prompt_cache_hit_tokens")
            .and_then(|v| v.as_u64()),
    };
    usage_from_response(kind, model, Some(usage_obj), computed, table)
}

pub fn build_openai_chat_request_body(req: &CompletionRequest) -> serde_json::Value {
    let mut messages = Vec::new();
    if let Some(sys) = &req.system {
        messages.push(serde_json::json!({ "role": "system", "content": sys }));
    }
    for m in &req.messages {
        let mut msg = serde_json::json!({
            "role": role_str(m.role),
            "content": m.content,
        });
        if let Some(tc_id) = &m.tool_call_id {
            msg["tool_call_id"] = serde_json::json!(tc_id);
        }
        if !m.tool_calls.is_empty() {
            let calls: Vec<_> = m
                .tool_calls
                .iter()
                .map(|c| {
                    serde_json::json!({
                        "id": c.id,
                        "type": "function",
                        "function": { "name": c.name, "arguments": c.arguments_json }
                    })
                })
                .collect();
            msg["tool_calls"] = serde_json::json!(calls);
        }
        messages.push(msg);
    }

    let mut body = serde_json::json!({
        "model": req.model,
        "messages": messages,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    if !req.tools.is_empty() {
        let tools: Vec<_> = req
            .tools
            .iter()
            .map(|t| {
                serde_json::json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.input_schema
                    }
                })
            })
            .collect();
        body["tools"] = serde_json::json!(tools);
    }
    if let Some(max) = req.max_tokens {
        body["max_tokens"] = serde_json::json!(max);
    }
    if let Some(temp) = req.temperature {
        body["temperature"] = serde_json::json!(temp);
    }
    body
}
