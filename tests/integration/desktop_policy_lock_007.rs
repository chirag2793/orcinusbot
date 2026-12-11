use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use tempfile::tempdir;
use uggla_core::policy::{EnterprisePolicyLock, Surface, may_enable, may_use_surface};
use uggla_core::{OrgId, OrgResidency};
use uggla_desktop::codesign::{
    CodesignError, CodesignProvider, SigningCredentials, validate_signing_gate,
};
use uggla_desktop::policy_lock::{PolicyLockClient, PolicyLockError, sign_policy_document};
use uggla_store::{Store, UpdateChannel};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use uggla_stt::engine::{DictationController, DictationMode, SttError};
use zeroize::Zeroizing;

#[tokio::test]
async fn enterprise_policy_lock_gates_ui_desktop_and_cloud_stt_and_signing_fails_closed() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("pol007.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x81u8; 32])),
        audit_kek: Some([0x82u8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org = OrgId::new();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org).await.unwrap();

    let signing = SigningKey::from_bytes(&[0x37u8; 32]);
    let lock = EnterprisePolicyLock {
        disable_local_pc: true,
        disable_chrome_ext: true,
        require_verified_marketplace: true,
        disable_cloud_stt: true,
        ..Default::default()
    };
    let now = Utc::now();
    let doc = sign_policy_document(
        org,
        lock,
        now,
        now + Duration::hours(12),
        "org-k2".into(),
        &signing,
    );
    let client = PolicyLockClient::new(signing.verifying_key());
    client
        .refresh_and_persist(scope.desktop(), &doc, now)
        .await
        .unwrap();

    // UI / policy helpers refuse opting in to locked surfaces
    assert!(may_enable(&lock, Surface::CloudStt).is_err());
    assert!(may_use_surface(&lock, Surface::CloudStt, true).is_err());
    assert!(may_enable(&lock, Surface::LocalPc).is_err());

    // Desktop policy client locks LocalPc + ChromeExt + CloudStt
    assert!(matches!(
        client
            .check_surface(scope.desktop(), Surface::LocalPc, now)
            .await,
        Err(PolicyLockError::Locked(Surface::LocalPc))
    ));
    assert!(matches!(
        client
            .check_surface(scope.desktop(), Surface::CloudStt, now)
            .await,
        Err(PolicyLockError::Locked(Surface::CloudStt))
    ));

    // STT engine refuses CloudOptIn while still permitting LocalOnly dictation
    let stt_cloud = DictationController::new(DictationMode::CloudOptIn, lock);
    assert!(matches!(
        stt_cloud.ensure_mode_permitted(),
        Err(SttError::CloudSttLockedByPolicy)
    ));
    let stt_local = DictationController::new(DictationMode::LocalOnly, lock);
    assert!(stt_local.ensure_mode_permitted().is_ok());

    // Fail-closed signing gates for Stable channel vs Beta dry-run
    assert!(matches!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::DryRunTestCert,
            &SigningCredentials::default(),
        ),
        Err(CodesignError::FailClosedOnStable)
    ));
    assert!(matches!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::AzureTrustedSigning,
            &SigningCredentials::default(),
        ),
        Err(CodesignError::MissingCredentials(_))
    ));
    assert!(
        validate_signing_gate(
            UpdateChannel::Beta,
            CodesignProvider::DryRunTestCert,
            &SigningCredentials::default(),
        )
        .is_ok()
    );
    assert!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::AzureTrustedSigning,
            &SigningCredentials {
                azure_endpoint_configured: true,
                apple_notary_configured: false,
                sigstore_configured: false,
            },
        )
        .is_ok()
    );
}
