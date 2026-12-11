use proptest::prelude::*;
use uggla_core::policy::EnterprisePolicyLock;
use uggla_core::{OrgId, SandboxId};
use uggla_sandbox::gpu::{
    CleanDeviceResetter, DeviceResetter, DriverKind, GpuClass, GpuDevice, GpuDeviceState,
    GpuIsolationKind, GpuJobRequest, GpuPlacementError, GpuPool, GpuPoolLaunchSpec, GpuScheduler,
};
use uuid::Uuid;

struct FailingResetter;

impl DeviceResetter for FailingResetter {
    fn reset_device(&self, _device_id: Uuid, _isolation: GpuIsolationKind) -> Result<(), String> {
        Err("GPU FLR timeout".into())
    }
}

#[test]
fn gpu_scheduler_enforces_pool_isolation_firecracker_ban_and_reset_hygiene() {
    let org_a = OrgId::new();
    let org_b = OrgId::new();
    let host_nv = Uuid::new_v4();
    let host_vfio = Uuid::new_v4();
    let pool_nv_id = Uuid::new_v4();
    let pool_vfio_id = Uuid::new_v4();
    let dev_nv_1 = Uuid::new_v4();
    let dev_nv_2 = Uuid::new_v4();
    let dev_vfio = Uuid::new_v4();

    // Multi-tenant GPU pool rejected
    let bad_pool = GpuPool {
        id: Uuid::new_v4(),
        name: "bad-multi".into(),
        isolation_kind: GpuIsolationKind::ContainerNvidia,
        gpu_class: GpuClass::GuestNvidia,
        multi_tenant: true,
        dedicated_org_id: None,
    };
    let mut sched = GpuScheduler::new();
    assert_eq!(
        sched.register_pool(bad_pool),
        Err(GpuPlacementError::MultiTenantPoolForbidden)
    );

    sched
        .register_pool(
            GpuPool::new_dedicated(
                pool_nv_id,
                "nv-pool",
                GpuIsolationKind::ContainerNvidia,
                GpuClass::GuestNvidia,
                None,
            )
            .unwrap(),
        )
        .unwrap();
    sched
        .register_pool(
            GpuPool::new_dedicated(
                pool_vfio_id,
                "vfio-pool",
                GpuIsolationKind::KataVfio,
                GpuClass::GuestVfio,
                None,
            )
            .unwrap(),
        )
        .unwrap();

    for (id, pool_id, host_id) in [
        (dev_nv_1, pool_nv_id, host_nv),
        (dev_nv_2, pool_nv_id, host_nv),
        (dev_vfio, pool_vfio_id, host_vfio),
    ] {
        sched
            .register_device(GpuDevice {
                id,
                pool_id,
                host_id,
                vendor: "nvidia".into(),
                model: "L4".into(),
                mem_mb: 24576,
                state: GpuDeviceState::Free,
                active_org_id: None,
            })
            .unwrap();
    }

    let unlocked = EnterprisePolicyLock::default();

    // Firecracker capability set excludes GPU at type/static level
    assert!(!DriverKind::Firecracker.capabilities().gpu);
    assert_eq!(
        sched.place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_a,
                gpu_class: GpuClass::GuestVfio,
                min_mem_mb: 8192,
                driver_kind: DriverKind::Firecracker,
                user_opted_in: true,
            },
            &unlocked,
        ),
        Err(GpuPlacementError::DriverDoesNotSupportGpu(
            DriverKind::Firecracker
        ))
    );

    // HostStt class never enters guest sandboxes
    assert_eq!(
        sched.place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_a,
                gpu_class: GpuClass::HostStt,
                min_mem_mb: 2048,
                driver_kind: DriverKind::ContainerNvidia,
                user_opted_in: true,
            },
            &unlocked,
        ),
        Err(GpuPlacementError::HostOnlyClassNotGuestAdmissible)
    );

    // Default off when user_opted_in == false
    assert_eq!(
        sched.place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_a,
                gpu_class: GpuClass::GuestNvidia,
                min_mem_mb: 8192,
                driver_kind: DriverKind::ContainerNvidia,
                user_opted_in: false,
            },
            &unlocked,
        ),
        Err(GpuPlacementError::NotOptedIn)
    );

    // Policy lock blocks placement
    assert_eq!(
        sched.place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_a,
                gpu_class: GpuClass::GuestNvidia,
                min_mem_mb: 8192,
                driver_kind: DriverKind::ContainerNvidia,
                user_opted_in: true,
            },
            &EnterprisePolicyLock {
                disable_guest_gpu: true,
                ..Default::default()
            },
        ),
        Err(GpuPlacementError::PolicyLocked)
    );

    // Org A places GuestNvidia onto host_nv
    let assign_a = sched
        .place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_a,
                gpu_class: GpuClass::GuestNvidia,
                min_mem_mb: 8192,
                driver_kind: DriverKind::ContainerNvidia,
                user_opted_in: true,
            },
            &unlocked,
        )
        .unwrap();
    assert_eq!(assign_a.host_id, host_nv);
    assert_eq!(assign_a.isolation_kind, GpuIsolationKind::ContainerNvidia);
    let spec_nv = GpuPoolLaunchSpec::for_assignment(&assign_a, None);
    assert!(spec_nv.cap_drop_all);
    assert_eq!(spec_nv.non_root_uid_gid, "65534:65534");

    // Org B cannot land on host_nv while Org A has an active GPU on host_nv (single-tenant host!)
    assert_eq!(
        sched.place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_b,
                gpu_class: GpuClass::GuestNvidia,
                min_mem_mb: 8192,
                driver_kind: DriverKind::ContainerNvidia,
                user_opted_in: true,
            },
            &unlocked,
        ),
        Err(GpuPlacementError::NoEligibleDevice(GpuClass::GuestNvidia))
    );

    // Org B places GuestVfio onto host_vfio
    let assign_b = sched
        .place(
            &GpuJobRequest {
                sandbox_id: SandboxId::new(),
                org_id: org_b,
                gpu_class: GpuClass::GuestVfio,
                min_mem_mb: 16384,
                driver_kind: DriverKind::KataVfio,
                user_opted_in: true,
            },
            &unlocked,
        )
        .unwrap();
    assert_eq!(assign_b.isolation_kind, GpuIsolationKind::KataVfio);

    // Clean reset restores Free and permits Org B to use host_nv afterward
    assert_eq!(
        sched
            .release_and_reset(assign_a.device_id, &CleanDeviceResetter)
            .unwrap(),
        GpuDeviceState::Free
    );

    // Failed reset marks device Faulty fail-closed
    assert_eq!(
        sched
            .release_and_reset(assign_b.device_id, &FailingResetter)
            .unwrap(),
        GpuDeviceState::Faulty
    );
    assert_eq!(
        sched.device(assign_b.device_id).unwrap().state,
        GpuDeviceState::Faulty
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn gpu_jobs_never_land_on_firecracker_or_multi_tenant_pools(
        class in prop_oneof![
            Just(GpuClass::None),
            Just(GpuClass::HostStt),
            Just(GpuClass::GuestNvidia),
            Just(GpuClass::GuestVfio),
        ],
        driver in prop_oneof![
            Just(DriverKind::Firecracker),
            Just(DriverKind::Container),
            Just(DriverKind::ContainerNvidia),
            Just(DriverKind::KataVfio),
            Just(DriverKind::HyperV),
            Just(DriverKind::Vz),
        ],
        locked in any::<bool>(),
        opted_in in any::<bool>(),
    ) {
        let mut sched = GpuScheduler::new();
        let p_nv = Uuid::new_v4();
        let p_vfio = Uuid::new_v4();
        sched.register_pool(GpuPool::new_dedicated(p_nv, "nv", GpuIsolationKind::ContainerNvidia, GpuClass::GuestNvidia, None).unwrap()).unwrap();
        sched.register_pool(GpuPool::new_dedicated(p_vfio, "vfio", GpuIsolationKind::KataVfio, GpuClass::GuestVfio, None).unwrap()).unwrap();
        sched.register_device(GpuDevice {
            id: Uuid::new_v4(), pool_id: p_nv, host_id: Uuid::new_v4(),
            vendor: "nvidia".into(), model: "L4".into(), mem_mb: 24576,
            state: GpuDeviceState::Free, active_org_id: None,
        }).unwrap();
        sched.register_device(GpuDevice {
            id: Uuid::new_v4(), pool_id: p_vfio, host_id: Uuid::new_v4(),
            vendor: "nvidia".into(), model: "L4".into(), mem_mb: 24576,
            state: GpuDeviceState::Free, active_org_id: None,
        }).unwrap();

        let lock = EnterprisePolicyLock { disable_guest_gpu: locked, ..Default::default() };
        let res = sched.place(&GpuJobRequest {
            sandbox_id: SandboxId::new(),
            org_id: OrgId::new(),
            gpu_class: class,
            min_mem_mb: 4096,
            driver_kind: driver,
            user_opted_in: opted_in,
        }, &lock);

        if let Ok(assign) = res {
            prop_assert!(!matches!(driver, DriverKind::Firecracker | DriverKind::Container | DriverKind::HyperV | DriverKind::Vz));
            prop_assert!(!locked && opted_in);
            prop_assert!(matches!(class, GpuClass::GuestNvidia | GpuClass::GuestVfio));
            match class {
                GpuClass::GuestNvidia => prop_assert_eq!(assign.isolation_kind, GpuIsolationKind::ContainerNvidia),
                GpuClass::GuestVfio => prop_assert_eq!(assign.isolation_kind, GpuIsolationKind::KataVfio),
                _ => unreachable!(),
            }
        }
    }
}
