use std::path::PathBuf;

use orcinus_core::SandboxId;
use orcinus_guest::{GuestConfig, run_guest};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .json()
        .init();

    let sock_path = PathBuf::from(
        std::env::var("ORCINUS_CHAN_SOCK")
            .unwrap_or_else(|_| "/run/orcinus-chan/chan.sock".to_string()),
    );
    let sandbox_id_str = std::env::var("ORCINUS_SANDBOX_ID")?;
    let sandbox_id = SandboxId::from_uuid(sandbox_id_str.parse()?);
    let token_hex = std::env::var("ORCINUS_START_TOKEN_HEX")?;
    let token_vec = hex::decode(token_hex.trim())?;
    let start_token: [u8; 32] = token_vec
        .try_into()
        .map_err(|_| "ORCINUS_START_TOKEN_HEX must be 64 hex chars")?;
    let workspace_root = PathBuf::from(
        std::env::var("ORCINUS_WORKSPACE").unwrap_or_else(|_| "/workspace".to_string()),
    );

    run_guest(GuestConfig {
        sandbox_id,
        start_token,
        channel_socket: sock_path,
        workspace_root,
    })
    .await?;

    Ok(())
}
