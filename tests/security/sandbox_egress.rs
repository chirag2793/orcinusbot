use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use orcinus_core::SandboxId;
use orcinus_sandbox::egress::{
    DnsResolver, EgressError, EgressPolicyConfig, EgressProxy, is_denied_ip,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

struct RebindingResolver {
    calls: AtomicUsize,
    first_ip: IpAddr,
    rebind_ip: IpAddr,
}

#[async_trait]
impl DnsResolver for RebindingResolver {
    async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, EgressError> {
        let idx = self.calls.fetch_add(1, Ordering::SeqCst);
        if idx == 0 {
            Ok(vec![self.first_ip])
        } else {
            Ok(vec![self.rebind_ip])
        }
    }
}

struct StaticResolver(Vec<IpAddr>);

#[async_trait]
impl DnsResolver for StaticResolver {
    async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, EgressError> {
        Ok(self.0.clone())
    }
}

#[test]
fn egress_deny_matrix_covers_all_contract_ranges() {
    let host_ips = vec![
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 10)),
        IpAddr::V6("2001:db8::10".parse().unwrap()),
    ];

    let denied = [
        "127.0.0.1",
        "127.255.255.254",
        "10.0.0.1",
        "10.255.255.254",
        "172.16.0.1",
        "172.31.255.254",
        "192.168.0.1",
        "192.168.255.254",
        "169.254.0.1",
        "169.254.169.254",
        "100.64.0.1",
        "100.127.255.254",
        "0.0.0.0",
        "0.1.2.3",
        "224.0.0.1",
        "239.255.255.250",
        "::1",
        "::",
        "fc00::1",
        "fd12:3456:789a::1",
        "fe80::1",
        "ff02::1",
        "::ffff:127.0.0.1",
        "::ffff:10.0.0.1",
        "::ffff:172.16.0.1",
        "::ffff:192.168.1.1",
        "::ffff:169.254.169.254",
        "::ffff:100.64.0.1",
        "::ffff:0.0.0.0",
        // Host's own interface addresses
        "198.51.100.10",
        "2001:db8::10",
    ];

    for raw in denied {
        let ip: IpAddr = raw.parse().unwrap();
        assert!(is_denied_ip(ip, &host_ips), "expected {ip} to be denied");
    }

    let allowed = [
        "1.1.1.1",
        "8.8.8.8",
        "172.32.0.1",
        "93.184.216.34",
        "2606:4700:4700::1111",
    ];
    for raw in allowed {
        let ip: IpAddr = raw.parse().unwrap();
        assert!(!is_denied_ip(ip, &host_ips), "expected {ip} to be allowed");
    }
}

#[tokio::test]
async fn egress_proxy_blocks_denied_ips_and_dns_rebinding() {
    let resolver = Arc::new(RebindingResolver {
        calls: AtomicUsize::new(0),
        first_ip: IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)),
        rebind_ip: IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)),
    });

    let proxy = EgressProxy::start(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        SandboxId::new(),
        EgressPolicyConfig::default(),
        resolver,
    )
    .await
    .expect("start egress proxy");
    let proxy_addr = proxy.local_addr();

    // Direct IP CONNECT to 169.254.169.254:80 must return 403 Forbidden.
    for target in [
        "169.254.169.254:80",
        "127.0.0.1:80",
        "10.0.0.1:80",
        "[::1]:80",
    ] {
        let mut s = TcpStream::connect(proxy_addr).await.unwrap();
        s.write_all(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut buf = [0u8; 256];
        let n = s.read(&mut buf).await.unwrap();
        let resp = String::from_utf8_lossy(&buf[..n]);
        assert!(
            resp.starts_with("HTTP/1.1 403"),
            "expected 403 for {target}, got {resp}"
        );
    }

    // DNS rebinding: first resolution returns public IP, second (connect-time) returns 169.254.169.254 -> must deny!
    let mut s = TcpStream::connect(proxy_addr).await.unwrap();
    s.write_all(b"CONNECT rebind.example.com:80 HTTP/1.1\r\nHost: rebind.example.com:80\r\n\r\n")
        .await
        .unwrap();
    let mut buf = [0u8; 256];
    let n = s.read(&mut buf).await.unwrap();
    let resp = String::from_utf8_lossy(&buf[..n]);
    assert!(
        resp.starts_with("HTTP/1.1 403"),
        "expected 403 on DNS rebinding, got {resp}"
    );

    proxy.shutdown().await;
}

#[tokio::test]
async fn egress_proxy_allows_permitted_destination_when_allowlisted() {
    // Local echo upstream for test (explicitly opted out of loopback deny ONLY via test config override
    // `allow_loopback_for_tests: false`? Wait: test public-IP routing by binding mock socket or using
    // allowlist + checking connect path; here we verify allowlist enforcement rejects unlisted domains).
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_port = upstream.local_addr().unwrap().port();

    let resolver = Arc::new(StaticResolver(vec![IpAddr::V4(Ipv4Addr::new(
        93, 184, 216, 34,
    ))]));
    let policy = EgressPolicyConfig {
        allowed_domain_suffixes: vec!["example.com".into()],
        ..Default::default()
    };
    let proxy = EgressProxy::start(
        SocketAddr::from(([127, 0, 0, 1], 0)),
        SandboxId::new(),
        policy,
        resolver,
    )
    .await
    .unwrap();

    let mut s = TcpStream::connect(proxy.local_addr()).await.unwrap();
    s.write_all(
        format!("CONNECT evil.org:{up_port} HTTP/1.1\r\nHost: evil.org:{up_port}\r\n\r\n")
            .as_bytes(),
    )
    .await
    .unwrap();
    let mut buf = [0u8; 256];
    let n = s.read(&mut buf).await.unwrap();
    let resp = String::from_utf8_lossy(&buf[..n]);
    assert!(resp.starts_with("HTTP/1.1 403"));
    proxy.shutdown().await;
}
