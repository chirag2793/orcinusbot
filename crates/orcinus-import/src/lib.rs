//! Opt-in 1Password (`op`) and Bitwarden (`bw`) credential import via external CLI
//! subprocesses only (zero GPL linkage), defaulting to reference-only mode.

pub mod bitwarden;
pub mod onepassword;
pub mod reference_mode;

pub const CRATE_NAME: &str = "orcinus-import";
