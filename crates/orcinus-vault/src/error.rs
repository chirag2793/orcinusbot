use orcinus_store::StoreError;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("wrong key or authenticated decryption failure")]
    WrongKey,
    #[error("cryptographic error: {0}")]
    Crypto(String),
    #[error("vault backend unavailable: {0}")]
    BackendUnavailable(String),
    #[error("DEK {0} has been shredded")]
    KeyShredded(Uuid),
    #[error("secret or key not found")]
    NotFound,
    #[error("secret grant denied: {0}")]
    GrantDenied(String),
    #[error("origin mismatch: expected {expected}, actual {actual}")]
    OriginMismatch { expected: String, actual: String },
    #[error("policy denied: {0}")]
    PolicyDenied(String),
    #[error("invalid vault input: {0}")]
    InvalidInput(String),
    #[error("erasure failure at step: {0}")]
    ErasureFault(String),
    #[error("store error: {0}")]
    Store(#[from] StoreError),
}
