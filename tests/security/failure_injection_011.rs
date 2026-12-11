use std::fs;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use ed25519_dalek::SigningKey;
use tempfile::tempdir;
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings};
use uggla_core::{OrgId, SandboxId};
use uggla_extdriver::{
    ExtActionKind, ExtApprovalGate, ExtDecision, ExtMessage, NativeMessagingHost, PairingRegistry,
};
use uggla_guest_macos::MacosGuestBackend;
use uggla_guest_windows::WindowsGuestBackend;
use uggla_localpc::{
    ApprovalDecision, ConsentAction, ConsentVerifier, GrantMode, LocalPcEngine, LocalPcError,
    LocalPcOpRequest, RootGrant,
};
use uggla_sandbox::driver::{DriverError, SandboxDriver, SandboxQuota, SandboxSpec};
use uggla_sandbox::drivers::hyperv_windows::WindowsGuestDriver;
use uggla_sandbox::drivers::vz_macos::MacosGuestDriver;
use uggla_sandbox::egress::EgressPolicyConfig;
use uggla_sandbox::gpu::{
    DeviceResetter, DriverKind, GpuClass, GpuDevice, GpuDeviceState, GpuIsolationKind,
    GpuJobRequest, GpuPlacementError, GpuPool, GpuScheduler,
};
use uuid::Uuid;

struct StaticLocalConsent;

#[async_trait]
impl ConsentVerifier for StaticLocalConsent {
    async fn request_approval(&self, _action: &ConsentAction) -> Result<ApprovalDecision, String> {
        Ok(ApprovalDecision::ApprovedOnce)
    }
}

struct SlowExtApproval {
    delay: Duration,
}

#[async_trait]
impl ExtApprovalGate for SlowExtApproval {
    async fn approve_action(
        &self,
        _bot_id: Uuid,
        _tab_id: u64,
        _origin: &str,
        _action: ExtActionKind,
    ) -> Result<ExtDecision, String> {
        tokio::time::sleep(self.delay).await;
        Ok(ExtDecision::AllowOnce)
    }
}

struct ResetFailure;

impl DeviceResetter for ResetFailure {
    fn reset_device(&self, _device_id: Uuid, _isolation: GpuIsolationKind) -> Result<(), String> {
        Err("PCIe VFIO FLR timed out".into())
    }
}

#[tokio::test]
async fn failure_injection_011_gpu_fault_ext_disconnect_revoke_and_guest_crash_fail_closed() {
    // 1. GPU fault mid-job + failed reset -> device quarantined as Faulty, next tenant blocked
    let mut sched = GpuScheduler::new();
    let pool_id = Uuid::new_v4();
    let dev_id = Uuid::new_v4();
    sched
        .register_pool(
            GpuPool::new_dedicated(
                pool_id,
                "vfio-pool",
                GpuIsolationKind::KataVfio,
                GpuClass::GuestVfio,
                None,
            )
            .unwrap(),
        )
        .unwrap();
    sched
        .register_device(GpuDevice {
            id: dev_id,
            pool_id,
            host_id: Uuid::new_v4(),
            vendor: "nvidia".into(),
            model: "L4".into(),
            mem_mb: 24576,
            state: GpuDeviceState::Free,
            active_org_id: None,
        })
        .unwrap();

    let unlocked = EnterprisePolicyLock::default();
    let org_a = OrgId::new();
    let org_b = OrgId::new();
    let assign = sched
        .place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_a,
                gpu_class: GpuClass::GuestVfio,
                min_mem_mb: 8192,
                driver_kind: DriverKind::KataVfio,
                user_opted_in: true,
            },
            &unlocked,
        )
        .unwrap();
    assert_eq!(
        sched
            .release_and_reset(assign.device_id, &ResetFailure)
            .unwrap(),
        GpuDeviceState::Faulty
    );
    assert_eq!(
        sched.place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_b,
                gpu_class: GpuClass::GuestVfio,
                min_mem_mb: 8192,
                driver_kind: DriverKind::KataVfio,
                user_opted_in: true,
            },
            &unlocked,
        ),
        Err(GpuPlacementError::NoEligibleDevice(GpuClass::GuestVfio))
    );

    // 2. Extension revoke mid-action cancels in <= 1 s
    let ext_key = SigningKey::from_bytes(&[0x44u8; 32]);
    let registry = PairingRegistry::new(["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string()]);
    registry
        .create_challenge(Uuid::new_v4(), "CODE1".into(), 300, Utc::now())
        .await;
    let paired = registry
        .complete_pairing(
            "CODE1",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "chrome",
            ext_key.verifying_key().as_bytes(),
            Utc::now(),
        )
        .await
        .unwrap();
    let host = Arc::new(NativeMessagingHost::new(
        Arc::clone(&registry),
        unlocked,
        LocalSurfaceSettings {
            chrome_ext_enabled: true,
            ..Default::default()
        },
        Arc::new(SlowExtApproval {
            delay: Duration::from_secs(10),
        }),
    ));
    let host_clone = Arc::clone(&host);
    let pid = paired.id;
    let inflight = tokio::spawn(async move {
        host_clone
            .handle_message(ExtMessage::Act {
                request_id: Uuid::new_v4(),
                pairing_id: pid,
                tab_id: 1,
                origin: "https://example.com".into(),
                action: ExtActionKind::Click,
                payload: serde_json::json!({}),
            })
            .await
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    let revoke_start = Instant::now();
    registry.revoke(pid, Utc::now()).await;
    let ext_res = inflight.await.unwrap();
    assert!(revoke_start.elapsed() < Duration::from_secs(1));
    assert!(matches!(
        ext_res,
        ExtMessage::Error { ref code, .. } if code == "revoked"
    ));

    // 3. Kill-switch revoke during Local-PC write aborts cleanly
    let dir = tempdir().unwrap();
    let root = dir.path().join("localpc");
    fs::create_dir_all(&root).unwrap();
    let engine = Arc::new(LocalPcEngine::new(
        [0x55u8; 32],
        unlocked,
        LocalSurfaceSettings {
            local_pc_enabled: true,
            ..Default::default()
        },
        Arc::new(StaticLocalConsent),
    ));
    let gid = Uuid::new_v4();
    let ks = engine
        .grant_root(RootGrant::new(gid, Uuid::new_v4(), &root, GrantMode::ReadWrite).unwrap())
        .await
        .unwrap();
    ks.revoke();
    assert!(matches!(
        engine
            .execute(
                gid,
                LocalPcOpRequest::WriteFile {
                    rel_path: "abort.txt".into(),
                    bytes: b"hello".to_vec(),
                    requested_scope: None,
                },
            )
            .await,
        Err(LocalPcError::Revoked)
    ));
    assert!(!root.join("abort.txt").exists());

    // 4. Guest agent crashes (Windows & macOS) fail closed with Disconnected
    let spec = SandboxSpec {
        sandbox_id: SandboxId::new(),
        bot_id: Uuid::new_v4(),
        image: "uggla/native:0.11.0".into(),
        workspace_dir: dir.path().join("ws"),
        channel_dir: dir.path().join("ch"),
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 9300)),
        egress_policy: EgressPolicyConfig::default(),
        start_token: [0x11u8; 32],
        quotas: SandboxQuota::default(),
    };

    let win_backend = WindowsGuestBackend::new();
    win_backend.simulate_crash(true).await;
    let win_drv = WindowsGuestDriver::new("W".into(), unlocked, true, true, win_backend);
    assert!(matches!(
        win_drv.create(spec.clone()).await,
        Err(DriverError::Disconnected)
    ));

    let mac_backend = MacosGuestBackend::new();
    mac_backend.simulate_crash(true).await;
    let mac_drv = MacosGuestDriver::new("M".into(), unlocked, true, true, mac_backend);
    assert!(matches!(
        mac_drv.create(spec).await,
        Err(DriverError::Disconnected)
    ));
}
