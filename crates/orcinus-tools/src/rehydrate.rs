use orcinus_approvals::policy::{PolicyDecision, PolicyEffect};
use orcinus_store::OrgScope;
use orcinus_vault::VaultService;
use uuid::Uuid;

use crate::error::ToolsError;
use crate::tokenize::Tokenizer;

/// Rehydrates session-scoped PII tokens ONLY when `decision.effect == PolicyEffect::Allow` (`FR-008`).
pub async fn rehydrate_text(
    scope: &dyn OrgScope,
    vault: &VaultService,
    run_id: Uuid,
    tokenized_text: &str,
    decision: &PolicyDecision,
) -> Result<String, ToolsError> {
    if decision.effect != PolicyEffect::Allow {
        return Err(ToolsError::PolicyDenied(decision.reason.clone()));
    }
    if !tokenized_text.contains('[') {
        return Ok(tokenized_text.to_string());
    }
    let Some((map, _)) = Tokenizer::load_map(scope, vault, run_id).await? else {
        return Ok(tokenized_text.to_string());
    };
    Ok(map.rehydrate(tokenized_text))
}
