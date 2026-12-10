//! `sandboxd`, the daemon inside a bot computer. It runs only in the Linux guest.

#[cfg(not(unix))]
fn main() {
    eprintln!("sandboxd runs inside the Linux guest image only.");
    std::process::exit(1);
}

#[cfg(unix)]
use std::path::PathBuf;

#[cfg(unix)]
use tracing_subscriber::EnvFilter;
#[cfg(unix)]
use uggla_core::SandboxId;
#[cfg(unix)]
use uggla_guest::browser::{BrowserEngine, ChromiumSettings};
#[cfg(unix)]
use uggla_guest::{GuestConfig, run_guest_with};

#[cfg(unix)]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .json()
        .init();

    let sock_path = PathBuf::from(
        std::env::var("UGGLA_CHAN_SOCK")
            .unwrap_or_else(|_| "/run/uggla-chan/chan.sock".to_string()),
    );
    let sandbox_id_str = std::env::var("UGGLA_SANDBOX_ID")?;
    let sandbox_id = SandboxId::from_uuid(sandbox_id_str.parse()?);
    let token_hex = std::env::var("UGGLA_START_TOKEN_HEX")?;
    let token_vec = hex::decode(token_hex.trim())?;
    let start_token: [u8; 32] = token_vec
        .try_into()
        .map_err(|_| "UGGLA_START_TOKEN_HEX must be 64 hex chars")?;
    let workspace_root = PathBuf::from(
        std::env::var("UGGLA_WORKSPACE").unwrap_or_else(|_| "/workspace".to_string()),
    );

    // The browser is chosen explicitly. A real Chromium needs its binary and the loopback proxy;
    // the HTTP-only stand-in exists for tests and must be asked for by name. An image with no
    // browser reports that plainly instead of pretending to have one.
    let engine = match std::env::var("UGGLA_BROWSER_BIN") {
        Ok(bin) if !bin.is_empty() => BrowserEngine::Chromium(ChromiumSettings {
            local: None,
            bin: PathBuf::from(bin),
            proxy_addr: std::env::var("UGGLA_PROXY_LISTEN")
                .unwrap_or_else(|_| "127.0.0.1:8888".to_string()),
            devtools_port: std::env::var("UGGLA_DEVTOOLS_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(9222),
        }),
        _ if std::env::var("UGGLA_BROWSER_TEST_DOUBLE").as_deref() == Ok("1") => {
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
