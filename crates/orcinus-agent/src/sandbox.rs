//! A computer for each bot in the local edition: one network-less container per bot, offered
//! to the model as shell and file tools and to the owner as a terminal. Opt-in.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use orcinus_core::SandboxId;
use orcinus_llm::{ToolCall, ToolDefinition};
use orcinus_sandbox::container::ContainerDriver;
use orcinus_sandbox::driver::{DriverError, SandboxDriver, SandboxQuota, SandboxSpec};
use orcinus_sandbox::egress::EgressPolicyConfig;
use rand::RngCore;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::agent_loop::{ToolExecutor, ToolOutput};
use crate::error::AgentError;
use crate::scheduler_hooks::{
    AdmissionDecision, HostUsage, IdleAction, LayeredIdleController, ResourceCaps, admit_workload,
};

const OUTPUT_LIMIT: usize = 16 * 1024;
const COMMAND_TIMEOUT_MS: u64 = 60_000;

pub struct SandboxManager {
    driver: ContainerDriver,
    image: String,
    /// Persistent bot workspaces.
    workspaces: PathBuf,
    /// Short-lived channel sockets. Unix socket paths are limited to about 100 bytes.
    channels: PathBuf,
    running: Mutex<HashMap<Uuid, LayeredIdleController>>,
    max_running: u32,
    idle_secs: u64,
}

fn setting(name: &str, default: u64) -> Result<u64, String> {
    match std::env::var(name) {
        Ok(raw) => raw
            .trim()
            .parse()
            .map_err(|_| format!("{name} must be a number")),
        Err(_) => Ok(default),
    }
}

fn private_dir(path: &Path, mode: u32) -> Result<(), DriverError> {
    let fail = |e: std::io::Error| DriverError::Runtime(format!("{}: {e}", path.display()));
    std::fs::create_dir_all(path).map_err(fail)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(fail)?;
    }
    Ok(())
}

impl SandboxManager {
    /// `Some` when `ORCINUS_SANDBOX=docker`. `workspaces` is where bot files are kept.
    pub fn from_env(workspaces: PathBuf) -> Result<Option<Arc<Self>>, String> {
        match std::env::var("ORCINUS_SANDBOX").ok().as_deref() {
            None | Some("") => return Ok(None),
            Some("docker") => {}
            Some(other) => return Err(format!("unknown ORCINUS_SANDBOX `{other}`")),
        }
        let channels = std::env::var_os("XDG_RUNTIME_DIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("orcinus");
        // Everything below these two is reachable only by this user on the host.
        private_dir(&channels, 0o700).map_err(|e| e.to_string())?;
        private_dir(&workspaces, 0o700).map_err(|e| e.to_string())?;
        let manager = Arc::new(Self {
            driver: ContainerDriver::connect_local_defaults().map_err(|e| e.to_string())?,
            image: std::env::var("ORCINUS_SANDBOX_IMAGE")
                .unwrap_or_else(|_| "orcinusbot/guest:s1".into()),
            workspaces: std::path::absolute(workspaces).map_err(|e| e.to_string())?,
            channels,
            running: Mutex::new(HashMap::new()),
            max_running: u32::try_from(setting("ORCINUS_SANDBOX_MAX", 4)?).unwrap_or(u32::MAX),
            idle_secs: setting("ORCINUS_SANDBOX_IDLE_SECS", 900)?,
        });
        tokio::spawn(Arc::clone(&manager).stop_idle());
        Ok(Some(manager))
    }

    /// Removes containers nobody has used for the idle period. Workspaces are kept.
    async fn stop_idle(self: Arc<Self>) {
        let mut ticks = tokio::time::interval(std::time::Duration::from_secs(30));
        loop {
            ticks.tick().await;
            let mut running = self.running.lock().await;
            let idle: Vec<Uuid> = running
                .iter()
                .filter(|(_, idle)| idle.poll(Utc::now()) == IdleAction::Hibernate)
                .map(|(bot, _)| *bot)
                .collect();
            for bot_id in idle {
                self.driver.remove_stale(SandboxId::from_uuid(bot_id)).await;
                running.remove(&bot_id);
            }
        }
    }

    /// Marks the bot's computer as in use, which holds off the idle shutdown.
    pub async fn touch(&self, bot_id: Uuid) {
        if let Some(idle) = self.running.lock().await.get_mut(&bot_id) {
            idle.record_activity(Utc::now());
        }
    }

    /// Starts the bot's container if it is not already answering.
    pub async fn ensure(&self, bot_id: Uuid) -> Result<SandboxId, DriverError> {
        let id = SandboxId::from_uuid(bot_id);
        let mut running = self.running.lock().await;
        if let Some(idle) = running.get_mut(&bot_id) {
            if self.driver.health(id).await.is_ok() {
                idle.record_activity(Utc::now());
                return Ok(id);
            }
            running.remove(&bot_id);
        }
        let caps = ResourceCaps {
            max_sandboxes_per_host: self.max_running,
            // The guest has no browser, and runs are limited elsewhere.
            max_browsers_per_sandbox: u32::MAX,
            max_tabs_per_browser: u32::MAX,
            max_concurrent_runs_per_org: u32::MAX,
        };
        let usage = HostUsage {
            active_sandboxes: u32::try_from(running.len()).unwrap_or(u32::MAX),
            sandbox_browsers: 0,
            browser_tabs: 0,
            org_running_runs: 0,
        };
        if let AdmissionDecision::Reject(reason) = admit_workload(&caps, &usage) {
            return Err(DriverError::Runtime(reason));
        }
        self.driver.remove_stale(id).await;
        let channel_dir = self.channels.join(bot_id.simple().to_string());
        let workspace_dir = self.workspaces.join(bot_id.to_string());
        private_dir(&channel_dir, 0o700)?;
        // Writable by the container's unprivileged user; its parent is private.
        private_dir(&workspace_dir, 0o777)?;
        let mut start_token = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut start_token);
        self.driver
            .create(SandboxSpec {
                sandbox_id: id,
                bot_id,
                image: self.image.clone(),
                workspace_dir,
                channel_dir,
                egress_proxy_addr: ([127, 0, 0, 1], 0).into(),
                egress_policy: EgressPolicyConfig::default(),
                start_token,
                quotas: SandboxQuota::default(),
            })
            .await?;
        if let Err(err) = self.driver.start(id).await {
            self.driver.remove_stale(id).await;
            return Err(err);
        }
        let idle = self.idle_secs;
        running.insert(
            bot_id,
            LayeredIdleController::new(Utc::now(), idle, idle, idle, idle),
        );
        Ok(id)
    }

    #[must_use]
    pub fn driver(&self) -> &ContainerDriver {
        &self.driver
    }
}

/// The sandbox tools of one bot.
pub struct SandboxTools {
    manager: Arc<SandboxManager>,
    bot_id: Uuid,
}

impl SandboxTools {
    #[must_use]
    pub fn new(manager: Arc<SandboxManager>, bot_id: Uuid) -> Self {
        Self { manager, bot_id }
    }

    async fn run(&self, name: &str, args: &Value) -> Result<String, String> {
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("missing string argument `{key}`"))
        };
        let id = self
            .manager
            .ensure(self.bot_id)
            .await
            .map_err(|e| e.to_string())?;
        let driver = self.manager.driver();
        match name {
            "shell_exec" => {
                let command = ["-c".to_string(), text("command")?.to_string()];
                let out = driver
                    .exec(
                        id,
                        "/bin/sh",
                        &command,
                        BTreeMap::new(),
                        None,
                        COMMAND_TIMEOUT_MS,
                        None,
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(format!(
                    "exit code {}\n{}{}",
                    out.exit_code,
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ))
            }
            "read_file" => driver
                .get_file(id, text("path")?)
                .await
                .map(|data| String::from_utf8_lossy(&data).into_owned())
                .map_err(|e| e.to_string()),
            "write_file" => {
                let content = text("content")?.as_bytes();
                driver
                    .put_file(id, text("path")?, content)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(format!("wrote {} bytes", content.len()))
            }
            other => Err(format!("unknown sandbox tool `{other}`")),
        }
    }
}

#[async_trait]
impl ToolExecutor for SandboxTools {
    fn definitions(&self) -> Vec<ToolDefinition> {
        let tool = |name: &str, description: &str, fields: &[&str]| ToolDefinition {
            name: name.into(),
            description: description.into(),
            input_schema: json!({
                "type": "object",
                "properties": fields
                    .iter()
                    .map(|f| ((*f).to_string(), json!({ "type": "string" })))
                    .collect::<serde_json::Map<_, _>>(),
                "required": fields,
            }),
        };
        vec![
            tool(
                "shell_exec",
                "Run a shell command in your own computer. It has no network access.",
                &["command"],
            ),
            tool(
                "read_file",
                "Read a file from your workspace, by relative path.",
                &["path"],
            ),
            tool(
                "write_file",
                "Write a file in your workspace, by relative path.",
                &["path", "content"],
            ),
        ]
    }

    fn is_idempotent(&self, tool_name: &str) -> bool {
        tool_name == "read_file"
    }

    async fn execute(
        &self,
        call: &ToolCall,
        _idempotency_key: &str,
    ) -> Result<ToolOutput, AgentError> {
        let args: Value = serde_json::from_str(&call.arguments_json).unwrap_or(Value::Null);
        // Failures go back to the model so it can adjust, rather than ending the run.
        let mut summary = self
            .run(&call.name, &args)
            .await
            .unwrap_or_else(|error| format!("error: {error}"));
        if summary.len() > OUTPUT_LIMIT {
            let mut end = OUTPUT_LIMIT;
            while !summary.is_char_boundary(end) {
                end -= 1;
            }
            summary.truncate(end);
            summary.push_str("\n[truncated]");
        }
        Ok(ToolOutput {
            raw_json: Value::Null,
            summary,
            idempotent: self.is_idempotent(&call.name),
            // Anything produced inside the sandbox is untrusted.
            tainted: true,
        })
    }
}
