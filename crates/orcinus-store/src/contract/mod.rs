//! Shared repository contract test suite executed against both Postgres and SQLite stores.

use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use orcinus_core::{ActorId, OrgId, OrgResidency, SubjectId, Waiver, ZdrStatus};
use uuid::Uuid;

use crate::{
    ApprovalRecord, AuditRow, BotRecord, BotState, BudgetRecord, ChainStatus,
    ConnectorBreakerState, ConnectorGrantRecord, ConnectorInstallRecord, ConnectorInstallState,
    ConnectorListingRecord, ConnectorRateStateRecord, ConnectorReviewStatus,
    ConnectorToolRiskRecord, ConnectorTrust, ConnectorVisibility, ControlLeaseRecord,
    DekEnvelopeRecord, ErasureRequestRecord, MediaArtifactRecord, MessageRole, NewAudit,
    NewSecretRecord, PolicyRuleRecord, ProviderZdrPolicyRecord, RetentionPolicyRecord, RunRecord,
    RunState, RunStepRecord, SandboxRecord, SecretGrantRecord, SessionRecord, Store, StoreError,
    SubjectKeyRecord, TokenMapRecord, TrustRootRecord, UsageRecord, audit,
};
use chrono::Duration as ChronoDuration;
use orcinus_core::SandboxId;
use secrecy::SecretString;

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

    // Item 8: 002-agent-core repository contract (bots, sandboxes, sessions, messages, runs, steps, connections, usage, leases)
    run_all_002(store, org_a, org_b).await;

    // Item 9: 005-connector-framework repository contract
    run_all_005(store, org_a, org_b).await;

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

pub async fn run_all_002<S>(store: &S, org_a: OrgId, org_b: OrgId)
where
    S: Store + Sync,
{
    let scope_a = store.scope(org_a).await.expect("scope A 002");
    let scope_b = store.scope(org_b).await.expect("scope B 002");
    let now = audit::normalize_timestamp(Utc::now());
    let owner = SubjectId::new();

    // 1. Bots + Sandboxes + Sessions
    let bot = BotRecord {
        id: Uuid::new_v4(),
        org_id: org_a,
        name: "research-bot".into(),
        owner_subject: owner,
        config: serde_json::json!({"provider": "anthropic"}),
        state: BotState::Active,
        created_at: now,
        updated_at: now,
    };
    scope_a.bots().upsert(bot.clone()).await.unwrap();
    assert_eq!(scope_a.bots().get(bot.id).await.unwrap(), Some(bot.clone()));
    assert_eq!(scope_a.bots().list(false).await.unwrap().len(), 1);
    assert!(scope_b.bots().get(bot.id).await.unwrap().is_none());

    assert!(
        scope_a
            .bots()
            .set_state(bot.id, BotState::Archived)
            .await
            .unwrap()
    );
    assert!(scope_a.bots().list(false).await.unwrap().is_empty());
    assert_eq!(scope_a.bots().list(true).await.unwrap().len(), 1);
    assert!(
        scope_a
            .bots()
            .set_state(bot.id, BotState::Active)
            .await
            .unwrap()
    );

    let sbx = SandboxRecord {
        id: SandboxId::new(),
        org_id: org_a,
        bot_id: bot.id,
        driver: "container".into(),
        state: "running".into(),
        host_ref: Some("local".into()),
        created_at: now,
    };
    scope_a.sandboxes().upsert(sbx.clone()).await.unwrap();
    assert_eq!(
        scope_a.sandboxes().get(sbx.id).await.unwrap(),
        Some(sbx.clone())
    );
    assert_eq!(
        scope_a.sandboxes().list_by_bot(bot.id).await.unwrap().len(),
        1
    );
    assert!(scope_b.sandboxes().get(sbx.id).await.unwrap().is_none());

    let sess = SessionRecord {
        id: Uuid::new_v4(),
        org_id: org_a,
        bot_id: bot.id,
        subject_id: owner,
        title: Some("Example summary".into()),
        created_at: now,
    };
    scope_a.sessions().create(sess.clone()).await.unwrap();
    assert_eq!(
        scope_a.sessions().get(sess.id).await.unwrap(),
        Some(sess.clone())
    );
    assert_eq!(
        scope_a
            .sessions()
            .list_by_bot(bot.id, 10, 0)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(scope_b.sessions().get(sess.id).await.unwrap().is_none());

    // 2. Encrypted Messages + Taint + Pagination
    for idx in 1..=3u64 {
        let pt = format!("message #{idx}");
        let enc = scope_a.seal_interim(pt.as_bytes()).unwrap();
        let rec = scope_a
            .messages()
            .append(
                sess.id,
                owner,
                if idx == 2 {
                    MessageRole::Tool
                } else {
                    MessageRole::User
                },
                enc,
                "org_interim_kek_v1",
                idx == 2,
            )
            .await
            .unwrap();
        assert_eq!(rec.seq, idx);
        assert_eq!(rec.tainted, idx == 2);
    }
    let page1 = scope_a
        .messages()
        .list_paginated(sess.id, 0, 2)
        .await
        .unwrap();
    assert_eq!(page1.len(), 2);
    assert_eq!(page1[0].seq, 1);
    assert_eq!(page1[1].seq, 2);
    let plain2 = scope_a.unseal_interim(&page1[1].content_enc).unwrap();
    assert_eq!(&*plain2, b"message #2");
    let page2 = scope_a
        .messages()
        .list_paginated(sess.id, 2, 2)
        .await
        .unwrap();
    assert_eq!(page2.len(), 1);
    assert_eq!(page2[0].seq, 3);
    assert!(
        scope_b
            .messages()
            .list_paginated(sess.id, 0, 10)
            .await
            .unwrap()
            .is_empty()
    );

    // 3. Runs (claim exclusivity + expiry reclaim + state transitions) + RunSteps (intent/result)
    let run = RunRecord {
        id: Uuid::new_v4(),
        org_id: org_a,
        session_id: sess.id,
        bot_id: bot.id,
        state: RunState::Queued,
        claimed_by: None,
        claim_expires_at: None,
        tainted: false,
        created_at: now,
        finished_at: None,
    };
    scope_a.runs().create(run.clone()).await.unwrap();
    let claimed = scope_a
        .runs()
        .claim_next("worker-1", now, 30)
        .await
        .unwrap()
        .expect("claim 1");
    assert_eq!(claimed.id, run.id);
    assert_eq!(claimed.state, RunState::Running);
    // Second active worker gets None while claim is fresh
    assert!(
        scope_a
            .runs()
            .claim_next("worker-2", now, 30)
            .await
            .unwrap()
            .is_none()
    );
    // Expired claim can be reclaimed
    let reclaimed = scope_a
        .runs()
        .claim_next("worker-2", now + ChronoDuration::seconds(31), 30)
        .await
        .unwrap()
        .expect("reclaim expired");
    assert_eq!(reclaimed.claimed_by.as_deref(), Some("worker-2"));

    let intent_enc = scope_a.seal_interim(b"{\"tool\":\"web_open\"}").unwrap();
    let step = RunStepRecord {
        run_id: run.id,
        org_id: org_a,
        step_no: 1,
        kind: "tool_call".into(),
        idempotency_key: "step-1-key".into(),
        idempotent: true,
        intent_enc,
        result_enc: None,
        started_at: now,
        finished_at: None,
    };
    scope_a.steps().record_intent(step.clone()).await.unwrap();
    // Duplicate idempotency_key -> Conflict
    let mut dup = step.clone();
    dup.step_no = 2;
    assert!(matches!(
        scope_a.steps().record_intent(dup).await,
        Err(StoreError::Conflict(_))
    ));
    let res_enc = scope_a.seal_interim(b"{\"ok\":true}").unwrap();
    scope_a
        .steps()
        .record_result(run.id, 1, res_enc, now + ChronoDuration::seconds(1))
        .await
        .unwrap();
    let steps = scope_a.steps().list_steps(run.id).await.unwrap();
    assert_eq!(steps.len(), 1);
    assert!(steps[0].result_enc.is_some());

    assert!(
        scope_a
            .runs()
            .update_state(
                run.id,
                RunState::Completed,
                true,
                Some(now + ChronoDuration::seconds(2))
            )
            .await
            .unwrap()
    );
    assert!(scope_b.runs().get(run.id).await.unwrap().is_none());

    // 4. ProviderConnections interim encrypted storage + UsageRecords
    let conn_id = Uuid::new_v4();
    let secret = SecretString::from("sk-orcinus-contract-test-secret".to_string());
    let rec = scope_a
        .provider_connections()
        .upsert_encrypted(
            conn_id,
            "openai",
            Some("https://api.openai.com/v1"),
            Some(&secret),
            "org_interim_kek_v1",
            Some("default-openai"),
        )
        .await
        .unwrap();
    assert_ne!(
        rec.key_enc.as_deref().unwrap_or_default(),
        b"sk-orcinus-contract-test-secret"
    );
    assert!(!format!("{rec:?}").contains("sk-orcinus-contract-test-secret"));
    let (_, decrypted) = scope_a
        .provider_connections()
        .get_decrypted(conn_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        decrypted.unwrap().as_str(),
        "sk-orcinus-contract-test-secret"
    );
    assert!(
        scope_b
            .provider_connections()
            .list()
            .await
            .unwrap()
            .is_empty()
    );

    let usage = UsageRecord {
        id: Uuid::new_v4(),
        org_id: org_a,
        run_id: Some(run.id),
        provider: "openai".into(),
        model: "gpt-4o".into(),
        input_tokens: Some(120),
        output_tokens: Some(45),
        figure_kind: "computed".into(),
        cost_micro_eur: Some(690),
        price_table_version: Some("2026-12-06.v1".into()),
        created_at: now,
    };
    scope_a.usage().record(usage.clone()).await.unwrap();
    assert_eq!(
        scope_a.usage().list_by_run(run.id).await.unwrap(),
        vec![usage]
    );
    assert!(scope_b.usage().list_org(10).await.unwrap().is_empty());

    // 5. ControlLease exclusivity + heartbeat + release + expiry
    let u1 = SubjectId::new();
    let u2 = SubjectId::new();
    let lease1: ControlLeaseRecord = scope_a
        .leases()
        .try_acquire(sbx.id, u1, now, 30)
        .await
        .unwrap();
    assert!(matches!(
        scope_a.leases().try_acquire(sbx.id, u2, now, 30).await,
        Err(StoreError::Conflict(_))
    ));
    let renewed = scope_a
        .leases()
        .heartbeat(lease1.id, u1, now + ChronoDuration::seconds(10), 30)
        .await
        .unwrap();
    assert!(renewed.expires_at > lease1.expires_at);
    assert!(matches!(
        scope_a.leases().heartbeat(lease1.id, u2, now, 30).await,
        Err(StoreError::Conflict(_))
    ));
    assert!(
        scope_a
            .leases()
            .release(
                lease1.id,
                u1,
                "user_handback",
                now + ChronoDuration::seconds(11)
            )
            .await
            .unwrap()
    );
    let lease2 = scope_a
        .leases()
        .try_acquire(sbx.id, u2, now + ChronoDuration::seconds(12), 30)
        .await
        .unwrap();
    // Stale expiry allows reclaim once expires_at <= now
    let lease3 = scope_a
        .leases()
        .try_acquire(
            sbx.id,
            u1,
            lease2.expires_at + ChronoDuration::seconds(1),
            30,
        )
        .await
        .unwrap();
    assert_ne!(lease3.id, lease2.id);
    assert!(
        scope_b
            .leases()
            .active_for_sandbox(sbx.id, now)
            .await
            .unwrap()
            .is_none()
    );

    // 6. 003-vault-policy-approvals repos + chain-key rotation parity
    let sub_c = SubjectId::new();
    let dek_id = Uuid::new_v4();
    scope_a
        .dek_envelopes()
        .upsert(DekEnvelopeRecord {
            key_id: dek_id,
            org_id: org_a,
            scope: "subject".into(),
            subject_id: Some(sub_c),
            wrapped_dek: vec![9, 8, 7, 6],
            kek_ref: "local://test".into(),
            state: "active".into(),
            created_at: now,
            shredded_at: None,
        })
        .await
        .unwrap();
    assert!(
        scope_a
            .dek_envelopes()
            .get_active_for_scope("subject", Some(sub_c))
            .await
            .unwrap()
            .is_some()
    );
    assert!(scope_b.dek_envelopes().get(dek_id).await.unwrap().is_none());

    let sec_id = Uuid::new_v4();
    let sec_meta = scope_a
        .secrets()
        .put_sealed(NewSecretRecord {
            id: sec_id,
            org_id: org_a,
            handle: "secret://site/login".into(),
            kind: "password".into(),
            value_enc: vec![1, 2, 3, 4, 5],
            key_id: dek_id,
            origin_pattern: "https://example.com".into(),
            created_at: now,
        })
        .await
        .unwrap();
    assert_eq!(sec_meta.handle, "secret://site/login");
    // No grant yet -> release_for_fill_ciphertext must return None
    assert!(
        scope_a
            .secrets()
            .release_for_fill_ciphertext("secret://site/login", bot.id)
            .await
            .unwrap()
            .is_none()
    );
    let grant_id = Uuid::new_v4();
    scope_a
        .secret_grants()
        .grant(SecretGrantRecord {
            id: grant_id,
            org_id: org_a,
            secret_id: sec_id,
            bot_id: bot.id,
            granted_by: sub_c,
            revoked_at: None,
            created_at: now,
        })
        .await
        .unwrap();
    let released = scope_a
        .secrets()
        .release_for_fill_ciphertext("secret://site/login", bot.id)
        .await
        .unwrap()
        .expect("active grant allows ciphertext fetch");
    assert_eq!(released.1, vec![1, 2, 3, 4, 5]);
    assert!(scope_a.secret_grants().revoke(grant_id, now).await.unwrap());
    assert!(
        scope_a
            .secrets()
            .release_for_fill_ciphertext("secret://site/login", bot.id)
            .await
            .unwrap()
            .is_none()
    );

    let rule_id = Uuid::new_v4();
    scope_a
        .policy_rules()
        .upsert(PolicyRuleRecord {
            id: rule_id,
            org_id: org_a,
            bot_id: Some(bot.id),
            tool_glob: "web_*".into(),
            risk_class: "read".into(),
            origin_matcher: Some("https://example.com".into()),
            taint_condition: "untainted".into(),
            effect: "allow".into(),
            taint_safe: false,
            scope: "always".into(),
            expires_at: None,
            created_by: sub_c,
            version: 1,
        })
        .await
        .unwrap();
    assert_eq!(
        scope_a
            .policy_rules()
            .list_applicable(Some(bot.id), now)
            .await
            .unwrap()
            .len(),
        1
    );

    let appr_id = Uuid::new_v4();
    let req_hash = [0x5Au8; 32];
    scope_a
        .approvals()
        .create(ApprovalRecord {
            id: appr_id,
            org_id: org_a,
            run_id: run.id,
            step_no: 1,
            request_hash: req_hash,
            summary: "fill login".into(),
            risk_class: "secret_use".into(),
            origin: Some("https://example.com".into()),
            tainted: false,
            state: "pending".into(),
            expires_at: now + ChronoDuration::minutes(5),
            decided_by: None,
            decided_at: None,
            decision_scope: None,
            decision_sig: None,
            created_at: now,
        })
        .await
        .unwrap();
    // Substitution guard: wrong request_hash fails
    assert!(matches!(
        scope_a
            .approvals()
            .decide(
                appr_id,
                "approved",
                sub_c,
                now,
                "once",
                &[1, 2, 3],
                &[0xFFu8; 32]
            )
            .await,
        Err(StoreError::Conflict(_))
    ));
    let decided = scope_a
        .approvals()
        .decide(
            appr_id,
            "approved",
            sub_c,
            now,
            "once",
            &[1, 2, 3],
            &req_hash,
        )
        .await
        .unwrap();
    assert_eq!(decided.state, "approved");

    scope_a
        .token_maps()
        .upsert(TokenMapRecord {
            run_id: run.id,
            org_id: org_a,
            map_enc: vec![4, 5, 6],
            key_id: dek_id,
            expires_at: now + ChronoDuration::hours(24),
        })
        .await
        .unwrap();
    assert!(scope_a.token_maps().get(run.id).await.unwrap().is_some());

    let budget_id = Uuid::new_v4();
    scope_a
        .budgets()
        .upsert(BudgetRecord {
            id: budget_id,
            org_id: org_a,
            scope: "org".into(),
            scope_id: None,
            period: "monthly".into(),
            cap_micro_eur: 1000,
            spent_micro_eur: 0,
            reserved_micro_eur: 0,
            on_cap: "stop".into(),
        })
        .await
        .unwrap();
    let res1 = scope_a
        .budgets()
        .reserve(budget_id, run.id, Uuid::new_v4(), 600, now)
        .await
        .unwrap();
    // Second 600 exceeds cap 1000 -> Conflict
    assert!(matches!(
        scope_a
            .budgets()
            .reserve(budget_id, run.id, Uuid::new_v4(), 600, now)
            .await,
        Err(StoreError::Conflict(_))
    ));
    scope_a.budgets().settle(res1.id, 450).await.unwrap();
    let b_after = scope_a.budgets().get(budget_id).await.unwrap().unwrap();
    assert_eq!(b_after.spent_micro_eur, 450);
    assert_eq!(b_after.reserved_micro_eur, 0);

    // Chain-key rotation (R3): fresh org, append under v1 -> rotate -> append under v2 -> rotate -> append under v3
    let org_d = OrgId::new();
    store
        .ensure_org(org_d, OrgResidency::Eu)
        .await
        .expect("ensure org D");
    let scope_d = store.scope(org_d).await.expect("scope D");
    for i in 0..3u32 {
        let r = scope_d
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::new(),
                action_class: format!("audit.epoch1.{i}"),
                payload_hmac: [0x55u8; 32],
                created_at: Some(now),
            })
            .await
            .unwrap();
        assert_eq!(r.chain_key_version, 1);
    }
    let v2 = scope_d.audit().rotate_chain_key().await.unwrap();
    assert_eq!(v2, 2);
    for i in 0..3u32 {
        let r = scope_d
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::new(),
                action_class: format!("audit.epoch2.{i}"),
                payload_hmac: [0x66u8; 32],
                created_at: Some(now),
            })
            .await
            .unwrap();
        assert_eq!(r.chain_key_version, 2);
    }
    let v3 = scope_d.audit().rotate_chain_key().await.unwrap();
    assert_eq!(v3, 3);
    let r_ep3 = scope_d
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::new(),
            action_class: "audit.epoch3".into(),
            payload_hmac: [0x77u8; 32],
            created_at: Some(now),
        })
        .await
        .unwrap();
    assert_eq!(r_ep3.chain_key_version, 3);
    assert_eq!(
        scope_d.audit().chain_key_versions().await.unwrap(),
        vec![1, 2, 3]
    );
    let multi_rep = scope_d.audit().verify(1).await.unwrap();
    assert!(
        multi_rep.is_valid(),
        "multi-epoch chain verify failed: {multi_rep:?}"
    );
    assert_eq!(multi_rep.checked_rows, 7);

    // Erasure + media_artifacts basic repo roundtrip
    let art_id = Uuid::new_v4();
    scope_a
        .media_artifacts()
        .insert(MediaArtifactRecord {
            id: art_id,
            org_id: org_a,
            subject_id: sub_c,
            session_id: Some(sess.id),
            s3_key: "media/test.png".into(),
            resource_kind: "media".into(),
            created_at: now - ChronoDuration::days(10),
            tombstoned: false,
        })
        .await
        .unwrap();
    assert_eq!(
        scope_a
            .media_artifacts()
            .list_expired("media", now - ChronoDuration::days(7), 10)
            .await
            .unwrap()
            .len(),
        1
    );
    let er_id = Uuid::new_v4();
    scope_a
        .erasures()
        .create(ErasureRequestRecord {
            id: er_id,
            org_id: org_a,
            subject_id: sub_c,
            requested_by: sub_c,
            state: "tombstoned".into(),
            tombstone_key: Some(format!("subject/{dek_id}")),
            created_at: now,
            completed_at: None,
        })
        .await
        .unwrap();
    assert_eq!(scope_a.erasures().list_incomplete().await.unwrap().len(), 1);
}

pub async fn run_all_005<S>(store: &S, org_a: OrgId, org_b: OrgId)
where
    S: Store + Sync,
{
    let scope_a = store.scope(org_a).await.expect("scope A 005");
    let scope_b = store.scope(org_b).await.expect("scope B 005");
    let now = audit::normalize_timestamp(Utc::now());
    let actor = SubjectId::new();

    // 1. Trust roots CRUD + revocation
    let root_id = Uuid::new_v4();
    let root = TrustRootRecord {
        id: root_id,
        name: "orcinus-prod-root-v1".into(),
        public_key: vec![0x11u8; 32],
        valid_from: now,
        revoked_at: None,
    };
    scope_a
        .connectors_catalog()
        .upsert_trust_root(root.clone())
        .await
        .unwrap();
    assert!(
        scope_a
            .connectors_catalog()
            .list_trust_roots(false)
            .await
            .unwrap()
            .iter()
            .any(|r| r.id == root_id)
    );
    assert!(
        scope_a
            .connectors_catalog()
            .revoke_trust_root(root_id, now)
            .await
            .unwrap()
    );
    assert!(
        !scope_a
            .connectors_catalog()
            .revoke_trust_root(root_id, now)
            .await
            .unwrap()
    );
    assert!(
        !scope_a
            .connectors_catalog()
            .list_trust_roots(false)
            .await
            .unwrap()
            .iter()
            .any(|r| r.id == root_id)
    );
    assert!(
        scope_a
            .connectors_catalog()
            .list_trust_roots(true)
            .await
            .unwrap()
            .iter()
            .any(|r| r.id == root_id && r.revoked_at.is_some())
    );

    // 2. Connector listings CRUD + unique (connector_id, version)
    let connector_id = format!("github-{}", Uuid::new_v4());
    let listing_v1_id = Uuid::new_v4();
    let digest_v1 = [0xAAu8; 32];
    let listing_v1 = ConnectorListingRecord {
        id: listing_v1_id,
        connector_id: connector_id.clone(),
        version: "1.0.0".into(),
        manifest_digest: digest_v1,
        manifest: serde_json::json!({"connector": {"id": connector_id, "version": "1.0.0"}}),
        publisher: "orcinus-first-party".into(),
        signature: Some(vec![1, 2, 3, 4]),
        countersignature: Some(vec![5, 6, 7, 8]),
        review_status: ConnectorReviewStatus::Verified,
        visibility: ConnectorVisibility::FirstParty,
        created_at: now,
    };
    scope_a
        .connectors_catalog()
        .upsert_listing(listing_v1.clone())
        .await
        .unwrap();
    assert_eq!(
        scope_a
            .connectors_catalog()
            .get_listing(listing_v1_id)
            .await
            .unwrap(),
        Some(listing_v1.clone())
    );
    assert_eq!(
        scope_a
            .connectors_catalog()
            .get_listing_by_version(&connector_id, "1.0.0")
            .await
            .unwrap(),
        Some(listing_v1.clone())
    );

    let listing_v2_id = Uuid::new_v4();
    let digest_v2 = [0xBBu8; 32];
    let listing_v2 = ConnectorListingRecord {
        id: listing_v2_id,
        connector_id: connector_id.clone(),
        version: "2.0.0".into(),
        manifest_digest: digest_v2,
        manifest: serde_json::json!({"connector": {"id": connector_id, "version": "2.0.0"}}),
        publisher: "orcinus-first-party".into(),
        signature: Some(vec![9, 10]),
        countersignature: Some(vec![11, 12]),
        review_status: ConnectorReviewStatus::Verified,
        visibility: ConnectorVisibility::FirstParty,
        created_at: now,
    };
    scope_a
        .connectors_catalog()
        .upsert_listing(listing_v2.clone())
        .await
        .unwrap();
    let listed = scope_a
        .connectors_catalog()
        .list_listings(Some(&connector_id))
        .await
        .unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].version, "1.0.0");
    assert_eq!(listed[1].version, "2.0.0");

    // 3. Seed bot + DEK + secret for token_secret_id & get_sealed_by_id
    let bot_id = Uuid::new_v4();
    scope_a
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id: org_a,
            name: "connector-bot".into(),
            owner_subject: actor,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    let dek_id = Uuid::new_v4();
    scope_a
        .dek_envelopes()
        .upsert(DekEnvelopeRecord {
            key_id: dek_id,
            org_id: org_a,
            scope: "org".into(),
            subject_id: None,
            wrapped_dek: vec![7, 7, 7, 7],
            kek_ref: "local://test".into(),
            state: "active".into(),
            created_at: now,
            shredded_at: None,
        })
        .await
        .unwrap();

    let secret_id = Uuid::new_v4();
    let secret_handle = format!("oauth://connector/{}", Uuid::new_v4());
    scope_a
        .secrets()
        .put_sealed(NewSecretRecord {
            id: secret_id,
            org_id: org_a,
            handle: secret_handle.clone(),
            kind: "oauth_token".into(),
            value_enc: vec![0xDE, 0xAD, 0xBE, 0xEF],
            key_id: dek_id,
            origin_pattern: "https://api.github.com".into(),
            created_at: now,
        })
        .await
        .unwrap();
    let sealed = scope_a
        .secrets()
        .get_sealed_by_id(secret_id)
        .await
        .unwrap()
        .expect("get_sealed_by_id returns sealed secret");
    assert_eq!(sealed.0.handle, secret_handle);
    assert_eq!(sealed.1, vec![0xDE, 0xAD, 0xBE, 0xEF]);
    assert!(
        scope_b
            .secrets()
            .get_sealed_by_id(secret_id)
            .await
            .unwrap()
            .is_none()
    );

    // 4. Connector installs + uniqueness + FK constraint + state/pin updates
    let install_id = Uuid::new_v4();
    let install_rec = ConnectorInstallRecord {
        id: install_id,
        org_id: org_a,
        listing_id: listing_v1_id,
        pinned_digest: digest_v1,
        trust: ConnectorTrust::Verified,
        state: ConnectorInstallState::Installed,
        oauth_app_ref: Some("byo-app-1".into()),
        token_secret_id: None,
        installed_by: actor,
        created_at: now,
    };
    scope_a
        .connector_installs()
        .install(install_rec.clone())
        .await
        .unwrap();
    assert_eq!(
        scope_a
            .connector_installs()
            .get_install(install_id)
            .await
            .unwrap(),
        Some(install_rec.clone())
    );
    assert_eq!(
        scope_a
            .connector_installs()
            .get_install_by_listing(listing_v1_id)
            .await
            .unwrap(),
        Some(install_rec)
    );

    // Duplicate (org_id, listing_id) -> Conflict
    let mut dup_install = ConnectorInstallRecord {
        id: Uuid::new_v4(),
        org_id: org_a,
        listing_id: listing_v1_id,
        pinned_digest: digest_v1,
        trust: ConnectorTrust::Verified,
        state: ConnectorInstallState::Installed,
        oauth_app_ref: None,
        token_secret_id: None,
        installed_by: actor,
        created_at: now,
    };
    assert!(matches!(
        scope_a
            .connector_installs()
            .install(dup_install.clone())
            .await,
        Err(StoreError::Conflict(_))
    ));
    // Nonexistent listing_id -> Constraint
    dup_install.listing_id = Uuid::new_v4();
    assert!(matches!(
        scope_a.connector_installs().install(dup_install).await,
        Err(StoreError::Constraint(_))
    ));

    // State update -> Connected with token_secret_id, then NeedsReauth preserving token_secret_id
    assert!(
        scope_a
            .connector_installs()
            .update_install_state(
                install_id,
                ConnectorInstallState::Connected,
                Some(secret_id)
            )
            .await
            .unwrap()
    );
    let after_conn = scope_a
        .connector_installs()
        .get_install(install_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_conn.state, ConnectorInstallState::Connected);
    assert_eq!(after_conn.token_secret_id, Some(secret_id));

    assert!(
        scope_a
            .connector_installs()
            .update_install_state(install_id, ConnectorInstallState::NeedsReauth, None)
            .await
            .unwrap()
    );
    let after_reauth = scope_a
        .connector_installs()
        .get_install(install_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_reauth.state, ConnectorInstallState::NeedsReauth);
    assert_eq!(after_reauth.token_secret_id, Some(secret_id));

    // Update pinned listing to v2
    assert!(
        scope_a
            .connector_installs()
            .update_pinned_listing(
                install_id,
                listing_v2_id,
                digest_v2,
                ConnectorTrust::Verified
            )
            .await
            .unwrap()
    );
    let after_pin = scope_a
        .connector_installs()
        .get_install(install_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_pin.listing_id, listing_v2_id);
    assert_eq!(after_pin.pinned_digest, digest_v2);

    // 5. Tool risks & rate state
    scope_a
        .connector_installs()
        .upsert_tool_risks(vec![
            ConnectorToolRiskRecord {
                install_id,
                org_id: org_a,
                tool: "issues.list".into(),
                risk_class: "read".into(),
                idempotent: true,
            },
            ConnectorToolRiskRecord {
                install_id,
                org_id: org_a,
                tool: "issues.create".into(),
                risk_class: "external_write".into(),
                idempotent: false,
            },
        ])
        .await
        .unwrap();
    let risks = scope_a
        .connector_installs()
        .list_tool_risks(install_id)
        .await
        .unwrap();
    assert_eq!(risks.len(), 2);
    assert_eq!(risks[0].tool, "issues.create");
    assert_eq!(risks[1].tool, "issues.list");

    let rate = ConnectorRateStateRecord {
        install_id,
        org_id: org_a,
        tool: "issues.list".into(),
        window_start: now,
        calls: 5,
        breaker: ConnectorBreakerState::Open,
    };
    scope_a
        .connector_installs()
        .upsert_rate_state(rate.clone())
        .await
        .unwrap();
    assert_eq!(
        scope_a
            .connector_installs()
            .get_rate_state(install_id, "issues.list")
            .await
            .unwrap(),
        Some(rate)
    );

    // 6. Connector grants + is_tool_granted + revocation
    let grant_id = Uuid::new_v4();
    let grant = ConnectorGrantRecord {
        id: grant_id,
        org_id: org_a,
        install_id,
        bot_id,
        tools_allowed: vec!["issues.list".into()],
        granted_by: actor,
        revoked_at: None,
        created_at: now,
    };
    scope_a
        .connector_grants()
        .grant(grant.clone())
        .await
        .unwrap();
    assert!(
        scope_a
            .connector_grants()
            .is_tool_granted(install_id, bot_id, "issues.list")
            .await
            .unwrap()
    );
    assert!(
        !scope_a
            .connector_grants()
            .is_tool_granted(install_id, bot_id, "issues.create")
            .await
            .unwrap()
    );
    assert_eq!(
        scope_a
            .connector_grants()
            .list_grants_for_bot(bot_id)
            .await
            .unwrap(),
        vec![grant.clone()]
    );
    assert_eq!(
        scope_a
            .connector_grants()
            .list_grants_for_install(install_id)
            .await
            .unwrap(),
        vec![grant]
    );

    assert!(
        scope_a
            .connector_grants()
            .revoke(grant_id, now)
            .await
            .unwrap()
    );
    assert!(
        !scope_a
            .connector_grants()
            .revoke(grant_id, now)
            .await
            .unwrap()
    );
    assert!(
        !scope_a
            .connector_grants()
            .is_tool_granted(install_id, bot_id, "issues.list")
            .await
            .unwrap()
    );

    // 7. Cross-tenant isolation (org_b never sees org_a's installs, risks, rate state, or grants)
    assert!(
        scope_b
            .connector_installs()
            .get_install(install_id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        scope_b
            .connector_installs()
            .get_install_by_listing(listing_v2_id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        scope_b
            .connector_installs()
            .list_installs()
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        scope_b
            .connector_installs()
            .list_tool_risks(install_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        scope_b
            .connector_installs()
            .get_rate_state(install_id, "issues.list")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        scope_b
            .connector_grants()
            .list_grants_for_bot(bot_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        scope_b
            .connector_grants()
            .list_grants_for_install(install_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        !scope_b
            .connector_grants()
            .is_tool_granted(install_id, bot_id, "issues.list")
            .await
            .unwrap()
    );

    // org_b can install the same global listing_v2 independently
    let install_b_id = Uuid::new_v4();
    scope_b
        .connector_installs()
        .install(ConnectorInstallRecord {
            id: install_b_id,
            org_id: org_b,
            listing_id: listing_v2_id,
            pinned_digest: digest_v2,
            trust: ConnectorTrust::Verified,
            state: ConnectorInstallState::Installed,
            oauth_app_ref: None,
            token_secret_id: None,
            installed_by: SubjectId::new(),
            created_at: now,
        })
        .await
        .unwrap();
    assert_eq!(
        scope_b
            .connector_installs()
            .list_installs()
            .await
            .unwrap()
            .len(),
        1
    );
}
