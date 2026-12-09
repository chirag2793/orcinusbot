use std::collections::BTreeMap;

use async_trait::async_trait;
use orcinus_core::SandboxId;

use crate::driver::{DriverError, IsolationKind, SandboxDriver, SandboxSpec};
use crate::drivers::{DriverIsolationMetadata, ManagedDriverCore, OsDriverBackend};
use crate::protocol::{ExecResult, HealthResult};

pub const WSL2_WEAKER_ISOLATION_LABEL: &str =
    "Shared WSL2 Linux kernel (weaker isolation than dedicated VM)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wsl2Config {
    pub distro_name: String,
    pub automount_enabled: bool,
    pub interop_enabled: bool,
}

impl Wsl2Config {
    #[must_use]
    pub fn hardened(distro_name: impl Into<String>) -> Self {
        Self {
            distro_name: distro_name.into(),
            automount_enabled: false,
            interop_enabled: false,
        }
    }
}

/// Validates that `/etc/wsl.conf` explicitly disables Windows drive automount and interop.
pub fn validate_wsl_conf(content: &str) -> Result<(), DriverError> {
    let mut section = String::new();
    let mut automount_false = false;
    let mut interop_false = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_ascii_lowercase();
            continue;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case("enabled")
        {
            let val = v.trim();
            match section.as_str() {
                "automount" if val.eq_ignore_ascii_case("false") => automount_false = true,
                "automount" => {
                    return Err(DriverError::Runtime(
                        "wsl.conf [automount] enabled must be false".into(),
                    ));
                }
                "interop" if val.eq_ignore_ascii_case("false") => interop_false = true,
                "interop" => {
                    return Err(DriverError::Runtime(
                        "wsl.conf [interop] enabled must be false".into(),
                    ));
                }
                _ => {}
            }
        }
    }

    if !automount_false || !interop_false {
        return Err(DriverError::Runtime(
            "wsl.conf must explicitly set enabled=false for [automount] and [interop]".into(),
        ));
    }
    Ok(())
}

/// Windows WSL2 driver importing dedicated `orcinus-guest` distribution.
/// Documents weaker isolation (shared WSL2 kernel across distros unless Hyper-V/WHPX used).
pub struct Wsl2Driver<B> {
    config: Wsl2Config,
    core: ManagedDriverCore<B>,
}

impl<B> Wsl2Driver<B> {
    pub fn with_backend(config: Wsl2Config, backend: B) -> Result<Self, DriverError> {
        if config.automount_enabled || config.interop_enabled {
            return Err(DriverError::Runtime(
                "Wsl2Config refuses enabled automount or Windows interop".into(),
            ));
        }
        Ok(Self {
            config,
            core: ManagedDriverCore::new(backend),
        })
    }

    #[must_use]
    pub fn config(&self) -> &Wsl2Config {
        &self.config
    }

    #[must_use]
    pub fn isolation_metadata(&self) -> DriverIsolationMetadata {
        DriverIsolationMetadata {
            driver_name: "wsl2".into(),
            host_os: "windows".into(),
            kind: IsolationKind::Container,
            weaker_isolation_warning: Some(WSL2_WEAKER_ISOLATION_LABEL.into()),
        }
    }
}

#[async_trait]
impl<B: OsDriverBackend> SandboxDriver for Wsl2Driver<B> {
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
