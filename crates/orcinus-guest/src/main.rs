use std::path::PathBuf;

use orcinus_core::SandboxId;
use orcinus_guest::browser::{BrowserEngine, ChromiumSettings};
use orcinus_guest::{GuestConfig, run_guest_with};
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

    // The browser is chosen explicitly. A real Chromium needs its binary and the loopback proxy;
    // the HTTP-only stand-in exists for tests and must be asked for by name. An image with no
    // browser reports that plainly instead of pretending to have one.
    let engine = match std::env::var("ORCINUS_BROWSER_BIN") {
        Ok(bin) if !bin.is_empty() => BrowserEngine::Chromium(ChromiumSettings {
            local: None,
            bin: PathBuf::from(bin),
            proxy_addr: std::env::var("ORCINUS_PROXY_LISTEN")
                .unwrap_or_else(|_| "127.0.0.1:8888".to_string()),
            devtools_port: std::env::var("ORCINUS_DEVTOOLS_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(9222),
        }),
        _ if std::env::var("ORCINUS_BROWSER_TEST_DOUBLE").as_deref() == Ok("1") => {
            BrowserEngine::TestDouble
        }
        _ => BrowserEngine::Disabled,
    };

    run_guest_with(
        GuestConfig {
            sandbox_id,
            start_token,
            channel_socket: sock_path,
            workspace_root,
        },
        engine,
    )
    .await?;

    Ok(())
}
