//! Sandbox driver traits, host-guest CBOR protocol, container driver, egress proxy, and telemetry scrubber.

#[cfg(feature = "driver")]
pub mod container;
#[cfg(feature = "driver")]
pub mod driver;
#[cfg(feature = "driver")]
pub mod egress;
#[cfg(feature = "driver")]
pub mod host_channel;
pub mod protocol;
#[cfg(feature = "driver")]
pub mod telemetry;

pub const CORE_CRATE: &str = orcinus_core::CRATE_NAME;
