use thiserror::Error;
use uggla_store::StoreError;

#[derive(Debug, Error)]
pub enum SchedulerError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("invalid cron expression: {0}")]
    InvalidCron(String),
    #[error("invalid IANA timezone: {0}")]
    InvalidTimezone(String),
    #[error("invalid routine configuration: {0}")]
    InvalidConfig(String),
    #[error("webhook signature invalid or expired")]
    WebhookAuthFailed,
    #[error("routine not found")]
    NotFound,
}
