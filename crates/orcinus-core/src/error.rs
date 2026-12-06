use thiserror::Error;

/// Domain-level errors shared across editions.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    #[error("surface is locked by enterprise policy")]
    PolicyLocked,
    #[error("provider blocked by residency or ZDR policy: {0}")]
    ResidencyBlocked(String),
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
}
