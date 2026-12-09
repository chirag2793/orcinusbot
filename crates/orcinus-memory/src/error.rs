use orcinus_store::StoreError;
use orcinus_vault::VaultError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MemoryError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("vault error: {0}")]
    Vault(#[from] VaultError),
    #[error("invalid embedding payload: {0}")]
    InvalidEmbedding(String),
    #[error("memory not found")]
    NotFound,
}
