//! RFC 9728 Protected Resource Metadata & RFC 8414 Authorization Server discovery (`R2` / `FR-003`).

use serde::{Deserialize, Serialize};
use url::Url;

use crate::egress::ConnectorEgressGuard;
use crate::error::McpError;

/// RFC 9728 OAuth 2.0 Protected Resource Metadata document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedResourceMetadata {
    pub resource: String,
    #[serde(default)]
    pub authorization_servers: Vec<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
    #[serde(default)]
    pub bearer_methods_supported: Vec<String>,
}

/// RFC 8414 OAuth 2.0 Authorization Server Metadata document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationServerMetadata {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
    #[serde(default)]
    pub client_id_metadata_document_supported: bool,
}

/// Fetches and validates RFC 9728 `/.well-known/oauth-protected-resource` metadata
/// strictly through [`ConnectorEgressGuard`].
pub async fn discover_protected_resource(
    client: &reqwest::Client,
    egress: &ConnectorEgressGuard,
    resource_metadata_url: &str,
) -> Result<ProtectedResourceMetadata, McpError> {
    let (validated_url, _) = egress.validate_url(resource_metadata_url).await?;
    let resp = client
        .get(validated_url)
        .send()
        .await
        .map_err(|e| McpError::OAuth(format!("rfc9728 metadata fetch failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(McpError::OAuth(format!(
            "rfc9728 metadata returned HTTP {}",
            resp.status()
        )));
    }

    let meta: ProtectedResourceMetadata = resp
        .json()
        .await
        .map_err(|e| McpError::OAuth(format!("invalid rfc9728 metadata json: {e}")))?;

    Url::parse(&meta.resource)
        .map_err(|_| McpError::OAuth("rfc9728 resource is not a valid URL".into()))?;
    if meta.authorization_servers.is_empty() {
        return Err(McpError::OAuth(
            "rfc9728 metadata missing authorization_servers".into(),
        ));
    }
    for srv in &meta.authorization_servers {
        Url::parse(srv).map_err(|_| {
            McpError::OAuth("rfc9728 authorization_server is not a valid URL".into())
        })?;
    }

    Ok(meta)
}

/// Fetches and validates RFC 8414 authorization server metadata for `issuer_url`
/// strictly through [`ConnectorEgressGuard`].
pub async fn discover_authorization_server(
    client: &reqwest::Client,
    egress: &ConnectorEgressGuard,
    issuer_url: &str,
) -> Result<AuthorizationServerMetadata, McpError> {
    let mut well_known = Url::parse(issuer_url)
        .map_err(|_| McpError::OAuth("invalid authorization server issuer url".into()))?;
    let base_path = well_known.path().trim_end_matches('/').to_string();
    well_known.set_path(&format!(
        "{base_path}/.well-known/oauth-authorization-server"
    ));

    let (validated_url, _) = egress.validate_url(well_known.as_str()).await?;
    let resp =
        client.get(validated_url).send().await.map_err(|e| {
            McpError::OAuth(format!("oauth authorization metadata fetch failed: {e}"))
        })?;

    if !resp.status().is_success() {
        return Err(McpError::OAuth(format!(
            "oauth authorization metadata returned HTTP {}",
            resp.status()
        )));
    }

    let meta: AuthorizationServerMetadata = resp
        .json()
        .await
        .map_err(|e| McpError::OAuth(format!("invalid authorization metadata json: {e}")))?;

    if !meta.code_challenge_methods_supported.is_empty()
        && !meta
            .code_challenge_methods_supported
            .iter()
            .any(|m| m == "S256")
    {
        return Err(McpError::OAuth(
            "authorization server does not advertise PKCE S256 support".into(),
        ));
    }
    egress.validate_url(&meta.authorization_endpoint).await?;
    egress.validate_url(&meta.token_endpoint).await?;

    Ok(meta)
}
