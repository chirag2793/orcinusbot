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

struct ManagedSandbox {
    spec: SandboxSpec,
    container_name: String,
    proxy: Option<EgressProxy>,
    session: Option<Arc<Mutex<HostChannelSession>>>,
    /// Serves the guest's loopback-proxy tunnels over the channel socket (browser egress).
    tunnels: Option<tokio::task::JoinHandle<()>>,
    /// The policy the tunnels consult for every new connection.
    live_policy: Arc<std::sync::RwLock<crate::egress::EgressPolicyConfig>>,
}

/// Rootless Linux container driver backed by `bollard` (Podman or Docker).
///
/// Dogfood-only for S1; microVM isolation (Firecracker/Kata) replaces this for untrusted
/// public tenants at S5 per Constitution III.
pub struct ContainerDriver {
    docker: Docker,
    sandboxes: Mutex<HashMap<SandboxId, ManagedSandbox>>,
    /// When set, guests are created with the Chromium profile ([`Self::build_browser_container_config`]).
    browser_enabled: bool,
}

impl ContainerDriver {
    pub fn connect_local_defaults() -> Result<Self, DriverError> {
        let docker = Docker::connect_with_local_defaults()
            .map_err(|e| DriverError::Runtime(e.to_string()))?;
        Ok(Self {
            docker,
            sandboxes: Mutex::new(HashMap::new()),
            browser_enabled: false,
        })
    }

    /// Replaces a running computer's egress policy. It applies to every tunnel opened after
    /// this call. Returns `false` when the sandbox is not known to this driver.
    pub async fn set_egress_policy(
        &self,
        sandbox_id: SandboxId,
        policy: crate::egress::EgressPolicyConfig,
    ) -> bool {
        let map = self.sandboxes.lock().await;
        let Some(entry) = map.get(&sandbox_id) else {
            return false;
        };
        match entry.live_policy.write() {
            Ok(mut live) => {
                *live = policy;
                true
            }
            Err(_) => false,
        }
    }

    /// Creates guests with the Chromium container profile (narrow seccomp allowing the
    /// browser's own user-namespace sandbox, a tmpfs for scratch space, and the in-guest
    /// loopback proxy tunnel). Without it a guest is terminal-only.
    #[must_use]
    pub fn with_browser(mut self, enabled: bool) -> Self {
        self.browser_enabled = enabled;
        self
    }

    /// Validates that no LLM keys or connector tokens are passed into sandbox `Exec` env.
    pub fn validate_no_secret_env(env: &BTreeMap<String, String>) -> Result<(), DriverError> {
        crate::driver::validate_no_secret_env(env)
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

    /// Variant of [`Self::build_container_config`] attaching the narrow Chromium seccomp
    /// profile (allowing unprivileged userns while keeping `cap_drop: ALL` and `no-new-privileges`)
    /// and pointing guest browsers to the in-guest loopback proxy tunnel (`127.0.0.1:8888`).
    #[must_use]
    pub fn build_browser_container_config(spec: &SandboxSpec) -> ContainerCreateBody {
        let mut body = Self::build_container_config(spec);
        if let Some(ref mut host) = body.host_config {
            let mut sec = host.security_opt.clone().unwrap_or_default();
            sec.push(format!(
                "seccomp={}",
                crate::seccomp_chromium::CHROMIUM_SECCOMP_PROFILE_JSON
            ));
            host.security_opt = Some(sec);
            // The rootfs is read-only, but Chromium needs scratch space. A size-capped,
            // non-executable tmpfs keeps that off the image and out of the workspace.
            let mut tmpfs = host.tmpfs.take().unwrap_or_default();
            tmpfs.insert(
                "/tmp".to_string(),
                "rw,noexec,nosuid,nodev,size=256m,mode=1777".to_string(),
            );
            host.tmpfs = Some(tmpfs);
            host.shm_size = Some(256 * 1024 * 1024);
        }
        let mut env = body.env.unwrap_or_default();
        env.retain(|item| !item.starts_with("HTTP_PROXY=") && !item.starts_with("HTTPS_PROXY="));
        env.push("ORCINUS_PROXY_LISTEN=127.0.0.1:8888".to_string());
        env.retain(|item| {
            ![
                "http_proxy=",
                "https_proxy=",
                "NO_PROXY=",
                "no_proxy=",
                "TMPDIR=",
            ]
            .iter()
            .any(|p| item.starts_with(p))
        });
        for name in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            env.push(format!("{name}=http://127.0.0.1:8888"));
        }
        // Local addresses never go through the proxy, which refuses them by design.
        env.push("NO_PROXY=localhost,127.0.0.1,::1".to_string());
        env.push("no_proxy=localhost,127.0.0.1,::1".to_string());
        // `/tmp` is `noexec`; builds that run what they compile need a place that is not.
        env.push("TMPDIR=/workspace/.tmp".to_string());
        body.env = Some(env);
        body
    }
}

#[async_trait]
impl SandboxDriver for ContainerDriver {
    async fn create(&self, spec: SandboxSpec) -> Result<(), DriverError> {
        let container_name = format!("orcinus-sbx-{}", spec.sandbox_id);
        let config = if self.browser_enabled {
            Self::build_browser_container_config(&spec)
        } else {
            Self::build_container_config(&spec)
        };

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
                live_policy: Arc::new(std::sync::RwLock::new(spec.egress_policy.clone())),
                spec,
                container_name,
                proxy: None,
                session: None,
                tunnels: None,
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

        // After the guest has authenticated, the same socket carries its proxy tunnels. The
        // listener moves into the server task; each tunnel is validated by `connect_validated`.
        let tunnels = if self.browser_enabled {
            let policy = {
                let map = self.sandboxes.lock().await;
                map.get(&sandbox_id)
                    .map(|e| Arc::clone(&e.live_policy))
                    .ok_or(DriverError::NotFound(sandbox_id))?
            };
            let resolver: Arc<dyn crate::egress::DnsResolver> =
                Arc::new(HickoryDnsResolver::system_or_default());
            Some(tokio::spawn(listener.serve_proxy_tunnels(policy, resolver)))
        } else {
            None
        };

        let mut map = self.sandboxes.lock().await;
        if let Some(entry) = map.get_mut(&sandbox_id) {
            entry.proxy = Some(proxy);
            entry.session = Some(Arc::new(Mutex::new(session)));
            entry.tunnels = tunnels;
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
            if let Some(t) = entry.tunnels.take() {
                t.abort();
            }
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

    pub async fn browser_open(
        &self,
        sandbox_id: SandboxId,
        url: &str,
        max_tabs: u32,
    ) -> Result<crate::host_channel::BrowserOpenOutput, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_open(url, max_tabs).await
    }

    pub async fn browser_back(
        &self,
        sandbox_id: SandboxId,
    ) -> Result<crate::host_channel::BrowserOpenOutput, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_back().await
    }

    pub async fn browser_read(
        &self,
        sandbox_id: SandboxId,
        offset: u64,
        limit: u64,
    ) -> Result<crate::host_channel::BrowserReadOutput, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_read(offset, limit).await
    }

    pub async fn browser_snapshot(
        &self,
        sandbox_id: SandboxId,
        page_id: &str,
    ) -> Result<crate::cdp::AxSnapshot, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_snapshot(page_id).await
    }

    pub async fn browser_act(
        &self,
        sandbox_id: SandboxId,
        element_ref: crate::cdp::ElementRef,
        action: crate::cdp::CdpActionKind,
    ) -> Result<String, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_act(element_ref, action).await
    }

    pub async fn browser_input_pointer(
        &self,
        sandbox_id: SandboxId,
        x: u32,
        y: u32,
        button: u8,
    ) -> Result<(), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_input_pointer(x, y, button).await
    }

    pub async fn browser_input_key(
        &self,
        sandbox_id: SandboxId,
        key: &str,
        pressed: bool,
    ) -> Result<(), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_input_key(key, pressed).await
    }

    pub async fn browser_input_scroll(
        &self,
        sandbox_id: SandboxId,
        dx: i32,
        dy: i32,
    ) -> Result<(), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.browser_input_scroll(dx, dy).await
    }

    pub async fn profile_seal(&self, sandbox_id: SandboxId) -> Result<Vec<u8>, DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.profile_seal().await
    }

    pub async fn profile_restore(
        &self,
        sandbox_id: SandboxId,
        archive_bytes: Vec<u8>,
    ) -> Result<(), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard.profile_restore(archive_bytes).await
    }

    pub async fn fill_secret(
        &self,
        sandbox_id: SandboxId,
        element_ref: crate::cdp::ElementRef,
        bound_origin: String,
        nonce: [u8; 16],
        secret_bytes: Vec<u8>,
    ) -> Result<(bool, String), DriverError> {
        let session = self.session_for(sandbox_id).await?;
        let mut guard = session.lock().await;
        guard
            .fill_secret(element_ref, bound_origin, nonce, secret_bytes)
            .await
    }

    /// Registers an already-connected host channel session (for local/test runners without Docker).
    pub async fn register_connected_session(
        &self,
        spec: SandboxSpec,
        session: Arc<Mutex<HostChannelSession>>,
    ) {
        let sandbox_id = spec.sandbox_id;
        let container_name = format!("orcinus-sbx-{sandbox_id}");
        self.sandboxes.lock().await.insert(
            sandbox_id,
            ManagedSandbox {
                live_policy: Arc::new(std::sync::RwLock::new(spec.egress_policy.clone())),
                spec,
                container_name,
                proxy: None,
                session: Some(session),
                tunnels: None,
            },
        );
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

    fn browser_spec() -> SandboxSpec {
        SandboxSpec {
            sandbox_id: SandboxId::new(),
            bot_id: uuid::Uuid::new_v4(),
            image: "orcinusbot/guest:013".into(),
            workspace_dir: "/tmp/ws".into(),
            channel_dir: "/tmp/ch".into(),
            egress_proxy_addr: ([127, 0, 0, 1], 0).into(),
            egress_policy: EgressPolicyConfig::default(),
            start_token: [7u8; 32],
            quotas: Default::default(),
        }
    }

    /// The shell reaches the internet only through the filtered proxy tunnel. Tools differ in
    /// which spelling of the proxy variables they read, so both are set, and local addresses
    /// bypass the proxy so a bot can run and test a server inside its own computer.
    #[test]
    fn shell_traffic_goes_through_the_proxy_under_every_spelling() {
        let body = ContainerDriver::build_browser_container_config(&browser_spec());
        let env = body.env.unwrap();
        for want in [
            "HTTP_PROXY=http://127.0.0.1:8888",
            "HTTPS_PROXY=http://127.0.0.1:8888",
            "http_proxy=http://127.0.0.1:8888",
            "https_proxy=http://127.0.0.1:8888",
            "NO_PROXY=localhost,127.0.0.1,::1",
            "no_proxy=localhost,127.0.0.1,::1",
            "TMPDIR=/workspace/.tmp",
        ] {
            assert!(env.iter().any(|e| e == want), "missing {want} in {env:?}");
        }
        let hc = body.host_config.unwrap();
        assert_eq!(
            hc.network_mode.as_deref(),
            Some("none"),
            "no direct network"
        );
        assert_eq!(hc.cap_drop.as_deref(), Some(&["ALL".to_string()][..]));
    }

    // Needs a local Docker daemon: present on the Linux CI runners, absent on hosted macOS.
    #[cfg(target_os = "linux")]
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
                    tunnels: None,
                    live_policy: Arc::new(std::sync::RwLock::new(EgressPolicyConfig::default())),
                },
            );
        }
        assert!(matches!(
            driver.health(disc).await,
            Err(DriverError::Disconnected)
        ));
    }
}
