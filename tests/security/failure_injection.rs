use std::fs;

use orcinus_store::{Store, StoreError};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use secrecy::SecretString;
use tempfile::tempdir;

#[tokio::test]
async fn sqlite_keying_fault_injection_never_falls_back_to_plaintext() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("fault.db");
    let salt_path = dir.path().join("fault.salt");
    let pass = SecretString::from("canary-passphrase-123".to_string());

    // 1. Create encrypted DB.
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: db_path.clone(),
        key_source: SqliteKeySource::Passphrase {
            passphrase: pass.clone(),
            salt_path: salt_path.clone(),
        },
        audit_kek: None,
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    store.close().await;

    // 2. Missing salt file on existing DB -> WrongKey (must NOT synthesize a new salt).
    let backup_salt = fs::read(&salt_path).unwrap();
    fs::remove_file(&salt_path).unwrap();
    let err_missing_salt = SqliteStore::open(SqliteStoreConfig {
        db_path: db_path.clone(),
        key_source: SqliteKeySource::Passphrase {
            passphrase: pass.clone(),
            salt_path: salt_path.clone(),
        },
        audit_kek: None,
        max_connections: 2,
    })
    .await
    .err()
    .expect("missing salt on existing DB must fail");
    assert_eq!(err_missing_salt, StoreError::WrongKey);

    // 3. Corrupted (wrong length) salt file -> WrongKey.
    fs::write(&salt_path, b"short").unwrap();
    let err_bad_salt = SqliteStore::open(SqliteStoreConfig {
        db_path: db_path.clone(),
        key_source: SqliteKeySource::Passphrase {
            passphrase: pass.clone(),
            salt_path: salt_path.clone(),
        },
        audit_kek: None,
        max_connections: 2,
    })
    .await
    .err()
    .expect("corrupt salt must fail");
    assert_eq!(err_bad_salt, StoreError::WrongKey);
    fs::write(&salt_path, &backup_salt).unwrap();

    // 4. Keychain unavailable + no passphrase -> WrongKey (no silent plaintext creation).
    let err_no_key = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("fresh_locked.db"),
        key_source: SqliteKeySource::KeychainOrPassphrase {
            service: "orcinusbot-nonexistent-test-service".into(),
            account: "nonexistent-account".into(),
            passphrase: None,
            salt_path: dir.path().join("fresh_locked.salt"),
        },
        audit_kek: None,
        max_connections: 2,
    })
    .await;
    // Note: if OS keychain happens to exist locally and succeeds, that's valid; otherwise WrongKey
    // and never a plaintext file. Check that if Err, it is WrongKey.
    if let Err(e) = err_no_key {
        assert_eq!(e, StoreError::WrongKey);
        assert!(!dir.path().join("fresh_locked.db").exists());
    }

    // 5. Corrupt DB header bytes -> WrongKey.
    let corrupt_db = dir.path().join("corrupt.db");
    fs::write(&corrupt_db, vec![0xDEu8; 4096]).unwrap();
    let corrupt_err = SqliteStore::open(SqliteStoreConfig {
        db_path: corrupt_db,
        key_source: SqliteKeySource::RawKey(zeroize::Zeroizing::new([0x11u8; 32])),
        audit_kek: None,
        max_connections: 1,
    })
    .await
    .err()
    .expect("corrupt db must be rejected");
    assert_eq!(corrupt_err, StoreError::WrongKey);
}
