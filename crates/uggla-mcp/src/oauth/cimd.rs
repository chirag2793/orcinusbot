//! OAuth 2.1 Client ID Metadata Document (CIMD) builder and validator (`R2` / `FR-003`).

use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::McpError;
use crate::oauth::pkce::validate_redirect_uri;

/// MCP OAuth Client ID Metadata Document (`client_id` is an HTTPS URL serving this JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientIdMetadataDocument {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub grant_types: Vec<String>,
    pub response_types: Vec<String>,
    pub token_endpoint_auth_method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<String>,
}

impl ClientIdMetadataDocument {
    /// Creates a public PKCE Client ID Metadata Document.
    pub fn new_public_pkce(
        client_id_url: impl Into<String>,
        client_name: impl Into<String>,
        redirect_uris: Vec<String>,
    ) -> Result<Self, McpError> {
        let doc = Self {
            client_id: client_id_url.into(),
            client_name: client_name.into(),
            redirect_uris,
            grant_types: vec!["authorization_code".into(), "refresh_token".into()],
            response_types: vec!["code".into()],
            token_endpoint_auth_method: "none".into(),
            client_uri: None,
            contacts: Vec::new(),
        };
        doc.validate()?;
        Ok(doc)
    }

    /// Validates CIMD invariants:
    /// - `client_id` is an HTTPS URL with a non-root path, no userinfo, no fragment
    /// - `redirect_uris` are non-empty and valid
    /// - `grant_types` includes `authorization_code`
    /// - `response_types` includes `code`
    /// - `token_endpoint_auth_method` is `none` for public PKCE clients.
    pub fn validate(&self) -> Result<(), McpError> {
        let parsed = Url::parse(&self.client_id)
            .map_err(|_| McpError::OAuth("CIMD client_id must be a valid URL".into()))?;
        if parsed.scheme() != "https" {
            return Err(McpError::OAuth(
                "CIMD client_id must use the https scheme".into(),
            ));
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(McpError::OAuth(
                "CIMD client_id must not contain userinfo".into(),
            ));
        }
        if parsed.fragment().is_some() {
            return Err(McpError::OAuth(
                "CIMD client_id must not contain a fragment".into(),
            ));
        }
        if parsed.path().is_empty() || parsed.path() == "/" {
            return Err(McpError::OAuth(
                "CIMD client_id URL must include a non-root path".into(),
            ));
        }
        if self.client_name.trim().is_empty() {
            return Err(McpError::OAuth("CIMD client_name must be non-empty".into()));
        }
        if self.redirect_uris.is_empty() {
            return Err(McpError::OAuth(
                "CIMD redirect_uris must contain at least one URI".into(),
            ));
        }
        for uri in &self.redirect_uris {
            validate_redirect_uri(uri)?;
        }
        if !self.grant_types.iter().any(|g| g == "authorization_code") {
            return Err(McpError::OAuth(
                "CIMD grant_types must include `authorization_code`".into(),
            ));
        }
        if !self.response_types.iter().any(|r| r == "code") {
            return Err(McpError::OAuth(
                "CIMD response_types must include `code`".into(),
            ));
        }
        if self.token_endpoint_auth_method != "none" {
            return Err(McpError::OAuth(
                "CIMD public PKCE client must set token_endpoint_auth_method = `none`".into(),
            ));
        }
        Ok(())
    }

    /// Serializes the validated document as JSON.
    pub fn to_json_string(&self) -> Result<String, McpError> {
        self.validate()?;
        serde_json::to_string_pretty(self)
            .map_err(|e| McpError::OAuth(format!("CIMD json serialize error: {e}")))
    }
}
