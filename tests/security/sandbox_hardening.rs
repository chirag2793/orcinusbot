use std::net::SocketAddr;
use std::path::PathBuf;

use uggla_core::SandboxId;
use uggla_sandbox::container::ContainerDriver;
use uggla_sandbox::driver::{
    IsolationKind, SandboxQuota, SandboxSpec, TenantTrustTier, check_driver_admission,
};
use uggla_sandbox::egress::EgressPolicyConfig;
use uuid::Uuid;

#[test]
fn container_driver_config_enforces_hardening_and_admission_rule() {
    // CHK004: Untrusted public tenants must be refused on container isolation.
    assert!(
        check_driver_admission(TenantTrustTier::UntrustedPublic, IsolationKind::Container).is_err()
    );
    assert!(
        check_driver_admission(TenantTrustTier::StaffDogfood, IsolationKind::Container).is_ok()
    );
    assert!(
        check_driver_admission(TenantTrustTier::SelfHostLocal, IsolationKind::Container).is_ok()
    );
    assert!(
        check_driver_admission(TenantTrustTier::UntrustedPublic, IsolationKind::MicroVm).is_ok()
    );

    let spec = SandboxSpec {
        sandbox_id: SandboxId::new(),
        bot_id: Uuid::new_v4(),
        image: "uggla/guest:s1".into(),
        workspace_dir: PathBuf::from("/var/lib/uggla/ws"),
        channel_dir: PathBuf::from("/run/uggla/sbx/1"),
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 9000)),
        egress_policy: EgressPolicyConfig::default(),
        start_token: [0x55u8; 32],
        quotas: SandboxQuota::default(),
    };

    let cfg = ContainerDriver::build_container_config(&spec);
    assert_eq!(cfg.user.as_deref(), Some("65534:65534"));

    let host = cfg.host_config.expect("host_config");
    assert_eq!(host.cap_drop, Some(vec!["ALL".to_string()]));
    assert_eq!(
        host.security_opt,
        Some(vec!["no-new-privileges:true".to_string()])
    );
    assert_eq!(host.readonly_rootfs, Some(true));
    assert_eq!(host.network_mode.as_deref(), Some("none"));
    assert_eq!(host.memory, Some(spec.quotas.memory_bytes as i64));
    assert_eq!(host.pids_limit, Some(spec.quotas.pids_limit));
    assert!(host.nano_cpus.unwrap_or_default() > 0);

    let mounts = host.mounts.expect("mounts");
    assert_eq!(mounts.len(), 2);
    for m in &mounts {
        let target = m.target.as_deref().unwrap_or_default();
        assert!(
            target == "/run/uggla-chan" || target == "/workspace",
            "unexpected host mount target: {target}"
        );
        let source = m.source.as_deref().unwrap_or_default();
        assert!(
            !source.contains("docker.sock"),
            "docker socket mount forbidden"
        );
    }
}
