use std::collections::BTreeMap;

use async_trait::async_trait;
use thiserror::Error;
use tokio::sync::Mutex;
use uggla_core::SandboxId;
use uggla_sandbox::driver::{DriverError, SandboxSpec};
use uggla_sandbox::drivers::OsDriverBackend;
use uggla_sandbox::protocol::{ExecResult, HealthResult, ProtocolErrorCode};

/// Apple macOS Software License Agreement allows at most 2 concurrent macOS VMs per Apple host.
pub const APPLE_EULA_MAX_VMS: usize = 2;

const STUB_PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MacosHardwareError {
    #[error(
        "macOS guests require Apple Silicon hardware (got {os}/{arch}, is_apple={is_apple_hardware})"
    )]
    NonAppleSiliconHost {
        os: String,
        arch: String,
        is_apple_hardware: bool,
    },
    #[error("Apple EULA permits at most {APPLE_EULA_MAX_VMS} concurrent macOS VMs")]
    EulaVmLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostArchProbe {
    pub os: String,
    pub arch: String,
    pub is_apple_hardware: bool,
}

impl HostArchProbe {
    #[must_use]
    pub fn current() -> Self {
        Self {
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            is_apple_hardware: cfg!(all(target_os = "macos", target_arch = "aarch64")),
        }
    }
}

/// Hardware gate refusing macOS guests on non-Apple-Silicon hardware (`R3`, `T016`).
pub fn verify_apple_silicon_host(probe: &HostArchProbe) -> Result<(), MacosHardwareError> {
    if probe.os == "macos" && probe.arch == "aarch64" && probe.is_apple_hardware {
        Ok(())
    } else {
        Err(MacosHardwareError::NonAppleSiliconHost {
            os: probe.os.clone(),
            arch: probe.arch.clone(),
            is_apple_hardware: probe.is_apple_hardware,
        })
    }
}

#[derive(Default)]
pub struct MacosGuestBackend {
    files: Mutex<BTreeMap<SandboxId, BTreeMap<String, Vec<u8>>>>,
    crashed: Mutex<bool>,
}

impl MacosGuestBackend {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn simulate_crash(&self, crashed: bool) {
        *self.crashed.lock().await = crashed;
    }

    async fn check_alive(&self) -> Result<(), DriverError> {
        if *self.crashed.lock().await {
            return Err(DriverError::Disconnected);
        }
        Ok(())
    }
}

#[async_trait]
impl OsDriverBackend for MacosGuestBackend {
    async fn provision(&self, spec: &SandboxSpec) -> Result<(), DriverError> {
        self.check_alive().await?;
        let mut map = self.files.lock().await;
        if map.len() >= APPLE_EULA_MAX_VMS {
            return Err(DriverError::Runtime(
                MacosHardwareError::EulaVmLimitExceeded.to_string(),
            ));
        }
        map.insert(spec.sandbox_id, BTreeMap::new());
        Ok(())
    }

    async fn boot(&self, _sandbox_id: SandboxId) -> Result<(), DriverError> {
        self.check_alive().await
    }

    async fn shutdown(&self, _sandbox_id: SandboxId) -> Result<(), DriverError> {
        Ok(())
    }

    async fn teardown(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
        self.files.lock().await.remove(&sandbox_id);
        Ok(())
    }

    async fn run_exec(
        &self,
        _sandbox_id: SandboxId,
        cmd: &str,
        args: &[String],
        _env: &BTreeMap<String, String>,
        _cwd: Option<&str>,
        _timeout_ms: u64,
        _stdin: Option<&[u8]>,
    ) -> Result<ExecResult, DriverError> {
        self.check_alive().await?;
        Ok(ExecResult {
            exit_code: 0,
            stdout: format!("macos:{cmd} {}", args.join(" ")).into_bytes(),
            stderr: Vec::new(),
            truncated: false,
        })
    }

    async fn write_file(
        &self,
        sandbox_id: SandboxId,
        rel_path: &str,
        data: &[u8],
    ) -> Result<(), DriverError> {
        self.check_alive().await?;
        let mut map = self.files.lock().await;
        let files = map
            .get_mut(&sandbox_id)
            .ok_or(DriverError::NotFound(sandbox_id))?;
        files.insert(rel_path.to_string(), data.to_vec());
        Ok(())
    }

    async fn read_file(
        &self,
        sandbox_id: SandboxId,
        rel_path: &str,
    ) -> Result<Vec<u8>, DriverError> {
        self.check_alive().await?;
        let map = self.files.lock().await;
        let files = map
            .get(&sandbox_id)
            .ok_or(DriverError::NotFound(sandbox_id))?;
        files
            .get(rel_path)
            .cloned()
            .ok_or_else(|| DriverError::Protocol {
                code: ProtocolErrorCode::Io,
                message: format!("missing file {rel_path}"),
            })
    }

    async fn capture_screen(&self, _sandbox_id: SandboxId) -> Result<Vec<u8>, DriverError> {
        self.check_alive().await?;
        Ok(STUB_PNG_1X1.to_vec())
    }

    async fn probe_health(&self, _sandbox_id: SandboxId) -> Result<HealthResult, DriverError> {
        self.check_alive().await?;
        Ok(HealthResult {
            uptime_secs: 1,
            load_avg_1m: 0.1,
            disk_free_bytes: 512 * 1024 * 1024,
        })
    }
}
