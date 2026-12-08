use orcinus_store::StoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SkillError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("invalid skill bundle: {0}")]
    InvalidBundle(String),
    #[error("skill cannot grant tools or secrets: {0}")]
    GrantEscalationForbidden(String),
    #[error("skill not allowlisted or version pin mismatch")]
    NotAllowlisted,
    #[error("skill bundle digest mismatch")]
    DigestMismatch,
    #[error("skill version not found")]
    NotFound,
}
