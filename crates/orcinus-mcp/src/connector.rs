//! Core `Connector` trait, `ToolSpec`, `ConnectorContext`, and `ConnectorOutput` (`FR-001`, `FR-006`).

use std::fmt;

use async_trait::async_trait;
use orcinus_approvals::policy::RiskClass;
use orcinus_core::{Edition, OrgId, SubjectId};
use orcinus_vault::SecretBytes;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::McpError;
use crate::sanitize::{SanitizedDescription, cap_tool_output};

/// Sanitized, risk-classified tool specification exposed by a [`Connector`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: SanitizedDescription,
    pub input_schema: serde_json::Value,
    pub risk_class: RiskClass,
    pub idempotent: bool,
    pub read_only_hint: Option<bool>,
}

/// Output produced by a connector tool invocation.
///
/// Security invariant (`FR-006`): `tainted` is ALWAYS `true` for every connector output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorOutput {
    pub content: String,
    pub raw_json: serde_json::Value,
    pub idempotent: bool,
    pub tainted: bool,
}

impl ConnectorOutput {
    /// Constructs a [`ConnectorOutput`] with `tainted = true` unconditionally enforced.
    #[must_use]
    pub fn new(
        content: impl Into<String>,
        raw_json: serde_json::Value,
        idempotent: bool,
    ) -> Self {
        Self {
            content: content.into(),
            raw_json,
            idempotent,
            tainted: true,
        }
    }

    /// Constructs a [`ConnectorOutput`] enforcing both `tainted = true` and a byte size cap
    /// on `raw_json`.
    #[must_use]
    pub fn new_capped(
        content: impl Into<String>,
        raw_json: serde_json::Value,
        idempotent: bool,
        max_bytes: usize,
    ) -> (Self, bool) {
        let (capped_json, truncated) = cap_tool_output(raw_json, max_bytes);
        let mut content_s = content.into();
        if truncated && content_s.len() > max_bytes {
            let mut end = max_bytes.min(content_s.len());
            while end > 0 && !content_s.is_char_boundary(end) {
                end -= 1;
            }
            content_s.truncate(end);
        }
        (Self::new(content_s, capped_json, idempotent), truncated)
    }
}

/// Execution context passed to [`Connector::call`].
///
/// Custom [`fmt::Debug`] redacts `oauth_token` to `[REDACTED]`.
#[derive(Clone)]
pub struct ConnectorContext {
    pub org_id: OrgId,
    pub bot_id: Uuid,
    pub run_id: Uuid,
    pub subject_id: SubjectId,
    pub edition: Edition,
    pub oauth_token: Option<SecretBytes>,
}

impl fmt::Debug for ConnectorContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectorContext")
            .field("org_id", &self.org_id)
            .field("bot_id", &self.bot_id)
            .field("run_id", &self.run_id)
            .field("subject_id", &self.subject_id)
            .field("edition", &self.edition)
            .field(
                "oauth_token",
                &self.oauth_token.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

/// Protocol-agnostic connector boundary isolating `rmcp` and third-party adapters (`FR-001`).
#[async_trait]
pub trait Connector: Send + Sync {
    /// Stable connector identifier (e.g. `"github"`, `"slack"`).
    fn id(&self) -> &str;

    /// Returns the discovered and risk-classified tools with sanitized descriptions.
    fn tools(&self) -> Vec<ToolSpec>;

    /// Executes a tool call and returns an output tagged `tainted = true`.
    async fn call(
        &self,
        ctx: &ConnectorContext,
        tool: &str,
        args: serde_json::Value,
    ) -> Result<ConnectorOutput, McpError>;

    /// Verifies transport/peer liveness.
    async fn health(&self) -> Result<(), McpError>;
}
