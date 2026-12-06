//! Shared repository contract test suite executed against both Postgres and SQLite stores.

use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use orcinus_core::{ActorId, OrgId, OrgResidency, SubjectId, Waiver, ZdrStatus};
use uuid::Uuid;

use crate::{
    AuditRow, ChainStatus, NewAudit, ProviderZdrPolicyRecord, RetentionPolicyRecord, Store,
    StoreError, SubjectKeyRecord, audit,
};

/// Test-only raw handle implemented by store test harnesses to verify tamper detection,
/// append-only enforcement, and schema-version refusal.
#[async_trait]
pub trait RawStoreControl: Send + Sync {
    /// Attempts an unguarded SQL UPDATE on `audit.action_class`; must fail due to trigger.
    async fn raw_update_audit(
        &self,
        org: OrgId,
        seq: u64,
        new_action: &str,
    ) -> Result<(), StoreError>;
    /// Attempts an unguarded SQL DELETE on `audit`; must fail due to trigger.
    async fn raw_delete_audit(&self, org: OrgId, seq: u64) -> Result<(), StoreError>;
    /// Drops the immutability trigger in a test copy/transaction only to simulate physical
    /// tampering (modify/delete/reorder) and verify `audit().verify()` catches it.
    async fn tamper_modify_audit_row(
        &self,
        org: OrgId,
        seq: u64,
        new_action: &str,
    ) -> Result<(), StoreError>;
    async fn tamper_delete_audit_row(&self, org: OrgId, seq: u64) -> Result<(), StoreError>;
    async fn tamper_swap_audit_seq(
        &self,
        org: OrgId,
        seq_a: u64,
        seq_b: u64,
    ) -> Result<(), StoreError>;
    /// Attempts inserting an invalid waiver (only signed_by set, signed_at NULL) to test CHECK.
    async fn raw_insert_half_waiver(&self, org: OrgId, provider_id: &str)
    -> Result<(), StoreError>;
    /// Inserts a future schema migration row (e.g. version 999) to test `SchemaTooNew`.
    async fn raw_insert_future_migration(&self, version: u32) -> Result<(), StoreError>;
}

/// Runs the complete contract suite (items 1–7 of `contracts/store-repository.md`)
/// against any `Store + RawStoreControl` pair.
pub async fn run_all<S, R>(store: &S, raw: &R, org_a: OrgId, org_b: OrgId)
where
    S: Store + Sync,
    R: RawStoreControl + Sync,
{
    store.migrate().await.expect("initial migrate");
    // Item 7: migrate twice is a no-op.
    store.migrate().await.expect("idempotent second migrate");
    store.health().await.expect("store health");

    store
        .ensure_org(org_a, OrgResidency::Eu)
        .await
        .expect("ensure org A");
    store
        .ensure_org(org_b, OrgResidency::Other)
        .await
        .expect("ensure org B");

    let scope_a = store.scope(org_a).await.expect("scope A");
    let scope_b = store.scope(org_b).await.expect("scope B");

    // Item 1: CRUD round-trips for SubjectKeyRepo, ProviderPolicyRepo, RetentionRepo.
    let sub_a = SubjectId::new();
    let now = audit::normalize_timestamp(Utc::now());
    let sk_rec = SubjectKeyRecord {
        subject_id: sub_a,
        org_id: org_a,
        kms_key_ref: "arn:aws:kms:eu-central-1:111111111111:key/test-key".into(),
        audit_salt_enc: vec![1, 2, 3, 4],
        rotated_at: now,
    };
    scope_a
        .subject_keys()
        .upsert(sk_rec.clone())
        .await
        .expect("upsert subject key");
    assert_eq!(
        scope_a.subject_keys().get(sub_a).await.unwrap(),
        Some(sk_rec.clone())
    );
    assert_eq!(scope_a.subject_keys().list().await.unwrap().len(), 1);

    let waiver = Waiver {
        signed_by: Uuid::new_v4(),
        signed_at: audit::normalize_timestamp(Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap()),
    };
    let pol_rec = ProviderZdrPolicyRecord {
        org_id: org_a,
        provider_id: "anthropic".into(),
        region: "eu-central-1".into(),
        zdr_status: ZdrStatus::PlatformManagedZdr,
        waiver: Some(waiver),
    };
    scope_a
        .provider_policies()
        .upsert(pol_rec.clone())
        .await
        .expect("upsert provider policy");
    assert_eq!(
        scope_a.provider_policies().get("anthropic").await.unwrap(),
        Some(pol_rec)
    );

    let ret_rec = RetentionPolicyRecord {
        org_id: org_a,
        resource_kind: "screenshot".into(),
        ttl_days: 7,
    };
    scope_a
        .retention()
        .upsert(ret_rec.clone())
        .await
        .expect("upsert retention");
    assert_eq!(
        scope_a.retention().get("screenshot").await.unwrap(),
        Some(ret_rec)
    );

    // Invalid retention ttl_days <= 0 maps to StoreError::Constraint on both stores.
    let bad_ret = RetentionPolicyRecord {
        org_id: org_a,
        resource_kind: "bad".into(),
        ttl_days: 0,
    };
    let err = scope_a
        .retention()
        .upsert(bad_ret)
        .await
        .expect_err("ttl_days <= 0 must fail");
    assert!(
        matches!(err, StoreError::Constraint(_)),
        "expected Constraint, got {err:?}"
    );

    // Item 2: Waiver both-or-neither enforced by CHECK constraint.
    let half_err = raw
        .raw_insert_half_waiver(org_a, "half-waiver-provider")
        .await
        .expect_err("half-populated waiver must fail CHECK");
    assert!(
        matches!(half_err, StoreError::Constraint(_)),
        "expected Constraint for half waiver, got {half_err:?}"
    );

    // Item 6: Cross-tenant isolation: scope(B) never sees A's rows.
    assert_eq!(scope_b.subject_keys().get(sub_a).await.unwrap(), None);
    assert!(scope_b.subject_keys().list().await.unwrap().is_empty());
    assert!(scope_b.provider_policies().list().await.unwrap().is_empty());
    assert!(scope_b.retention().list().await.unwrap().is_empty());

    // Item 3: Audit append yields contiguous seq, correct prev_hash, and concurrent appends yield no forks.
    let mut handles = Vec::new();
    let salt = [0x5Au8; 32];
    for i in 0..8u32 {
        let sc = store.scope(org_a).await.expect("scope for task");
        handles.push(tokio::spawn(async move {
            let phmac = audit::compute_payload_hmac(&salt, &("concurrent", i)).unwrap();
            sc.audit()
                .append(NewAudit {
                    id: None,
                    actor_uuid: ActorId::new(),
                    action_class: format!("task.{i}"),
                    payload_hmac: phmac,
                    created_at: None,
                })
                .await
        }));
    }
    let mut appended: Vec<AuditRow> = Vec::new();
    for h in handles {
        appended.push(h.await.unwrap().expect("concurrent append succeeds"));
    }
    appended.sort_by_key(|r| r.seq);
    for (idx, row) in appended.iter().enumerate() {
        assert_eq!(row.seq, (idx as u64) + 1);
    }
    let report = scope_a.audit().verify(1).await.expect("verify chain");
    assert!(report.is_valid(), "expected valid chain: {report:?}");
    assert_eq!(report.checked_rows, 8);
    assert!(scope_b.audit().list_from(1).await.unwrap().is_empty());

    // Destroying subject salt (US3.3) leaves audit chain verification passing.
    assert!(scope_a.subject_keys().delete(sub_a).await.unwrap());
    let report_after_shred = scope_a.audit().verify(1).await.unwrap();
    assert!(report_after_shred.is_valid());

    // Item 5: UPDATE / DELETE on audit rejected.
    let upd_err = raw
        .raw_update_audit(org_a, 1, "tampered")
        .await
        .expect_err("UPDATE on audit must be rejected");
    assert!(
        matches!(upd_err, StoreError::AuditImmutable(_)),
        "expected AuditImmutable, got {upd_err:?}"
    );
    let del_err = raw
        .raw_delete_audit(org_a, 1)
        .await
        .expect_err("DELETE on audit must be rejected");
    assert!(
        matches!(del_err, StoreError::AuditImmutable(_)),
        "expected AuditImmutable, got {del_err:?}"
    );

    // Item 4: verify detects modify / delete / reorder (using test-only raw tamper handle).
    raw.tamper_modify_audit_row(org_a, 3, "tampered")
        .await
        .unwrap();
    let mod_rep = scope_a.audit().verify(1).await.unwrap();
    assert!(matches!(mod_rep.status, ChainStatus::Broken { seq: 3, .. }));

    // Verify reorder detection on org_b
    for i in 0..3u32 {
        let phmac = audit::compute_payload_hmac(&salt, &("b", i)).unwrap();
        scope_b
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::new(),
                action_class: format!("b.{i}"),
                payload_hmac: phmac,
                created_at: None,
            })
            .await
            .unwrap();
    }
    raw.tamper_swap_audit_seq(org_b, 1, 2).await.unwrap();
    let reord_rep = scope_b.audit().verify(1).await.unwrap();
    assert!(matches!(
        reord_rep.status,
        ChainStatus::Broken { seq: 1, .. }
    ));

    // Verify delete detection on org_b (delete seq 1 after restoring? Actually delete seq 2 on a fresh org)
    let org_c = OrgId::new();
    store
        .ensure_org(org_c, OrgResidency::Eu)
        .await
        .expect("ensure org C");
    let scope_c = store.scope(org_c).await.unwrap();
    for i in 0..4u32 {
        let phmac = audit::compute_payload_hmac(&salt, &("c", i)).unwrap();
        scope_c
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::new(),
                action_class: format!("c.{i}"),
                payload_hmac: phmac,
                created_at: None,
            })
            .await
            .unwrap();
    }
    raw.tamper_delete_audit_row(org_c, 2).await.unwrap();
    let del_rep = scope_c.audit().verify(1).await.unwrap();
    assert!(matches!(del_rep.status, ChainStatus::Broken { seq: 2, .. }));

    // Item 7b: DB with higher schema version -> SchemaTooNew.
    raw.raw_insert_future_migration(999).await.unwrap();
    let schema_err = store
        .migrate()
        .await
        .expect_err("higher schema version must yield SchemaTooNew");
    assert_eq!(
        schema_err,
        StoreError::SchemaTooNew {
            found: 999,
            max: crate::migrations::MAX_SCHEMA_VERSION
        }
    );
}
