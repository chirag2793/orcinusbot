use orcinus_store::StoreError;
use orcinus_vault::VaultError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ToolsError {
    #[error("rehydration denied by policy: {0}")]
    PolicyDenied(String),
    #[error("token map not found or expired")]
    TokenMapMissing,
    #[error("vault error: {0}")]
    Vault(#[from] VaultError),
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("serialization error: {0}")]
    Codec(String),
}
