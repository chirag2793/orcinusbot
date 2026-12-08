use std::fs;

use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use orcinus_core::policy::{EnterprisePolicyLock, Surface};
use orcinus_core::{OrgId, OrgResidency};
use orcinus_desktop::policy_lock::{PolicyLockClient, PolicyLockError};
use orcinus_desktop::updater::{BootOutcome, UpdateManifest, UpdaterEngine, sign_update_manifest};
use orcinus_import::bitwarden::BitwardenCli;
use orcinus_import::onepassword::OnePasswordCli;
use orcinus_import::reference_mode::{ImportError, ImportRequest, execute_import};
use orcinus_sandbox::guest_catalog::{
    GuestCatalog, GuestCatalogEntry, GuestCatalogError, GuestImageVerifier, sign_guest_catalog,
};
use orcinus_store::{ImportSource, PolicyLockStateRecord, Store, UpdateChannel};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_stt::models::{ModelCatalog, ModelError, PinnedSttModel};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use zeroize::Zeroizing;

#[tokio::test]
async fn failure_injection_007_recovers_cleanly_from_corrupt_downloads_rollback_and_cli_errors() {
    let dir = tempdir().unwrap();

    // 1. Corrupted guest image & STT weight blobs never pollute cache directories
    let signing = SigningKey::from_bytes(&[0x51u8; 32]);
    let guest_cache = dir.path().join("guest_cache");
    let verifier = GuestImageVerifier::new(signing.verifying_key(), &guest_cache);
    let catalog = sign_guest_catalog(
        GuestCatalog {
            version: 1,
            images: vec![GuestCatalogEntry {
                os: "linux".into(),
                version: "0.7.0".into(),
                format: "oci".into(),
                sha256: Sha256::digest(b"expected").into(),
                url: "https://releases.orcinus.io/img".into(),
                capabilities: serde_json::json!({}),
            }],
            signature: vec![],
        },
        &signing,
    );
    assert!(matches!(
        verifier.install_verified_bytes(&catalog, "linux", "0.7.0", "oci", b"truncated"),
        Err(GuestCatalogError::DigestMismatch)
    ));
    assert!(!guest_cache.join("linux-0.7.0-oci.img").exists());

    let stt_cache = dir.path().join("stt_cache");
    let stt_cat = ModelCatalog::new(
        &stt_cache,
        vec![PinnedSttModel {
            id: "base.en".into(),
            size_bytes: 8,
            sha256: Sha256::digest(b"expected").into(),
            url: "https://huggingface.co/model".into(),
        }],
    );
    assert!(matches!(
        stt_cat.install_verified_bytes("base.en", b"truncated"),
        Err(ModelError::DigestMismatch)
    ));
    assert!(!stt_cache.join("base.en.bin").exists());

    // 2. Corrupt persisted policy_lock_state fails closed instead of silently unlocking surfaces
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("fi007.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x91u8; 32])),
        audit_kek: Some([0x92u8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org = OrgId::new();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org).await.unwrap();

    let now = Utc::now();
    scope
        .desktop()
        .upsert_policy_lock(PolicyLockStateRecord {
            org_id: org,
            lock: serde_json::json!({"disable_cloud_stt": false}),
            signature: vec![0xFF; 64],
            fetched_at: now,
            valid_until: now + Duration::hours(1),
        })
        .await
        .unwrap();
    let lock_client = PolicyLockClient::new(signing.verifying_key());
    assert!(matches!(
        lock_client
            .check_surface(scope.desktop(), Surface::CloudStt, now)
            .await,
        Err(PolicyLockError::Malformed(_))
    ));

    scope
        .desktop()
        .upsert_policy_lock(PolicyLockStateRecord {
            org_id: org,
            lock: serde_json::to_value(EnterprisePolicyLock::default()).unwrap(),
            signature: vec![0xFF; 64],
            fetched_at: now,
            valid_until: now + Duration::hours(1),
        })
        .await
        .unwrap();
    assert!(matches!(
        lock_client
            .check_surface(scope.desktop(), Surface::CloudStt, now)
            .await,
        Err(PolicyLockError::InvalidSignature)
    ));

    // 3. Updater rollback restores previous bundle on simulated startup crash/health failure
    let updater = UpdaterEngine::new(signing.verifying_key(), "0.7.0", UpdateChannel::Stable);
    let m = sign_update_manifest(
        UpdateManifest {
            version: "0.7.1".into(),
            channel: UpdateChannel::Stable,
            pub_date: now,
            url: "https://releases.orcinus.io/0.7.1".into(),
            sha256: [0x11u8; 32],
            signature: vec![],
        },
        &signing,
    );
    let prev = dir.path().join("prev");
    let next = dir.path().join("next");
    let active = dir.path().join("ACTIVE");
    updater
        .stage_and_record(scope.desktop(), &m, &prev, &next, &active)
        .await
        .unwrap();
    assert_eq!(
        updater
            .verify_boot_health_or_rollback(scope.desktop(), &active, false)
            .await
            .unwrap(),
        BootOutcome::RolledBack
    );
    assert_eq!(fs::read_to_string(&active).unwrap(), prev.to_string_lossy());

    // 4. Non-existent CLI binary cleanly yields ImportError::CliFailed (no panic)
    let op = OnePasswordCli::with_binary(dir.path().join("missing-op-bin"));
    let bw = BitwardenCli::with_binary(dir.path().join("missing-bw-bin"));
    let err = execute_import(
        scope.as_ref(),
        &op,
        Some(&bw),
        ImportRequest::default_reference(ImportSource::OnePassword),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, ImportError::CliFailed(_)));
}
