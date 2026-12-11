use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Chrome native messaging caps host-to-extension messages at 1 MiB.
pub const MAX_NATIVE_FRAME_BYTES: usize = 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ExtDriverError {
    #[error("chrome extension surface is locked by enterprise policy")]
    PolicyLocked,
    #[error("chrome extension surface is not enabled")]
    NotEnabled,
    #[error("extension ID is not pinned/authorized: {0}")]
    UnauthorizedExtensionId(String),
    #[error("invalid pairing code or signature")]
    InvalidPairing,
    #[error("extension pairing {0} has been revoked")]
    Revoked(Uuid),
    #[error("action denied by user or policy: {0}")]
    Denied(String),
    #[error("forbidden cookie or profile access attempted: {0}")]
    ForbiddenCookieOrProfileAccess(String),
    #[error("native messaging protocol error: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtActionKind {
    SnapshotTab,
    Click,
    Type,
    Scroll,
    Navigate,
    ReadSelection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExtMessage {
    Hello {
        protocol_version: u32,
        pairing_id: Uuid,
        extension_id: String,
        nonce_hex: String,
        signature_hex: String,
    },
    HelloAck {
        protocol_version: u32,
        pairing_id: Uuid,
        bot_id: Uuid,
    },
    Pair {
        pairing_code: String,
        extension_id: String,
        browser: String,
        public_key_hex: String,
    },
    PairAck {
        pairing_id: Uuid,
        bot_id: Uuid,
    },
    Act {
        request_id: Uuid,
        pairing_id: Uuid,
        tab_id: u64,
        origin: String,
        action: ExtActionKind,
        payload: serde_json::Value,
    },
    Result {
        request_id: Uuid,
        ok: bool,
        data: serde_json::Value,
    },
    Revoke {
        pairing_id: Uuid,
        reason: String,
    },
    Error {
        request_id: Option<Uuid>,
        code: String,
        message: String,
    },
}

const FORBIDDEN_COOKIE_PROFILE_TERMS: &[&str] = &[
    "document.cookie",
    "chrome.cookies",
    "browser.cookies",
    "set-cookie",
    "webrequest",
    "login data",
    ".chrome-profile",
    "user data/default/cookies",
    "local state",
];

/// Rejects any extension action or payload attempting to inspect browser cookies,
/// signed-in profile files, or raw `webRequest` bodies.
pub fn validate_no_cookie_or_profile_access(
    origin: &str,
    payload: &serde_json::Value,
) -> Result<(), ExtDriverError> {
    let lower_origin = origin.trim().to_ascii_lowercase();
    if lower_origin.starts_with("chrome://")
        || lower_origin.starts_with("chrome-extension://")
        || lower_origin.starts_with("file://")
        || lower_origin.starts_with("edge://")
        || lower_origin.starts_with("about:")
    {
        return Err(ExtDriverError::ForbiddenCookieOrProfileAccess(format!(
            "privileged scheme forbidden: {origin}"
        )));
    }
    if !(lower_origin.starts_with("https://") || lower_origin.starts_with("http://")) {
        return Err(ExtDriverError::Protocol(format!(
            "unsupported origin scheme: {origin}"
        )));
    }
    let serialized = serde_json::to_string(payload)
        .unwrap_or_default()
        .to_ascii_lowercase();
    for term in FORBIDDEN_COOKIE_PROFILE_TERMS {
        if serialized.contains(term) {
            return Err(ExtDriverError::ForbiddenCookieOrProfileAccess(
                (*term).to_string(),
            ));
        }
    }
    Ok(())
}

/// Encodes an [`ExtMessage`] with Chrome's 4-byte little-endian length prefix.
pub fn encode_native_frame(msg: &ExtMessage) -> Result<Vec<u8>, ExtDriverError> {
    let body = serde_json::to_vec(msg).map_err(|e| ExtDriverError::Protocol(e.to_string()))?;
    if body.len() > MAX_NATIVE_FRAME_BYTES {
        return Err(ExtDriverError::Protocol(format!(
            "frame size {} exceeds max {MAX_NATIVE_FRAME_BYTES}",
            body.len()
        )));
    }
    let len = u32::try_from(body.len())
        .map_err(|_| ExtDriverError::Protocol("frame length overflow".into()))?;
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Decodes one Chrome native-messaging frame (4-byte LE length prefix + UTF-8 JSON).
pub fn decode_native_frame(bytes: &[u8]) -> Result<(ExtMessage, usize), ExtDriverError> {
    if bytes.len() < 4 {
        return Err(ExtDriverError::Protocol(
            "truncated 4-byte length header".into(),
        ));
    }
    let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if len == 0 || len > MAX_NATIVE_FRAME_BYTES {
        return Err(ExtDriverError::Protocol(format!(
            "invalid native frame length {len}"
        )));
    }
    let total = 4usize
        .checked_add(len)
        .ok_or_else(|| ExtDriverError::Protocol("frame length overflow".into()))?;
    if bytes.len() < total {
        return Err(ExtDriverError::Protocol("incomplete frame body".into()));
    }
    let msg: ExtMessage = serde_json::from_slice(&bytes[4..total])
        .map_err(|e| ExtDriverError::Protocol(format!("invalid JSON frame: {e}")))?;
    Ok((msg, total))
}
