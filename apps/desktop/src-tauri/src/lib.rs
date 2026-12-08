//! Orcinus Desktop shell library: authenticated IPC, signed policy-lock client,
//! signed anti-rollback updater, global hotkey routing, and tray lifecycle.

pub mod codesign;
pub mod hotkeys;
pub mod ipc;
pub mod policy_lock;
pub mod tray;
pub mod updater;

pub const CRATE_NAME: &str = "orcinus-desktop";
