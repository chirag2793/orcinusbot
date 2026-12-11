use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uggla_core::{
    ActorId, Decision, OrgResidency, ProviderZdrMetadata, SubjectId, Waiver, ZdrStatus,
    decide_provider,
};
use uggla_store::{NewAudit, OrgScope, ProviderZdrPolicyRecord, audit};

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

#[derive(Serialize)]
struct ZdrAuditPayload<'a> {
    provider_id: &'a str,
    action: &'a str,
    allowed: bool,
}

async fn zdr_audit_hmac(
    scope: &dyn OrgScope,
    provider_id: &str,
    action: &str,
    allowed: bool,
) -> Result<[u8; 32], LlmError> {
    audit::scoped_payload_hmac(
        scope.audit(),
        &ZdrAuditPayload {
            provider_id,
            action,
            allowed,
        },
    )
    .await
    .map_err(|e| LlmError::InvalidConfig(format!("zdr audit hmac: {e}")))
}

/// Evaluates `001 decide_provider` against live `provider_zdr_policies` in `scope`,
/// failing closed on missing metadata or revoked/invalid waivers and auditing every decision (`FR-009`).
pub async fn decide_and_audit_provider_from_store(
    scope: &dyn OrgScope,
    org_residency: OrgResidency,
    provider_id: &str,
    meta: Option<&ProviderZdrMetadata>,
    actor: ActorId,
    now: DateTime<Utc>,
) -> Result<Decision, LlmError> {
    let policy_rec = scope
        .provider_policies()
        .get(provider_id)
        .await
        .map_err(|e| LlmError::InvalidConfig(format!("load provider policy: {e}")))?;

    let waiver = policy_rec.and_then(|p| p.waiver);
    let dec = decide_provider(org_residency, meta, waiver.as_ref(), now);
    let norm_now = audit::normalize_timestamp(now);

    match &dec {
        Decision::Allow => {
            let phmac = zdr_audit_hmac(scope, provider_id, "allow", true).await?;
            let _ = scope
                .audit()
                .append(NewAudit {
                    id: None,
                    actor_uuid: actor,
                    action_class: "zdr.allow".into(),
                    payload_hmac: phmac,
                    created_at: Some(norm_now),
                })
                .await;
            Ok(dec)
        }
        Decision::AllowWithWaiver(_) => {
            let phmac = zdr_audit_hmac(scope, provider_id, "allow_waiver", true).await?;
            let _ = scope
                .audit()
                .append(NewAudit {
                    id: None,
                    actor_uuid: actor,
                    action_class: "zdr.allow_waiver".into(),
                    payload_hmac: phmac,
                    created_at: Some(norm_now),
                })
                .await;
            Ok(dec)
        }
        Decision::Block(reason) => {
            let phmac = zdr_audit_hmac(scope, provider_id, "block", false).await?;
            let _ = scope
                .audit()
                .append(NewAudit {
                    id: None,
                    actor_uuid: actor,
                    action_class: "zdr.block".into(),
                    payload_hmac: phmac,
                    created_at: Some(norm_now),
                })
                .await;
            Err(LlmError::ResidencyBlocked(*reason))
        }
    }
}

/// Records an admin-signed ZDR/residency waiver in `provider_zdr_policies` and audits it.
pub async fn grant_zdr_waiver(
    scope: &dyn OrgScope,
    provider_id: &str,
    region: &str,
    zdr_status: ZdrStatus,
    signed_by: SubjectId,
    now: DateTime<Utc>,
) -> Result<(), LlmError> {
    let norm_now = audit::normalize_timestamp(now);
    scope
        .provider_policies()
        .upsert(ProviderZdrPolicyRecord {
            org_id: scope.org_id(),
            provider_id: provider_id.to_string(),
            region: region.to_string(),
            zdr_status,
            waiver: Some(Waiver {
                signed_by: signed_by.as_uuid(),
                signed_at: norm_now,
            }),
        })
        .await
        .map_err(|e| LlmError::InvalidConfig(format!("upsert zdr waiver: {e}")))?;

    let phmac = zdr_audit_hmac(scope, provider_id, "waiver_granted", true).await?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(signed_by.as_uuid()),
            action_class: "zdr.waiver_granted".into(),
            payload_hmac: phmac,
            created_at: Some(norm_now),
        })
        .await
        .map_err(|e| LlmError::InvalidConfig(format!("audit zdr waiver: {e}")))?;
    Ok(())
}

/// Revokes a previously granted ZDR waiver and audits revocation immediately (`FR-009`).
pub async fn revoke_zdr_waiver(
    scope: &dyn OrgScope,
    provider_id: &str,
    revoked_by: SubjectId,
    now: DateTime<Utc>,
) -> Result<(), LlmError> {
    let norm_now = audit::normalize_timestamp(now);
    if let Some(mut existing) = scope
        .provider_policies()
        .get(provider_id)
        .await
        .map_err(|e| LlmError::InvalidConfig(format!("load provider policy: {e}")))?
    {
        existing.waiver = None;
        scope
            .provider_policies()
            .upsert(existing)
            .await
            .map_err(|e| LlmError::InvalidConfig(format!("revoke zdr waiver: {e}")))?;
    }
    let phmac = zdr_audit_hmac(scope, provider_id, "waiver_revoked", false).await?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(revoked_by.as_uuid()),
            action_class: "zdr.waiver_revoked".into(),
            payload_hmac: phmac,
            created_at: Some(norm_now),
        })
        .await
        .map_err(|e| LlmError::InvalidConfig(format!("audit zdr revoke: {e}")))?;
    Ok(())
}
