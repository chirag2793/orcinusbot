use thiserror::Error;
use uggla_store::StoreError;
use uggla_vault::VaultError;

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
