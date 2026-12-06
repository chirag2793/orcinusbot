use orcinus_core::BlockReason;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LlmError {
    #[error("explicit model id is required (default models are never hard-coded)")]
    MissingModel,
    #[error("provider blocked by residency/ZDR policy: {0:?}")]
    ResidencyBlocked(BlockReason),
    #[error("budget cap reached for {budget_id} (action={action})")]
    BudgetCapReached {
        budget_id: uuid::Uuid,
        action: String,
    },
    #[error("vision/image input is disabled or unsupported by selected provider")]
    VisionNotEnabled,
    #[error("invalid provider configuration: {0}")]
    InvalidConfig(String),
    #[error("provider returned HTTP {status}: {body}")]
    HttpStatus { status: u16, body: String },
    #[error("provider rate limited (retry_after_secs={retry_after_secs:?})")]
    RateLimited { retry_after_secs: Option<u64> },
    #[error("malformed provider stream frame: {0}")]
    StreamParse(String),
    #[error("request cancelled")]
    Cancelled,
    #[error("provider transport error: {0}")]
    Transport(String),
}

impl LlmError {
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. }
                | Self::Transport(_)
                | Self::HttpStatus {
                    status: 500..=599 | 429,
                    ..
                }
        )
    }
}
