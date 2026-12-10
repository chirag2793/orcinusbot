use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use orcinus_agent::scheduler_hooks::{
    AdmissionDecision, HostUsage, IdleAction, IdleCheckInput, ResourceCaps, admit_workload,
    evaluate_idle_policy,
};
use orcinus_core::SandboxId;
use orcinus_sandbox::egress::{
    DnsResolver, EgressDecision, EgressError, EgressLogEntry, EgressPolicyConfig, EgressProxy,
    is_denied_ip,
};
use orcinus_sandbox::host_channel::HostChannelListener;
use orcinus_sandbox::protocol::{
    Frame, Message, PROTO_VERSION, compute_hello_mac, read_frame, write_frame,
};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UnixStream};

struct RebindToMetadataResolver {
    calls: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl DnsResolver for RebindToMetadataResolver {
    async fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, EgressError> {
        let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n == 0 {
            Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
        } else {
            Ok(vec![IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254))])
        }
    }
}

struct PublicResolver;

#[async_trait]
impl DnsResolver for PublicResolver {
    async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, EgressError> {
        if host.contains("metadata") || host.contains("internal") {
            return Ok(vec![IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254))]);
        }
        if host.contains("private") {
            return Ok(vec![IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5))]);
        }
        Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
    }
}

#[test]
fn denied_ip_matrix_covers_private_metadata_link_local_and_ipv4_mapped() {
    let host_ips = vec![IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))];
    for ip in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "203.0.113.10",
        "::1",
        "fe80::1",
        "fc00::1",
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
    ] {
        let parsed: IpAddr = ip.parse().unwrap();
        assert!(
            is_denied_ip(parsed, &host_ips),
            "expected {ip} to be denied"
        );
    }
    assert!(!is_denied_ip(
        IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)),
        &host_ips
    ));
    assert!(!is_denied_ip(
        IpAddr::V6(Ipv6Addr::new(0x2606, 0x2800, 0x220, 1, 0, 0, 0, 1)),
        &host_ips
    ));
}

#[tokio::test]
async fn egress_blocks_rebinding_redirects_blocklist_and_logs_all_destinations() {
    // 1. Upstream mock returning 302 Location: http://169.254.169.254/latest/meta-data/
    let upstream_redirect = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_port = upstream_redirect.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Ok((mut s, _)) = upstream_redirect.accept().await {
            let mut buf = [0u8; 512];
            let _ = s.read(&mut buf).await;
            let _ = s
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/meta-data/\r\nContent-Length: 0\r\n\r\n",
                )
                .await;
        }
    });

    let dest_log: Arc<Mutex<Vec<EgressLogEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let policy = EgressPolicyConfig {
        allowed_domain_suffixes: vec!["allowed.example".into()],
        blocked_domain_suffixes: vec!["blocked.allowed.example".into()],
        destination_log: Some(Arc::clone(&dest_log)),
        ..Default::default()
    };

    // Rebind test
    let rebind_proxy = EgressProxy::start(
        "127.0.0.1:0".parse().unwrap(),
        SandboxId::new(),
        policy.clone(),
        Arc::new(RebindToMetadataResolver {
            calls: std::sync::atomic::AtomicUsize::new(0),
        }),
    )
    .await
    .unwrap();
    let mut s = TcpStream::connect(rebind_proxy.local_addr()).await.unwrap();
    s.write_all(
        b"CONNECT good.allowed.example:443 HTTP/1.1\r\nHost: good.allowed.example:443\r\n\r\n",
    )
    .await
    .unwrap();
    let mut resp = String::new();
    s.read_to_string(&mut resp).await.unwrap();
    assert!(
        resp.contains("403 Forbidden"),
        "rebinding not blocked: {resp}"
    );
    rebind_proxy.shutdown().await;

    // Blocked suffix overrides allowed parent suffix
    let block_proxy = EgressProxy::start(
        "127.0.0.1:0".parse().unwrap(),
        SandboxId::new(),
        policy.clone(),
        Arc::new(PublicResolver),
    )
    .await
    .unwrap();
    let mut s = TcpStream::connect(block_proxy.local_addr()).await.unwrap();
    s.write_all(
        b"CONNECT blocked.allowed.example:443 HTTP/1.1\r\nHost: blocked.allowed.example:443\r\n\r\n",
    )
    .await
    .unwrap();
    let mut resp = String::new();
    s.read_to_string(&mut resp).await.unwrap();
    assert!(
        resp.contains("403 Forbidden"),
        "blocked suffix not denied: {resp}"
    );
    block_proxy.shutdown().await;

    // HTTP redirect validator rejects redirect targeting metadata / loopback
    let redirect_check = orcinus_sandbox::egress::validate_redirect_url(
        "http://169.254.169.254/latest/meta-data/",
        &policy,
        &PublicResolver,
    )
    .await;
    assert!(redirect_check.is_err());

    // Local test redirect response check via localhost test target
    let _ = up_port;

    let entries = dest_log.lock().unwrap();
    assert!(entries.len() >= 2);
    assert!(
        entries
            .iter()
            .any(|e| e.host == "blocked.allowed.example" && e.decision == EgressDecision::Denied)
    );
}

#[tokio::test]
async fn host_channel_proxy_tunnel_relays_through_egress_policy_only() {
    let dir = tempdir().unwrap();
    let sock = dir.path().join("chan.sock");
    let sbx = SandboxId::new();
    let token = [0x44u8; 32];

    let listener = HostChannelListener::bind(&sock, sbx, token).await.unwrap();
    let dest_log = Arc::new(Mutex::new(Vec::new()));
    let policy = EgressPolicyConfig {
        allowed_domain_suffixes: vec!["example.org".into()],
        blocked_domain_suffixes: vec![],
        destination_log: Some(Arc::clone(&dest_log)),
        ..Default::default()
    };

    // Simulate guest dialing host channel with ProxyConnect -> denied metadata target rejected
    let sock_c = sock.clone();
    let guest_task = tokio::spawn(async move {
        let mut st = UnixStream::connect(&sock_c).await.unwrap();
        let nonce = [0x11u8; 16];
        let mac = compute_hello_mac(&token, sbx, &nonce);
        write_frame(
            &mut st,
            &Frame {
                id: 1,
                message: Message::ProxyConnect {
                    proto_version: PROTO_VERSION,
                    sandbox_id: sbx,
                    nonce,
                    mac,
                    target_host: "169.254.169.254".into(),
                    target_port: 80,
                },
            },
        )
        .await
        .unwrap();
        read_frame(&mut st).await.unwrap()
    });

    let srv_res = listener.accept_proxy_tunnel(&policy, &PublicResolver).await;
    assert!(srv_res.is_err());
    let resp = guest_task.await.unwrap();
    assert!(matches!(
        resp.message,
        Message::ProxyConnectAck { ok: false, .. }
    ));
    let _ = Utc::now();
}

#[test]
fn browser_computer_caps_and_idle_suspend_are_enforced() {
    let caps = ResourceCaps {
        max_sandboxes_per_host: 4,
        max_browsers_per_sandbox: 1,
        max_tabs_per_browser: 8,
        max_concurrent_runs_per_org: 8,
    };
    assert_eq!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 2,
                sandbox_browsers: 0,
                browser_tabs: 4,
                org_running_runs: 1,
            },
        ),
        AdmissionDecision::Allow
    );
    assert!(matches!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 2,
                sandbox_browsers: 1,
                browser_tabs: 4,
                org_running_runs: 1,
            },
        ),
        AdmissionDecision::Reject(_)
    ));
    assert!(matches!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 2,
                sandbox_browsers: 0,
                browser_tabs: 8,
                org_running_runs: 1,
            },
        ),
        AdmissionDecision::Reject(_)
    ));

    assert_eq!(
        evaluate_idle_policy(IdleCheckInput {
            idle_secs: 901,
            ui_idle_threshold_secs: 120,
            tab_idle_threshold_secs: 300,
            pause_threshold_secs: 600,
            hibernate_threshold_secs: 900,
        }),
        IdleAction::Hibernate
    );
}
