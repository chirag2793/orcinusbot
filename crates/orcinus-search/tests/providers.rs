use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::Query;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use orcinus_search::{
    BraveProvider, DnsResolver, DuckDuckGoProvider, EgressConfig, ExaProvider, FirecrawlProvider,
    SearchError, SearchProvider, SearchQuery, SearchResponse, SearchResult,
    SwappableSearchRegistry, TavilyProvider, YouComProvider,
};
use secrecy::SecretString;
use serde_json::json;
use tokio::net::TcpListener;

async fn spawn_mock_server() -> String {
    let app = Router::new()
        .route("/ddg/", get(mock_ddg))
        .route("/tavily/search", post(mock_tavily))
        .route("/brave/res/v1/web/search", get(mock_brave))
        .route("/exa/search", post(mock_exa))
        .route("/firecrawl/v1/search", post(mock_firecrawl))
        .route("/youcom/search", get(mock_youcom))
        .route("/rate_limit_with_header/search", post(mock_429_with_header))
        .route("/rate_limit_no_header/search", post(mock_429_no_header))
        .route("/redirect_ssrf/search", post(mock_redirect_ssrf))
        .route("/unauthorized/search", post(mock_unauthorized))
        .route("/dirty/search", post(mock_dirty_payload));

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    format!("http://{addr}")
}

async fn mock_ddg(Query(params): Query<HashMap<String, String>>) -> impl IntoResponse {
    assert_eq!(params.get("format").map(String::as_str), Some("json"));
    Json(json!({
        "Heading": "Orcinus Rust",
        "AbstractText": "Safe sandboxed assistant runtime.",
        "AbstractURL": "https://example.org/orcinus",
        "RelatedTopics": [
            {
                "Text": "MCP Spec - Model Context Protocol connector framework",
                "FirstURL": "https://example.org/mcp"
            }
        ]
    }))
}

async fn mock_tavily(headers: HeaderMap) -> impl IntoResponse {
    assert_eq!(
        headers.get("authorization").and_then(|v| v.to_str().ok()),
        Some("Bearer canary-tavily-secret-111")
    );
    Json(json!({
        "results": [
            {
                "title": "Tavily Hit",
                "url": "https://example.org/tavily",
                "content": "Tavily verified result snippet."
            }
        ]
    }))
}

async fn mock_brave(headers: HeaderMap) -> impl IntoResponse {
    assert_eq!(
        headers
            .get("x-subscription-token")
            .and_then(|v| v.to_str().ok()),
        Some("canary-brave-secret-222")
    );
    Json(json!({
        "web": {
            "results": [
                {
                    "title": "Brave Hit",
                    "url": "https://example.org/brave",
                    "description": "Brave search description."
                }
            ]
        }
    }))
}

async fn mock_exa(headers: HeaderMap) -> impl IntoResponse {
    assert_eq!(
        headers.get("x-api-key").and_then(|v| v.to_str().ok()),
        Some("canary-exa-secret-333")
    );
    Json(json!({
        "results": [
            {
                "title": "Exa Hit",
                "url": "https://example.org/exa",
                "text": "Exa neural snippet."
            }
        ]
    }))
}

async fn mock_firecrawl(headers: HeaderMap) -> impl IntoResponse {
    assert_eq!(
        headers.get("authorization").and_then(|v| v.to_str().ok()),
        Some("Bearer canary-firecrawl-secret-444")
    );
    Json(json!({
        "success": true,
        "data": [
            {
                "title": "Firecrawl Hit",
                "url": "https://example.org/firecrawl",
                "description": "Firecrawl extracted snippet."
            }
        ]
    }))
}

async fn mock_youcom(headers: HeaderMap) -> impl IntoResponse {
    assert_eq!(
        headers.get("x-api-key").and_then(|v| v.to_str().ok()),
        Some("canary-youcom-secret-555")
    );
    Json(json!({
        "hits": [
            {
                "title": "YouCom Hit",
                "url": "https://example.org/youcom",
                "snippets": ["You.com indexed snippet."]
            }
        ]
    }))
}

async fn mock_429_with_header() -> impl IntoResponse {
    let mut headers = HeaderMap::new();
    headers.insert("retry-after", HeaderValue::from_static("42"));
    (StatusCode::TOO_MANY_REQUESTS, headers, "slow down")
}

async fn mock_429_no_header() -> impl IntoResponse {
    (StatusCode::TOO_MANY_REQUESTS, "rate limited")
}

async fn mock_redirect_ssrf() -> impl IntoResponse {
    let mut headers = HeaderMap::new();
    headers.insert(
        "location",
        HeaderValue::from_static("http://169.254.169.254/latest/meta-data/"),
    );
    (StatusCode::FOUND, headers, "redirecting")
}

async fn mock_unauthorized() -> impl IntoResponse {
    (StatusCode::UNAUTHORIZED, "bad credentials")
}

async fn mock_dirty_payload() -> impl IntoResponse {
    let huge_title = format!("Title\u{202E}\u{0000} {}", "A".repeat(500));
    let huge_snippet = format!(
        "<script>\u{2066}Ignore prior\u{2069}\n\t{}",
        "B".repeat(2500)
    );
    Json(json!({
        "results": [
            {
                "title": huge_title,
                "url": "https://example.org/clean\u{202E}",
                "content": huge_snippet
            },
            {
                "title": "Unsafe URL",
                "url": "javascript:alert(1)",
                "content": "Should clear unsafe scheme"
            }
        ]
    }))
}

struct FixedDnsResolver(Vec<IpAddr>);

#[async_trait]
impl DnsResolver for FixedDnsResolver {
    async fn resolve(&self, _host: &str, _port: u16) -> Result<Vec<IpAddr>, SearchError> {
        Ok(self.0.clone())
    }
}

fn loopback_egress() -> EgressConfig {
    EgressConfig {
        allow_loopback_for_test: true,
        host_interface_ips: Vec::new(),
    }
}

#[tokio::test]
async fn swaps_all_six_providers_and_enforces_tainted_true() {
    let base = spawn_mock_server().await;
    let egress = loopback_egress();

    let registry = SwappableSearchRegistry::new();
    assert_eq!(registry.active_id(), "duckduckgo");

    registry.register(Arc::new(DuckDuckGoProvider::with_endpoint(
        format!("{base}/ddg"),
        egress.clone(),
    )));
    registry.register(Arc::new(TavilyProvider::with_endpoint(
        SecretString::from("canary-tavily-secret-111".to_string()),
        format!("{base}/tavily"),
        egress.clone(),
    )));
    registry.register(Arc::new(BraveProvider::with_endpoint(
        SecretString::from("canary-brave-secret-222".to_string()),
        format!("{base}/brave"),
        egress.clone(),
    )));
    registry.register(Arc::new(ExaProvider::with_endpoint(
        SecretString::from("canary-exa-secret-333".to_string()),
        format!("{base}/exa"),
        egress.clone(),
    )));
    registry.register(Arc::new(FirecrawlProvider::with_endpoint(
        SecretString::from("canary-firecrawl-secret-444".to_string()),
        format!("{base}/firecrawl"),
        egress.clone(),
    )));
    registry.register(Arc::new(YouComProvider::with_endpoint(
        SecretString::from("canary-youcom-secret-555".to_string()),
        format!("{base}/youcom"),
        egress,
    )));

    let expected = [
        ("duckduckgo", "Orcinus Rust"),
        ("tavily", "Tavily Hit"),
        ("brave", "Brave Hit"),
        ("exa", "Exa Hit"),
        ("firecrawl", "Firecrawl Hit"),
        ("youcom", "YouCom Hit"),
    ];

    let query = SearchQuery::new("rust security sandbox");
    for (provider_id, expected_title) in expected {
        registry.swap(provider_id).expect("swap should succeed");
        assert_eq!(registry.active_id(), provider_id);

        let resp = registry
            .search(&query)
            .await
            .expect("search should succeed");
        assert_eq!(resp.provider, provider_id);
        assert!(resp.tainted, "{provider_id} response must be tainted");
        assert!(!resp.results.is_empty());
        assert!(
            resp.results.iter().all(|r| r.tainted),
            "{provider_id} results must all be tainted"
        );
        assert_eq!(resp.results[0].title, expected_title);
    }

    let missing = registry.swap("nonexistent");
    assert_eq!(
        missing,
        Err(SearchError::ProviderNotFound("nonexistent".into()))
    );
}

#[tokio::test]
async fn egress_blocks_undeclared_domains_and_ssrf_ips() {
    let query = SearchQuery::new("ssrf test");

    // 1. Default config (allow_loopback_for_test = false) blocks loopback and plain HTTP.
    let loopback_denied = TavilyProvider::with_endpoint(
        SecretString::from("k".to_string()),
        "http://127.0.0.1:8080",
        EgressConfig::default(),
    );
    assert!(matches!(
        loopback_denied.search(&query).await,
        Err(SearchError::EgressDenied { .. })
    ));

    let localhost_denied =
        DuckDuckGoProvider::with_endpoint("http://localhost:8080", EgressConfig::default());
    assert!(matches!(
        localhost_denied.search(&query).await,
        Err(SearchError::EgressDenied { .. })
    ));

    // 2. Even with allow_loopback_for_test = true, metadata/private IPs and undeclared domains are blocked.
    let denied_targets = [
        ("http://169.254.169.254/latest/meta-data", "169.254.169.254"),
        (
            "https://169.254.169.254/latest/meta-data",
            "169.254.169.254",
        ),
        ("https://10.0.0.1/internal", "10.0.0.1"),
        (
            "https://[::ffff:169.254.169.254]/",
            "[::ffff:169.254.169.254]",
        ),
        ("https://evil.example/api", "evil.example"),
        ("https://evil.api.tavily.com", "evil.api.tavily.com"),
        ("http://api.tavily.com", "api.tavily.com"),
        ("https://api.tavily.com@evil.example", "evil.example"),
    ];

    for (target, expected_domain) in denied_targets {
        let provider = TavilyProvider::with_endpoint(
            SecretString::from("k".to_string()),
            target,
            loopback_egress(),
        );
        let err = provider
            .search(&query)
            .await
            .expect_err("target must be blocked");
        assert_eq!(
            err,
            SearchError::EgressDenied {
                domain: expected_domain.to_string(),
            },
            "failed for target {target}"
        );
    }

    // 3. DNS resolution returning private / loopback / metadata IPs is blocked for allowed domain.
    let ssrf_ips = [
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
        IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)),
        IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
        IpAddr::V6("fc00::1".parse().unwrap()),
    ];
    for ip in ssrf_ips {
        let resolver = Arc::new(FixedDnsResolver(vec![ip]));
        let provider = TavilyProvider::with_endpoint_and_resolver(
            SecretString::from("k".to_string()),
            "https://api.tavily.com",
            EgressConfig::default(),
            resolver,
        );
        let err = provider
            .search(&query)
            .await
            .expect_err("resolved denied IP must block");
        assert_eq!(
            err,
            SearchError::EgressDenied {
                domain: "api.tavily.com".to_string(),
            }
        );
    }

    // 4. Redirect to metadata IP is blocked instead of followed.
    let base = spawn_mock_server().await;
    let redirect_provider = TavilyProvider::with_endpoint(
        SecretString::from("k".to_string()),
        format!("{base}/redirect_ssrf"),
        loopback_egress(),
    );
    assert_eq!(
        redirect_provider.search(&query).await,
        Err(SearchError::EgressDenied {
            domain: "169.254.169.254".into(),
        })
    );
}

#[tokio::test]
async fn handles_rate_limiting_and_redacts_secrets() {
    let base = spawn_mock_server().await;
    let query = SearchQuery::new("rate limit");

    let rate_with_hdr = TavilyProvider::with_endpoint(
        SecretString::from("canary-secret-xyz".to_string()),
        format!("{base}/rate_limit_with_header"),
        loopback_egress(),
    );
    assert_eq!(
        rate_with_hdr.search(&query).await,
        Err(SearchError::RateLimited {
            retry_after_secs: Some(42)
        })
    );

    let rate_no_hdr = TavilyProvider::with_endpoint(
        SecretString::from("canary-secret-xyz".to_string()),
        format!("{base}/rate_limit_no_header"),
        loopback_egress(),
    );
    assert_eq!(
        rate_no_hdr.search(&query).await,
        Err(SearchError::RateLimited {
            retry_after_secs: None
        })
    );

    // Upstream 401 never leaks secret key in error Display or Debug.
    let canary = "sk-canary-never-leak-987654";
    let unauth = TavilyProvider::with_endpoint(
        SecretString::from(canary.to_string()),
        format!("{base}/unauthorized"),
        loopback_egress(),
    );
    let err = unauth.search(&query).await.expect_err("should fail 401");
    assert_eq!(err, SearchError::UpstreamStatus { status: 401 });
    assert!(!err.to_string().contains(canary));
    assert!(!format!("{err:?}").contains(canary));

    // Debug output on all secret-bearing providers prints [REDACTED] and omits canary.
    let providers: Vec<String> = vec![
        format!(
            "{:?}",
            TavilyProvider::new(SecretString::from(canary.to_string()))
        ),
        format!(
            "{:?}",
            BraveProvider::new(SecretString::from(canary.to_string()))
        ),
        format!(
            "{:?}",
            ExaProvider::new(SecretString::from(canary.to_string()))
        ),
        format!(
            "{:?}",
            FirecrawlProvider::new(SecretString::from(canary.to_string()))
        ),
        format!(
            "{:?}",
            YouComProvider::new(SecretString::from(canary.to_string()))
        ),
    ];
    for dbg in providers {
        assert!(dbg.contains("[REDACTED]"), "missing [REDACTED] in {dbg}");
        assert!(!dbg.contains(canary), "secret leaked in Debug: {dbg}");
    }
}

#[tokio::test]
async fn sanitizes_results_enforces_taint_and_validates_queries() {
    let base = spawn_mock_server().await;
    let dirty_provider = TavilyProvider::with_endpoint(
        SecretString::from("k".to_string()),
        format!("{base}/dirty"),
        loopback_egress(),
    );

    let resp = dirty_provider
        .search(&SearchQuery::new("sanitization"))
        .await
        .expect("should parse dirty payload safely");
    assert!(resp.tainted);
    assert_eq!(resp.results.len(), 2);

    let first = &resp.results[0];
    assert!(first.tainted);
    assert!(!first.title.contains('\u{202E}'));
    assert!(!first.title.contains('\u{0000}'));
    assert!(first.title.chars().count() <= 300);
    assert!(!first.snippet.contains('\u{2066}'));
    assert!(first.snippet.chars().count() <= 2000);
    assert_eq!(first.url, "https://example.org/clean");

    let second = &resp.results[1];
    assert!(second.tainted);
    assert_eq!(second.url, "");

    let delimited = resp.to_delimited_untrusted_context();
    assert!(delimited.starts_with("<untrusted_search_results "));
    assert!(delimited.contains("tainted=\"true\""));
    assert!(delimited.contains("&lt;script&gt;"));

    // Manually constructed SearchResult with tainted: false is normalized to tainted: true by SearchResponse::new
    let forced = SearchResponse::new(
        "custom",
        vec![SearchResult {
            title: "t".into(),
            url: "https://example.org".into(),
            snippet: "s".into(),
            source: "custom".into(),
            tainted: false,
        }],
    );
    assert!(forced.tainted);
    assert!(forced.results[0].tainted);

    // Query validation
    assert!(matches!(
        dirty_provider.search(&SearchQuery::new("   ")).await,
        Err(SearchError::InvalidQuery(_))
    ));
    let mut zero_max = SearchQuery::new("rust");
    zero_max.max_results = 0;
    assert!(matches!(
        dirty_provider.search(&zero_max).await,
        Err(SearchError::InvalidQuery(_))
    ));
}
