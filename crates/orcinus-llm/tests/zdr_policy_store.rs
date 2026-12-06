use chrono::Utc;
use orcinus_core::{
    ActorId, Decision, OrgResidency, ProviderZdrMetadata, Region, SubjectId, ZdrStatus,
};
use orcinus_llm::LlmError;
use orcinus_llm::residency::{
    decide_and_audit_provider_from_store, grant_zdr_waiver, revoke_zdr_waiver,
};
use orcinus_store::{ProviderZdrPolicyRecord, Store};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use tempfile::tempdir;
use zeroize::Zeroizing;

#[tokio::test]
async fn zdr_store_waiver_grant_enforcement_revocation_and_audit() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("zdr_store.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x91u8; 32])),
        audit_kek: Some([0x77u8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let scope = store.local_scope().await.unwrap();
    let org_id = scope.org_id();
    let _ = store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();

    let now = Utc::now();
    let admin = SubjectId::new();
    let actor = ActorId::from_uuid(admin.as_uuid());

    let meta_us_byo = ProviderZdrMetadata {
        region: Region::parse("us-east-1"),
        zdr_status: ZdrStatus::ByoKeyUnverified,
    };

    // Initial policy with NO waiver -> fail closed
    scope
        .provider_policies()
        .upsert(ProviderZdrPolicyRecord {
            org_id,
            provider_id: "openai".into(),
            region: "us-east-1".into(),
            zdr_status: ZdrStatus::ByoKeyUnverified,
            waiver: None,
        })
        .await
        .unwrap();

    let blocked = decide_and_audit_provider_from_store(
        scope.as_ref(),
        OrgResidency::Eu,
        "openai",
        Some(&meta_us_byo),
        actor,
        now,
    )
    .await
    .unwrap_err();
    assert!(matches!(blocked, LlmError::ResidencyBlocked(_)));

    // Grant admin-signed waiver -> allowed with waiver and audited
    grant_zdr_waiver(
        scope.as_ref(),
        "openai",
        "us-east-1",
        ZdrStatus::ByoKeyUnverified,
        admin,
        now,
    )
    .await
    .unwrap();

    let allowed = decide_and_audit_provider_from_store(
        scope.as_ref(),
        OrgResidency::Eu,
        "openai",
        Some(&meta_us_byo),
        actor,
        now,
    )
    .await
    .unwrap();
    assert!(matches!(allowed, Decision::AllowWithWaiver(_)));

    // Revoke waiver -> immediately fail-closed again and audited
    revoke_zdr_waiver(scope.as_ref(), "openai", admin, now)
        .await
        .unwrap();
    let after_revoke = decide_and_audit_provider_from_store(
        scope.as_ref(),
        OrgResidency::Eu,
        "openai",
        Some(&meta_us_byo),
        actor,
        now,
    )
    .await
    .unwrap_err();
    assert!(matches!(after_revoke, LlmError::ResidencyBlocked(_)));

    assert!(scope.audit().verify(1).await.unwrap().is_valid());
}
