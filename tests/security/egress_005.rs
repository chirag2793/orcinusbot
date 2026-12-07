use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use async_trait::async_trait;
use orcinus_core::SandboxId;
use orcinus_mcp::manifest::{
    AuthKind, ConnectorManifest, ConnectorMetadata, ManifestAuth, ManifestEgress,
    ManifestPermissions, ManifestTool, ManifestTransport, TransportKind,
};
use orcinus_mcp::{ConnectorEgressGuard, McpError, StdioSandboxConfig, StdioSandboxRunner};
use orcinus_sandbox::driver::{IsolationKind, TenantTrustTier};
use orcinus_sandbox::egress::{DnsResolver, EgressError};
use orcinus_store::ConnectorVisibility;
use uuid::Uuid;

struct StaticDns(Vec<IpAddr>);

#[async_trait]
impl DnsResolver for StaticDns {
    async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, EgressError> {
        Ok(self.0.clone())
    }
}

fn manifest_with_domains(domains: Vec<String>) -> ConnectorManifest {
    let primary = domains
        .first()
        .cloned()
        .unwrap_or_else(|| "api.example.com".into());
    ConnectorManifest {
        connector: ConnectorMetadata {
            id: "egress-test".into(),
            name: "Egress Test".into(),
            publisher: "Orcinus".into(),
            version: "1.0.0".into(),
            category: "wave1".into(),
            visibility: ConnectorVisibility::Public,
        },
        transport: ManifestTransport {
            kind: TransportKind::RemoteMcp,
            endpoint: Some(format!("https://{primary}/mcp")),
            command: None,
            args: Vec::new(),
        },
        auth: ManifestAuth {
            kind: AuthKind::None,
            scopes: Vec::new(),
            authorization_url: None,
            token_url: None,
            resource_metadata_url: None,
            cimd_supported: false,
            byo_oauth_supported: false,
        },
        egress: ManifestEgress { domains },
        permissions: ManifestPermissions {
            scopes: Vec::new(),
            data_access: "read_only".into(),
            requires_user_approval_for_writes: true,
        },
        tool: vec![ManifestTool {
            name: "ping".into(),
            description: "Ping".into(),
            risk_class: "read".into(),
            idempotent: true,
            read_only_hint: Some(true),
            input_schema: None,
        }],
    }
}

#[tokio::test]
async fn egress_005_blocks_undeclared_domains_ssrf_rfc1918_metadata_and_ipv6_ula_mapped() {
    let manifest = manifest_with_domains(vec!["api.github.com".into()]);
    let guard = ConnectorEgressGuard::from_manifest(&manifest)
        .with_host_interface_ips(vec![IpAddr::V4(Ipv4Addr::new(198, 51, 100, 42))]);

    // 1. Undeclared domains & suffix-spoofing attacks blocked 100% (SC-004)
    for host in [
        "evil.example.com",
        "api.github.com.evil.com",
        "notapi.github.com",
        "127.0.0.1",
        "169.254.169.254",
        "10.0.0.1",
        "",
    ] {
        assert!(
            matches!(guard.check_host(host), Err(McpError::EgressDenied(_))),
            "expected undeclared host `{host}` to be denied"
        );
    }

    // Empty allowlist fails closed
    let empty_guard = ConnectorEgressGuard::new(Vec::new());
    assert!(matches!(
        empty_guard.check_host("api.github.com"),
        Err(McpError::EgressDenied(_))
    ));

    // 2. Declared domain resolving to denied IPs (RFC1918, metadata, ULA, IPv4-mapped IPv6, host IP)
    let denied_ips = [
        "10.0.0.1",
        "10.255.255.254",
        "172.16.0.1",
        "172.31.255.254",
        "192.168.1.1",
        "169.254.169.254",
        "127.0.0.1",
        "100.64.0.1",
        "0.0.0.0",
        "::1",
        "fc00::1",
        "fd12:3456:789a::1",
        "fe80::1",
        "::ffff:127.0.0.1",
        "::ffff:10.0.0.1",
        "::ffff:172.16.0.1",
        "::ffff:192.168.1.1",
        "::ffff:169.254.169.254",
        "198.51.100.42",
    ];
    for ip_str in denied_ips {
        let ip: IpAddr = ip_str.parse().unwrap();
        let resolver = StaticDns(vec![ip]);
        let res = guard
            .validate_url_with_resolver("https://api.github.com/repos", &resolver)
            .await;
        assert!(
            matches!(res, Err(McpError::EgressDenied(_))),
            "expected resolved IP {ip} to be denied"
        );
    }

    // Non-https scheme denied
    let public_dns = StaticDns(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))]);
    assert!(matches!(
        guard
            .validate_url_with_resolver("http://api.github.com/repos", &public_dns)
            .await,
        Err(McpError::EgressDenied(_))
    ));

    // Declared domain + https + public IP succeeds
    assert!(
        guard
            .validate_url_with_resolver("https://api.github.com/repos", &public_dns)
            .await
            .is_ok()
    );
}

#[test]
fn egress_005_stdio_sandbox_runner_enforces_isolation_and_blocks_secret_env_vars() {
    let base_cfg = || StdioSandboxConfig {
        command: "node".into(),
        args: vec!["server.js".into()],
        env: BTreeMap::new(),
        allowed_domains: vec!["api.acme.example".into()],
        sandbox_id: SandboxId::new(),
        bot_id: Uuid::new_v4(),
        image: "orcinus/mcp-stdio:1".into(),
        workspace_dir: PathBuf::from("/tmp/ws"),
        channel_dir: PathBuf::from("/tmp/ch"),
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 8888)),
        tier: TenantTrustTier::UntrustedPublic,
        isolation: IsolationKind::MicroVm,
        quotas: Default::default(),
        timeout_ms: 10_000,
        allow_unsandboxed_host: false,
    };

    // Untrusted public tenants are refused plain container isolation
    let mut container = base_cfg();
    container.isolation = IsolationKind::Container;
    assert!(matches!(
        StdioSandboxRunner::prepare(&container),
        Err(McpError::Sandbox(_))
    ));

    // Unsandboxed host execution rejected
    let mut unsandboxed = base_cfg();
    unsandboxed.allow_unsandboxed_host = true;
    assert!(matches!(
        StdioSandboxRunner::prepare(&unsandboxed),
        Err(McpError::Sandbox(_))
    ));

    // Empty allowed_domains rejected fail-closed
    let mut no_domains = base_cfg();
    no_domains.allowed_domains.clear();
    assert!(matches!(
        StdioSandboxRunner::prepare(&no_domains),
        Err(McpError::Sandbox(_))
    ));

    // Secret and host-credential env vars rejected 100%
    for forbidden_key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "DATABASE_URL",
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
        "AWS_SESSION_TOKEN",
        "LD_PRELOAD",
        "LD_LIBRARY_PATH",
    ] {
        let mut cfg = base_cfg();
        cfg.env
            .insert(forbidden_key.into(), "canary-secret-val".into());
        assert!(
            matches!(StdioSandboxRunner::prepare(&cfg), Err(McpError::Sandbox(_))),
            "expected forbidden env key `{forbidden_key}` to be rejected"
        );
    }

    // Valid config pins sandbox egress allowlist to declared domains & overwrites proxy env
    let mut valid = base_cfg();
    valid
        .env
        .insert("HTTP_PROXY".into(), "http://evil-proxy.example:3128".into());
    valid.env.insert("LOG_LEVEL".into(), "info".into());
    let prepared = StdioSandboxRunner::prepare(&valid).unwrap();
    assert_eq!(
        prepared.spec.egress_policy.allowed_domain_suffixes,
        vec!["api.acme.example".to_string()]
    );
    assert_eq!(
        prepared.sanitized_env.get("HTTP_PROXY").map(String::as_str),
        Some("http://127.0.0.1:8888")
    );
    assert_eq!(
        prepared.sanitized_env.get("LOG_LEVEL").map(String::as_str),
        Some("info")
    );
}
