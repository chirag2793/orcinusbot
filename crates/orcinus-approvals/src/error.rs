use orcinus_store::StoreError;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum ApprovalsError {
    #[error("approval not found: {0}")]
    NotFound(Uuid),
    #[error("approval conflict or request mismatch: {0}")]
    Conflict(String),
    #[error("invalid signature or cryptographic key: {0}")]
    Signature(String),
    #[error("invalid approval input: {0}")]
    InvalidInput(String),
    #[error("store error: {0}")]
    Store(#[from] StoreError),
}

impl From<StoreError> for Box<ApprovalsError> {
    fn from(err: StoreError) -> Self {
        Box::new(ApprovalsError::Store(err))
    }
}
