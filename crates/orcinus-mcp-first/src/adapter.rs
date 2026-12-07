//! Shared [`CatalogConnectorAdapter`] wrapping `rmcp` or TLS 1.3 HTTP/JSON-RPC
//! transports behind [`orcinus_mcp::Connector`] with egress, rate-limit, R4 risk,
//! R5 description sanitization, BYO OAuth, and `tainted = true` invariants.

use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use orcinus_mcp::rmcp_adapter::DEFAULT_MAX_TOOL_OUTPUT_BYTES;
use orcinus_mcp::{
    AuthKind, ByoOAuthConfig, Connector, ConnectorContext, ConnectorEgressGuard, ConnectorManifest,
    ConnectorOutput, ConnectorRateLimiter, McpError, RateLimitConfig, RmcpConnectorAdapter,
    ToolSpec, classify_tool_risk, sanitize_tool_description,
};
use orcinus_store::ConnectorTrust;
use orcinus_vault::SecretBytes;
use reqwest::header::{
    ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue, LOCATION, RETRY_AFTER,
};
use serde_json::Value;
use url::Url;
use zeroize::Zeroizing;

const MAX_HTTP_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone)]
enum CatalogTransport {
    Rmcp(Arc<RmcpConnectorAdapter>),
    HttpJsonRpc {
        endpoint: String,
        client: reqwest::Client,
    },
}

struct CompiledTool {
    spec: ToolSpec,
    validator: Option<jsonschema::Validator>,
}

/// Concrete [`Connector`] implementation for built-in catalog connectors.
///
/// Wraps either an [`RmcpConnectorAdapter`] (for `remote_mcp` / `stdio` transports)
/// or an egress-guarded TLS 1.3 HTTP/JSON-RPC client (for `http_api` / `oauth_api`),
/// enforcing:
/// - R4 risk classification (unknown tools & `readOnlyHint: false` mismatches -> `ExternalWrite`)
/// - R5 untrusted tool-description sanitization
/// - Manifest `[egress].domains` + SSRF IP allowlist (`ConnectorEgressGuard`)
/// - Per-`(OrgId, connector_id, tool)` rate limiting, `429 Retry-After` cooldown, & circuit breaker
/// - Unconditional `ConnectorOutput { tainted: true, .. }` + output byte capping
pub struct CatalogConnectorAdapter {
    manifest: ConnectorManifest,
    trust: ConnectorTrust,
    egress: ConnectorEgressGuard,
    rate_limiter: Arc<ConnectorRateLimiter>,
    byo_oauth: Option<ByoOAuthConfig>,
    api_key: Option<SecretBytes>,
    api_key_header: Option<&'static str>,
    tools: Vec<ToolSpec>,
    tool_index: HashMap<String, CompiledTool>,
    transport: CatalogTransport,
    max_output_bytes: usize,
}

impl fmt::Debug for CatalogConnectorAdapter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CatalogConnectorAdapter")
            .field("id", &self.manifest.connector.id)
            .field("version", &self.manifest.connector.version)
            .field("trust", &self.trust)
            .field("allowed_domains", &self.egress.allowed_domains())
            .field("byo_oauth_configured", &self.byo_oauth.is_some())
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("tool_count", &self.tools.len())
            .field("max_output_bytes", &self.max_output_bytes)
            .finish()
    }
}

impl CatalogConnectorAdapter {
    /// Wraps a connected [`RmcpConnectorAdapter`] under `manifest` and `trust`.
    ///
    /// Re-applies R4 risk classification against `manifest` so undeclared tools or
    /// `readOnlyHint: false` mismatches are always escalated to `ExternalWrite`, and
    /// guarantees R5-sanitized tool descriptions.
    pub fn from_rmcp(
        manifest: ConnectorManifest,
        trust: ConnectorTrust,
        adapter: Arc<RmcpConnectorAdapter>,
    ) -> Result<Self, McpError> {
        let raw_specs = adapter.tools();
        let mut specs = Vec::with_capacity(raw_specs.len());
        let mut index = HashMap::with_capacity(raw_specs.len());

        for mut spec in raw_specs {
            let manifest_tool = manifest.find_tool(&spec.name);
            let classified = classify_tool_risk(manifest_tool, spec.read_only_hint, trust);
            spec.risk_class = classified.risk_class;
            spec.idempotent = classified.idempotent;
            spec.description = sanitize_tool_description(spec.description.inner());
            let validator = compile_schema_validator(&spec.name, &spec.input_schema)?;
            index.insert(
                spec.name.clone(),
                CompiledTool {
                    spec: spec.clone(),
                    validator,
                },
            );
            specs.push(spec);
        }

        let egress = ConnectorEgressGuard::from_manifest(&manifest);
        Ok(Self {
            manifest,
            trust,
            egress,
            rate_limiter: Arc::new(ConnectorRateLimiter::new(RateLimitConfig::default())),
            byo_oauth: None,
            api_key: None,
            api_key_header: None,
            tools: specs,
            tool_index: index,
            transport: CatalogTransport::Rmcp(adapter),
            max_output_bytes: DEFAULT_MAX_TOOL_OUTPUT_BYTES,
        })
    }

    /// Constructs an HTTP/JSON-RPC connector backed by a TLS 1.3 `reqwest::Client`
    /// with redirects disabled (`Policy::none()`) and strict [`ConnectorEgressGuard`] checks.
    pub fn from_http(
        manifest: ConnectorManifest,
        trust: ConnectorTrust,
        endpoint_override: Option<String>,
        egress_override: Option<ConnectorEgressGuard>,
    ) -> Result<Self, McpError> {
        let egress =
            egress_override.unwrap_or_else(|| ConnectorEgressGuard::from_manifest(&manifest));
        let endpoint = match endpoint_override {
            Some(ep) => ep,
            None => manifest.transport.endpoint.clone().ok_or_else(|| {
                McpError::InvalidManifest(format!(
                    "connector `{}` missing transport.endpoint",
                    manifest.connector.id
                ))
            })?,
        };
        check_url_syntax_and_host(&egress, &endpoint)?;
        let client = egress.build_tls13_client()?;

        let mut specs = Vec::with_capacity(manifest.tools().len());
        let mut index = HashMap::with_capacity(manifest.tools().len());
        for mt in manifest.tools() {
            let classified = classify_tool_risk(Some(mt), mt.read_only_hint, trust);
            let input_schema = mt
                .input_schema
                .clone()
                .unwrap_or_else(|| serde_json::json!({ "type": "object" }));
            let validator = compile_schema_validator(&mt.name, &input_schema)?;
            let spec = ToolSpec {
                name: mt.name.clone(),
                description: sanitize_tool_description(&mt.description),
                input_schema,
                risk_class: classified.risk_class,
                idempotent: classified.idempotent,
                read_only_hint: mt.read_only_hint,
            };
            index.insert(
                mt.name.clone(),
                CompiledTool {
                    spec: spec.clone(),
                    validator,
                },
            );
            specs.push(spec);
        }

        Ok(Self {
            manifest,
            trust,
            egress,
            rate_limiter: Arc::new(ConnectorRateLimiter::new(RateLimitConfig::default())),
            byo_oauth: None,
            api_key: None,
            api_key_header: None,
            tools: specs,
            tool_index: index,
            transport: CatalogTransport::HttpJsonRpc { endpoint, client },
            max_output_bytes: DEFAULT_MAX_TOOL_OUTPUT_BYTES,
        })
    }

    /// Overrides the [`ConnectorRateLimiter`] instance used by this adapter.
    #[must_use]
    pub fn with_rate_limiter(mut self, rate_limiter: Arc<ConnectorRateLimiter>) -> Self {
        self.rate_limiter = rate_limiter;
        self
    }

    /// Overrides the [`ConnectorEgressGuard`] (e.g. enabling loopback for local mock tests).
    #[must_use]
    pub fn with_egress_guard(mut self, egress: ConnectorEgressGuard) -> Self {
        self.egress = egress;
        self
    }

    /// Attaches a bring-your-own OAuth app configuration (`ByoOAuthConfig`) for self-host
    /// or local edition connectors where `manifest.auth.byo_oauth_supported == true`.
    pub fn with_byo_oauth(mut self, config: ByoOAuthConfig) -> Result<Self, McpError> {
        if !self.manifest.auth.byo_oauth_supported {
            return Err(McpError::OAuth(format!(
                "connector `{}` does not support BYO OAuth configuration",
                self.manifest.connector.id
            )));
        }
        if config.client_id.trim().is_empty() {
            return Err(McpError::OAuth(
                "byo_oauth client_id must be non-empty".into(),
            ));
        }
        orcinus_mcp::oauth::pkce::validate_redirect_uri(&config.redirect_uri)?;
        self.byo_oauth = Some(config);
        Ok(self)
    }

    /// Overrides the maximum serialized output byte cap.
    #[must_use]
    pub fn with_max_output_bytes(mut self, max_bytes: usize) -> Self {
        self.max_output_bytes = max_bytes;
        self
    }

    /// Attaches a Vault-opened API key or bot token (wrapped in [`SecretBytes`])
    /// for `AuthKind::ApiKey` / `AuthKind::Bearer` HTTP connectors.
    #[must_use]
    pub fn with_api_key(mut self, api_key: SecretBytes) -> Self {
        self.api_key = Some(api_key);
        self
    }

    /// Sets a custom HTTP header name for [`Self::with_api_key`] (defaults to `Authorization: Bearer`).
    #[must_use]
    pub fn with_api_key_header(mut self, header_name: &'static str) -> Self {
        self.api_key_header = Some(header_name);
        self
    }

    /// Returns the parsed [`ConnectorManifest`].
    #[must_use]
    pub fn manifest(&self) -> &ConnectorManifest {
        &self.manifest
    }

    /// Returns the install trust tier for this adapter.
    #[must_use]
    pub const fn trust(&self) -> ConnectorTrust {
        self.trust
    }

    /// Returns the active [`ConnectorEgressGuard`].
    #[must_use]
    pub const fn egress(&self) -> &ConnectorEgressGuard {
        &self.egress
    }

    /// Returns the shared [`ConnectorRateLimiter`].
    #[must_use]
    pub const fn rate_limiter(&self) -> &Arc<ConnectorRateLimiter> {
        &self.rate_limiter
    }

    /// Returns the configured [`ByoOAuthConfig`], if present.
    #[must_use]
    pub const fn byo_oauth(&self) -> Option<&ByoOAuthConfig> {
        self.byo_oauth.as_ref()
    }

    /// Synchronously validates `raw_url` syntax, scheme, and `[egress].domains` allowlist.
    pub fn check_egress_url(&self, raw_url: &str) -> Result<Url, McpError> {
        check_url_syntax_and_host(&self.egress, raw_url)
    }

    /// Validates `raw_url` against scheme, `[egress].domains`, DNS resolution, and SSRF IP deny rules.
    pub async fn validate_egress_url(&self, raw_url: &str) -> Result<Url, McpError> {
        let (url, _) = self.egress.validate_url(raw_url).await?;
        Ok(url)
    }

    async fn call_http(
        &self,
        ctx: &ConnectorContext,
        endpoint: &str,
        client: &reqwest::Client,
        entry: &CompiledTool,
        tool: &str,
        args: Value,
    ) -> Result<ConnectorOutput, McpError> {
        let base_trimmed = endpoint.trim_end_matches('/');
        let target_url = format!("{base_trimmed}/tools/{tool}");
        let (validated_url, _) = self.egress.validate_url(&target_url).await?;

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let credential = ctx.oauth_token.as_ref().or(self.api_key.as_ref());
        if let Some(secret) = credential {
            let raw_tok = Zeroizing::new(secret.expose_utf8()?.to_string());
            if let Some(hdr_name) = self.api_key_header {
                let name = HeaderName::from_bytes(hdr_name.as_bytes())
                    .map_err(|_| McpError::Transport("invalid api key header name".into()))?;
                let mut val = HeaderValue::from_str(raw_tok.as_str())
                    .map_err(|_| McpError::Transport("invalid credential header value".into()))?;
                val.set_sensitive(true);
                headers.insert(name, val);
            } else {
                let bearer = Zeroizing::new(format!("Bearer {}", raw_tok.as_str()));
                let mut val = HeaderValue::from_str(bearer.as_str())
                    .map_err(|_| McpError::Transport("invalid bearer header value".into()))?;
                val.set_sensitive(true);
                headers.insert(AUTHORIZATION, val);
            }
        } else if self.manifest.auth.kind != AuthKind::None {
            return Err(McpError::NeedsReauth(format!(
                "connector `{}` requires an active credential",
                self.manifest.connector.id
            )));
        }

        let payload = serde_json::json!({
            "tool": tool,
            "arguments": args,
        });

        let key = (
            ctx.org_id,
            self.manifest.connector.id.clone(),
            tool.to_string(),
        );
        let now = Utc::now();

        let mut resp = match client
            .post(validated_url)
            .headers(headers)
            .json(&payload)
            .send()
            .await
        {
            Ok(r) => r,
            Err(_) => {
                self.rate_limiter.record_failure(&key, now);
                return Err(McpError::Transport(format!(
                    "connector `{}` HTTP request failed",
                    self.manifest.connector.id
                )));
            }
        };

        let status = resp.status();
        if status.is_redirection() {
            let redirect_host = resp
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|loc| Url::parse(loc).ok())
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_else(|| "redirect".to_string());
            return Err(McpError::EgressDenied(format!(
                "redirect to `{redirect_host}` blocked by connector egress policy"
            )));
        }

        if status.as_u16() == 429 {
            let retry_hdr = resp
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok());
            return Err(self.rate_limiter.record_upstream_429(&key, retry_hdr, now));
        }

        if status.as_u16() == 401 {
            return Err(McpError::NeedsReauth(format!(
                "connector `{}` upstream returned 401 unauthorized",
                self.manifest.connector.id
            )));
        }

        if !status.is_success() {
            self.rate_limiter.record_failure(&key, now);
            return Err(McpError::Transport(format!(
                "connector `{}` upstream returned HTTP {}",
                self.manifest.connector.id,
                status.as_u16()
            )));
        }

        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| {
            self.rate_limiter.record_failure(&key, now);
            McpError::Transport(format!(
                "connector `{}` failed reading response body",
                self.manifest.connector.id
            ))
        })? {
            if body.len().saturating_add(chunk.len()) > MAX_HTTP_RESPONSE_BYTES {
                return Err(McpError::Transport(
                    "connector response exceeded maximum HTTP payload limit".into(),
                ));
            }
            body.extend_from_slice(&chunk);
        }

        let raw_json: Value = serde_json::from_slice(&body).map_err(|e| {
            self.rate_limiter.record_failure(&key, now);
            McpError::Transport(format!("invalid connector JSON response: {e}"))
        })?;
        let content = raw_json
            .get("content")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| raw_json.to_string());

        self.rate_limiter.record_success(&key);
        let (output, _) = ConnectorOutput::new_capped(
            content,
            raw_json,
            entry.spec.idempotent,
            self.max_output_bytes,
        );
        Ok(output)
    }
}

#[async_trait]
impl Connector for CatalogConnectorAdapter {
    fn id(&self) -> &str {
        &self.manifest.connector.id
    }

    fn tools(&self) -> Vec<ToolSpec> {
        self.tools.clone()
    }

    async fn call(
        &self,
        ctx: &ConnectorContext,
        tool: &str,
        args: Value,
    ) -> Result<ConnectorOutput, McpError> {
        let entry = self
            .tool_index
            .get(tool)
            .ok_or_else(|| McpError::ToolNotFound {
                tool: tool.to_string(),
            })?;

        if let Some(ref validator) = entry.validator
            && let Err(err) = validator.validate(&args)
        {
            return Err(McpError::SchemaValidation(format!(
                "tool `{tool}` arguments failed schema validation: {err}"
            )));
        }

        let key = (
            ctx.org_id,
            self.manifest.connector.id.clone(),
            tool.to_string(),
        );
        let now = Utc::now();
        self.rate_limiter.check(&key, now)?;

        match &self.transport {
            CatalogTransport::Rmcp(adapter) => match adapter.call(ctx, tool, args).await {
                Ok(out) => {
                    self.rate_limiter.record_success(&key);
                    let (capped, _) = ConnectorOutput::new_capped(
                        out.content,
                        out.raw_json,
                        entry.spec.idempotent,
                        self.max_output_bytes,
                    );
                    Ok(capped)
                }
                Err(McpError::Transport(msg)) if looks_like_rate_limit(&msg) => {
                    let retry_hdr = extract_retry_after_token(&msg);
                    Err(self
                        .rate_limiter
                        .record_upstream_429(&key, retry_hdr.as_deref(), now))
                }
                Err(err) => {
                    if matches!(err, McpError::Transport(_)) {
                        self.rate_limiter.record_failure(&key, now);
                    }
                    Err(err)
                }
            },
            CatalogTransport::HttpJsonRpc { endpoint, client } => {
                self.call_http(ctx, endpoint, client, entry, tool, args)
                    .await
            }
        }
    }

    async fn health(&self) -> Result<(), McpError> {
        match &self.transport {
            CatalogTransport::Rmcp(adapter) => adapter.health().await,
            CatalogTransport::HttpJsonRpc { endpoint, .. } => {
                self.check_egress_url(endpoint)?;
                Ok(())
            }
        }
    }
}

fn compile_schema_validator(
    tool_name: &str,
    schema: &Value,
) -> Result<Option<jsonschema::Validator>, McpError> {
    let Some(obj) = schema.as_object() else {
        return Ok(None);
    };
    if obj.is_empty() {
        return Ok(None);
    }
    let validator = jsonschema::validator_for(schema).map_err(|e| {
        McpError::SchemaValidation(format!("invalid input schema for tool `{tool_name}`: {e}"))
    })?;
    Ok(Some(validator))
}

fn check_url_syntax_and_host(
    egress: &ConnectorEgressGuard,
    raw_url: &str,
) -> Result<Url, McpError> {
    let parsed = Url::parse(raw_url)
        .map_err(|e| McpError::EgressDenied(format!("invalid url `{raw_url}`: {e}")))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| McpError::EgressDenied("url missing host".into()))?;
    let trimmed_host = host.trim_matches(|c| c == '[' || c == ']');
    let scheme = parsed.scheme();
    let is_loopback_host = trimmed_host.eq_ignore_ascii_case("localhost")
        || trimmed_host
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    let allowed_scheme = scheme == "https"
        || (scheme == "http"
            && is_loopback_host
            && egress
                .allowed_domains()
                .iter()
                .any(|d| d == trimmed_host || d.eq_ignore_ascii_case("localhost")));
    if !allowed_scheme {
        return Err(McpError::EgressDenied(format!(
            "scheme `{scheme}` is denied for `{trimmed_host}`"
        )));
    }
    egress.check_host(trimmed_host)?;
    Ok(parsed)
}

fn looks_like_rate_limit(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("429") || lower.contains("retry-after") || lower.contains("retry_after")
}

fn extract_retry_after_token(msg: &str) -> Option<String> {
    let lower = msg.to_ascii_lowercase();
    for needle in [
        "retry-after:",
        "retry-after=",
        "retry_after:",
        "retry_after=",
    ] {
        if let Some(pos) = lower.find(needle) {
            let rest = msg[pos + needle.len()..].trim_start();
            let token: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !token.is_empty() {
                return Some(token);
            }
        }
    }
    None
}
