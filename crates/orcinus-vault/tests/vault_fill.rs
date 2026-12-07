use std::sync::Arc;

use chrono::Utc;
use orcinus_core::{OrgResidency, SubjectId};
use orcinus_store::{BotRecord, BotState, Store};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_vault::{
    DekScope, LocalKeySource, LocalKeychainBackend, SecretBytes, VaultError, VaultService,
};
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

#[tokio::test]
async fn vault_put_grant_revoke_origin_and_shred_fail_closed() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("vault_fill.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x41u8; 32])),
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
    let sub = SubjectId::new();
    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "fill-bot".into(),
            owner_subject: sub,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x55u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend, "local://kek");
    let canary = "CANARY_PASSWORD_VAULT_4411";

    let meta = vault
        .put_secret(
            scope.as_ref(),
            "secret://site/login",
            "password",
            &SecretBytes::from_vec(canary.as_bytes().to_vec()),
            "https://app.example.com",
            DekScope::Subject(sub),
            sub,
            now,
        )
        .await
        .unwrap();

    assert_eq!(meta.handle, "secret://site/login");
    assert!(!format!("{meta:?}").contains(canary));

    // No grant yet -> GrantDenied
    let no_grant = vault
        .release_for_fill(
            scope.as_ref(),
            "secret://site/login",
            bot_id,
            "https://app.example.com",
            [1u8; 16],
            sub,
            now,
        )
        .await
        .unwrap_err();
    assert!(matches!(no_grant, VaultError::GrantDenied(_)));

    // Grant to bot
    let grant = vault
        .grant_secret(scope.as_ref(), meta.id, bot_id, sub, now)
        .await
        .unwrap();

    // Wrong origin -> OriginMismatch
    let wrong_origin = vault
        .release_for_fill(
            scope.as_ref(),
            "secret://site/login",
            bot_id,
            "https://evil.example.com",
            [2u8; 16],
            sub,
            now,
        )
        .await
        .unwrap_err();
    assert!(matches!(wrong_origin, VaultError::OriginMismatch { .. }));

    // Matching origin -> releases secret in zeroize-on-drop SecretBytes
    let rel = vault
        .release_for_fill(
            scope.as_ref(),
            "secret://site/login",
            bot_id,
            "https://app.example.com/login",
            [3u8; 16],
            sub,
            now,
        )
        .await
        .unwrap();
    assert_eq!(vault.kek_ref(), "local://kek");
    assert!(
        vault
            .put_secret(
                scope.as_ref(),
                "bad\nhandle",
                "password",
                &SecretBytes::from_vec(b"x".to_vec()),
                "https://app.example.com",
                DekScope::Subject(sub),
                sub,
                now,
            )
            .await
            .is_err()
    );

    assert_eq!(rel.secret.expose_utf8().unwrap(), canary);
    let rel_dbg = format!("{rel:?}");
    assert!(rel_dbg.contains("FillRelease"));
    assert!(!rel_dbg.contains(canary));

    // Revoke grant -> GrantDenied
    assert!(
        vault
            .revoke_secret(scope.as_ref(), grant.id, sub, now)
            .await
            .unwrap()
    );
    let after_revoke = vault
        .release_for_fill(
            scope.as_ref(),
            "secret://site/login",
            bot_id,
            "https://app.example.com",
            [4u8; 16],
            sub,
            now,
        )
        .await
        .unwrap_err();
    assert!(matches!(after_revoke, VaultError::GrantDenied(_)));

    // Audit chain intact across put, grant, deny, release, revoke with non-trivial HMACs
    assert!(scope.audit().verify(1).await.unwrap().is_valid());
    let audits = scope.audit().list_from(1).await.unwrap();
    assert!(
        audits
            .iter()
            .all(|a| a.payload_hmac != [0u8; 32] && a.payload_hmac != [1u8; 32])
    );

    // open_secret_by_id decrypts directly for control-plane callers (e.g. OAuth token refresh)
    // and records vault.secret.open audit entry without leaking secret bytes.
    let (opened_meta, opened_bytes) = vault
        .open_secret_by_id(scope.as_ref(), meta.id, sub, now)
        .await
        .unwrap();
    assert_eq!(opened_meta.id, meta.id);
    assert_eq!(opened_bytes.expose_utf8().unwrap(), canary);
    assert!(!format!("{opened_bytes:?}").contains(canary));

    let audits_after = scope.audit().list_from(1).await.unwrap();
    assert_eq!(
        audits_after.last().unwrap().action_class,
        "vault.secret.open"
    );

    // Nonexistent secret -> NotFound
    assert!(matches!(
        vault
            .open_secret_by_id(scope.as_ref(), Uuid::new_v4(), sub, now)
            .await,
        Err(VaultError::NotFound)
    ));

    // Shredded DEK -> KeyShredded (fail-closed)
    assert!(
        !scope
            .dek_envelopes()
            .shred_subject_keys(sub, now)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        vault
            .open_secret_by_id(scope.as_ref(), meta.id, sub, now)
            .await,
        Err(VaultError::KeyShredded(_))
    ));
}
