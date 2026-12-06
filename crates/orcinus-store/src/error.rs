use thiserror::Error;

/// Unified repository error mapped consistently across PostgreSQL and SQLite stores.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum StoreError {
    #[error("wrong store key or passphrase")]
    WrongKey,
    #[error("database schema version {found} is newer than supported maximum {max}")]
    SchemaTooNew { found: u32, max: u32 },
    #[error("missing tenant context")]
    TenantMissing,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("constraint violation: {0}")]
    Constraint(String),
    #[error("record not found")]
    NotFound,
    #[error("audit table is append-only: {0}")]
    AuditImmutable(String),
    #[error("store backend error: {0}")]
    Backend(String),
}
