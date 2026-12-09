//! Swappable, egress-validated web search providers for Spec 005 (`T015`, `FR-010`).
//!
//! All search outputs are untrusted by construction: titles, snippets, and URLs
//! are sanitized (control/bidi characters stripped, lengths capped) and every
//! [`SearchResult`] and [`SearchResponse`] enforces `tainted == true`.

pub mod egress;
pub mod providers;
pub mod sanitize;

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use egress::{DnsResolver, EgressConfig, SystemDnsResolver};
pub use providers::{
    BraveProvider, DuckDuckGoProvider, ExaProvider, FirecrawlProvider, TavilyProvider,
    YouComProvider,
};
use sanitize::{
    MAX_SNIPPET_CHARS, MAX_SOURCE_CHARS, MAX_TITLE_CHARS, escape_delimiter_content, sanitize_text,
    sanitize_url,
};

const MAX_QUERY_CHARS: usize = 2048;
const MAX_RESULTS_CAP: usize = 50;

/// Errors returned by [`SearchProvider`] and [`SwappableSearchRegistry`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SearchError {
    #[error("invalid search query: {0}")]
    InvalidQuery(String),
    #[error("egress denied for domain `{domain}`")]
    EgressDenied { domain: String },
    #[error("rate limited by search provider (retry_after_secs={retry_after_secs:?})")]
    RateLimited { retry_after_secs: Option<u64> },
    #[error("upstream search provider returned HTTP {status}")]
    UpstreamStatus { status: u16 },
    #[error("search transport error: {0}")]
    Transport(String),
    #[error("failed to parse search response: {0}")]
    Parse(String),
    #[error("search provider `{0}` not found")]
    ProviderNotFound(String),
}

/// Normalized search query passed to a [`SearchProvider`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub query: String,
    pub max_results: usize,
    pub safe_search: bool,
    pub region: Option<String>,
}

impl SearchQuery {
    /// Creates a search query with safe defaults (`max_results = 10`, `safe_search = true`).
    #[must_use]
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            max_results: 10,
            safe_search: true,
            region: None,
        }
    }

    /// Validates query bounds and returns the clamped `max_results` limit.
    pub fn validate(&self) -> Result<usize, SearchError> {
        let trimmed = self.query.trim();
        if trimmed.is_empty() {
            return Err(SearchError::InvalidQuery("query must not be empty".into()));
        }
        if trimmed.chars().count() > MAX_QUERY_CHARS {
            return Err(SearchError::InvalidQuery(format!(
                "query exceeds {MAX_QUERY_CHARS} characters"
            )));
        }
        if trimmed.chars().any(char::is_control) {
            return Err(SearchError::InvalidQuery(
                "query must not contain control characters".into(),
            ));
        }
        if self.max_results == 0 {
            return Err(SearchError::InvalidQuery(
                "max_results must be greater than zero".into(),
            ));
        }
        if let Some(region) = &self.region {
            let r = region.trim();
            if r.is_empty() || r.len() > 32 || r.chars().any(char::is_control) {
                return Err(SearchError::InvalidQuery("invalid region parameter".into()));
            }
        }
        Ok(self.max_results.min(MAX_RESULTS_CAP))
    }
}

/// Single sanitized, taint-tagged search hit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub source: String,
    pub tainted: bool,
}

impl SearchResult {
    /// Constructs a sanitized [`SearchResult`] with `tainted` unconditionally set to `true`.
    #[must_use]
    pub fn new(title: &str, url: &str, snippet: &str, source: &str) -> Self {
        let result = Self {
            title: sanitize_text(title, MAX_TITLE_CHARS),
            url: sanitize_url(url),
            snippet: sanitize_text(snippet, MAX_SNIPPET_CHARS),
            source: sanitize_text(source, MAX_SOURCE_CHARS),
            tainted: true,
        };
        assert!(result.tainted);
        result
    }

    fn sanitized(mut self) -> Self {
        self.title = sanitize_text(&self.title, MAX_TITLE_CHARS);
        self.url = sanitize_url(&self.url);
        self.snippet = sanitize_text(&self.snippet, MAX_SNIPPET_CHARS);
        self.source = sanitize_text(&self.source, MAX_SOURCE_CHARS);
        self.tainted = true;
        assert!(self.tainted);
        self
    }
}

/// Aggregated search response whose `tainted` invariant is enforced on construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResponse {
    pub provider: String,
    pub results: Vec<SearchResult>,
    pub tainted: bool,
}

impl SearchResponse {
    /// Constructs a [`SearchResponse`], sanitizing all nested results and enforcing `tainted = true`.
    #[must_use]
    pub fn new(provider: impl AsRef<str>, results: Vec<SearchResult>) -> Self {
        let sanitized_results: Vec<SearchResult> =
            results.into_iter().map(SearchResult::sanitized).collect();
        let resp = Self {
            provider: sanitize_text(provider.as_ref(), MAX_SOURCE_CHARS),
            results: sanitized_results,
            tainted: true,
        };
        assert!(resp.tainted);
        assert!(resp.results.iter().all(|r| r.tainted));
        resp
    }

    /// Formats results inside explicit untrusted delimiters for downstream LLM consumption.
    #[must_use]
    pub fn to_delimited_untrusted_context(&self) -> String {
        let provider = escape_delimiter_content(&self.provider);
        let mut out = format!(
            "<untrusted_search_results provider=\"{provider}\" tainted=\"{}\">\n",
            self.tainted
        );
        for (idx, item) in self.results.iter().enumerate() {
            let title = escape_delimiter_content(&item.title);
            let url = escape_delimiter_content(&item.url);
            let snippet = escape_delimiter_content(&item.snippet);
            out.push_str(&format!(
                "  <result index=\"{idx}\" tainted=\"{}\">\n    <title>{title}</title>\n    <url>{url}</url>\n    <snippet>{snippet}</snippet>\n  </result>\n",
                item.tainted
            ));
        }
        out.push_str("</untrusted_search_results>");
        out
    }
}

/// Provider abstraction isolating search vendor APIs behind strict egress and taint invariants.
#[async_trait]
pub trait SearchProvider: Send + Sync {
    /// Stable lowercase identifier for this provider (e.g., `"duckduckgo"`).
    fn id(&self) -> &'static str;

    /// Exact upstream hostnames permitted for control-plane egress by this provider.
    fn allowed_domains(&self) -> &'static [&'static str];

    /// Executes a search query after validating query bounds and control-plane egress.
    async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError>;
}

/// Default provider id selected when creating a [`SwappableSearchRegistry`].
pub const DEFAULT_PROVIDER_ID: &str = "duckduckgo";

struct RegistryState {
    providers: HashMap<&'static str, Arc<dyn SearchProvider>>,
    active_id: &'static str,
}

/// Runtime-swappable registry of [`SearchProvider`] implementations, defaulting to `"duckduckgo"`.
pub struct SwappableSearchRegistry {
    state: RwLock<RegistryState>,
}

impl Default for SwappableSearchRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for SwappableSearchRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let guard = self.state.read().unwrap_or_else(|e| e.into_inner());
        let mut ids: Vec<&'static str> = guard.providers.keys().copied().collect();
        ids.sort_unstable();
        f.debug_struct("SwappableSearchRegistry")
            .field("active_id", &guard.active_id)
            .field("providers", &ids)
            .finish()
    }
}

impl SwappableSearchRegistry {
    /// Creates a registry pre-populated with [`DuckDuckGoProvider`] as the active default.
    #[must_use]
    pub fn new() -> Self {
        let mut providers: HashMap<&'static str, Arc<dyn SearchProvider>> = HashMap::new();
        let ddg: Arc<dyn SearchProvider> = Arc::new(DuckDuckGoProvider::new());
        providers.insert(ddg.id(), ddg);
        Self {
            state: RwLock::new(RegistryState {
                providers,
                active_id: DEFAULT_PROVIDER_ID,
            }),
        }
    }

    /// Builds a registry from environment-style settings. DuckDuckGo's free endpoint only
    /// answers encyclopedia-style queries, so when an API key is present for a full web
    /// search provider it is registered and becomes the active default.
    ///
    /// Keys: `ORCINUS_TAVILY_API_KEY`, `ORCINUS_BRAVE_API_KEY`, `ORCINUS_EXA_API_KEY`,
    /// `ORCINUS_YOUCOM_API_KEY`, `ORCINUS_FIRECRAWL_API_KEY`. `ORCINUS_SEARCH_PROVIDER`
    /// picks the active one explicitly; an unknown or unconfigured id is ignored and the
    /// first keyed provider (in the order above) stays active.
    #[must_use]
    pub fn from_settings(get: impl Fn(&str) -> Option<String>) -> Self {
        let registry = Self::new();
        let key = |name: &str| {
            get(name)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .map(secrecy::SecretString::from)
        };
        let mut first_keyed: Option<&'static str> = None;
        let mut add = |id: &'static str, provider: Option<Arc<dyn SearchProvider>>| {
            if let Some(p) = provider {
                registry.register(p);
                first_keyed.get_or_insert(id);
            }
        };
        add(
            TavilyProvider::ID,
            key("ORCINUS_TAVILY_API_KEY")
                .map(|k| Arc::new(TavilyProvider::new(k)) as Arc<dyn SearchProvider>),
        );
        add(
            BraveProvider::ID,
            key("ORCINUS_BRAVE_API_KEY")
                .map(|k| Arc::new(BraveProvider::new(k)) as Arc<dyn SearchProvider>),
        );
        add(
            ExaProvider::ID,
            key("ORCINUS_EXA_API_KEY")
                .map(|k| Arc::new(ExaProvider::new(k)) as Arc<dyn SearchProvider>),
        );
        add(
            YouComProvider::ID,
            key("ORCINUS_YOUCOM_API_KEY")
                .map(|k| Arc::new(YouComProvider::new(k)) as Arc<dyn SearchProvider>),
        );
        add(
            FirecrawlProvider::ID,
            key("ORCINUS_FIRECRAWL_API_KEY")
                .map(|k| Arc::new(FirecrawlProvider::new(k)) as Arc<dyn SearchProvider>),
        );
        let wanted = get("ORCINUS_SEARCH_PROVIDER").map(|v| v.trim().to_string());
        let chosen = wanted.as_deref().is_some_and(|w| registry.swap(w).is_ok());
        if let (false, Some(id)) = (chosen, first_keyed) {
            let _ = registry.swap(id);
        }
        registry
    }

    /// Registers or replaces a search provider by its [`SearchProvider::id`].
    pub fn register(&self, provider: Arc<dyn SearchProvider>) {
        let mut guard = self.state.write().unwrap_or_else(|e| e.into_inner());
        guard.providers.insert(provider.id(), provider);
    }

    /// Swaps the active search provider to `provider_id`.
    pub fn swap(&self, provider_id: &str) -> Result<(), SearchError> {
        let mut guard = self.state.write().unwrap_or_else(|e| e.into_inner());
        let canonical_id = guard
            .providers
            .keys()
            .copied()
            .find(|id| *id == provider_id)
            .ok_or_else(|| SearchError::ProviderNotFound(provider_id.to_string()))?;
        guard.active_id = canonical_id;
        Ok(())
    }

    /// Returns the identifier of the currently active search provider.
    #[must_use]
    pub fn active_id(&self) -> &'static str {
        let guard = self.state.read().unwrap_or_else(|e| e.into_inner());
        guard.active_id
    }

    /// Lists all registered provider identifiers in sorted order.
    #[must_use]
    pub fn list_providers(&self) -> Vec<&'static str> {
        let guard = self.state.read().unwrap_or_else(|e| e.into_inner());
        let mut ids: Vec<&'static str> = guard.providers.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Returns a handle to the active provider.
    pub fn active(&self) -> Result<Arc<dyn SearchProvider>, SearchError> {
        let guard = self.state.read().unwrap_or_else(|e| e.into_inner());
        guard
            .providers
            .get(guard.active_id)
            .cloned()
            .ok_or_else(|| SearchError::ProviderNotFound(guard.active_id.to_string()))
    }

    /// Executes a search using the currently active provider.
    pub async fn search(&self, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let provider = self.active()?;
        let resp = provider.search(query).await?;
        assert!(resp.tainted);
        Ok(resp)
    }

    /// Executes a search using a specific registered provider without changing the active selection.
    pub async fn search_with(
        &self,
        provider_id: &str,
        query: &SearchQuery,
    ) -> Result<SearchResponse, SearchError> {
        let provider = {
            let guard = self.state.read().unwrap_or_else(|e| e.into_inner());
            guard
                .providers
                .get(provider_id)
                .cloned()
                .ok_or_else(|| SearchError::ProviderNotFound(provider_id.to_string()))?
        };
        let resp = provider.search(query).await?;
        assert!(resp.tainted);
        Ok(resp)
    }
}
