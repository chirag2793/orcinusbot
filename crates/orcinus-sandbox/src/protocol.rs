use std::collections::BTreeMap;
use std::fmt;
use std::io;

use hmac::{Hmac, Mac};
use orcinus_core::SandboxId;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Zeroize-on-drop secret byte buffer with redacted `Debug` for `Message::FillSecret`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct RedactedFillBytes(Vec<u8>);

impl fmt::Debug for RedactedFillBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedactedFillBytes")
            .field("len", &self.0.len())
            .field("bytes", &"[REDACTED]")
            .finish()
    }
}

impl RedactedFillBytes {
    #[must_use]
    pub fn from_vec(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn expose_bytes(&self) -> &[u8] {
        &self.0
    }
}

type HmacSha256 = Hmac<Sha256>;

pub const PROTO_VERSION: u16 = 1;
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_EXEC_OUTPUT_BYTES: usize = 1024 * 1024;
pub const FILE_CHUNK_SIZE: usize = 256 * 1024;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("frame length {0} exceeds maximum {MAX_FRAME_BYTES}")]
    FrameTooLarge(usize),
    #[error("invalid cbor payload: {0}")]
    InvalidCbor(String),
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtocolErrorCode {
    ProtocolMismatch,
    Unauthorized,
    Timeout,
    PathEscape,
    TooLarge,
    RateLimited,
    Io,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySpan {
    pub name: String,
    pub start_unix_ms: i64,
    pub end_unix_ms: i64,
    pub attrs: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecResult {
    pub exit_code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthResult {
    pub uptime_secs: u64,
    pub load_avg_1m: f64,
    pub disk_free_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Hello {
        proto_version: u16,
        sandbox_id: SandboxId,
        nonce: [u8; 16],
        mac: [u8; 32],
    },
    HelloAck {
        proto_version: u16,
    },
    Exec {
        cmd: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
        cwd: Option<String>,
        timeout_ms: u64,
        stdin: Option<Vec<u8>>,
    },
    ExecResult(ExecResult),
    PutFile {
        path: String,
        offset: u64,
        data: Vec<u8>,
        eof: bool,
    },
    PutFileAck,
    GetFile {
        path: String,
        offset: u64,
        max_bytes: u32,
    },
    FileChunk {
        offset: u64,
        data: Vec<u8>,
        eof: bool,
    },
    Screenshot,
    ScreenshotResult {
        png: Vec<u8>,
    },
    PtyOpen {
        session_id: uuid::Uuid,
        cols: u16,
        rows: u16,
    },
    PtyOpened {
        session_id: uuid::Uuid,
    },
    PtyInput {
        session_id: uuid::Uuid,
        data: Vec<u8>,
    },
    PtyResize {
        session_id: uuid::Uuid,
        cols: u16,
        rows: u16,
    },
    PtyRead {
        session_id: uuid::Uuid,
    },
    PtyOutput {
        session_id: uuid::Uuid,
        data: Vec<u8>,
    },
    PtyClose {
        session_id: uuid::Uuid,
    },
    CdpSnapshot {
        page_id: String,
        raw_cdp_ax_json: Vec<u8>,
    },
    CdpSnapshotResult(crate::cdp::AxSnapshot),
    CdpAct {
        element_ref: crate::cdp::ElementRef,
        action: crate::cdp::CdpActionKind,
    },
    CdpActResult {
        ok: bool,
        message: String,
    },
    CdpSetOrigin {
        page_id: String,
        origin: String,
    },
    CdpSetOriginAck,
    FillSecret {
        element_ref: crate::cdp::ElementRef,
        bound_origin: String,
        nonce: [u8; 16],
        secret_utf8: RedactedFillBytes,
    },
    FillSecretResult {
        ok: bool,
        status: String,
    },
    Health,
    HealthResult(HealthResult),
    ProxyConnect {
        proto_version: u16,
        sandbox_id: SandboxId,
        nonce: [u8; 16],
        mac: [u8; 32],
        target_host: String,
        target_port: u16,
    },
    ProxyConnectAck {
        ok: bool,
        error: Option<String>,
    },
    BrowserOpen {
        url: String,
        max_tabs: u32,
    },
    BrowserOpenResult {
        ok: bool,
        page_id: String,
        url: String,
        title: String,
        message: String,
    },
    BrowserBack,
    /// Reads a window of the current page's full text (additive; see PROTO_VERSION notes).
    BrowserRead {
        offset: u64,
        limit: u64,
    },
    BrowserReadResult {
        ok: bool,
        text: String,
        total_chars: u64,
        next_offset: Option<u64>,
        message: String,
    },
    BrowserInputPointer {
        x: u32,
        y: u32,
        button: u8,
    },
    BrowserInputKey {
        key: String,
        pressed: bool,
    },
    BrowserInputScroll {
        dx: i32,
        dy: i32,
    },
    BrowserInputAck,
    ProfileSeal,
    ProfileSealedResult {
        archive_bytes: Vec<u8>,
    },
    ProfileRestore {
        archive_bytes: Vec<u8>,
    },
    ProfileRestoreAck,
    Telemetry {
        spans: Vec<TelemetrySpan>,
    },
    Error {
        code: ProtocolErrorCode,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub id: u64,
    pub message: Message,
}

/// Computes `HMAC-SHA256(start_token, sandbox_id || nonce)`.
#[must_use]
pub fn compute_hello_mac(
    start_token: &[u8; 32],
    sandbox_id: SandboxId,
    nonce: &[u8; 16],
) -> [u8; 32] {
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(start_token).expect("32-byte key valid for HMAC");
    mac.update(sandbox_id.as_uuid().as_bytes());
    mac.update(nonce);
    mac.finalize().into_bytes().into()
}

/// Constant-time verification of guest `Hello` MAC.
#[must_use]
pub fn verify_hello_mac(
    start_token: &[u8; 32],
    sandbox_id: SandboxId,
    nonce: &[u8; 16],
    presented_mac: &[u8; 32],
) -> bool {
    let expected = compute_hello_mac(start_token, sandbox_id, nonce);
    bool::from(expected.ct_eq(presented_mac))
}

/// Encodes a [`Frame`] as `u32 BE length || CBOR`.
pub fn encode_frame(frame: &Frame) -> Result<Vec<u8>, ProtocolError> {
    let mut payload = Vec::new();
    ciborium::ser::into_writer(frame, &mut payload)
        .map_err(|e| ProtocolError::InvalidCbor(e.to_string()))?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge(payload.len()));
    }
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Pure decoder used by both runtime readers and the `cargo-fuzz` decoder target.
pub fn decode_frame_bytes(raw: &[u8]) -> Result<Frame, ProtocolError> {
    if raw.len() < 4 {
        return Err(ProtocolError::InvalidCbor("truncated length header".into()));
    }
    let len = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge(len));
    }
    if raw.len() < 4 + len {
        return Err(ProtocolError::InvalidCbor("truncated frame body".into()));
    }
    ciborium::de::from_reader(&raw[4..4 + len])
        .map_err(|e| ProtocolError::InvalidCbor(e.to_string()))
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &Frame,
) -> Result<(), ProtocolError> {
    let encoded = encode_frame(frame)?;
    writer.write_all(&encoded).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> Result<Frame, ProtocolError> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge(len));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    ciborium::de::from_reader(body.as_slice())
        .map_err(|e| ProtocolError::InvalidCbor(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip_and_oversize_rejection() {
        let id = SandboxId::new();
        let token = [0xAAu8; 32];
        let nonce = [0xBBu8; 16];
        let mac = compute_hello_mac(&token, id, &nonce);
        assert!(verify_hello_mac(&token, id, &nonce, &mac));
        assert!(!verify_hello_mac(&[0xCCu8; 32], id, &nonce, &mac));

        let frame = Frame {
            id: 42,
            message: Message::Hello {
                proto_version: PROTO_VERSION,
                sandbox_id: id,
                nonce,
                mac,
            },
        };
        let encoded = encode_frame(&frame).unwrap();
        let decoded = decode_frame_bytes(&encoded).unwrap();
        assert_eq!(frame, decoded);

        let too_big = (MAX_FRAME_BYTES as u32 + 1).to_be_bytes();
        assert!(matches!(
            decode_frame_bytes(&too_big),
            Err(ProtocolError::FrameTooLarge(_))
        ));
        assert!(matches!(
            decode_frame_bytes(&[0, 1]),
            Err(ProtocolError::InvalidCbor(_))
        ));
        assert!(matches!(
            decode_frame_bytes(&[0, 0, 0, 10, 1, 2]),
            Err(ProtocolError::InvalidCbor(_))
        ));
        assert!(matches!(
            decode_frame_bytes(&[0, 0, 0, 2, 0xff, 0xff]),
            Err(ProtocolError::InvalidCbor(_))
        ));
    }

    #[tokio::test]
    async fn async_read_frame_rejects_oversize_and_invalid_cbor() {
        use tokio::io::AsyncWriteExt;

        let (mut w, mut r) = tokio::io::duplex(64);
        w.write_all(&(MAX_FRAME_BYTES as u32 + 1).to_be_bytes())
            .await
            .unwrap();
        assert!(matches!(
            read_frame(&mut r).await,
            Err(ProtocolError::FrameTooLarge(_))
        ));

        let (mut w2, mut r2) = tokio::io::duplex(64);
        w2.write_all(&[0, 0, 0, 2, 0xff, 0xff]).await.unwrap();
        assert!(matches!(
            read_frame(&mut r2).await,
            Err(ProtocolError::InvalidCbor(_))
        ));
    }
}
