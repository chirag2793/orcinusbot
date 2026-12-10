use thiserror::Error;
use uggla_store::StoreError;
use uggla_vault::VaultError;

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
