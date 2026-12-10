use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::LlmError;
use crate::residency::{ProviderCallContext, stream_with_guard};
use crate::types::{CompletionRequest, DeltaStream, LlmProvider, ProviderKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFallbackEntry {
    pub provider: ProviderKind,
    pub model: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFallbackChain {
    pub user_approved: bool,
    pub chain: Vec<StoredFallbackEntry>,
}

#[derive(Clone)]
pub struct FallbackEntry {
    pub provider: ProviderKind,
    pub model: String,
    pub provider_impl: Arc<dyn LlmProvider>,
}

#[derive(Clone)]
pub struct FallbackPlan {
    pub user_approved: bool,
    pub entries: Vec<FallbackEntry>,
}

pub struct ApprovedFallbackOutcome {
    pub selected_provider: ProviderKind,
    pub selected_model: String,
    pub stream: DeltaStream,
    pub failover_count: usize,
}

/// Evaluates an explicitly user-approved fallback chain strictly *between* calls (`FR-014`).
/// Unapproved or empty chains fail closed; residency-blocked providers are never bypassed.
pub async fn stream_with_approved_fallback(
    plan: &FallbackPlan,
    ctx: &ProviderCallContext,
    req: CompletionRequest,
    cancel: CancellationToken,
) -> Result<ApprovedFallbackOutcome, LlmError> {
    if !plan.user_approved {
        return Err(LlmError::InvalidConfig(
            "fallback chain is not user-approved".into(),
        ));
    }
    if plan.entries.is_empty() {
        return Err(LlmError::InvalidConfig(
            "empty approved fallback chain".into(),
        ));
    }

    let mut last_err = None;
    for (idx, entry) in plan.entries.iter().enumerate() {
        let mut entry_req = req.clone();
        entry_req.model = entry.model.clone();
        match stream_with_guard(entry.provider_impl.as_ref(), ctx, entry_req, cancel.clone()).await
        {
            Ok(stream) => {
                return Ok(ApprovedFallbackOutcome {
                    selected_provider: entry.provider,
                    selected_model: entry.model.clone(),
                    stream,
                    failover_count: idx,
                });
            }
            Err(err) if err.is_retryable() => {
                tracing::warn!(
                    provider = ?entry.provider,
                    model = %entry.model,
                    failover_index = idx,
                    %err,
                    "pre-call provider failure; failing over to next approved entry"
                );
                last_err = Some(err);
            }
            Err(err) => return Err(err),
        }
    }

    Err(last_err.unwrap_or_else(|| LlmError::InvalidConfig("all fallback entries failed".into())))
}
