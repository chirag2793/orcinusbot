use std::sync::Arc;

use chrono::{DateTime, Utc};
use orcinus_core::{Decision, OrgResidency, Waiver, decide_provider};
use tokio_util::sync::CancellationToken;

use crate::error::LlmError;
use crate::types::{CompletionRequest, DeltaStream, LlmProvider, ProviderKind};

#[derive(Debug, Clone)]
pub struct ProviderCallContext {
    pub org_residency: OrgResidency,
    pub waiver: Option<Waiver>,
    pub now: DateTime<Utc>,
}

pub struct FallbackOutcome {
    pub selected_provider: ProviderKind,
    pub stream: DeltaStream,
    pub failover_count: usize,
}

/// Evaluates `001` `decide_provider` fail-closed before issuing any request to `provider`.
pub async fn stream_with_guard(
    provider: &dyn LlmProvider,
    ctx: &ProviderCallContext,
    req: CompletionRequest,
    cancel: CancellationToken,
) -> Result<DeltaStream, LlmError> {
    match decide_provider(
        ctx.org_residency,
        provider.metadata(),
        ctx.waiver.as_ref(),
        ctx.now,
    ) {
        Decision::Allow | Decision::AllowWithWaiver(_) => provider.stream(req, cancel).await,
        Decision::Block(reason) => Err(LlmError::ResidencyBlocked(reason)),
    }
}

/// Evaluates an ordered approved provider chain strictly *between* calls (never mid-stream).
pub async fn stream_with_fallback(
    providers: &[Arc<dyn LlmProvider>],
    ctx: &ProviderCallContext,
    req: CompletionRequest,
    cancel: CancellationToken,
) -> Result<FallbackOutcome, LlmError> {
    if providers.is_empty() {
        return Err(LlmError::InvalidConfig(
            "empty provider fallback chain".into(),
        ));
    }

    let mut last_err = None;
    for (idx, provider) in providers.iter().enumerate() {
        match stream_with_guard(provider.as_ref(), ctx, req.clone(), cancel.clone()).await {
            Ok(stream) => {
                return Ok(FallbackOutcome {
                    selected_provider: provider.kind(),
                    stream,
                    failover_count: idx,
                });
            }
            Err(err) if err.is_retryable() => {
                tracing::warn!(
                    provider = ?provider.kind(),
                    failover_index = idx,
                    %err,
                    "pre-call provider failure; failing over to next approved provider"
                );
                last_err = Some(err);
            }
            Err(err) => return Err(err),
        }
    }

    Err(last_err.unwrap_or_else(|| LlmError::InvalidConfig("all fallback providers failed".into())))
}
