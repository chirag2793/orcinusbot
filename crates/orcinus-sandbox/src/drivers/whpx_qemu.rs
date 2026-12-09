use std::collections::BTreeMap;

use async_trait::async_trait;
use orcinus_core::SandboxId;

use crate::driver::{DriverError, IsolationKind, SandboxDriver, SandboxSpec};
use crate::drivers::{DriverIsolationMetadata, ManagedDriverCore, OsDriverBackend};
use crate::protocol::{ExecResult, HealthResult};

/// Optional Windows Hypervisor Platform (WHPX) + QEMU driver providing full kernel isolation
/// on Windows Home editions without Hyper-V management cmdlets.
pub struct WhpxQemuDriver<B> {
    qemu_bin: String,
    core: ManagedDriverCore<B>,
}

impl<B> WhpxQemuDriver<B> {
    #[must_use]
    pub fn with_backend(qemu_bin: String, backend: B) -> Self {
        Self {
            qemu_bin,
            core: ManagedDriverCore::new(backend),
        }
    }

    #[must_use]
    pub fn qemu_bin(&self) -> &str {
        &self.qemu_bin
    }

    #[must_use]
    pub fn isolation_metadata(&self) -> DriverIsolationMetadata {
        DriverIsolationMetadata {
            driver_name: "whpx_qemu".into(),
            host_os: "windows".into(),
            kind: IsolationKind::MicroVm,
            weaker_isolation_warning: None,
        }
    }
}

#[async_trait]
impl<B: OsDriverBackend> SandboxDriver for WhpxQemuDriver<B> {
    async fn create(&self, spec: SandboxSpec) -> Result<(), DriverError> {
        self.core.create(spec).await
    }

    async fn start(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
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
        self.core.put_file(sandbox_id, rel_path, data).await
    }

    async fn get_file(
        &self,
        sandbox_id: SandboxId,
        rel_path: &str,
    ) -> Result<Vec<u8>, DriverError> {
        self.core.get_file(sandbox_id, rel_path).await
    }

    async fn screenshot(&self, sandbox_id: SandboxId) -> Result<Vec<u8>, DriverError> {
        self.core.screenshot(sandbox_id).await
    }

    async fn health(&self, sandbox_id: SandboxId) -> Result<HealthResult, DriverError> {
        self.core.health(sandbox_id).await
    }
}
