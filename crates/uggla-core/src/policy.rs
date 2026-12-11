use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Error returned when an enterprise policy lock forbids enabling a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("surface is locked by enterprise policy")]
pub struct Locked;

/// Org-level overrides pushed to managed clients. `true` = surface forcibly disabled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnterprisePolicyLock {
    pub disable_local_pc: bool,
    pub disable_chrome_ext: bool,
    pub require_verified_marketplace: bool,
    pub disable_cloud_stt: bool,
    #[serde(default)]
    pub disable_windows_guest: bool,
    #[serde(default)]
    pub disable_macos_guest: bool,
    #[serde(default)]
    pub disable_guest_gpu: bool,
}

/// Risky client or marketplace surfaces controlled by enterprise policy locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Surface {
    LocalPc,
    ChromeExt,
    UnverifiedMarketplace,
    CloudStt,
    WindowsGuest,
    MacosGuest,
    GuestGpu,
}

impl Surface {
    /// Database identifier in `surface_enablement.surface` (for extra surfaces).
    #[must_use]
    pub const fn as_db_str(self) -> Option<&'static str> {
        match self {
            Self::LocalPc => Some("local_pc"),
            Self::ChromeExt => Some("chrome_ext"),
            Self::WindowsGuest => Some("windows_guest"),
            Self::MacosGuest => Some("macos_guest"),
            Self::GuestGpu => Some("guest_gpu"),
            Self::UnverifiedMarketplace | Self::CloudStt => None,
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "local_pc" => Some(Self::LocalPc),
            "chrome_ext" => Some(Self::ChromeExt),
            "windows_guest" => Some(Self::WindowsGuest),
            "macos_guest" => Some(Self::MacosGuest),
            "guest_gpu" => Some(Self::GuestGpu),
            _ => None,
        }
    }
}

/// Local user opt-in settings. Risky surfaces default to `false` (off).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalSurfaceSettings {
    pub local_pc_enabled: bool,
    pub chrome_ext_enabled: bool,
    pub cloud_stt_enabled: bool,
    #[serde(default)]
    pub windows_guest_enabled: bool,
    #[serde(default)]
    pub macos_guest_enabled: bool,
    #[serde(default)]
    pub guest_gpu_enabled: bool,
}

impl LocalSurfaceSettings {
    /// Returns `true` only if the user opted in locally AND the enterprise lock permits it.
    #[must_use]
    pub const fn is_enabled(&self, surface: Surface, lock: &EnterprisePolicyLock) -> bool {
        if may_enable(lock, surface).is_err() {
            return false;
        }
        match surface {
            Surface::LocalPc => self.local_pc_enabled,
            Surface::ChromeExt => self.chrome_ext_enabled,
            Surface::CloudStt => self.cloud_stt_enabled,
            Surface::WindowsGuest => self.windows_guest_enabled,
            Surface::MacosGuest => self.macos_guest_enabled,
            Surface::GuestGpu => self.guest_gpu_enabled,
            Surface::UnverifiedMarketplace => false,
        }
    }
}

/// Returns `Err(Locked)` if the lock forbids enabling the surface; user preference never overrides.
pub const fn may_enable(lock: &EnterprisePolicyLock, surface: Surface) -> Result<(), Locked> {
    let disabled = match surface {
        Surface::LocalPc => lock.disable_local_pc,
        Surface::ChromeExt => lock.disable_chrome_ext,
        Surface::UnverifiedMarketplace => lock.require_verified_marketplace,
        Surface::CloudStt => lock.disable_cloud_stt,
        Surface::WindowsGuest => lock.disable_windows_guest,
        Surface::MacosGuest => lock.disable_macos_guest,
        Surface::GuestGpu => lock.disable_guest_gpu,
    };
    if disabled { Err(Locked) } else { Ok(()) }
}

/// Evaluates whether a surface may be used given the enterprise lock and a user opt-in flag.
pub const fn may_use_surface(
    lock: &EnterprisePolicyLock,
    surface: Surface,
    user_opted_in: bool,
) -> Result<bool, Locked> {
    match may_enable(lock, surface) {
        Err(Locked) => Err(Locked),
        Ok(()) => Ok(user_opted_in),
    }
}
