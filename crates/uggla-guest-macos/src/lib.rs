//! macOS guest agent (`sandboxd-macos`): Apple Silicon Virtualization.framework
//! hardware & EULA gate, Accessibility tree parser, CGEvent input actions, and
//! shared `sandboxd` driver conformance backend (`011` T016/T017).

pub mod accessibility;
pub mod agent;

pub use accessibility::{
    AX_MAX_DEPTH, AX_MAX_NODES, AccessibilityError, AxElementInput, CgEventAction,
    parse_accessibility_tree_json,
};
pub use agent::{
    APPLE_EULA_MAX_VMS, HostArchProbe, MacosGuestBackend, MacosHardwareError,
    verify_apple_silicon_host,
};

pub const CRATE_NAME: &str = "uggla-guest-macos";
