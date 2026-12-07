//! Error types for the `orcinus-mcp` connector framework.

use thiserror::Error;
use uuid::Uuid;

/// Unified error type for connector manifest, signature, OAuth, policy, egress,
/// rate limiting, sandbox, and MCP transport operations.
///
/// Security invariant: error messages MUST NEVER include raw OAuth tokens,
/// refresh tokens, authorization codes, or client secrets.
#[derive(Debug, Error)]
pub enum McpError {
    #[error("invalid connector manifest: {0}")]
    InvalidManifest(String),

    #[error("manifest signature verification failed: {0}")]
    SignatureVerification(String),

    #[error("manifest downgrade or replay rejected: {0}")]
    DowngradeOrReplay(String),

    #[error("oauth error: {0}")]
    OAuth(String),

    #[error("oauth pkce or state mismatch")]
    OAuthStateMismatch,

    #[error("oauth redirect uri mismatch")]
    OAuthRedirectMismatch,

    #[error("connector requires re-authentication: {0}")]
    NeedsReauth(String),

    #[error("connector grant revoked or missing for bot {bot_id} tool `{tool}`")]
    GrantRevoked { bot_id: Uuid, tool: String },

    #[error("egress denied: {0}")]
    EgressDenied(String),

    #[error("rate limited; retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u64 },

    #[error("connector circuit breaker is open")]
    CircuitOpen,

    #[error("blocked by enterprise policy lock: {0}")]
    PolicyLocked(String),

    #[error("unverified connectors are blocked in hosted edition")]
    UnverifiedBlockedInHosted,

    #[error("connector call denied by policy: {0}")]
    PolicyDenied(String),

    #[error("connector call requires approval: {0}")]
    ApprovalRequired(String),

    #[error("connector manifest digest mismatch against pinned listing")]
    DigestMismatch,

    #[error("connector install is not active (state={0})")]
    InstallNotActive(String),

    #[error("mcp transport error: {0}")]
    Transport(String),

    #[error("tool `{tool}` not found on connector")]
    ToolNotFound { tool: String },

    #[error("tool input schema validation failed: {0}")]
    SchemaValidation(String),

    #[error("sandbox error: {0}")]
    Sandbox(String),

    #[error("store error: {0}")]
    Store(#[from] orcinus_store::StoreError),

    #[error("vault error: {0}")]
    Vault(#[from] orcinus_vault::VaultError),
}
