//! Batch 2 catalog connectors (`T019`):
//! Microsoft Outlook, Calendly, Granola, Figma, and Canva.

use orcinus_mcp::ConnectorManifest;

use crate::catalog::batch2_manifests;
use crate::macros::define_catalog_connector;

define_catalog_connector!(
    /// Microsoft Outlook (Graph / Work IQ) connector (`connectors/outlook.toml`).
    pub struct OutlookConnector,
    id = "outlook"
);

define_catalog_connector!(
    /// Calendly remote MCP connector (`connectors/calendly.toml`).
    pub struct CalendlyConnector,
    id = "calendly"
);

define_catalog_connector!(
    /// Granola remote MCP connector (`connectors/granola.toml`).
    pub struct GranolaConnector,
    id = "granola"
);

define_catalog_connector!(
    /// Figma remote MCP connector (`connectors/figma.toml`).
    pub struct FigmaConnector,
    id = "figma"
);

define_catalog_connector!(
    /// Canva remote MCP connector (`connectors/canva.toml`).
    pub struct CanvaConnector,
    id = "canva"
);

/// Namespace & catalog helpers for all Batch 2 connectors.
#[derive(Debug, Clone, Copy, Default)]
pub struct Batch2Connectors;

impl Batch2Connectors {
    /// Stable connector IDs for Batch 2.
    pub const IDS: &'static [&'static str] = &[
        OutlookConnector::ID,
        CalendlyConnector::ID,
        GranolaConnector::ID,
        FigmaConnector::ID,
        CanvaConnector::ID,
    ];

    /// Returns all parsed Batch 2 [`ConnectorManifest`] definitions.
    #[must_use]
    pub fn manifests() -> Vec<ConnectorManifest> {
        batch2_manifests()
    }
}
