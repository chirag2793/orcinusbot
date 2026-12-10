use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uggla_core::policy::{EnterprisePolicyLock, Surface, may_use_surface};
use uggla_core::{OrgId, SandboxId};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuClass {
    None,
    HostStt,
    GuestNvidia,
    GuestVfio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuIsolationKind {
    ContainerNvidia,
    KataVfio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuDeviceState {
    Free,
    Assigned,
    Faulty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriverKind {
    Firecracker,
    Container,
    ContainerNvidia,
    KataVfio,
    HyperV,
    Vz,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DriverCapabilities {
    pub gpu: bool,
    pub gpu_classes: Vec<GpuClass>,
}

impl DriverKind {
    /// Type-level / static driver capability matrix (`R1`).
    /// Firecracker NEVER exposes GPU capability.
    #[must_use]
    pub fn capabilities(self) -> DriverCapabilities {
        match self {
            Self::Firecracker | Self::Container | Self::HyperV | Self::Vz => DriverCapabilities {
                gpu: false,
                gpu_classes: Vec::new(),
            },
            Self::ContainerNvidia => DriverCapabilities {
                gpu: true,
                gpu_classes: vec![GpuClass::GuestNvidia],
            },
            Self::KataVfio => DriverCapabilities {
                gpu: true,
                gpu_classes: vec![GpuClass::GuestVfio],
            },
        }
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GpuPlacementError {
    #[error("guest GPU surface is locked by enterprise policy")]
    PolicyLocked,
    #[error("guest GPU requires explicit user opt-in")]
    NotOptedIn,
    #[error("driver {0:?} does not support GPU workloads")]
    DriverDoesNotSupportGpu(DriverKind),
    #[error("host-only GPU class HostStt must never enter a guest sandbox")]
    HostOnlyClassNotGuestAdmissible,
    #[error("GPU class None does not request a GPU device")]
    NoGpuRequested,
    #[error("multi-tenant GPU pools are forbidden")]
    MultiTenantPoolForbidden,
    #[error("no eligible free GPU device available for class {0:?}")]
    NoEligibleDevice(GpuClass),
    #[error("GPU device {0} not found")]
    DeviceNotFound(Uuid),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuPool {
    pub id: Uuid,
    pub name: String,
    pub isolation_kind: GpuIsolationKind,
    pub gpu_class: GpuClass,
    pub multi_tenant: bool,
    pub dedicated_org_id: Option<OrgId>,
}

impl GpuPool {
    pub fn new_dedicated(
        id: Uuid,
        name: impl Into<String>,
        isolation_kind: GpuIsolationKind,
        gpu_class: GpuClass,
        dedicated_org_id: Option<OrgId>,
    ) -> Result<Self, GpuPlacementError> {
        match (gpu_class, isolation_kind) {
            (GpuClass::GuestNvidia, GpuIsolationKind::ContainerNvidia)
            | (GpuClass::GuestVfio, GpuIsolationKind::KataVfio) => {}
            (GpuClass::HostStt, _) => {
                return Err(GpuPlacementError::HostOnlyClassNotGuestAdmissible);
            }
            (GpuClass::None, _) => return Err(GpuPlacementError::NoGpuRequested),
            _ => return Err(GpuPlacementError::NoEligibleDevice(gpu_class)),
        }
        Ok(Self {
            id,
            name: name.into(),
            isolation_kind,
            gpu_class,
            multi_tenant: false,
            dedicated_org_id,
        })
    }

    pub fn validate(&self) -> Result<(), GpuPlacementError> {
        if self.multi_tenant {
            return Err(GpuPlacementError::MultiTenantPoolForbidden);
        }
        match (self.gpu_class, self.isolation_kind) {
            (GpuClass::GuestNvidia, GpuIsolationKind::ContainerNvidia)
            | (GpuClass::GuestVfio, GpuIsolationKind::KataVfio) => Ok(()),
            (GpuClass::HostStt, _) => Err(GpuPlacementError::HostOnlyClassNotGuestAdmissible),
            (GpuClass::None, _) => Err(GpuPlacementError::NoGpuRequested),
            _ => Err(GpuPlacementError::NoEligibleDevice(self.gpu_class)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuDevice {
    pub id: Uuid,
    pub pool_id: Uuid,
    pub host_id: Uuid,
    pub vendor: String,
    pub model: String,
    pub mem_mb: u32,
    pub state: GpuDeviceState,
    pub active_org_id: Option<OrgId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuJobRequest {
    pub sandbox_id: SandboxId,
    pub org_id: OrgId,
    pub gpu_class: GpuClass,
    pub min_mem_mb: u32,
    pub driver_kind: DriverKind,
    pub user_opted_in: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuAssignment {
    pub sandbox_id: SandboxId,
    pub org_id: OrgId,
    pub pool_id: Uuid,
    pub host_id: Uuid,
    pub device_id: Uuid,
    pub isolation_kind: GpuIsolationKind,
}

/// Abstracts GPU device-reset hygiene (`nvidia-smi --gpu-reset` or VFIO FLR) between jobs/tenants.
pub trait DeviceResetter: Send + Sync {
    fn reset_device(&self, device_id: Uuid, isolation: GpuIsolationKind) -> Result<(), String>;
}

#[derive(Debug, Default)]
pub struct CleanDeviceResetter;

impl DeviceResetter for CleanDeviceResetter {
    fn reset_device(&self, _device_id: Uuid, _isolation: GpuIsolationKind) -> Result<(), String> {
        Ok(())
    }
}

/// Hardened runtime configuration emitted for `ContainerNvidia` and `KataVfio` pools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuPoolLaunchSpec {
    pub isolation_kind: GpuIsolationKind,
    pub device_id: Uuid,
    pub nvidia_visible_devices: Option<String>,
    pub vfio_pci_bdf: Option<String>,
    pub non_root_uid_gid: String,
    pub cap_drop_all: bool,
}

impl GpuPoolLaunchSpec {
    #[must_use]
    pub fn for_assignment(assignment: &GpuAssignment, pci_bdf: Option<String>) -> Self {
        match assignment.isolation_kind {
            GpuIsolationKind::ContainerNvidia => Self {
                isolation_kind: GpuIsolationKind::ContainerNvidia,
                device_id: assignment.device_id,
                nvidia_visible_devices: Some(assignment.device_id.to_string()),
                vfio_pci_bdf: None,
                non_root_uid_gid: "65534:65534".into(),
                cap_drop_all: true,
            },
            GpuIsolationKind::KataVfio => Self {
                isolation_kind: GpuIsolationKind::KataVfio,
                device_id: assignment.device_id,
                nvidia_visible_devices: None,
                vfio_pci_bdf: pci_bdf.or_else(|| Some("0000:01:00.0".into())),
                non_root_uid_gid: "65534:65534".into(),
                cap_drop_all: true,
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct GpuScheduler {
    pools: BTreeMap<Uuid, GpuPool>,
    devices: BTreeMap<Uuid, GpuDevice>,
}

impl GpuScheduler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_pool(&mut self, pool: GpuPool) -> Result<(), GpuPlacementError> {
        pool.validate()?;
        self.pools.insert(pool.id, pool);
        Ok(())
    }

    pub fn register_device(&mut self, device: GpuDevice) -> Result<(), GpuPlacementError> {
        let pool = self
            .pools
            .get(&device.pool_id)
            .ok_or(GpuPlacementError::NoEligibleDevice(GpuClass::None))?;
        pool.validate()?;
        self.devices.insert(device.id, device);
        Ok(())
    }

    #[must_use]
    pub fn device(&self, device_id: Uuid) -> Option<&GpuDevice> {
        self.devices.get(&device_id)
    }

    /// Places a GPU job strictly onto an eligible dedicated single-tenant GPU pool host (`SC-001`).
    pub fn place(
        &mut self,
        req: &GpuJobRequest,
        lock: &EnterprisePolicyLock,
    ) -> Result<GpuAssignment, GpuPlacementError> {
        match req.gpu_class {
            GpuClass::None => return Err(GpuPlacementError::NoGpuRequested),
            GpuClass::HostStt => return Err(GpuPlacementError::HostOnlyClassNotGuestAdmissible),
            GpuClass::GuestNvidia | GpuClass::GuestVfio => {}
        }

        match may_use_surface(lock, Surface::GuestGpu, req.user_opted_in) {
            Err(_) => return Err(GpuPlacementError::PolicyLocked),
            Ok(false) => return Err(GpuPlacementError::NotOptedIn),
            Ok(true) => {}
        }

        let caps = req.driver_kind.capabilities();
        if !caps.gpu || !caps.gpu_classes.contains(&req.gpu_class) {
            return Err(GpuPlacementError::DriverDoesNotSupportGpu(req.driver_kind));
        }

        // Compute which hosts currently have an active assignment to a DIFFERENT org, so a
        // host is never shared across tenants even if multiple devices exist on one host.
        let mut host_org_busy: BTreeMap<Uuid, OrgId> = BTreeMap::new();
        for dev in self.devices.values() {
            if dev.state == GpuDeviceState::Assigned
                && let Some(org) = dev.active_org_id
            {
                host_org_busy.insert(dev.host_id, org);
            }
        }

        let mut chosen_id = None;
        let mut chosen_iso = None;
        for dev in self.devices.values() {
            if dev.state != GpuDeviceState::Free || dev.mem_mb < req.min_mem_mb {
                continue;
            }
            let Some(pool) = self.pools.get(&dev.pool_id) else {
                continue;
            };
            if pool.multi_tenant || pool.validate().is_err() || pool.gpu_class != req.gpu_class {
                continue;
            }
            if let Some(ded_org) = pool.dedicated_org_id
                && ded_org != req.org_id
            {
                continue;
            }
            if let Some(&busy_org) = host_org_busy.get(&dev.host_id)
                && busy_org != req.org_id
            {
                continue;
            }
            chosen_id = Some(dev.id);
            chosen_iso = Some(pool.isolation_kind);
            break;
        }

        let dev_id = chosen_id.ok_or(GpuPlacementError::NoEligibleDevice(req.gpu_class))?;
        let isolation_kind =
            chosen_iso.ok_or(GpuPlacementError::NoEligibleDevice(req.gpu_class))?;
        let dev = self
            .devices
            .get_mut(&dev_id)
            .ok_or(GpuPlacementError::DeviceNotFound(dev_id))?;
        dev.state = GpuDeviceState::Assigned;
        dev.active_org_id = Some(req.org_id);

        Ok(GpuAssignment {
            sandbox_id: req.sandbox_id,
            org_id: req.org_id,
            pool_id: dev.pool_id,
            host_id: dev.host_id,
            device_id: dev.id,
            isolation_kind,
        })
    }

    pub fn mark_faulty(&mut self, device_id: Uuid) -> Result<(), GpuPlacementError> {
        let dev = self
            .devices
            .get_mut(&device_id)
            .ok_or(GpuPlacementError::DeviceNotFound(device_id))?;
        dev.state = GpuDeviceState::Faulty;
        dev.active_org_id = None;
        Ok(())
    }

    /// Releases a GPU device and runs reset hygiene. If reset fails, the device is
    /// marked `Faulty` fail-closed so no subsequent job/tenant can inherit dirty state.
    pub fn release_and_reset(
        &mut self,
        device_id: Uuid,
        resetter: &dyn DeviceResetter,
    ) -> Result<GpuDeviceState, GpuPlacementError> {
        let pool_id = self
            .devices
            .get(&device_id)
            .ok_or(GpuPlacementError::DeviceNotFound(device_id))?
            .pool_id;
        let iso = self
            .pools
            .get(&pool_id)
            .map(|p| p.isolation_kind)
            .unwrap_or(GpuIsolationKind::KataVfio);

        let next_state = match resetter.reset_device(device_id, iso) {
            Ok(()) => GpuDeviceState::Free,
            Err(_) => GpuDeviceState::Faulty,
        };
        let dev = self
            .devices
            .get_mut(&device_id)
            .ok_or(GpuPlacementError::DeviceNotFound(device_id))?;
        dev.state = next_state;
        dev.active_org_id = None;
        Ok(next_state)
    }
}
