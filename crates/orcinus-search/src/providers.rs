//! Concrete [`SearchProvider`] implementations for Spec 005 (`T015`, `FR-010`).

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, LOCATION};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::egress::{
    DnsResolver, EgressConfig, SystemDnsResolver, build_tls13_client, parse_retry_after_secs,
    validate_and_resolve_egress,
};
use crate::{SearchError, SearchProvider, SearchQuery, SearchResponse, SearchResult};

const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone)]
struct EndpointTransport {
    base_url: String,
    egress: EgressConfig,
    resolver: Arc<dyn DnsResolver>,
}

impl EndpointTransport {
    fn production(base_url: &'static str) -> Self {
        Self {
            base_url: base_url.to_string(),
            egress: EgressConfig::default(),
            resolver: Arc::new(SystemDnsResolver),
        }
    }

    fn custom(
        base_url: impl Into<String>,
        egress: EgressConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            egress,
            resolver,
        }
    }

    async fn execute_json<T: DeserializeOwned>(
        &self,
        path: &str,
        allowed_domains: &[&str],
        method: RequestMethod<'_>,
        auth: AuthHeader<'_>,
    ) -> Result<T, SearchError> {
        let base_trimmed = self.base_url.trim_end_matches('/');
        let raw_url = format!("{base_trimmed}{path}");
        let mut url = Url::parse(&raw_url).map_err(|_| SearchError::EgressDenied {
            domain: self.base_url.clone(),
        })?;

        if let RequestMethod::Get { query_params } = &method {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in *query_params {
                pairs.append_pair(k, v);
            }
        }

        let pinned = validate_and_resolve_egress(
            &url,
            allowed_domains,
            &self.egress,
            self.resolver.as_ref(),
        )
        .await?;

        let client = build_tls13_client(pinned.as_ref().map(|(d, a)| (d.as_str(), *a)))?;

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        match auth {
            AuthHeader::None => {}
            AuthHeader::Bearer(secret) => {
                let mut val = HeaderValue::from_str(&format!("Bearer {}", secret.expose_secret()))
                    .map_err(|_| SearchError::Transport("invalid bearer header".into()))?;
                val.set_sensitive(true);
                headers.insert(AUTHORIZATION, val);
            }
            AuthHeader::Header { name, value } => {
                let header_name = HeaderName::from_bytes(name.as_bytes())
                    .map_err(|_| SearchError::Transport("invalid auth header name".into()))?;
                let mut val = HeaderValue::from_str(value.expose_secret())
                    .map_err(|_| SearchError::Transport("invalid auth header value".into()))?;
                val.set_sensitive(true);
                headers.insert(header_name, val);
            }
        }

        let request = match method {
            RequestMethod::Get { .. } => client.get(url).headers(headers),
            RequestMethod::PostJson { body } => client.post(url).headers(headers).json(body),
        };

        let mut resp = request
            .send()
            .await
            .map_err(|e| SearchError::Transport(sanitize_reqwest_error(e)))?;

        let status = resp.status();
        if status.as_u16() == 429 {
            return Err(SearchError::RateLimited {
                retry_after_secs: parse_retry_after_secs(resp.headers()),
            });
        }
        if status.is_redirection() {
            let redirect_domain = resp
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|loc| Url::parse(loc).ok())
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_else(|| "redirect".to_string());
            return Err(SearchError::EgressDenied {
                domain: redirect_domain,
            });
        }
        if !status.is_success() {
            return Err(SearchError::UpstreamStatus {
                status: status.as_u16(),
            });
        }

        if resp
            .content_length()
            .is_some_and(|len| len > MAX_RESPONSE_BYTES as u64)
        {
            return Err(SearchError::Parse(
                "upstream search response exceeds size limit".into(),
            ));
        }

        let mut body = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| SearchError::Transport(sanitize_reqwest_error(e)))?
        {
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err(SearchError::Parse(
                    "upstream search response exceeds size limit".into(),
                ));
            }
            body.extend_from_slice(&chunk);
        }

        serde_json::from_slice(&body)
            .map_err(|e| SearchError::Parse(format!("invalid JSON payload: {e}")))
    }
}

enum RequestMethod<'a> {
    Get {
        query_params: &'a [(&'a str, String)],
    },
    PostJson {
        body: &'a serde_json::Value,
    },
}

enum AuthHeader<'a> {
    None,
    Bearer(&'a SecretString),
    Header {
        name: &'static str,
        value: &'a SecretString,
    },
}

fn sanitize_reqwest_error(err: reqwest::Error) -> String {
    if err.is_timeout() {
        "request timed out".into()
    } else if err.is_connect() {
        "connection failed".into()
    } else {
        err.without_url().to_string()
    }
}

// ---------------------------------------------------------------------------
// 1. DuckDuckGo (default, no API key required)
// ---------------------------------------------------------------------------

/// Default search provider backed by DuckDuckGo (`api.duckduckgo.com`, `html.duckduckgo.com`).
#[derive(Clone)]
pub struct DuckDuckGoProvider {
    transport: EndpointTransport,
}

impl Default for DuckDuckGoProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for DuckDuckGoProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DuckDuckGoProvider")
            .field("base_url", &self.transport.base_url)
            .finish()
    }
}

impl DuckDuckGoProvider {
    pub const ID: &'static str = "duckduckgo";
    pub const ALLOWED_DOMAINS: &'static [&'static str] =
        &["api.duckduckgo.com", "html.duckduckgo.com"];
    const DEFAULT_BASE_URL: &'static str = "https://api.duckduckgo.com";

    #[must_use]
    pub fn new() -> Self {
        Self {
            transport: EndpointTransport::production(Self::DEFAULT_BASE_URL),
        }
    }

    #[must_use]
    pub fn with_endpoint(base_url: impl Into<String>, egress: EgressConfig) -> Self {
        Self::with_endpoint_and_resolver(base_url, egress, Arc::new(SystemDnsResolver))
    }

    #[must_use]
    pub fn with_endpoint_and_resolver(
        base_url: impl Into<String>,
        egress: EgressConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Self {
        Self {
            transport: EndpointTransport::custom(base_url, egress, resolver),
        }
    }
}

#[derive(Deserialize)]
struct DdgResponse {
    #[serde(rename = "Heading", default)]
    heading: String,
    #[serde(rename = "AbstractText", default)]
    abstract_text: String,
    #[serde(rename = "AbstractURL", default)]
    abstract_url: String,
    #[serde(rename = "Results", default)]
    results: Vec<DdgTopic>,
    #[serde(rename = "RelatedTopics", default)]
    related_topics: Vec<DdgTopicOrGroup>,
}

#[derive(Deserialize)]
struct DdgTopic {
    #[serde(rename = "Text", default)]
    text: String,
    #[serde(rename = "FirstURL", default)]
    first_url: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DdgTopicOrGroup {
    Group {
        #[serde(rename = "Topics", default)]
        topics: Vec<DdgTopic>,
    },
    Topic(DdgTopic),
}

fn ddg_topic_to_result(topic: DdgTopic) -> Option<SearchResult> {
    if topic.first_url.trim().is_empty() || topic.text.trim().is_empty() {
        return None;
    }
    let (title, snippet) = match topic.text.split_once(" - ") {
        Some((t, s)) => (t, s),
        None => (topic.text.as_str(), topic.text.as_str()),
    };
    Some(SearchResult::new(
        title,
        &topic.first_url,
        snippet,
        DuckDuckGoProvider::ID,
    ))
}

#[async_trait]
impl SearchProvider for DuckDuckGoProvider {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn allowed_domains(&self) -> &'static [&'static str] {
        Self::ALLOWED_DOMAINS
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let max_results = query.validate()?;
        let mut params = vec![
            ("q", query.query.trim().to_string()),
            ("format", "json".to_string()),
            ("no_html", "1".to_string()),
            ("skip_disambig", "1".to_string()),
            (
                "kp",
                if query.safe_search { "1" } else { "-1" }.to_string(),
            ),
        ];
        if let Some(region) = &query.region {
            params.push(("kl", region.trim().to_string()));
        }

        let payload: DdgResponse = self
            .transport
            .execute_json(
                "/",
                Self::ALLOWED_DOMAINS,
                RequestMethod::Get {
                    query_params: &params,
                },
                AuthHeader::None,
            )
            .await?;

        let mut results = Vec::new();
        if !payload.abstract_url.trim().is_empty() && !payload.abstract_text.trim().is_empty() {
            let title = if payload.heading.trim().is_empty() {
                payload.abstract_text.as_str()
            } else {
                payload.heading.as_str()
            };
            results.push(SearchResult::new(
                title,
                &payload.abstract_url,
                &payload.abstract_text,
                Self::ID,
            ));
        }

        for topic in payload.results {
            if results.len() >= max_results {
                break;
            }
            if let Some(item) = ddg_topic_to_result(topic) {
                results.push(item);
            }
        }

        for entry in payload.related_topics {
            if results.len() >= max_results {
                break;
            }
            match entry {
                DdgTopicOrGroup::Topic(topic) => {
                    if let Some(item) = ddg_topic_to_result(topic) {
                        results.push(item);
                    }
                }
                DdgTopicOrGroup::Group { topics } => {
                    for topic in topics {
                        if results.len() >= max_results {
                            break;
                        }
                        if let Some(item) = ddg_topic_to_result(topic) {
                            results.push(item);
                        }
                    }
                }
            }
        }

        Ok(SearchResponse::new(Self::ID, results))
    }
}

// ---------------------------------------------------------------------------
// 2. Tavily (`api.tavily.com`, Bearer SecretString)
// ---------------------------------------------------------------------------

/// Tavily Search API provider (`api.tavily.com`).
#[derive(Clone)]
pub struct TavilyProvider {
    api_key: SecretString,
    transport: EndpointTransport,
}

impl fmt::Debug for TavilyProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TavilyProvider")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.transport.base_url)
            .finish()
    }
}

impl TavilyProvider {
    pub const ID: &'static str = "tavily";
    pub const ALLOWED_DOMAINS: &'static [&'static str] = &["api.tavily.com"];
    const DEFAULT_BASE_URL: &'static str = "https://api.tavily.com";

    #[must_use]
    pub fn new(api_key: SecretString) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::production(Self::DEFAULT_BASE_URL),
        }
    }

    #[must_use]
    pub fn with_endpoint(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
    ) -> Self {
        Self::with_endpoint_and_resolver(api_key, base_url, egress, Arc::new(SystemDnsResolver))
    }

    #[must_use]
    pub fn with_endpoint_and_resolver(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::custom(base_url, egress, resolver),
        }
    }
}

#[derive(Deserialize)]
struct TavilyResponse {
    #[serde(default)]
    results: Vec<TavilyHit>,
}

#[derive(Deserialize)]
struct TavilyHit {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    snippet: String,
}

#[async_trait]
impl SearchProvider for TavilyProvider {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn allowed_domains(&self) -> &'static [&'static str] {
        Self::ALLOWED_DOMAINS
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let max_results = query.validate()?;
        let body = serde_json::json!({
            "query": query.query.trim(),
            "max_results": max_results,
            "search_depth": "basic"
        });

        let payload: TavilyResponse = self
            .transport
            .execute_json(
                "/search",
                Self::ALLOWED_DOMAINS,
                RequestMethod::PostJson { body: &body },
                AuthHeader::Bearer(&self.api_key),
            )
            .await?;

        let results = payload
            .results
            .into_iter()
            .take(max_results)
            .map(|hit| {
                let snippet = if hit.content.is_empty() {
                    hit.snippet
                } else {
                    hit.content
                };
                SearchResult::new(&hit.title, &hit.url, &snippet, Self::ID)
            })
            .collect();

        Ok(SearchResponse::new(Self::ID, results))
    }
}

// ---------------------------------------------------------------------------
// 3. Brave Search (`api.search.brave.com`, `X-Subscription-Token`)
// ---------------------------------------------------------------------------

/// Brave Web Search API provider (`api.search.brave.com`).
#[derive(Clone)]
pub struct BraveProvider {
    api_key: SecretString,
    transport: EndpointTransport,
}

impl fmt::Debug for BraveProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BraveProvider")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.transport.base_url)
            .finish()
    }
}

impl BraveProvider {
    pub const ID: &'static str = "brave";
    pub const ALLOWED_DOMAINS: &'static [&'static str] = &["api.search.brave.com"];
    const DEFAULT_BASE_URL: &'static str = "https://api.search.brave.com";

    #[must_use]
    pub fn new(api_key: SecretString) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::production(Self::DEFAULT_BASE_URL),
        }
    }

    #[must_use]
    pub fn with_endpoint(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
    ) -> Self {
        Self::with_endpoint_and_resolver(api_key, base_url, egress, Arc::new(SystemDnsResolver))
    }

    #[must_use]
    pub fn with_endpoint_and_resolver(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::custom(base_url, egress, resolver),
        }
    }
}

#[derive(Deserialize)]
struct BraveResponse {
    #[serde(default)]
    web: Option<BraveWebResults>,
}

#[derive(Deserialize)]
struct BraveWebResults {
    #[serde(default)]
    results: Vec<BraveHit>,
}

#[derive(Deserialize)]
struct BraveHit {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    description: String,
}

#[async_trait]
impl SearchProvider for BraveProvider {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn allowed_domains(&self) -> &'static [&'static str] {
        Self::ALLOWED_DOMAINS
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let max_results = query.validate()?;
        let mut params = vec![
            ("q", query.query.trim().to_string()),
            ("count", max_results.min(20).to_string()),
            (
                "safesearch",
                if query.safe_search { "strict" } else { "off" }.to_string(),
            ),
        ];
        if let Some(region) = &query.region {
            params.push(("country", region.trim().to_string()));
        }

        let payload: BraveResponse = self
            .transport
            .execute_json(
                "/res/v1/web/search",
                Self::ALLOWED_DOMAINS,
                RequestMethod::Get {
                    query_params: &params,
                },
                AuthHeader::Header {
                    name: "X-Subscription-Token",
                    value: &self.api_key,
                },
            )
            .await?;

        let results = payload
            .web
            .map(|w| w.results)
            .unwrap_or_default()
            .into_iter()
            .take(max_results)
            .map(|hit| SearchResult::new(&hit.title, &hit.url, &hit.description, Self::ID))
            .collect();

        Ok(SearchResponse::new(Self::ID, results))
    }
}

// ---------------------------------------------------------------------------
// 4. Exa (`api.exa.ai`, `x-api-key`)
// ---------------------------------------------------------------------------

/// Exa neural search provider (`api.exa.ai`).
#[derive(Clone)]
pub struct ExaProvider {
    api_key: SecretString,
    transport: EndpointTransport,
}

impl fmt::Debug for ExaProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExaProvider")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.transport.base_url)
            .finish()
    }
}

impl ExaProvider {
    pub const ID: &'static str = "exa";
    pub const ALLOWED_DOMAINS: &'static [&'static str] = &["api.exa.ai"];
    const DEFAULT_BASE_URL: &'static str = "https://api.exa.ai";

    #[must_use]
    pub fn new(api_key: SecretString) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::production(Self::DEFAULT_BASE_URL),
        }
    }

    #[must_use]
    pub fn with_endpoint(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
    ) -> Self {
        Self::with_endpoint_and_resolver(api_key, base_url, egress, Arc::new(SystemDnsResolver))
    }

    #[must_use]
    pub fn with_endpoint_and_resolver(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::custom(base_url, egress, resolver),
        }
    }
}

#[derive(Deserialize)]
struct ExaResponse {
    #[serde(default)]
    results: Vec<ExaHit>,
}

#[derive(Deserialize)]
struct ExaHit {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    highlights: Vec<String>,
}

#[async_trait]
impl SearchProvider for ExaProvider {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn allowed_domains(&self) -> &'static [&'static str] {
        Self::ALLOWED_DOMAINS
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let max_results = query.validate()?;
        let body = serde_json::json!({
            "query": query.query.trim(),
            "numResults": max_results,
            "contents": { "text": true }
        });

        let payload: ExaResponse = self
            .transport
            .execute_json(
                "/search",
                Self::ALLOWED_DOMAINS,
                RequestMethod::PostJson { body: &body },
                AuthHeader::Header {
                    name: "x-api-key",
                    value: &self.api_key,
                },
            )
            .await?;

        let results = payload
            .results
            .into_iter()
            .take(max_results)
            .map(|hit| {
                let snippet = if hit.text.is_empty() {
                    hit.highlights.join(" ")
                } else {
                    hit.text
                };
                SearchResult::new(&hit.title, &hit.url, &snippet, Self::ID)
            })
            .collect();

        Ok(SearchResponse::new(Self::ID, results))
    }
}

// ---------------------------------------------------------------------------
// 5. Firecrawl (`api.firecrawl.dev`, Bearer)
// ---------------------------------------------------------------------------

/// Firecrawl search provider (`api.firecrawl.dev`).
#[derive(Clone)]
pub struct FirecrawlProvider {
    api_key: SecretString,
    transport: EndpointTransport,
}

impl fmt::Debug for FirecrawlProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FirecrawlProvider")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.transport.base_url)
            .finish()
    }
}

impl FirecrawlProvider {
    pub const ID: &'static str = "firecrawl";
    pub const ALLOWED_DOMAINS: &'static [&'static str] = &["api.firecrawl.dev"];
    const DEFAULT_BASE_URL: &'static str = "https://api.firecrawl.dev";

    #[must_use]
    pub fn new(api_key: SecretString) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::production(Self::DEFAULT_BASE_URL),
        }
    }

    #[must_use]
    pub fn with_endpoint(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
    ) -> Self {
        Self::with_endpoint_and_resolver(api_key, base_url, egress, Arc::new(SystemDnsResolver))
    }

    #[must_use]
    pub fn with_endpoint_and_resolver(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::custom(base_url, egress, resolver),
        }
    }
}

#[derive(Deserialize)]
struct FirecrawlResponse {
    #[serde(default)]
    data: Vec<FirecrawlHit>,
}

#[derive(Deserialize)]
struct FirecrawlHit {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    markdown: String,
}

#[async_trait]
impl SearchProvider for FirecrawlProvider {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn allowed_domains(&self) -> &'static [&'static str] {
        Self::ALLOWED_DOMAINS
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let max_results = query.validate()?;
        let mut body = serde_json::json!({
            "query": query.query.trim(),
            "limit": max_results,
        });
        if let Some(region) = &query.region {
            body["country"] = serde_json::Value::String(region.trim().to_string());
        }

        let payload: FirecrawlResponse = self
            .transport
            .execute_json(
                "/v1/search",
                Self::ALLOWED_DOMAINS,
                RequestMethod::PostJson { body: &body },
                AuthHeader::Bearer(&self.api_key),
            )
            .await?;

        let results = payload
            .data
            .into_iter()
            .take(max_results)
            .map(|hit| {
                let snippet = if hit.description.is_empty() {
                    hit.markdown
                } else {
                    hit.description
                };
                SearchResult::new(&hit.title, &hit.url, &snippet, Self::ID)
            })
            .collect();

        Ok(SearchResponse::new(Self::ID, results))
    }
}

// ---------------------------------------------------------------------------
// 6. You.com (`api.ydc-index.io`, `X-API-Key`)
// ---------------------------------------------------------------------------

/// You.com search API provider (`api.ydc-index.io`).
#[derive(Clone)]
pub struct YouComProvider {
    api_key: SecretString,
    transport: EndpointTransport,
}

impl fmt::Debug for YouComProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("YouComProvider")
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.transport.base_url)
            .finish()
    }
}

impl YouComProvider {
    pub const ID: &'static str = "youcom";
    pub const ALLOWED_DOMAINS: &'static [&'static str] = &["api.ydc-index.io"];
    const DEFAULT_BASE_URL: &'static str = "https://api.ydc-index.io";

    #[must_use]
    pub fn new(api_key: SecretString) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::production(Self::DEFAULT_BASE_URL),
        }
    }

    #[must_use]
    pub fn with_endpoint(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
    ) -> Self {
        Self::with_endpoint_and_resolver(api_key, base_url, egress, Arc::new(SystemDnsResolver))
    }

    #[must_use]
    pub fn with_endpoint_and_resolver(
        api_key: SecretString,
        base_url: impl Into<String>,
        egress: EgressConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Self {
        Self {
            api_key,
            transport: EndpointTransport::custom(base_url, egress, resolver),
        }
    }
}

#[derive(Deserialize)]
struct YouComResponse {
    #[serde(default)]
    hits: Vec<YouComHit>,
}

#[derive(Deserialize)]
struct YouComHit {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    snippets: Vec<String>,
}

#[async_trait]
impl SearchProvider for YouComProvider {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn allowed_domains(&self) -> &'static [&'static str] {
        Self::ALLOWED_DOMAINS
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let max_results = query.validate()?;
        let mut params = vec![
            ("query", query.query.trim().to_string()),
            ("count", max_results.to_string()),
        ];
        if let Some(region) = &query.region {
            params.push(("country", region.trim().to_string()));
        }

        let payload: YouComResponse = self
            .transport
            .execute_json(
                "/search",
                Self::ALLOWED_DOMAINS,
                RequestMethod::Get {
                    query_params: &params,
                },
                AuthHeader::Header {
                    name: "X-API-Key",
                    value: &self.api_key,
                },
            )
            .await?;

        let results = payload
            .hits
            .into_iter()
            .take(max_results)
            .map(|hit| {
                let snippet = if hit.snippets.is_empty() {
                    hit.description
                } else {
                    hit.snippets.join(" ")
                };
                SearchResult::new(&hit.title, &hit.url, &snippet, Self::ID)
            })
            .collect();

        Ok(SearchResponse::new(Self::ID, results))
    }
}
