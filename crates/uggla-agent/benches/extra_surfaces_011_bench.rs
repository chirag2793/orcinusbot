use std::hint::black_box;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use criterion::{Criterion, criterion_group, criterion_main};
use ed25519_dalek::SigningKey;
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings};
use uggla_core::{OrgId, SandboxId};
use uggla_extdriver::{
    ExtActionKind, ExtApprovalGate, ExtDecision, ExtMessage, NativeMessagingHost, PairingRegistry,
};
use uggla_sandbox::gpu::{
    CleanDeviceResetter, DriverKind, GpuClass, GpuDevice, GpuDeviceState, GpuIsolationKind,
    GpuJobRequest, GpuPool, GpuScheduler,
};
use uuid::Uuid;

struct BenchExtGate;

#[async_trait]
impl ExtApprovalGate for BenchExtGate {
    async fn approve_action(
        &self,
        _bot_id: Uuid,
        _tab_id: u64,
        _origin: &str,
        _action: ExtActionKind,
    ) -> Result<ExtDecision, String> {
        Ok(ExtDecision::AllowOnce)
    }
}

fn bench_gpu_placement_latency(c: &mut Criterion) {
    let org_id = OrgId::new();
    let pool_id = Uuid::new_v4();
    let host_id = Uuid::new_v4();
    let dev_id = Uuid::new_v4();
    let unlocked = EnterprisePolicyLock::default();

    let mut sched = GpuScheduler::new();
    sched
        .register_pool(
            GpuPool::new_dedicated(
                pool_id,
                "vfio-bench",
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
            host_id,
            vendor: "nvidia".into(),
            model: "L4".into(),
            mem_mb: 24576,
            state: GpuDeviceState::Free,
            active_org_id: None,
        })
        .unwrap();

    c.bench_function("gpu_placement_latency", |b| {
        b.iter(|| {
            let req = GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id,
                gpu_class: GpuClass::GuestVfio,
                min_mem_mb: 8192,
                driver_kind: DriverKind::KataVfio,
                user_opted_in: true,
            };
            let assign = sched.place(black_box(&req), &unlocked).unwrap();
            let _ = sched
                .release_and_reset(assign.device_id, &CleanDeviceResetter)
                .unwrap();
        });
    });
}

fn bench_extension_action_roundtrip(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (host, pairing_id) = rt.block_on(async {
        let key = SigningKey::from_bytes(&[0x33u8; 32]);
        let registry = PairingRegistry::new(["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string()]);
        registry
            .create_challenge(Uuid::new_v4(), "BENCH".into(), 300, Utc::now())
            .await;
        let paired = registry
            .complete_pairing(
                "BENCH",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "chrome",
                key.verifying_key().as_bytes(),
                Utc::now(),
            )
            .await
            .unwrap();
        let host = NativeMessagingHost::new(
            registry,
            EnterprisePolicyLock::default(),
            LocalSurfaceSettings {
                chrome_ext_enabled: true,
                ..Default::default()
            },
            Arc::new(BenchExtGate),
        );
        (host, paired.id)
    });

    c.bench_function("extension_action_roundtrip", |b| {
        b.iter(|| {
            let res = rt.block_on(host.handle_message(ExtMessage::Act {
                request_id: Uuid::new_v4(),
                pairing_id,
                tab_id: 1,
                origin: "https://example.com".into(),
                action: ExtActionKind::SnapshotTab,
                payload: serde_json::json!({}),
            }));
            black_box(res);
        });
    });
}

criterion_group!(
    benches,
    bench_gpu_placement_latency,
    bench_extension_action_roundtrip
);
criterion_main!(benches);
