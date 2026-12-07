//! Control-plane egress validation and TLS 1.3 HTTP client construction.

use std::net::{IpAddr, SocketAddr};
use std::sync::OnceLock;
use std::time::Duration;

use async_trait::async_trait;
use orcinus_sandbox::egress::{domain_allowed, is_denied_ip};
use reqwest::redirect::Policy;
use rustls::ClientConfig;
use url::{Host, Url};

use crate::SearchError;

const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(15);

/// Control-plane egress policy configuration for search providers.
#[derive(Debug, Clone, Default)]
pub struct EgressConfig {
    /// Explicit test/dev opt-in allowing `http://` only to loopback targets
    /// (`127.0.0.1`, `[::1]`, `localhost`). Undeclared domains and non-loopback
    /// private/metadata IPs remain strictly denied.
    pub allow_loopback_for_test: bool,
    /// Additional host interface IPs to reject during SSRF checks.
    pub host_interface_ips: Vec<IpAddr>,
}

/// DNS resolution abstraction so SSRF/rebinding checks can be tested deterministically offline.
#[async_trait]
pub trait DnsResolver: Send + Sync {
    async fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, SearchError>;
}

/// Default DNS resolver backed by Tokio's async system resolver.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemDnsResolver;

#[async_trait]
impl DnsResolver for SystemDnsResolver {
    async fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, SearchError> {
        let addrs: Vec<IpAddr> = tokio::net::lookup_host((host, port))
            .await
            .map_err(|e| SearchError::Transport(format!("dns lookup failed: {e}")))?
            .map(|sa| sa.ip())
            .collect();
        if addrs.is_empty() {
            return Err(SearchError::Transport(
                "dns lookup returned no addresses".into(),
            ));
        }
        Ok(addrs)
    }
}

fn tls13_client_config() -> Result<ClientConfig, SearchError> {
    static TLS_CFG: OnceLock<Result<ClientConfig, String>> = OnceLock::new();
    let res = TLS_CFG.get_or_init(|| {
        #[allow(deprecated)]
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|e| format!("tls13 config: {e}"))
            .map(|builder| builder.with_root_certificates(roots).with_no_client_auth())
    });

    res.clone().map_err(SearchError::Transport)
}

/// Builds a `reqwest::Client` pinned to TLS 1.3 (`rustls` + `webpki-roots`),
/// with automatic redirects disabled to prevent redirect-based SSRF.
pub fn build_tls13_client(
    pinned_addr: Option<(&str, SocketAddr)>,
) -> Result<reqwest::Client, SearchError> {
    let tls_cfg = tls13_client_config()?;
    let mut builder = reqwest::Client::builder()
        .use_preconfigured_tls(tls_cfg)
        .redirect(Policy::none())
        .timeout(DEFAULT_HTTP_TIMEOUT);
    if let Some((domain, addr)) = pinned_addr {
        builder = builder.resolve(domain, addr);
    }
    builder
        .build()
        .map_err(|e| SearchError::Transport(format!("http client build failed: {e}")))
}

fn host_label(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_string()
}

fn is_loopback_host(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(v4) => v4.is_loopback(),
        Host::Ipv6(v6) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
        Host::Domain(d) => d.eq_ignore_ascii_case("localhost"),
    }
}

fn authority_has_backslash(raw: &str) -> bool {
    if let Some((_, after_scheme)) = raw.split_once("://") {
        let authority = after_scheme
            .split(&['/', '?', '#'][..])
            .next()
            .unwrap_or(after_scheme);
        return authority.contains('\\');
    }
    false
}

/// Validates a target URL before an HTTP call:
/// - Rejects userinfo (`@`) and backslash authority confusion.
/// - Permits `http://`/`https://` to loopback ONLY when `config.allow_loopback_for_test` is enabled.
/// - Otherwise requires `https://`, validates host against `allowed_domains` (using
///   `orcinus_sandbox::egress::domain_allowed`), resolves DNS, and rejects any private/loopback/
///   link-local/metadata/reserved IP via `orcinus_sandbox::egress::is_denied_ip`.
///
/// Returns an optional `(domain, SocketAddr)` to pin into `reqwest::ClientBuilder::resolve`
/// so DNS rebinding cannot occur between validation and TCP connect.
pub async fn validate_and_resolve_egress(
    url: &Url,
    allowed_domains: &[&str],
    config: &EgressConfig,
    resolver: &dyn DnsResolver,
) -> Result<Option<(String, SocketAddr)>, SearchError> {
    let domain_str = host_label(url);
    if !url.username().is_empty()
        || url.password().is_some()
        || authority_has_backslash(url.as_str())
    {
        return Err(SearchError::EgressDenied { domain: domain_str });
    }

    let Some(host) = url.host() else {
        return Err(SearchError::EgressDenied { domain: domain_str });
    };
    let Some(port) = url.port_or_known_default() else {
        return Err(SearchError::EgressDenied { domain: domain_str });
    };

    if config.allow_loopback_for_test && is_loopback_host(&host) {
        if url.scheme() != "http" && url.scheme() != "https" {
            return Err(SearchError::EgressDenied { domain: domain_str });
        }
        if let Host::Domain(dom) = host {
            let ips = resolver.resolve(dom, port).await?;
            if ips.iter().any(|ip| !ip.is_loopback()) {
                return Err(SearchError::EgressDenied {
                    domain: dom.to_string(),
                });
            }
            return Ok(Some((dom.to_string(), SocketAddr::new(ips[0], port))));
        }
        return Ok(None);
    }

    if url.scheme() != "https" {
        return Err(SearchError::EgressDenied { domain: domain_str });
    }

    match host {
        Host::Ipv4(v4) => {
            let _denied = is_denied_ip(IpAddr::V4(v4), &config.host_interface_ips);
            Err(SearchError::EgressDenied {
                domain: v4.to_string(),
            })
        }
        Host::Ipv6(v6) => {
            let _denied = is_denied_ip(IpAddr::V6(v6), &config.host_interface_ips);
            Err(SearchError::EgressDenied {
                domain: format!("[{v6}]"),
            })
        }
        Host::Domain(domain) => {
            if domain.is_empty() || domain.ends_with('.') || allowed_domains.is_empty() {
                return Err(SearchError::EgressDenied {
                    domain: domain.to_string(),
                });
            }

            let allowed_vec: Vec<String> = allowed_domains
                .iter()
                .map(|d| d.to_ascii_lowercase())
                .collect();
            let exact_match = allowed_domains
                .iter()
                .any(|d| d.eq_ignore_ascii_case(domain));
            if !exact_match || !domain_allowed(domain, &allowed_vec) {
                return Err(SearchError::EgressDenied {
                    domain: domain.to_string(),
                });
            }

            let resolved_ips = resolver.resolve(domain, port).await?;
            for ip in &resolved_ips {
                if is_denied_ip(*ip, &config.host_interface_ips) {
                    return Err(SearchError::EgressDenied {
                        domain: domain.to_string(),
                    });
                }
            }

            Ok(Some((
                domain.to_string(),
                SocketAddr::new(resolved_ips[0], port),
            )))
        }
    }
}

/// Parses an integer `Retry-After` HTTP header value into seconds.
#[must_use]
pub fn parse_retry_after_secs(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.trim().parse::<u64>().ok())
}
