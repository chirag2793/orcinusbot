//! Wave 1 catalog connectors (`T013`, `T014`):
//! GitHub, Slack, Notion, Linear, Gmail, and Google Calendar (including BYO OAuth support).

use orcinus_mcp::ConnectorManifest;

use crate::catalog::wave1_manifests;
use crate::macros::define_catalog_connector;

define_catalog_connector!(
    /// GitHub remote MCP connector (`connectors/github.toml`).
    pub struct GitHubConnector,
    id = "github"
);

define_catalog_connector!(
    /// Slack remote MCP connector (`connectors/slack.toml`).
    pub struct SlackConnector,
    id = "slack"
);

define_catalog_connector!(
    /// Notion remote MCP connector (`connectors/notion.toml`).
    pub struct NotionConnector,
    id = "notion"
);

define_catalog_connector!(
    /// Linear remote MCP connector (`connectors/linear.toml`).
    pub struct LinearConnector,
    id = "linear"
);

define_catalog_connector!(
    /// Gmail OAuth/MCP connector with BYO OAuth support (`connectors/gmail.toml`).
    pub struct GmailConnector,
    id = "gmail"
);

define_catalog_connector!(
    /// Google Calendar OAuth/MCP connector with BYO OAuth support (`connectors/google-calendar.toml`).
    pub struct GoogleCalendarConnector,
    id = "google-calendar"
);

/// Namespace & catalog helpers for all Wave 1 connectors.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wave1Connectors;

impl Wave1Connectors {
    /// Stable connector IDs for Wave 1.
    pub const IDS: &'static [&'static str] = &[
        GitHubConnector::ID,
        SlackConnector::ID,
        NotionConnector::ID,
        LinearConnector::ID,
        GmailConnector::ID,
        GoogleCalendarConnector::ID,
    ];

    /// Returns all parsed Wave 1 [`ConnectorManifest`] definitions.
    #[must_use]
    pub fn manifests() -> Vec<ConnectorManifest> {
        wave1_manifests()
    }
}
