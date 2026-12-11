use thiserror::Error;
use uggla_core::BlockReason;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LlmError {
    #[error("explicit model id is required (default models are never hard-coded)")]
    MissingModel,
    #[error("{}", residency_message(*.0))]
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

/// Shown to the person whose run was stopped, so it says what to do rather than which rule fired.
fn residency_message(reason: BlockReason) -> &'static str {
    match reason {
        BlockReason::NonEuRegion | BlockReason::ZdrUnverified => {
            "Blocked by data residency: this organisation keeps its data in the EU, and Uggla \
             cannot verify where this model provider stores data or how long it keeps it. An owner \
             can accept this under Settings > Models, or the server can be started with \
             UGGLA_ORG_RESIDENCY=other."
        }
        BlockReason::MissingMetadata => {
            "Blocked by data residency: the model provider reports no region or retention \
             information, so it cannot be used."
        }
        BlockReason::InvalidWaiver => {
            "Blocked by data residency: the recorded acceptance for this provider is not valid. \
             Accept it again under Settings > Models."
        }
    }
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
