#[cfg(unix)]
use std::fs;
use std::net::SocketAddr;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
#[cfg(unix)]
use tokio::net::UnixListener;
use tokio::task::JoinHandle;
use zeroize::Zeroizing;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

const ALLOWED_ORIGINS: &[&str] = &[
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

const ALLOWED_HOSTS: &[&str] = &["tauri.localhost", "localhost", "127.0.0.1"];

const FORBIDDEN_COMMAND_PREFIXES: &[&str] = &[
    "get_secret",
    "read_secret",
    "export_secret",
    "export_vault",
    "dump_credentials",
    "read_dek",
    "unseal_secret",
];

const ALLOWED_SAFE_COMMANDS: &[&str] = &[
    "get_health",
    "list_drafts",
    "trigger_dictation_ui",
    "update_tray_status",
];

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("unauthorized IPC bearer token")]
    Unauthorized,
    #[error("forbidden IPC origin: {0}")]
    ForbiddenOrigin(String),
    #[error("forbidden IPC host: {0}")]
    ForbiddenHost(String),
    #[error("forbidden secret-bearing IPC command: {0}")]
    ForbiddenCommand(String),
    #[error("unknown IPC command: {0}")]
    UnknownCommand(String),
    #[error("invalid Windows Named Pipe ACL descriptor: {0}")]
    InvalidPipeAcl(String),
    #[error("refusing to listen on non-loopback address {0}")]
    NotLoopback(SocketAddr),
    #[error("IPC transport error: {0}")]
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcTransportConfig {
    UnixSocket { path: PathBuf },
    WindowsNamedPipe { name: String, sddl: String },
    LoopbackTokenized { addr: SocketAddr },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcRequest {
    pub command: String,
    pub origin: Option<String>,
    pub host: Option<String>,
    pub bearer_token: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub status: String,
    pub payload: serde_json::Value,
}

#[must_use]
pub fn is_secret_bearing_command(command: &str) -> bool {
    let lower = command.trim().to_ascii_lowercase();
    FORBIDDEN_COMMAND_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

pub fn verify_windows_pipe_sddl(sddl: &str) -> Result<(), IpcError> {
    if !sddl.starts_with("D:") {
        return Err(IpcError::InvalidPipeAcl(
            "SDDL must specify a DACL starting with D:".into(),
        ));
    }
    for banned in [";WD", ";AU", ";BU", ";AN", ";BG"] {
        if sddl.contains(banned) {
            return Err(IpcError::InvalidPipeAcl(format!(
                "SDDL contains overly broad ACE {banned}"
            )));
        }
    }
    if !(sddl.contains(";OW") || sddl.contains(";SY")) {
        return Err(IpcError::InvalidPipeAcl(
            "SDDL must restrict access to owner (;OW) or local system (;SY)".into(),
        ));
    }
    Ok(())
}

pub struct IpcAuthGuard {
    expected_token_hex: Zeroizing<String>,
}

impl IpcAuthGuard {
    #[must_use]
    pub fn new(token: [u8; 32]) -> Self {
        Self {
            expected_token_hex: Zeroizing::new(hex::encode(token)),
        }
    }

    pub fn authorize(&self, req: &IpcRequest) -> Result<(), IpcError> {
        let origin = req.origin.as_deref().unwrap_or("");
        if !ALLOWED_ORIGINS.contains(&origin) {
            return Err(IpcError::ForbiddenOrigin(origin.to_string()));
        }

        let host = req.host.as_deref().unwrap_or("");
        if !ALLOWED_HOSTS.contains(&host) {
            return Err(IpcError::ForbiddenHost(host.to_string()));
        }

        let actual = req.bearer_token.as_bytes();
        let expected = self.expected_token_hex.as_bytes();
        if actual.len() != expected.len() || !bool::from(actual.ct_eq(expected)) {
            return Err(IpcError::Unauthorized);
        }

        if is_secret_bearing_command(&req.command) {
            return Err(IpcError::ForbiddenCommand(req.command.clone()));
        }
        if !ALLOWED_SAFE_COMMANDS.contains(&req.command.as_str()) {
            return Err(IpcError::UnknownCommand(req.command.clone()));
        }
        Ok(())
    }

    pub fn dispatch(&self, req: &IpcRequest) -> IpcResponse {
        match self.authorize(req) {
            Ok(()) => match req.command.as_str() {
                "get_health" => IpcResponse {
                    status: "ok".into(),
                    payload: serde_json::json!({ "healthy": true }),
                },
                cmd => IpcResponse {
                    status: "ok".into(),
                    payload: serde_json::json!({ "handled": cmd }),
                },
            },
            Err(err) => IpcResponse {
                status: "error".into(),
                payload: serde_json::json!({ "error": err.to_string() }),
            },
        }
    }
}

/// Largest request line a client may send.
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

/// Answers one newline-terminated request on an accepted connection.
async fn serve_one<S>(stream: S, guard: &IpcAuthGuard)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader.take(MAX_REQUEST_BYTES)).lines();
    let Ok(Some(line)) = lines.next_line().await else {
        return;
    };
    let resp = match serde_json::from_str::<IpcRequest>(&line) {
        Ok(req) => guard.dispatch(&req),
        Err(err) => IpcResponse {
            status: "error".into(),
            payload: serde_json::json!({ "error": err.to_string() }),
        },
    };
    if let Ok(mut out) = serde_json::to_string(&resp) {
        out.push('\n');
        let _ = writer.write_all(out.as_bytes()).await;
    }
}

pub async fn bind_ipc_listener(
    cfg: &IpcTransportConfig,
    token: [u8; 32],
) -> Result<JoinHandle<()>, IpcError> {
    let guard = Arc::new(IpcAuthGuard::new(token));
    match cfg {
        #[cfg(unix)]
        IpcTransportConfig::UnixSocket { path } => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| IpcError::Io(e.to_string()))?;
            }
            if path.exists() {
                let _ = fs::remove_file(path);
            }
            let listener = UnixListener::bind(path).map_err(|e| IpcError::Io(e.to_string()))?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
                .map_err(|e| IpcError::Io(e.to_string()))?;
            Ok(tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let guard = Arc::clone(&guard);
                    tokio::spawn(async move { serve_one(stream, &guard).await });
                }
            }))
        }
        #[cfg(not(unix))]
        IpcTransportConfig::UnixSocket { .. } => Err(IpcError::Io(
            "UnixSocket transport requires a Unix host".into(),
        )),
        IpcTransportConfig::WindowsNamedPipe { sddl, .. } => {
            verify_windows_pipe_sddl(sddl)?;
            // No pipe server exists yet: fail rather than report a listener.
            Err(IpcError::Io(
                "Windows named pipe transport is not implemented".into(),
            ))
        }
        IpcTransportConfig::LoopbackTokenized { addr } => {
            if !addr.ip().is_loopback() {
                return Err(IpcError::NotLoopback(*addr));
            }
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .map_err(|e| IpcError::Io(e.to_string()))?;
            Ok(tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let guard = Arc::clone(&guard);
                    tokio::spawn(async move { serve_one(stream, &guard).await });
                }
            }))
        }
    }
}

#[cfg(unix)]
pub async fn send_uds_request(path: &Path, req: &IpcRequest) -> Result<IpcResponse, IpcError> {
    let stream = tokio::net::UnixStream::connect(path)
        .await
        .map_err(|e| IpcError::Io(e.to_string()))?;
    let (reader, mut writer) = stream.into_split();
    let mut payload = serde_json::to_string(req).map_err(|e| IpcError::Io(e.to_string()))?;
    payload.push('\n');
    writer
        .write_all(payload.as_bytes())
        .await
        .map_err(|e| IpcError::Io(e.to_string()))?;
    let mut line = String::new();
    let mut buf = BufReader::new(reader);
    buf.read_line(&mut line)
        .await
        .map_err(|e| IpcError::Io(e.to_string()))?;
    serde_json::from_str(&line).map_err(|e| IpcError::Io(e.to_string()))
}
