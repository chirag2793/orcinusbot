use chrono::{DateTime, Utc};
use serde::Serialize;
use uggla_core::{ActorId, SubjectId};
use uggla_store::{ErasureRequestRecord, NewAudit, OrgScope, audit};
use uuid::Uuid;

use crate::backend::SecretsBackend;
use crate::error::VaultError;
use crate::tombstone::TombstoneStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErasureFailurePoint {
    AfterTombstone,
    AfterKeyShred,
    AfterMarkTombstoned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErasureReceipt {
    pub request_id: Uuid,
    pub subject_id: SubjectId,
    pub tombstone_key: String,
    pub shredded_key_ids: Vec<Uuid>,
    pub tombstoned_counts: (u64, u64, u64),
    pub state: String,
}

#[derive(Serialize)]
struct ErasureAuditPayload {
    subject_id: SubjectId,
    request_id: Uuid,
    key_count: usize,
}

async fn erasure_audit_hmac(
    scope: &dyn OrgScope,
    subject_id: SubjectId,
    request_id: Uuid,
    key_count: usize,
) -> Result<[u8; 32], VaultError> {
    audit::scoped_payload_hmac(
        scope.audit(),
        &ErasureAuditPayload {
            subject_id,
            request_id,
            key_count,
        },
    )
    .await
    .map_err(VaultError::Store)
}

pub struct ErasureService;

impl ErasureService {
    /// Crash-safe R2 GDPR Art. 17 synchronous O(1) shredding (`FR-012`, `SC-004`):
    /// 1) Write WORM S3 Object Lock tombstone (`subject/{key_id}.json`) -> record state `tombstoned`
    /// 2) Destroy wrapped DEK + audit salt in one transaction (+ backend destroy_key) -> state `shredded`
    /// 3) Mark subject rows tombstoned -> state `compacting` (async Step 4 `done` handled by Reaper)
    pub async fn erase_subject(
        scope: &dyn OrgScope,
        tombstones: &dyn TombstoneStore,
        backend: &dyn SecretsBackend,
        subject_id: SubjectId,
        actor: ActorId,
        now: DateTime<Utc>,
    ) -> Result<ErasureReceipt, VaultError> {
        Self::erase_subject_with_fault(scope, tombstones, backend, subject_id, actor, now, None)
            .await
    }

    pub async fn erase_subject_with_fault(
        scope: &dyn OrgScope,
        tombstones: &dyn TombstoneStore,
        backend: &dyn SecretsBackend,
        subject_id: SubjectId,
        actor: ActorId,
        now: DateTime<Utc>,
        fail_at: Option<ErasureFailurePoint>,
    ) -> Result<ErasureReceipt, VaultError> {
        let norm_now = audit::normalize_timestamp(now);
        let envelopes = scope.dek_envelopes().list_by_subject(subject_id).await?;
        let key_ids: Vec<Uuid> = envelopes.iter().map(|e| e.key_id).collect();

        // Step 1: Write WORM S3 Object Lock tombstone FIRST (idempotent before DB mutation)
        let tombstone_key = tombstones
            .put_tombstone(subject_id, &key_ids, norm_now)
            .await?;
        let request_id = Uuid::new_v4();
        scope
            .erasures()
            .create(ErasureRequestRecord {
                id: request_id,
                org_id: scope.org_id(),
                subject_id,
                requested_by: SubjectId::from_uuid(actor.0),
                state: "tombstoned".into(),
                tombstone_key: Some(tombstone_key.clone()),
                created_at: norm_now,
                completed_at: None,
            })
            .await?;

        if fail_at == Some(ErasureFailurePoint::AfterTombstone) {
            return Err(VaultError::ErasureFault(
                "simulated crash after step 1 (tombstone written)".into(),
            ));
        }

        Self::drive_from_state(
            scope,
            backend,
            request_id,
            subject_id,
            &tombstone_key,
            "tombstoned",
            &envelopes,
            actor,
            norm_now,
            fail_at,
        )
        .await
    }

    /// Re-drives any incomplete erasure requests (`tombstoned`, `shredded`) idempotently to `compacting`.
    pub async fn resume_incomplete(
        scope: &dyn OrgScope,
        tombstones: &dyn TombstoneStore,
        backend: &dyn SecretsBackend,
        actor: ActorId,
        now: DateTime<Utc>,
    ) -> Result<Vec<ErasureReceipt>, VaultError> {
        let norm_now = audit::normalize_timestamp(now);
        let incomplete = scope.erasures().list_incomplete().await?;
        let mut receipts = Vec::new();
        for req in incomplete {
            if matches!(req.state.as_str(), "tombstoned" | "shredded") {
                let envelopes = scope
                    .dek_envelopes()
                    .list_by_subject(req.subject_id)
                    .await?;
                let key_ids: Vec<Uuid> = envelopes.iter().map(|e| e.key_id).collect();
                let tk = match req.tombstone_key {
                    Some(k) => k,
                    None => {
                        tombstones
                            .put_tombstone(req.subject_id, &key_ids, norm_now)
                            .await?
                    }
                };
                let rec = Self::drive_from_state(
                    scope,
                    backend,
                    req.id,
                    req.subject_id,
                    &tk,
                    &req.state,
                    &envelopes,
                    actor,
                    norm_now,
                    None,
                )
                .await?;
                receipts.push(rec);
            }
        }
        Ok(receipts)
    }

    #[allow(clippy::too_many_arguments)]
    async fn drive_from_state(
        scope: &dyn OrgScope,
        backend: &dyn SecretsBackend,
        request_id: Uuid,
        subject_id: SubjectId,
        tombstone_key: &str,
        initial_state: &str,
        envelopes: &[uggla_store::DekEnvelopeRecord],
        actor: ActorId,
        norm_now: DateTime<Utc>,
        fail_at: Option<ErasureFailurePoint>,
    ) -> Result<ErasureReceipt, VaultError> {
        let shredded_key_ids = if initial_state == "tombstoned" {
            // Step 2: Destroy wrapped DEK + audit salt rows in one transaction
            let shredded = scope
                .dek_envelopes()
                .shred_subject_keys(subject_id, norm_now)
                .await?;
            for env in envelopes {
                if !env.kek_ref.is_empty() {
                    backend.destroy_key(&env.kek_ref, env.key_id).await?;
                }
            }
            scope
                .erasures()
                .update_state(request_id, "shredded", Some(tombstone_key), None)
                .await?;
            if fail_at == Some(ErasureFailurePoint::AfterKeyShred) {
                return Err(VaultError::ErasureFault(
                    "simulated crash after step 2 (keys shredded)".into(),
                ));
            }
            shredded
        } else {
            envelopes.iter().map(|e| e.key_id).collect()
        };

        // Step 3: Mark subject data rows tombstoned for async Reaper compaction (`compacting`)
        let counts = scope.erasures().mark_subject_tombstoned(subject_id).await?;
        if fail_at == Some(ErasureFailurePoint::AfterMarkTombstoned) {
            return Err(VaultError::ErasureFault(
                "simulated crash after step 3 (rows tombstoned before state transition)".into(),
            ));
        }

        scope
            .erasures()
            .update_state(request_id, "compacting", Some(tombstone_key), None)
            .await?;

        let phmac =
            erasure_audit_hmac(scope, subject_id, request_id, shredded_key_ids.len()).await?;
        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: actor,
                action_class: "gdpr.erasure.sync".into(),
                payload_hmac: phmac,
                created_at: Some(norm_now),
            })
            .await?;

        Ok(ErasureReceipt {
            request_id,
            subject_id,
            tombstone_key: tombstone_key.to_string(),
            shredded_key_ids,
            tombstoned_counts: counts,
            state: "compacting".into(),
        })
    }
}
