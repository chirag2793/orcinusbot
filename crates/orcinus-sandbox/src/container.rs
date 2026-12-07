use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use bollard::Docker;
use bollard::models::{ContainerCreateBody, HostConfig, Mount, MountType};
use bollard::query_parameters::{
    CreateContainerOptionsBuilder, RemoveContainerOptionsBuilder, StartContainerOptions,
    StopContainerOptionsBuilder,
};
use orcinus_core::SandboxId;
use tokio::sync::Mutex;

use crate::driver::{DriverError, SandboxDriver, SandboxSpec};
use crate::egress::{EgressProxy, HickoryDnsResolver};
use crate::host_channel::{HostChannelListener, HostChannelSession};
use crate::protocol::{ExecResult, HealthResult};

const FORBIDDEN_SECRET_ENV_PATTERNS: &[&str] = &[
    "API_KEY",
    "SECRET",
    "TOKEN",
    "PASSWORD",
    "PRIVATE_KEY",
    "CREDENTIAL",
];

struct ManagedSandbox {
    spec: SandboxSpec,
    container_name: String,
    proxy: Option<EgressProxy>,
    session: Option<Arc<Mutex<HostChannelSession>>>,
}

/// Rootless Linux container driver backed by `bollard` (Podman or Docker).
///
/// Dogfood-only for S1; microVM isolation (Firecracker/Kata) replaces this for untrusted
/// public tenants at S5 per Constitution III.
pub struct ContainerDriver {
    docker: Docker,
    sandboxes: Mutex<HashMap<SandboxId, ManagedSandbox>>,
}

impl ContainerDriver {
    pub fn connect_local_defaults() -> Result<Self, DriverError> {
        let docker = Docker::connect_with_local_defaults()
            .map_err(|e| DriverError::Runtime(e.to_string()))?;
        Ok(Self {
            docker,
            sandboxes: Mutex::new(HashMap::new()),
        })
    }

    /// Validates that no LLM keys or connector tokens are passed into sandbox `Exec` env.
    pub fn validate_no_secret_env(env: &BTreeMap<String, String>) -> Result<(), DriverError> {
        for key in env.keys() {
            let upper = key.to_ascii_uppercase();
            if FORBIDDEN_SECRET_ENV_PATTERNS
                .iter()
                .any(|pat| upper.contains(pat))
            {
                return Err(DriverError::SecretEnvRejected(key.clone()));
            }
        }
        Ok(())
    }

    /// Builds the hardened OCI container configuration (non-root, cap-drop ALL,
    /// no-new-privileges, read-only rootfs, quotas, private channel bind mount).
    #[must_use]
    pub fn build_container_config(spec: &SandboxSpec) -> ContainerCreateBody {
        let chan_mount = Mount {
            target: Some("/run/orcinus-chan".to_string()),
            source: Some(spec.channel_dir.display().to_string()),
            typ: Some(MountType::BIND),
            read_only: Some(false),
            ..Default::default()
        };
        let workspace_mount = Mount {
            target: Some("/workspace".to_string()),
            source: Some(spec.workspace_dir.display().to_string()),
            typ: Some(MountType::BIND),
            read_only: Some(false),
            ..Default::default()
        };

        let host_config = HostConfig {
            cap_drop: Some(vec!["ALL".to_string()]),
            security_opt: Some(vec!["no-new-privileges:true".to_string()]),
            readonly_rootfs: Some(true),
            mounts: Some(vec![chan_mount, workspace_mount]),
            memory: Some(spec.quotas.memory_bytes as i64),
            nano_cpus: Some((spec.quotas.cpu_cores * 1_000_000_000.0) as i64),
            pids_limit: Some(spec.quotas.pids_limit),
            network_mode: Some("none".to_string()),
            ..Default::default()
        };

        let env = vec![
            "ORCINUS_CHAN_SOCK=/run/orcinus-chan/chan.sock".to_string(),
            format!("ORCINUS_SANDBOX_ID={}", spec.sandbox_id),
            format!("ORCINUS_START_TOKEN_HEX={}", hex::encode(spec.start_token)),
            "ORCINUS_WORKSPACE=/workspace".to_string(),
            format!("HTTP_PROXY=http://{}", spec.egress_proxy_addr),
            format!("HTTPS_PROXY=http://{}", spec.egress_proxy_addr),
        ];

        ContainerCreateBody {
            image: Some(spec.image.clone()),
            user: Some("65534:65534".to_string()),
            env: Some(env),
            host_config: Some(host_config),
            ..Default::default()
        }
    }
}

#[async_trait]
impl SandboxDriver for ContainerDriver {
    async fn create(&self, spec: SandboxSpec) -> Result<(), DriverError> {
        let container_name = format!("orcinus-sbx-{}", spec.sandbox_id);
        let config = Self::build_container_config(&spec);

        self.docker
            .create_container(
                Some(
                    CreateContainerOptionsBuilder::default()
                        .name(&container_name)
                        .build(),
                ),
                config,
            )
            .await
            .map_err(|e| DriverError::Runtime(e.to_string()))?;

        let mut map = self.sandboxes.lock().await;
        map.insert(
            spec.sandbox_id,
            ManagedSandbox {
                spec,
                container_name,
                proxy: None,
                session: None,
            },
        );
        Ok(())
    }

    async fn start(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
        let (spec, container_name) = {
            let map = self.sandboxes.lock().await;
            let entry = map
                .get(&sandbox_id)
                .ok_or(DriverError::NotFound(sandbox_id))?;
            (entry.spec.clone(), entry.container_name.clone())
        };

        let sock_path = spec.channel_dir.join("chan.sock");
        let listener = HostChannelListener::bind(&sock_path, sandbox_id, spec.start_token).await?;
        // The guest runs as an unprivileged user that is not the host user, so it needs to
        // reach the socket through its own mount. The caller keeps `channel_dir`'s parent
        // private (0700), which keeps other host users out, and the guest must still
        // authenticate with the start token.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for (path, mode) in [(&spec.channel_dir, 0o711), (&sock_path, 0o666)] {
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
                    .map_err(|e| DriverError::Runtime(e.to_string()))?;
            }
        }
        let resolver = Arc::new(HickoryDnsResolver::system_or_default());
        let proxy = EgressProxy::start(
            spec.egress_proxy_addr,
            sandbox_id,
            spec.egress_policy.clone(),
            resolver,
        )
        .await
        .map_err(|e| DriverError::Runtime(e.to_string()))?;

        self.docker
            .start_container(&container_name, None::<StartContainerOptions>)
            .await
            .map_err(|e| DriverError::Runtime(e.to_string()))?;

        let session = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            listener.accept_authenticated(),
        )
        .await
        .map_err(|_| DriverError::Runtime("timed out waiting for guest Hello".into()))??;

        let mut map = self.sandboxes.lock().await;
        if let Some(entry) = map.get_mut(&sandbox_id) {
            entry.proxy = Some(proxy);
            entry.session = Some(Arc::new(Mutex::new(session)));
        }
        Ok(())
    }

    async fn stop(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
        let (container_name, proxy) = {
            let mut map = self.sandboxes.lock().await;
            let entry = map
                .get_mut(&sandbox_id)
                .ok_or(DriverError::NotFound(sandbox_id))?;
            entry.session = None;
            (entry.container_name.clone(), entry.proxy.take())
        };

        let _ = self
            .docker
            .stop_container(
                &container_name,
                Some(StopContainerOptionsBuilder::default().t(5).build()),
            )
            .await;
        if let Some(p) = proxy {
            p.shutdown().await;
        }
        Ok(())
    }

    async fn destroy(&self, sandbox_id: SandboxId) -> Result<(), DriverError> {
        let _ = self.stop(sandbox_id).await;
        let container_name = {
            let mut map = self.sandboxes.lock().await;
            let entry = map
                .remove(&sandbox_id)
                .ok_or(DriverError::NotFound(sandbox_id))?;
            entry.container_name
        };

        self.docker
            .remove_container(
                &container_name,
                Some(RemoveContainerOptionsBuilder::default().force(true).build()),
            )
            .await
            .map_err(|e| DriverError::Runtime(e.to_string()))?;
        Ok(())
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
        Self::validate_no_secret_env(&env)?;
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.exec(cmd, args, env, cwd, timeout_ms, stdin).await
    }

    async fn put_file(
        &self,
        sandbox_id: SandboxId,
        rel_path: &str,
        data: &[u8],
    ) -> Result<(), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.put_file(rel_path, data).await
    }

    async fn get_file(
        &self,
        sandbox_id: SandboxId,
        rel_path: &str,
    ) -> Result<Vec<u8>, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.get_file(rel_path).await
    }

    async fn screenshot(&self, sandbox_id: SandboxId) -> Result<Vec<u8>, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.screenshot().await
    }

    async fn health(&self, sandbox_id: SandboxId) -> Result<HealthResult, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.health().await
    }
}

impl ContainerDriver {
    /// Removes a container left behind by an earlier process, if there is one.
    pub async fn remove_stale(&self, sandbox_id: SandboxId) {
        let _ = self
            .docker
            .remove_container(
                &format!("orcinus-sbx-{sandbox_id}"),
                Some(RemoveContainerOptionsBuilder::default().force(true).build()),
            )
            .await;
        self.sandboxes.lock().await.remove(&sandbox_id);
    }

    pub async fn pty_open(
        &self,
        sandbox_id: SandboxId,
        session_id: uuid::Uuid,
    ) -> Result<(), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.pty_open(session_id, 120, 32).await
    }

    pub async fn pty_input(
        &self,
        sandbox_id: SandboxId,
        session_id: uuid::Uuid,
        data: Vec<u8>,
    ) -> Result<Vec<u8>, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.pty_input(session_id, data).await
    }

    pub async fn pty_read(
        &self,
        sandbox_id: SandboxId,
        session_id: uuid::Uuid,
    ) -> Result<Vec<u8>, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.pty_read(session_id).await
    }

    pub async fn pty_close(
        &self,
        sandbox_id: SandboxId,
        session_id: uuid::Uuid,
    ) -> Result<(), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.pty_close(session_id).await
    }

    async fn session_for(
        &self,
        sandbox_id: SandboxId,
    ) -> Result<Arc<Mutex<HostChannelSession>>, DriverError> {
        let map = self.sandboxes.lock().await;
        let entry = map
            .get(&sandbox_id)
            .ok_or(DriverError::NotFound(sandbox_id))?;
        entry.session.clone().ok_or(DriverError::Disconnected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::EgressPolicyConfig;

    #[test]
    fn validate_no_secret_env_rejects_all_forbidden_patterns() {
        let mut ok = BTreeMap::new();
        ok.insert("RUST_LOG".into(), "info".into());
        assert!(ContainerDriver::validate_no_secret_env(&ok).is_ok());

        for bad_key in [
            "OPENAI_API_KEY",
            "db_secret",
            "AUTH_TOKEN",
            "DB_PASSWORD",
            "TLS_PRIVATE_KEY",
            "GCP_CREDENTIAL",
        ] {
            let mut bad = BTreeMap::new();
            bad.insert(bad_key.into(), "v".into());
            assert!(matches!(
                ContainerDriver::validate_no_secret_env(&bad),
                Err(DriverError::SecretEnvRejected(_))
            ));
        }
    }

    #[tokio::test]
    async fn container_driver_reports_not_found_and_disconnected_without_side_effects() {
        let driver = ContainerDriver::connect_local_defaults().unwrap();
        let missing = SandboxId::new();

        assert!(matches!(
            driver.start(missing).await,
            Err(DriverError::NotFound(_))
        ));
        assert!(matches!(
            driver.stop(missing).await,
            Err(DriverError::NotFound(_))
        ));
        assert!(matches!(
            driver.destroy(missing).await,
            Err(DriverError::NotFound(_))
        ));
        assert!(matches!(
            driver
                .exec(missing, "true", &[], BTreeMap::new(), None, 100, None)
                .await,
            Err(DriverError::NotFound(_))
        ));
        assert!(matches!(
            driver.put_file(missing, "a", b"x").await,
            Err(DriverError::NotFound(_))
        ));
        assert!(matches!(
            driver.get_file(missing, "a").await,
            Err(DriverError::NotFound(_))
        ));
        assert!(matches!(
            driver.screenshot(missing).await,
            Err(DriverError::NotFound(_))
        ));
        assert!(matches!(
            driver.health(missing).await,
            Err(DriverError::NotFound(_))
        ));

        // Disconnected entry when session is None
        let disc = SandboxId::new();
        {
            let mut map = driver.sandboxes.lock().await;
            map.insert(
                disc,
                ManagedSandbox {
                    spec: SandboxSpec {
                        sandbox_id: disc,
                        bot_id: uuid::Uuid::new_v4(),
                        image: "alpine:latest".into(),
                        workspace_dir: std::path::PathBuf::from("/tmp"),
                        channel_dir: std::path::PathBuf::from("/tmp"),
                        egress_proxy_addr: "127.0.0.1:0".parse().unwrap(),
                        egress_policy: EgressPolicyConfig::default(),
                        start_token: [0; 32],
                        quotas: crate::driver::SandboxQuota::default(),
                    },
                    container_name: format!("orcinus-test-{disc}"),
                    proxy: None,
                    session: None,
                },
            );
        }
        assert!(matches!(
            driver.health(disc).await,
            Err(DriverError::Disconnected)
        ));
    }
}
