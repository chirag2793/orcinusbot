#[cfg(all(feature = "edition-hosted", feature = "edition-local"))]
compile_error!(
    "Features `edition-hosted` and `edition-local` are mutually exclusive; enable only one."
);

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use orcinus_core::SandboxId;
use orcinus_sandbox::egress::{EgressPolicyConfig, EgressProxy, HickoryDnsResolver};
use orcinus_sandbox::host_channel::HostChannelListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .json()
        .init();

    let sandbox_id = std::env::var("ORCINUS_SANDBOX_ID")
        .ok()
        .and_then(|s| s.parse::<uuid::Uuid>().ok())
        .map(SandboxId::from_uuid)
        .unwrap_or_default();

    let channel_sock = PathBuf::from(
        std::env::var("ORCINUS_HOST_CHAN_SOCK")
            .unwrap_or_else(|_| format!("/tmp/orcinus-sbx-{sandbox_id}/chan.sock")),
    );
    let proxy_addr: SocketAddr = std::env::var("ORCINUS_EGRESS_BIND")
        .unwrap_or_else(|_| "127.0.0.1:0".to_string())
        .parse()?;

    // No default: a guessable token would let any local process pose as the guest.
    let start_token: [u8; 32] = hex::decode(
        std::env::var("ORCINUS_START_TOKEN_HEX")
            .map_err(|_| "ORCINUS_START_TOKEN_HEX must be set")?
            .trim(),
    )?
    .try_into()
    .map_err(|_| "ORCINUS_START_TOKEN_HEX must be 32 bytes")?;

    let resolver = Arc::new(HickoryDnsResolver::system_or_default());
    let proxy = EgressProxy::start(
        proxy_addr,
        sandbox_id,
        EgressPolicyConfig::default(),
        resolver,
    )
    .await?;
    let listener = HostChannelListener::bind(&channel_sock, sandbox_id, start_token).await?;

    tracing::info!(
        %sandbox_id,
        channel = %channel_sock.display(),
        egress_proxy = %proxy.local_addr(),
        "sandboxd-host listening for outbound guest connection"
    );

    let mut session = listener.accept_authenticated().await?;
    let health = session.health().await?;
    tracing::info!(%sandbox_id, uptime = health.uptime_secs, "guest authenticated and healthy");

    tokio::signal::ctrl_c().await?;
    proxy.shutdown().await;
    Ok(())
}
