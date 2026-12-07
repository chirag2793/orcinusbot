//! Connector manifest schema (`connectors/*.toml`), validation, canonical TOML
//! serialization, SHA-256 digest computation, and SemVer comparison.

use std::cmp::Ordering;
use std::collections::HashSet;

use orcinus_sandbox::egress::domain_allowed;
use orcinus_store::ConnectorVisibility;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::error::McpError;

/// Parsed SemVer 2.0.0 version supporting strict precedence comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    /// Parses a SemVer string (`MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]`).
    pub fn parse(raw: &str) -> Result<Self, McpError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            return Err(McpError::InvalidManifest(
                "version must be a non-empty SemVer string".into(),
            ));
        }
        let without_build = trimmed.split('+').next().unwrap_or(trimmed);
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) => {
                if p.is_empty() {
                    return Err(McpError::InvalidManifest(format!(
                        "empty pre-release identifier in version `{raw}`"
                    )));
                }
                (c, Some(p.to_string()))
            }
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major_s = parts.next().ok_or_else(|| {
            McpError::InvalidManifest(format!("invalid semver `{raw}`: missing major"))
        })?;
        let minor_s = parts.next().ok_or_else(|| {
            McpError::InvalidManifest(format!("invalid semver `{raw}`: missing minor"))
        })?;
        let patch_s = parts.next().ok_or_else(|| {
            McpError::InvalidManifest(format!("invalid semver `{raw}`: missing patch"))
        })?;
        if parts.next().is_some() {
            return Err(McpError::InvalidManifest(format!(
                "invalid semver `{raw}`: too many components"
            )));
        }
        let parse_num = |s: &str| -> Result<u64, McpError> {
            if s.is_empty() || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(McpError::InvalidManifest(format!(
                    "invalid semver numeric component `{s}` in `{raw}`"
                )));
            }
            s.parse::<u64>().map_err(|_| {
                McpError::InvalidManifest(format!("semver component overflow in `{raw}`"))
            })
        };
        Ok(Self {
            major: parse_num(major_s)?,
            minor: parse_num(minor_s)?,
            patch: parse_num(patch_s)?,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => cmp_prerelease(a, b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn cmp_prerelease(a: &str, b: &str) -> Ordering {
    let mut ia = a.split('.');
    let mut ib = b.split('.');
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(pa), Some(pb)) => {
                let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => pa.cmp(pb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorMetadata {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub category: String,
    pub visibility: ConnectorVisibility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportKind {
    RemoteMcp,
    HttpApi,
    OauthApi,
    Stdio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestTransport {
    pub kind: TransportKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    Oauth2Pkce,
    ApiKey,
    Bearer,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestAuth {
    pub kind: AuthKind,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorization_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_metadata_url: Option<String>,
    #[serde(default)]
    pub cimd_supported: bool,
    #[serde(default)]
    pub byo_oauth_supported: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEgress {
    pub domains: Vec<String>,
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestPermissions {
    #[serde(default)]
    pub scopes: Vec<String>,
    pub data_access: String,
    #[serde(default = "default_true")]
    pub requires_user_approval_for_writes: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestTool {
    pub name: String,
    pub description: String,
    pub risk_class: String,
    pub idempotent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only_hint: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_schema: Option<serde_json::Value>,
}

/// Declarative connector manifest matching `connectors/*.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorManifest {
    pub connector: ConnectorMetadata,
    pub transport: ManifestTransport,
    pub auth: ManifestAuth,
    pub egress: ManifestEgress,
    pub permissions: ManifestPermissions,
    #[serde(rename = "tool", default)]
    pub tool: Vec<ManifestTool>,
}

impl ConnectorManifest {
    /// Parses a TOML manifest and validates all structural and security invariants.
    pub fn from_toml_str(raw: &str) -> Result<Self, McpError> {
        let manifest: Self = toml::from_str(raw)
            .map_err(|e| McpError::InvalidManifest(format!("toml parse error: {e}")))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Returns declared tools.
    #[must_use]
    pub fn tools(&self) -> &[ManifestTool] {
        &self.tool
    }

    /// Looks up a declared tool by exact name.
    #[must_use]
    pub fn find_tool(&self, name: &str) -> Option<&ManifestTool> {
        self.tool.iter().find(|t| t.name == name)
    }

    /// Validates required metadata, SemVer, egress domain allowlist, URL matching,
    /// transport parameters, and declared tools.
    pub fn validate(&self) -> Result<(), McpError> {
        validate_non_empty_no_ctrl("connector.id", &self.connector.id)?;
        if !self
            .connector
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(McpError::InvalidManifest(
                "connector.id must contain only ASCII alphanumeric, `-`, or `_`".into(),
            ));
        }
        validate_non_empty_no_ctrl("connector.name", &self.connector.name)?;
        validate_non_empty_no_ctrl("connector.publisher", &self.connector.publisher)?;
        validate_non_empty_no_ctrl("connector.category", &self.connector.category)?;
        SemVer::parse(&self.connector.version)?;

        if self.egress.domains.is_empty() {
            return Err(McpError::InvalidManifest(
                "egress.domains must declare at least one allowed domain".into(),
            ));
        }
        for domain in &self.egress.domains {
            validate_egress_domain(domain)?;
        }

        match self.transport.kind {
            TransportKind::Stdio => {
                let cmd = self.transport.command.as_deref().ok_or_else(|| {
                    McpError::InvalidManifest(
                        "stdio transport requires non-empty `transport.command`".into(),
                    )
                })?;
                validate_non_empty_no_ctrl("transport.command", cmd)?;
                if let Some(ep) = self.transport.endpoint.as_deref() {
                    validate_url_against_egress("transport.endpoint", ep, &self.egress.domains)?;
                }
            }
            TransportKind::RemoteMcp | TransportKind::HttpApi | TransportKind::OauthApi => {
                let ep = self.transport.endpoint.as_deref().ok_or_else(|| {
                    McpError::InvalidManifest(
                        "remote/http transport requires `transport.endpoint`".into(),
                    )
                })?;
                validate_url_against_egress("transport.endpoint", ep, &self.egress.domains)?;
            }
        }

        if let Some(url) = self.auth.authorization_url.as_deref() {
            validate_url_against_egress("auth.authorization_url", url, &self.egress.domains)?;
        }
        if let Some(url) = self.auth.token_url.as_deref() {
            validate_url_against_egress("auth.token_url", url, &self.egress.domains)?;
        }
        if let Some(url) = self.auth.resource_metadata_url.as_deref() {
            validate_url_against_egress(
                "auth.resource_metadata_url",
                url,
                &self.egress.domains,
            )?;
        }
        if self.auth.kind == AuthKind::Oauth2Pkce
            && (self.auth.authorization_url.is_none() || self.auth.token_url.is_none())
        {
            return Err(McpError::InvalidManifest(
                "oauth2_pkce auth requires authorization_url and token_url".into(),
            ));
        }

        validate_non_empty_no_ctrl("permissions.data_access", &self.permissions.data_access)?;

        if self.tool.is_empty() {
            return Err(McpError::InvalidManifest(
                "manifest must declare at least one [[tool]]".into(),
            ));
        }
        let mut seen = HashSet::new();
        for tool in &self.tool {
            validate_non_empty_no_ctrl("tool.name", &tool.name)?;
            if !seen.insert(tool.name.as_str()) {
                return Err(McpError::InvalidManifest(format!(
                    "duplicate tool declaration `{}`",
                    tool.name
                )));
            }
            if tool.description.chars().any(char::is_control) {
                return Err(McpError::InvalidManifest(format!(
                    "tool `{}` description contains control characters",
                    tool.name
                )));
            }
            match tool.risk_class.as_str() {
                "read" | "external_write" | "send" | "spend" | "secret_use" | "irreversible"
                | "credential_change" | "unknown" => {}
                other => {
                    return Err(McpError::InvalidManifest(format!(
                        "tool `{}` has invalid risk_class `{other}`",
                        tool.name
                    )));
                }
            }
        }

        Ok(())
    }

    /// Produces deterministic canonical TOML bytes after validating the manifest.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, McpError> {
        self.validate()?;
        let s = toml::to_string(self)
            .map_err(|e| McpError::InvalidManifest(format!("canonical serialize error: {e}")))?;
        Ok(s.into_bytes())
    }

    /// Computes the SHA-256 digest over [`Self::canonical_bytes`].
    pub fn manifest_digest(&self) -> Result<[u8; 32], McpError> {
        let bytes = self.canonical_bytes()?;
        Ok(Sha256::digest(&bytes).into())
    }
}

fn validate_non_empty_no_ctrl(field: &str, value: &str) -> Result<(), McpError> {
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err(McpError::InvalidManifest(format!(
            "`{field}` must be non-empty and free of control characters"
        )));
    }
    Ok(())
}

fn validate_egress_domain(domain: &str) -> Result<(), McpError> {
    let trimmed = domain.trim();
    if trimmed.is_empty()
        || trimmed != domain
        || trimmed.contains('*')
        || trimmed.contains('/')
        || trimmed.contains(':')
        || trimmed.contains(char::is_whitespace)
        || trimmed.chars().any(char::is_control)
    {
        return Err(McpError::InvalidManifest(format!(
            "invalid egress domain `{domain}`"
        )));
    }
    Ok(())
}

fn validate_url_against_egress(
    field: &str,
    raw_url: &str,
    egress_domains: &[String],
) -> Result<(), McpError> {
    let parsed = Url::parse(raw_url)
        .map_err(|e| McpError::InvalidManifest(format!("invalid URL in `{field}`: {e}")))?;
    let host = parsed.host_str().ok_or_else(|| {
        McpError::InvalidManifest(format!("URL in `{field}` is missing host"))
    })?;
    let is_loopback = matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1");
    let scheme = parsed.scheme();
    if scheme != "https" && !(scheme == "http" && is_loopback) {
        return Err(McpError::InvalidManifest(format!(
            "`{field}` must use https (or http only for loopback), got `{scheme}`"
        )));
    }
    if !domain_allowed(host, egress_domains) {
        return Err(McpError::InvalidManifest(format!(
            "`{field}` host `{host}` is not allowed by [egress].domains"
        )));
    }
    Ok(())
}
