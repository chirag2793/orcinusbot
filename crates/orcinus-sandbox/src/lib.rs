//! Sandbox driver traits, host-guest CBOR protocol, container driver, egress proxy, and telemetry scrubber.

pub mod cdp;
#[cfg(feature = "driver")]
pub mod container;
pub mod derived_creds;
#[cfg(feature = "driver")]
pub mod driver;
#[cfg(feature = "driver")]
pub mod egress;
#[cfg(feature = "driver")]
pub mod host_channel;
pub mod protocol;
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
