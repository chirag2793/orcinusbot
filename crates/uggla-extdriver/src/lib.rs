//! Chrome-extension native-messaging driver (`011-extra-surfaces` US4 / R5).
//!
//! Off by default, locked by `EnterprisePolicyLock`, authenticated via pinned
//! extension ID and Ed25519 pairing keys, per-origin runtime permissions only,
//! zero cookie/profile access, per-action approvals, and instant revocation.

pub mod native_host;
pub mod pairing;
pub mod protocol;

pub use native_host::{ExtApprovalGate, ExtDecision, NativeMessagingHost};
pub use pairing::{
    ALLOWED_MV3_PERMISSIONS, FORBIDDEN_MV3_PERMISSIONS, PairedExtension, PairingChallenge,
    PairingRegistry, audit_manifest_permissions, is_valid_chrome_extension_id,
};
pub use protocol::{
    ExtActionKind, ExtDriverError, ExtMessage, MAX_NATIVE_FRAME_BYTES, decode_native_frame,
    encode_native_frame, validate_no_cookie_or_profile_access,
};

pub const CRATE_NAME: &str = "uggla-extdriver";
