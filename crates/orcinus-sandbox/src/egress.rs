use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use async_trait::async_trait;
use hickory_resolver::TokioResolver;
use hickory_resolver::config::ResolverConfig;
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use orcinus_core::SandboxId;
use rustls::ClientConfig;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinHandle;

#[derive(Debug, Error)]
pub enum EgressError {
    #[error("destination denied by egress policy: {0}")]
    Denied(String),
    #[error("dns resolution failed for {host}: {reason}")]
    Dns { host: String, reason: String },
    #[error("egress rate limit exceeded")]
    RateLimited,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct EgressPolicyConfig {
    /// Allowed domain suffixes (e.g. `example.com`). Empty = allow all public IPs not in deny list.
    pub allowed_domain_suffixes: Vec<String>,
    /// Host's own interface IP addresses that must never be reachable by guests.
    pub host_interface_ips: Vec<IpAddr>,
    /// Concurrent active proxied connections per sandbox.
    pub max_concurrent_conns: usize,
    /// Optional per-connection byte cap (bytes/run).
    pub max_bytes_per_conn: Option<u64>,
}

impl Default for EgressPolicyConfig {
    fn default() -> Self {
        Self {
            allowed_domain_suffixes: Vec::new(),
            host_interface_ips: Vec::new(),
            max_concurrent_conns: 32,
            max_bytes_per_conn: None,
        }
    }
}

/// Checks whether `ip` falls inside any denied private, loopback, link-local,
/// metadata, CGNAT, ULA, multicast, unspecified, IPv4-mapped IPv6, or host-owned IP range.
#[must_use]
pub fn is_denied_ip(ip: IpAddr, host_ips: &[IpAddr]) -> bool {
    if host_ips.contains(&ip) {
        return true;
    }

    match ip {
        IpAddr::V4(v4) => is_denied_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                return is_denied_ip(IpAddr::V4(mapped_v4), host_ips);
            }
            if let Some(compat_v4) = v6.to_ipv4() {
                // Only IPv4-compatible `::a.b.c.d` (not normal IPv6)
                if v6.segments()[0..6] == [0, 0, 0, 0, 0, 0] {
                    return is_denied_ip(IpAddr::V4(compat_v4), host_ips);
                }
            }
            is_denied_v6(v6)
        }
    }
}

fn is_denied_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let is_cgnat = o[0] == 100 && (o[1] & 0b1100_0000) == 64; // 100.64.0.0/10
    let is_zero_net = o[0] == 0; // 0.0.0.0/8
    let is_bench = o[0] == 198 && (o[1] == 18 || o[1] == 19); // 198.18.0.0/15
    let is_reserved_future = o[0] >= 240; // 240.0.0.0/4 (reserved + broadcast)
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_documentation()
        || is_cgnat
        || is_zero_net
        || is_bench
        || is_reserved_future
}

fn is_denied_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let is_ula = (s[0] & 0xfe00) == 0xfc00; // fc00::/7
    let is_link_local = (s[0] & 0xffc0) == 0xfe80; // fe80::/10
    ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || is_ula || is_link_local
}

#[must_use]
pub fn domain_allowed(host: &str, allowed_suffixes: &[String]) -> bool {
    if allowed_suffixes.is_empty() {
        return true;
    }
    let host_lc = host.trim_end_matches('.').to_ascii_lowercase();
    allowed_suffixes.iter().any(|suf| {
        let s = suf.trim_start_matches('.').to_ascii_lowercase();
        host_lc == s || host_lc.ends_with(&format!(".{s}"))
    })
}

/// TLS 1.3 minimum client configuration for any session terminated by the proxy.
pub fn proxy_upstream_tls13_config(
    roots: rustls::RootCertStore,
) -> Result<ClientConfig, EgressError> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| EgressError::Denied(format!("tls13 config: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth()
        .pipe(Ok)
}

trait PipeExt: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<X> PipeExt for X {}

#[async_trait]
pub trait DnsResolver: Send + Sync {
    async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, EgressError>;
}

pub struct HickoryDnsResolver {
    inner: TokioResolver,
}

impl HickoryDnsResolver {
    #[must_use]
    pub fn system_or_default() -> Self {
        let inner = TokioResolver::builder_tokio()
            .and_then(|b| b.build())
            .unwrap_or_else(|_| {
                TokioResolver::builder_with_config(
                    ResolverConfig::default(),
                    TokioRuntimeProvider::default(),
                )
                .build()
                .expect("default DNS resolver config is valid")
            });
        Self { inner }
    }
}

#[async_trait]
impl DnsResolver for HickoryDnsResolver {
    async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, EgressError> {
        let resp = self
            .inner
            .lookup_ip(host)
            .await
            .map_err(|e| EgressError::Dns {
                host: host.to_string(),
                reason: e.to_string(),
            })?;
        let ips: Vec<IpAddr> = resp.iter().collect();
        if ips.is_empty() {
            return Err(EgressError::Dns {
                host: host.to_string(),
                reason: "no addresses returned".into(),
            });
        }
        Ok(ips)
    }
}

/// Host-side policy egress proxy (`CONNECT` tunnel + plain HTTP proxy) that performs its
/// own DNS resolution and validates resolved IPs both after lookup and immediately at `connect()`.
pub struct EgressProxy {
    local_addr: SocketAddr,
    shutdown_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl EgressProxy {
    pub async fn start(
        bind_addr: SocketAddr,
        sandbox_id: SandboxId,
        policy: EgressPolicyConfig,
        resolver: Arc<dyn DnsResolver>,
    ) -> Result<Self, EgressError> {
        let listener = TcpListener::bind(bind_addr).await?;
        let local_addr = listener.local_addr()?;
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let conn_sem = Arc::new(Semaphore::new(policy.max_concurrent_conns.max(1)));
        let policy = Arc::new(policy);

        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        let Ok((stream, _peer)) = accepted else { break; };
                        let Ok(permit) = conn_sem.clone().try_acquire_owned() else {
                            let mut s = stream;
                            let _ = s.write_all(b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n").await;
                            continue;
                        };
                        let pol = Arc::clone(&policy);
                        let res = Arc::clone(&resolver);
                        tokio::spawn(async move {
                            let _permit = permit;
                            let _ = handle_client(stream, sandbox_id, &pol, res.as_ref()).await;
                        });
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            shutdown_tx,
            task,
        })
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        let _ = self.task.await;
    }
}

async fn handle_client(
    stream: TcpStream,
    sandbox_id: SandboxId,
    policy: &EgressPolicyConfig,
    resolver: &dyn DnsResolver,
) -> Result<(), EgressError> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    let n = reader.read_line(&mut request_line).await?;
    if n == 0 {
        return Ok(());
    }

    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).await?;
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        headers.push(line);
    }

    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        let mut inner = reader.into_inner();
        let _ = inner
            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
            .await;
        return Ok(());
    }

    let method = parts[0];
    let target = parts[1];

    if method.eq_ignore_ascii_case("CONNECT") {
        let Some((host, port)) = parse_host_port(target, 443) else {
            let mut inner = reader.into_inner();
            let _ = inner
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
                .await;
            return Ok(());
        };

        let mut client = reader.into_inner();
        match connect_validated(sandbox_id, &host, port, policy, resolver).await {
            Ok(mut upstream) => {
                client
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await?;
                relay_with_cap(&mut client, &mut upstream, policy.max_bytes_per_conn).await;
            }
            Err(err) => {
                tracing::warn!(%sandbox_id, %host, port, %err, "egress CONNECT denied");
                let _ = client
                    .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        }
        return Ok(());
    }

    // Plain HTTP proxy request (`GET http://host:port/path HTTP/1.1`)
    let Some((host, port, path)) = parse_http_proxy_url(target) else {
        let mut inner = reader.into_inner();
        let _ = inner
            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
            .await;
        return Ok(());
    };

    let mut client = reader.into_inner();
    match connect_validated(sandbox_id, &host, port, policy, resolver).await {
        Ok(mut upstream) => {
            let version = parts.get(2).copied().unwrap_or("HTTP/1.1");
            upstream
                .write_all(format!("{method} {path} {version}\r\n").as_bytes())
                .await?;
            for h in &headers {
                if !h.to_ascii_lowercase().starts_with("proxy-connection:") {
                    upstream.write_all(h.as_bytes()).await?;
                }
            }
            upstream.write_all(b"\r\n").await?;
            relay_with_cap(&mut client, &mut upstream, policy.max_bytes_per_conn).await;
        }
        Err(err) => {
            tracing::warn!(%sandbox_id, %host, port, %err, "egress HTTP denied");
            let _ = client
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                .await;
        }
    }
    Ok(())
}

async fn relay_with_cap(a: &mut TcpStream, b: &mut TcpStream, max_bytes: Option<u64>) {
    match max_bytes {
        Some(limit) => {
            let (ar, mut aw) = a.split();
            let (br, mut bw) = b.split();
            let mut ar_lim = ar.take(limit);
            let mut br_lim = br.take(limit);
            let c2u = async {
                let r = tokio::io::copy(&mut ar_lim, &mut bw).await;
                let _ = bw.shutdown().await;
                r
            };
            let u2c = async {
                let r = tokio::io::copy(&mut br_lim, &mut aw).await;
                let _ = aw.shutdown().await;
                r
            };
            let _ = tokio::join!(c2u, u2c);
        }
        None => {
            let _ = tokio::io::copy_bidirectional(a, b).await;
        }
    }
}

async fn connect_validated(
    sandbox_id: SandboxId,
    host: &str,
    port: u16,
    policy: &EgressPolicyConfig,
    resolver: &dyn DnsResolver,
) -> Result<TcpStream, EgressError> {
    let trimmed_host = host.trim_matches(|c| c == '[' || c == ']');

    if let Ok(ip) = trimmed_host.parse::<IpAddr>() {
        if !policy.allowed_domain_suffixes.is_empty() {
            return Err(EgressError::Denied(
                "raw IP destination blocked when domain allowlist is active".into(),
            ));
        }
        if is_denied_ip(ip, &policy.host_interface_ips) {
            tracing::info!(%sandbox_id, qname = %trimmed_host, result_class = "denied_ip", "egress lookup");
            return Err(EgressError::Denied(ip.to_string()));
        }
        tracing::info!(%sandbox_id, qname = %trimmed_host, result_class = "allowed_ip", "egress lookup");
        return Ok(TcpStream::connect(SocketAddr::new(ip, port)).await?);
    }

    if !domain_allowed(trimmed_host, &policy.allowed_domain_suffixes) {
        tracing::info!(%sandbox_id, qname = %trimmed_host, result_class = "denied_allowlist", "egress lookup");
        return Err(EgressError::Denied(format!(
            "domain {trimmed_host} not in allowlist"
        )));
    }

    // Initial DNS lookup + check
    let initial_ips = resolver.resolve(trimmed_host).await?;
    for ip in &initial_ips {
        if is_denied_ip(*ip, &policy.host_interface_ips) {
            tracing::info!(%sandbox_id, qname = %trimmed_host, result_class = "denied_resolved_ip", "egress lookup");
            return Err(EgressError::Denied(format!(
                "resolved denied ip {ip} for {trimmed_host}"
            )));
        }
    }

    // Connect-time re-resolution & re-validation to defeat DNS rebinding (TOCTOU).
    let connect_ips = resolver.resolve(trimmed_host).await?;
    let mut chosen = None;
    for ip in connect_ips {
        if is_denied_ip(ip, &policy.host_interface_ips) {
            tracing::info!(%sandbox_id, qname = %trimmed_host, result_class = "denied_rebind", "egress lookup");
            return Err(EgressError::Denied(format!(
                "dns rebinding detected for {trimmed_host}: {ip}"
            )));
        }
        if chosen.is_none() {
            chosen = Some(ip);
        }
    }

    let ip = chosen.ok_or_else(|| EgressError::Dns {
        host: trimmed_host.to_string(),
        reason: "empty connect IP list".into(),
    })?;
    tracing::info!(%sandbox_id, qname = %trimmed_host, result_class = "allowed", "egress lookup");
    Ok(TcpStream::connect(SocketAddr::new(ip, port)).await?)
}

fn parse_host_port(target: &str, default_port: u16) -> Option<(String, u16)> {
    if let Some(rest) = target.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse().ok()?
        } else {
            default_port
        };
        return Some((host.to_string(), port));
    }
    if let Some((h, p)) = target.rsplit_once(':')
        && !h.contains(':')
    {
        return Some((h.to_string(), p.parse().ok()?));
    }
    Some((target.to_string(), default_port))
}

fn parse_http_proxy_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = parse_host_port(authority, 80)?;
    Some((host, port, path.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct StaticResolver(Vec<IpAddr>);

    #[async_trait]
    impl DnsResolver for StaticResolver {
        async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, EgressError> {
            Ok(self.0.clone())
        }
    }

    struct RebindResolver {
        calls: std::sync::atomic::AtomicUsize,
    }

    #[async_trait]
    impl DnsResolver for RebindResolver {
        async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, EgressError> {
            let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n == 0 {
                Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
            } else {
                Ok(vec![IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))])
            }
        }
    }

    #[test]
    fn ip_and_domain_and_url_helpers_cover_all_branches() {
        let host_ip = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5));
        assert!(is_denied_ip(host_ip, &[host_ip]));

        // Allowed public IPv4 & denied IPv4 ranges (RFC1918, CGNAT boundaries, 0/8, bench, doc, bcast, 240/4)
        for allowed_v4 in [
            "1.1.1.1",
            "93.184.216.34",
            "100.63.255.254",
            "100.128.0.1",
            "198.17.0.1",
            "198.20.0.1",
        ] {
            let ip: IpAddr = allowed_v4.parse().unwrap();
            assert!(
                !is_denied_ip(ip, &[]),
                "expected public IPv4 {allowed_v4} allowed"
            );
        }
        for denied_v4 in [
            "0.0.0.0",
            "10.0.0.1",
            "100.64.0.1",
            "100.127.255.254",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.19.0.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
        ] {
            let ip: IpAddr = denied_v4.parse().unwrap();
            assert!(is_denied_ip(ip, &[]), "expected denied IPv4 {denied_v4}");
        }

        // IPv4-mapped & IPv4-compatible IPv6
        let mapped_priv = Ipv6Addr::new(0, 0, 0, 0, 0, 0xffff, 0x0a00, 0x0001);
        assert!(is_denied_ip(IpAddr::V6(mapped_priv), &[]));
        let compat_priv = Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0x0a00, 0x0001);
        assert!(is_denied_ip(IpAddr::V6(compat_priv), &[]));

        // IPv6 ULA, link-local, loopback, unspecified, multicast, public
        assert!(is_denied_ip(IpAddr::V6("fd00::1".parse().unwrap()), &[]));
        assert!(is_denied_ip(IpAddr::V6("fe80::1".parse().unwrap()), &[]));
        assert!(is_denied_ip(IpAddr::V6("::1".parse().unwrap()), &[]));
        assert!(is_denied_ip(IpAddr::V6("::".parse().unwrap()), &[]));
        assert!(is_denied_ip(IpAddr::V6("ff02::1".parse().unwrap()), &[]));
        assert!(!is_denied_ip(
            IpAddr::V6("2606:4700:4700::1111".parse().unwrap()),
            &[]
        ));

        assert!(domain_allowed("api.openai.com", &[]));
        assert!(domain_allowed("api.openai.com.", &[".openai.com".into()]));
        assert!(!domain_allowed("evil.com", &["openai.com".into()]));

        assert_eq!(
            parse_host_port("[2001:db8::1]:8443", 443),
            Some(("2001:db8::1".into(), 8443))
        );
        assert_eq!(
            parse_host_port("[2001:db8::1]", 443),
            Some(("2001:db8::1".into(), 443))
        );
        assert_eq!(parse_host_port("[2001:db8::1]:notaport", 443), None);
        assert_eq!(
            parse_host_port("example.com", 80),
            Some(("example.com".into(), 80))
        );
        assert_eq!(
            parse_http_proxy_url("http://example.com:8080/v1/chat"),
            Some(("example.com".into(), 8080, "/v1/chat".into()))
        );
        assert_eq!(
            parse_http_proxy_url("http://example.com"),
            Some(("example.com".into(), 80, "/".into()))
        );
        assert!(parse_http_proxy_url("https://example.com/a").is_none());

        assert!(proxy_upstream_tls13_config(rustls::RootCertStore::empty()).is_ok());
        let _resolver = HickoryDnsResolver::system_or_default();
    }

    #[tokio::test]
    async fn proxy_handles_malformed_denied_rebind_and_rate_limit() {
        let pol = EgressPolicyConfig {
            allowed_domain_suffixes: vec!["example.com".into()],
            max_concurrent_conns: 16,
            ..Default::default()
        };
        let resolver = Arc::new(RebindResolver {
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let proxy = EgressProxy::start(
            "127.0.0.1:0".parse().unwrap(),
            SandboxId::new(),
            pol,
            resolver,
        )
        .await
        .unwrap();
        let addr = proxy.local_addr();

        // Immediate EOF
        let s = TcpStream::connect(addr).await.unwrap();
        drop(s);

        // Malformed request line -> 400
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"ONLYONEWORD\r\n\r\n").await.unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).await.unwrap();
        assert!(buf.contains("400 Bad Request"), "got {buf}");

        // Bad CONNECT target -> 400
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"CONNECT [unclosed HTTP/1.1\r\nHost: bad\r\n\r\n")
            .await
            .unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).await.unwrap();
        assert!(buf.contains("400 Bad Request"), "got {buf}");

        // Bad plain HTTP target -> 400
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"GET /relative HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).await.unwrap();
        assert!(buf.contains("400 Bad Request"), "got {buf}");

        // Denied raw IP with allowlist active via plain HTTP -> 403
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"GET http://1.1.1.1/test HTTP/1.1\r\nHost: 1.1.1.1\r\n\r\n")
            .await
            .unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).await.unwrap();
        assert!(buf.contains("403 Forbidden"), "got {buf}");

        // Rebinding CONNECT -> 403
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"CONNECT api.example.com:443 HTTP/1.1\r\nHost: api.example.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).await.unwrap();
        assert!(buf.contains("403 Forbidden"), "got {buf}");

        // Domain not in allowlist CONNECT & GET -> 403
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(b"CONNECT evil.org:443 HTTP/1.1\r\nHost: evil.org:443\r\n\r\n")
            .await
            .unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).await.unwrap();
        assert!(buf.contains("403 Forbidden"), "got {buf}");

        // Resolver lookup smoke test (nonexistent domain -> Err or empty)
        let res = HickoryDnsResolver::system_or_default();
        let _ = res.resolve("nonexistent.invalid.").await;

        proxy.shutdown().await;

        // 429 rate limit when max_concurrent_conns == 1 is held open
        let pol_rl = EgressPolicyConfig {
            max_concurrent_conns: 1,
            ..Default::default()
        };
        let proxy_rl = EgressProxy::start(
            "127.0.0.1:0".parse().unwrap(),
            SandboxId::new(),
            pol_rl,
            Arc::new(StaticResolver(vec![])),
        )
        .await
        .unwrap();
        let addr_rl = proxy_rl.local_addr();
        let hold = TcpStream::connect(addr_rl).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let mut second = TcpStream::connect(addr_rl).await.unwrap();
        let mut buf = String::new();
        second.read_to_string(&mut buf).await.unwrap();
        assert!(buf.contains("429 Too Many Requests"), "got {buf}");
        drop(hold);
        proxy_rl.shutdown().await;
    }

    #[tokio::test]
    async fn connect_validated_empty_ips_and_relay_with_cap_work() {
        let pol = EgressPolicyConfig::default();
        let err = connect_validated(
            SandboxId::new(),
            "empty.invalid",
            80,
            &pol,
            &StaticResolver(vec![]),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, EgressError::Dns { .. }));

        // Denied initial resolved IP
        let err = connect_validated(
            SandboxId::new(),
            "priv.invalid",
            80,
            &pol,
            &StaticResolver(vec![IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1))]),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, EgressError::Denied(_)));

        // relay_with_cap (Some and None)
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let laddr = listener.local_addr().unwrap();
        let accept_fut = tokio::spawn(async move {
            let (mut s1, _) = listener.accept().await.unwrap();
            let (mut s2, _) = listener.accept().await.unwrap();
            relay_with_cap(&mut s1, &mut s2, Some(4)).await;
        });
        let mut c1 = TcpStream::connect(laddr).await.unwrap();
        let mut c2 = TcpStream::connect(laddr).await.unwrap();
        c1.write_all(b"abcdef").await.unwrap();
        c1.shutdown().await.unwrap();
        c2.shutdown().await.unwrap();
        let mut got = Vec::new();
        c2.read_to_end(&mut got).await.unwrap();
        assert_eq!(got, b"abcd");
        drop(c2);
        accept_fut.await.unwrap();

        let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let laddr2 = listener2.local_addr().unwrap();
        let accept_fut2 = tokio::spawn(async move {
            let (mut s1, _) = listener2.accept().await.unwrap();
            let (mut s2, _) = listener2.accept().await.unwrap();
            relay_with_cap(&mut s1, &mut s2, None).await;
        });
        let mut d1 = TcpStream::connect(laddr2).await.unwrap();
        let mut d2 = TcpStream::connect(laddr2).await.unwrap();
        d1.write_all(b"hello!").await.unwrap();
        d1.shutdown().await.unwrap();
        d2.shutdown().await.unwrap();
        let mut got2 = Vec::new();
        d2.read_to_end(&mut got2).await.unwrap();
        assert_eq!(got2, b"hello!");
        drop(d2);
        accept_fut2.await.unwrap();
    }
}
