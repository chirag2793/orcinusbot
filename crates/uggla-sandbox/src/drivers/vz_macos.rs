use std::collections::BTreeMap;

use async_trait::async_trait;
use uggla_core::SandboxId;
use uggla_core::policy::{EnterprisePolicyLock, Surface, may_use_surface};

use crate::driver::{DriverError, IsolationKind, SandboxDriver, SandboxSpec};
use crate::drivers::{DriverIsolationMetadata, ManagedDriverCore, OsDriverBackend};
use crate::gpu::DriverCapabilities;
use crate::protocol::{ExecResult, HealthResult};

/// Opt-in macOS guest desktop driver (`011` US2 / R3) via Virtualization.framework.
/// Refuses non-Apple-Silicon hardware and enforces `EnterprisePolicyLock`.
pub struct MacosGuestDriver<B> {
    helper_bin: String,
    policy_lock: EnterprisePolicyLock,
    opted_in: bool,
    is_apple_silicon_host: bool,
    core: ManagedDriverCore<B>,
}

impl<B> MacosGuestDriver<B> {
    #[must_use]
    pub fn new(
        helper_bin: String,
        policy_lock: EnterprisePolicyLock,
        opted_in: bool,
        is_apple_silicon_host: bool,
        backend: B,
    ) -> Self {
        Self {
            helper_bin,
            policy_lock,
            opted_in,
            is_apple_silicon_host,
            core: ManagedDriverCore::new(backend),
        }
    }

    #[must_use]
    pub fn helper_bin(&self) -> &str {
        &self.helper_bin
    }

    #[must_use]
    pub fn isolation_metadata(&self) -> DriverIsolationMetadata {
        DriverIsolationMetadata {
            driver_name: "vz-macos-guest".into(),
            host_os: "macos".into(),
            kind: IsolationKind::MicroVm,
            weaker_isolation_warning: None,
        }
    }

    fn check_gate(&self) -> Result<(), DriverError> {
        match may_use_surface(&self.policy_lock, Surface::MacosGuest, self.opted_in) {
            Err(_) => {
                return Err(DriverError::Runtime(
                    "macos_guest is locked by enterprise policy".into(),
                ));
            }
            Ok(false) => {
                return Err(DriverError::Runtime(
                    "macos_guest is off by default and requires explicit opt-in".into(),
                ));
            }
            Ok(true) => {}
        }
        if !self.is_apple_silicon_host {
            return Err(DriverError::Runtime(
                "macos_guest requires Apple Silicon hardware (Virtualization.framework)".into(),
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl<B: OsDriverBackend> SandboxDriver for MacosGuestDriver<B> {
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
