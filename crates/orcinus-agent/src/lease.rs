use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use orcinus_core::{ActorId, SandboxId, SubjectId};
use orcinus_store::{ControlLeaseRecord, NewAudit, OrgScope};
use sha2::Sha256;
use uuid::Uuid;

use crate::error::AgentError;

pub const DEFAULT_LEASE_TTL_SECS: i64 = 30;

fn lease_audit_hmac(sandbox_id: SandboxId, detail: &str) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(b"orcinus-lease-audit-salt-v1")
        .expect("static salt valid");
    mac.update(sandbox_id.as_uuid().as_bytes());
    mac.update(detail.as_bytes());
    mac.finalize().into_bytes().into()
}

pub struct ControlLeaseService;

impl ControlLeaseService {
    pub async fn acquire(
        scope: &dyn OrgScope,
        sandbox_id: SandboxId,
        holder_subject: SubjectId,
        actor: ActorId,
        now: DateTime<Utc>,
        ttl_secs: i64,
    ) -> Result<ControlLeaseRecord, AgentError> {
        let lease = scope
            .leases()
            .try_acquire(sandbox_id, holder_subject, now, ttl_secs)
            .await
            .map_err(|e| AgentError::LeaseConflict(e.to_string()))?;

        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: actor,
                action_class: "lease.acquired".into(),
                payload_hmac: lease_audit_hmac(sandbox_id, &lease.id.to_string()),
                created_at: Some(now),
            })
            .await?;

        Ok(lease)
    }

    pub async fn heartbeat(
        scope: &dyn OrgScope,
        lease_id: Uuid,
        holder_subject: SubjectId,
        now: DateTime<Utc>,
        ttl_secs: i64,
    ) -> Result<ControlLeaseRecord, AgentError> {
        if ttl_secs <= 0 {
            return Err(AgentError::LeaseConflict(
                "lease ttl_secs must be positive".into(),
            ));
        }
        let lease = scope
            .leases()
            .heartbeat(lease_id, holder_subject, now, ttl_secs)
            .await
            .map_err(|e| AgentError::LeaseConflict(e.to_string()))?;

        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId(holder_subject.0),
                action_class: "lease.heartbeat".into(),
                payload_hmac: lease_audit_hmac(lease.sandbox_id, &lease.id.to_string()),
                created_at: Some(now),
            })
            .await?;

        Ok(lease)
    }

    pub async fn release(
        scope: &dyn OrgScope,
        lease_id: Uuid,
        sandbox_id: SandboxId,
        holder_subject: SubjectId,
        actor: ActorId,
        reason: &str,
        now: DateTime<Utc>,
    ) -> Result<bool, AgentError> {
        let Some(active) = scope.leases().active_for_sandbox(sandbox_id, now).await? else {
            return Ok(false);
        };
        if active.id != lease_id || active.holder_subject != holder_subject {
            return Ok(false);
        }
        let released = scope
            .leases()
            .release(lease_id, holder_subject, reason, now)
            .await?;
        if released {
            scope
                .audit()
                .append(NewAudit {
                    id: None,
                    actor_uuid: actor,
                    action_class: "lease.released".into(),
                    payload_hmac: lease_audit_hmac(sandbox_id, reason),
                    created_at: Some(now),
                })
                .await?;
        }
        Ok(released)
    }

    pub async fn is_active(
        scope: &dyn OrgScope,
        sandbox_id: SandboxId,
        now: DateTime<Utc>,
    ) -> Result<bool, AgentError> {
        Ok(scope
            .leases()
            .active_for_sandbox(sandbox_id, now)
            .await?
            .is_some())
    }

    pub async fn active_holder(
        scope: &dyn OrgScope,
        sandbox_id: SandboxId,
        now: DateTime<Utc>,
    ) -> Result<Option<ControlLeaseRecord>, AgentError> {
        Ok(scope.leases().active_for_sandbox(sandbox_id, now).await?)
    }

    pub async fn expire_if_stale(
        scope: &dyn OrgScope,
        sandbox_id: SandboxId,
        actor: ActorId,
        now: DateTime<Utc>,
    ) -> Result<bool, AgentError> {
        let Some(unreleased) = scope
            .leases()
            .active_for_sandbox(sandbox_id, DateTime::UNIX_EPOCH)
            .await?
        else {
            return Ok(false);
        };
        if unreleased.expires_at > now {
            return Ok(false);
        }
        let released = scope
            .leases()
            .release(unreleased.id, unreleased.holder_subject, "expired", now)
            .await?;
        if released {
            scope
                .audit()
                .append(NewAudit {
                    id: None,
                    actor_uuid: actor,
                    action_class: "lease.expired".into(),
                    payload_hmac: lease_audit_hmac(sandbox_id, &unreleased.id.to_string()),
                    created_at: Some(now),
                })
                .await?;
        }
        Ok(released)
    }
}
