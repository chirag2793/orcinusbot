use chrono::{DateTime, Utc};
use orcinus_core::ActorId;
use orcinus_store::{NewAudit, OrgScope, audit};
use serde::Serialize;

use crate::error::ApprovalsError;

const STATIC_EXPIRY_SALT: [u8; 32] = *b"orcinus-approval-expiry-salt-03!";

#[derive(Serialize)]
struct ExpiryAuditPayload {
    expired_count: u64,
}

/// Sweeps overdue pending approvals into `expired` state and records an audit event when > 0.
pub async fn expire_overdue_approvals(
    scope: &dyn OrgScope,
    now: DateTime<Utc>,
) -> Result<u64, ApprovalsError> {
    let norm_now = audit::normalize_timestamp(now);
    let count = scope.approvals().expire_overdue(norm_now).await?;
    if count > 0 {
        let phmac = audit::compute_payload_hmac(
            &STATIC_EXPIRY_SALT,
            &ExpiryAuditPayload {
                expired_count: count,
            },
        )?;
        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::from_uuid(scope.org_id().as_uuid()),
                action_class: "approval.expired".into(),
                payload_hmac: phmac,
                created_at: Some(norm_now),
            })
            .await?;
    }
    Ok(count)
}
