//! Windows guest agent (`sandboxd-windows`): UI Automation snapshot tree parser,
//! Win32 input dispatch plan, and shared `sandboxd` driver conformance backend (`011` T015/T017).

pub mod agent;
pub mod uia;

pub use agent::{WindowsGuestBackend, WindowsGuestConfig};
pub use uia::{
    MAX_UIA_DEPTH, MAX_UIA_NODES, UiaError, UiaNodeInput, Win32InputAction, parse_uia_tree_json,
};

pub const CRATE_NAME: &str = "uggla-guest-windows";
