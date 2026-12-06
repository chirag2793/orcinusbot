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
}

/// Risky client or marketplace surfaces controlled by enterprise policy locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Surface {
    LocalPc,
    ChromeExt,
    UnverifiedMarketplace,
    CloudStt,
}

/// Local user opt-in settings. Risky surfaces default to `false` (off).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalSurfaceSettings {
    pub local_pc_enabled: bool,
    pub chrome_ext_enabled: bool,
    pub cloud_stt_enabled: bool,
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
