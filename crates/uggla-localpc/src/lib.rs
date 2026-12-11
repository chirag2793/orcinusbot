//! Local-PC confined filesystem surface (`011-extra-surfaces` US3 / R4).
//!
//! Off by default, locked by `EnterprisePolicyLock`, strictly confined to explicitly
//! granted canonical roots, routed through per-action approvals (no always-allow
//! for delete or overwrite), and immediately revocable via [`KillSwitch`].

pub mod consent;
pub mod fs;
pub mod revoke;
pub mod roots;

pub use consent::{
    ApprovalDecision, ConsentAction, ConsentError, ConsentVerifier, LocalPcOpKind,
    classify_localpc_risk,
};
pub use fs::{
    ConfinedDirEntry, LocalPcAuditEvent, LocalPcEngine, LocalPcOpRequest, LocalPcOpResult,
};
pub use revoke::KillSwitch;
pub use roots::{GrantMode, LocalPcError, RootGrant, hmac_path, resolve_confined_path};

pub const CRATE_NAME: &str = "uggla-localpc";
