//! First-wave, batch-2, and first-party connectors for Spec 005 (`T013`, `T014`, `T019`, `T020`).
//!
//! Provides:
//! - Embedded catalog TOML manifests (`connectors/*.toml`) via [`CatalogManifestEntry`],
//!   [`all_builtin_manifests`], and [`manifest_by_id`]
//! - [`CatalogConnectorAdapter`] implementing [`orcinus_mcp::Connector`] over `rmcp` or TLS 1.3 HTTP/JSON-RPC
//!   with egress allowlist enforcement, rate limiting, R4 risk classification, R5 description sanitization,
//!   BYO OAuth config support, and `tainted = true` outputs
//! - Typed Wave 1 (`GitHubConnector`, `SlackConnector`, `NotionConnector`, `LinearConnector`,
//!   `GmailConnector`, `GoogleCalendarConnector`), Batch 2 (`OutlookConnector`, `CalendlyConnector`,
//!   `GranolaConnector`, `FigmaConnector`, `CanvaConnector`), and First-Party (`DiscordConnector`,
//!   `MeetConnector`, `MediaGenConnector` with `RiskClass::Spend` budget integration) connectors.

pub mod adapter;
pub mod batch2;
pub mod catalog;
pub mod first_party;
mod macros;
pub mod wave1;

pub use adapter::CatalogConnectorAdapter;
pub use batch2::{
    Batch2Connectors, CalendlyConnector, CanvaConnector, FigmaConnector, GranolaConnector,
    OutlookConnector,
};
pub use catalog::{
    CatalogCategory, CatalogManifestEntry, all_builtin_manifests, batch2_manifests,
    builtin_entries, first_party_manifests, manifest_by_id, manifest_entry_by_id,
    manifests_by_category, wave1_manifests,
};
pub use first_party::{
    DEFAULT_IMAGE_COST_MICRO_EUR, DEFAULT_VIDEO_COST_MICRO_EUR, DiscordConnector,
    FirstPartyConnectors, MediaGenBudgetConfig, MediaGenConnector, MeetConnector,
};
pub use wave1::{
    GitHubConnector, GmailConnector, GoogleCalendarConnector, LinearConnector, NotionConnector,
    SlackConnector, Wave1Connectors,
};
