//! Sandbox driver traits, host-guest CBOR protocol, container driver, egress proxy, and telemetry scrubber.

pub mod cdp;
// The container driver and its host channel use Unix domain sockets, so they are Unix-only.
#[cfg(all(feature = "driver", unix))]
pub mod container;
pub mod derived_creds;
#[cfg(feature = "driver")]
pub mod driver;
#[cfg(feature = "driver")]
pub mod egress;
#[cfg(all(feature = "driver", unix))]
pub mod host_channel;
pub mod protocol;
pub mod seccomp_chromium;
#[cfg(feature = "driver")]
pub mod stream;
#[cfg(feature = "driver")]
pub mod telemetry;
pub mod term;

#[cfg(feature = "driver")]
pub mod drivers;
#[cfg(feature = "driver")]
pub mod guest_catalog;

pub const CORE_CRATE: &str = orcinus_core::CRATE_NAME;
