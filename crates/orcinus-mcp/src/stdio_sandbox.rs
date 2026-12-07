//! Sandboxed stdio MCP server runner (`FR-002`, `R6`).
//!
//! Third-party stdio MCP servers MUST NEVER execute unsandboxed on the host or inherit
//! host/LLM environment credentials. All execution is routed through [`SandboxDriver`]
//! with `network_mode=none` + egress proxy allowlist restricted to manifest `[egress].domains`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use orcinus_core::SandboxId;
use orcinus_sandbox::container::ContainerDriver;
use orcinus_sandbox::driver::{
    IsolationKind, SandboxDriver, SandboxQuota, SandboxSpec, TenantTrustTier, check_driver_admission,
};
use orcinus_sandbox::egress::EgressPolicyConfig;
use orcinus_sandbox::protocol::ExecResult;
use rand::RngCore;
use uuid::Uuid;

use crate::error::McpError;
use crate::manifest::{ConnectorManifest, TransportKind};

const EXTRA_FORBIDDEN_ENV_KEYS: &[&str] = &[
    "DATABASE_URL",
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
];

/// Configuration for running a third-party stdio MCP server strictly inside a sandbox.
#[derive(Debug, Clone)]
pub struct StdioSandboxConfig {
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub allowed_domains: Vec<String>,
    pub sandbox_id: SandboxId,
    pub bot_id: Uuid,
    pub image: String,
    pub workspace_dir: PathBuf,
    pub channel_dir: PathBuf,
    pub egress_proxy_addr: SocketAddr,
    pub tier: TenantTrustTier,
    pub isolation: IsolationKind,
    pub quotas: SandboxQuota,
    pub timeout_ms: u64,
    /// Must always remain `false`; setting `true` is rejected fail-closed.
    pub allow_unsandboxed_host: bool,
}

impl StdioSandboxConfig {
    /// Constructs a sandbox config from a validated stdio [`ConnectorManifest`].
    #[allow(clippy::too_many_arguments)]
    pub fn from_manifest(
        manifest: &ConnectorManifest,
        sandbox_id: SandboxId,
        bot_id: Uuid,
        image: impl Into<String>,
        workspace_dir: PathBuf,
        channel_dir: PathBuf,
        egress_proxy_addr: SocketAddr,
        tier: TenantTrustTier,
        isolation: IsolationKind,
    ) -> Result<Self, McpError> {
        if manifest.transport.kind != TransportKind::Stdio {
            return Err(McpError::Sandbox(
                "StdioSandboxConfig requires transport.kind = stdio".into(),
            ));
        }
        let command = manifest
            .transport
            .command
            .clone()
            .filter(|c| !c.trim().is_empty())
            .ok_or_else(|| McpError::Sandbox("stdio manifest missing transport.command".into()))?;

        Ok(Self {
            command,
            args: manifest.transport.args.clone(),
            env: BTreeMap::new(),
            allowed_domains: manifest.egress.domains.clone(),
            sandbox_id,
            bot_id,
            image: image.into(),
            workspace_dir,
            channel_dir,
            egress_proxy_addr,
            tier,
            isolation,
            quotas: SandboxQuota::default(),
            timeout_ms: 30_000,
            allow_unsandboxed_host: false,
        })
    }
}

/// Prepared isolated sandbox spec + validated command/environment for a stdio MCP server.
#[derive(Debug, Clone)]
pub struct PreparedStdioSandbox {
    pub spec: SandboxSpec,
    pub command: String,
    pub args: Vec<String>,
    pub sanitized_env: BTreeMap<String, String>,
    pub timeout_ms: u64,
}

/// Validates and executes third-party stdio MCP commands strictly inside [`SandboxDriver`].
pub struct StdioSandboxRunner;

impl StdioSandboxRunner {
    /// Validates sandbox admission, rejects unsandboxed execution, forbids host/LLM secret
    /// environment variables, strips unallowed environment variables, and builds a [`SandboxSpec`]
    /// whose egress policy is locked to `config.allowed_domains`.
    pub fn prepare(config: &StdioSandboxConfig) -> Result<PreparedStdioSandbox, McpError> {
        if config.allow_unsandboxed_host {
            return Err(McpError::Sandbox(
                "unsandboxed host execution of third-party stdio MCP servers is forbidden".into(),
            ));
        }

        check_driver_admission(config.tier, config.isolation)
            .map_err(|msg| McpError::Sandbox(msg.to_string()))?;

        if config.command.trim().is_empty() || config.command.chars().any(char::is_control) {
            return Err(McpError::Sandbox(
                "stdio command must be non-empty and free of control characters".into(),
            ));
        }
        for arg in &config.args {
            if arg.chars().any(|c| c == '\0') {
                return Err(McpError::Sandbox(
                    "stdio argument contains NUL byte".into(),
                ));
            }
        }
        if config.allowed_domains.is_empty() {
            return Err(McpError::Sandbox(
                "stdio sandbox requires explicit non-empty allowed_domains".into(),
            ));
        }

        ContainerDriver::validate_no_secret_env(&config.env)
            .map_err(|e| McpError::Sandbox(e.to_string()))?;

        for key in config.env.keys() {
            let upper = key.to_ascii_uppercase();
            if EXTRA_FORBIDDEN_ENV_KEYS.contains(&upper.as_str()) {
                return Err(McpError::Sandbox(format!(
                    "forbidden host environment variable `{key}` in stdio sandbox config"
                )));
            }
        }

        let mut sanitized_env = BTreeMap::new();
        sanitized_env.insert(
            "PATH".into(),
            "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into(),
        );
        sanitized_env.insert("LANG".into(), "C.UTF-8".into());
        sanitized_env.insert("LC_ALL".into(), "C.UTF-8".into());
        let proxy_url = format!("http://{}", config.egress_proxy_addr);
        sanitized_env.insert("HTTP_PROXY".into(), proxy_url.clone());
        sanitized_env.insert("HTTPS_PROXY".into(), proxy_url);

        for (k, v) in &config.env {
            // Only forward explicitly safe, non-secret non-proxy overrides.
            let upper = k.to_ascii_uppercase();
            if !matches!(
                upper.as_str(),
                "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY" | "NO_PROXY"
            ) {
                sanitized_env.insert(k.clone(), v.clone());
            }
        }

        let mut start_token = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut start_token);

        let spec = SandboxSpec {
            sandbox_id: config.sandbox_id,
            bot_id: config.bot_id,
            image: config.image.clone(),
            workspace_dir: config.workspace_dir.clone(),
            channel_dir: config.channel_dir.clone(),
            egress_proxy_addr: config.egress_proxy_addr,
            egress_policy: EgressPolicyConfig {
                allowed_domain_suffixes: config.allowed_domains.clone(),
                ..Default::default()
            },
            start_token,
            quotas: config.quotas.clone(),
        };

        Ok(PreparedStdioSandbox {
            spec,
            command: config.command.clone(),
            args: config.args.clone(),
            sanitized_env,
            timeout_ms: config.timeout_ms,
        })
    }

    /// Creates, starts, and executes the stdio MCP command inside the provided [`SandboxDriver`].
    pub async fn run_in_sandbox(
        driver: &dyn SandboxDriver,
        config: &StdioSandboxConfig,
        stdin_payload: Option<Vec<u8>>,
    ) -> Result<ExecResult, McpError> {
        let prepared = Self::prepare(config)?;
        let sandbox_id = prepared.spec.sandbox_id;

        driver
            .create(prepared.spec)
            .await
            .map_err(|e| McpError::Sandbox(format!("sandbox create failed: {e}")))?;
        driver
            .start(sandbox_id)
            .await
            .map_err(|e| McpError::Sandbox(format!("sandbox start failed: {e}")))?;

        let exec_res = driver
            .exec(
                sandbox_id,
                &prepared.command,
                &prepared.args,
                prepared.sanitized_env,
                Some("/workspace".into()),
                prepared.timeout_ms,
                stdin_payload,
            )
            .await
            .map_err(|e| McpError::Sandbox(format!("sandbox exec failed: {e}")))?;

        Ok(exec_res)
    }
}
