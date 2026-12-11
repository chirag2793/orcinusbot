use std::collections::BTreeMap;

use async_trait::async_trait;
use uggla_core::SandboxId;
use uggla_core::policy::{EnterprisePolicyLock, Surface, may_use_surface};

use crate::driver::{DriverError, IsolationKind, SandboxDriver, SandboxSpec};
use crate::drivers::{DriverIsolationMetadata, ManagedDriverCore, OsDriverBackend};
use crate::gpu::DriverCapabilities;
use crate::protocol::{ExecResult, HealthResult};

/// Opt-in Windows guest desktop driver (`011` US2 / R2) enforcing `EnterprisePolicyLock`,
/// user opt-in, and Windows licence/ISO acknowledgement (never redistributing Windows).
pub struct WindowsGuestDriver<B> {
    vm_prefix: String,
    policy_lock: EnterprisePolicyLock,
    opted_in: bool,
    user_supplied_license: bool,
    core: ManagedDriverCore<B>,
}

impl<B> WindowsGuestDriver<B> {
    #[must_use]
    pub fn new(
        vm_prefix: String,
        policy_lock: EnterprisePolicyLock,
        opted_in: bool,
        user_supplied_license: bool,
        backend: B,
    ) -> Self {
        Self {
            vm_prefix,
            policy_lock,
            opted_in,
            user_supplied_license,
            core: ManagedDriverCore::new(backend),
        }
    }

    #[must_use]
    pub fn vm_prefix(&self) -> &str {
        &self.vm_prefix
    }

    #[must_use]
    pub fn isolation_metadata(&self) -> DriverIsolationMetadata {
        DriverIsolationMetadata {
            driver_name: "hyperv-windows-guest".into(),
            host_os: "windows".into(),
            kind: IsolationKind::MicroVm,
            weaker_isolation_warning: None,
        }
    }

    fn check_gate(&self) -> Result<(), DriverError> {
        match may_use_surface(&self.policy_lock, Surface::WindowsGuest, self.opted_in) {
            Err(_) => {
                return Err(DriverError::Runtime(
                    "windows_guest is locked by enterprise policy".into(),
                ));
            }
            Ok(false) => {
                return Err(DriverError::Runtime(
                    "windows_guest is off by default and requires explicit opt-in".into(),
                ));
            }
            Ok(true) => {}
        }
        if !self.user_supplied_license {
            return Err(DriverError::Runtime(
                "user-supplied Windows licence/ISO required (Uggla never redistributes Windows)"
                    .into(),
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl<B: OsDriverBackend> SandboxDriver for WindowsGuestDriver<B> {
    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities::default()
    }

    async fn create(&self, spec: SandboxSpec) -> Result<(), DriverError> {
        self.check_gate()?;
        self.core.create(spec).await
    }

    async fn start(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
        self.check_gate()?;
        self.core.start(sandbox_id).await
    }

    async fn stop(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
        self.core.stop(sandbox_id).await
    }

    async fn destroy(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
        self.core.destroy(sandbox_id).await
    }

    async fn exec(
        &self,
        sandbox_id: SandboxId,
        cmd: &str,
        args: &[String],
        env: BTreeMap<String, String>,
        cwd: Option<String>,
        timeout_ms: u64,
        stdin: Option<Vec<u8>>,
    ) -> Result<ExecResult, DriverError> {
        self.check_gate()?;
        self.core
            .exec(sandbox_id, cmd, args, env, cwd, timeout_ms, stdin)
            .await
    }

    async fn put_file(
        &self,
        sandbox_id: SandboxId,
        rel_path: &str,
        data: &[u8],
    ) -> Result<(), DriverError> {
        self.check_gate()?;
        self.core.put_file(sandbox_id, rel_path, data).await
    }

    async fn get_file(
        &self,
        sandbox_id: SandboxId,
        rel_path: &str,
    ) -> Result<Vec<u8>, DriverError> {
        self.check_gate()?;
        self.core.get_file(sandbox_id, rel_path).await
    }

    async fn screenshot(&self, sandbox_id: SandboxId) -> Result<Vec<u8>, DriverError> {
        self.check_gate()?;
        self.core.screenshot(sandbox_id).await
    }

    async fn health(&self, sandbox_id: SandboxId) -> Result<HealthResult, DriverError> {
        self.check_gate()?;
        self.core.health(sandbox_id).await
    }
}
