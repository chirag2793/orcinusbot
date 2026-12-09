use orcinus_store::StoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReceiptError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("signing key `{0}` not found")]
    UnknownKey(String),
    #[error("receipt integrity or signature verification failed: {0}")]
    VerificationFailed(String),
    #[error("serialization error: {0}")]
    Serialization(String),
}
