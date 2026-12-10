use std::fs;
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use rand::RngCore;
use secrecy::{ExposeSecret, SecretString};
use uggla_store::StoreError;
use zeroize::Zeroizing;

/// Argon2id parameters mandated by FR-022 / design_draft.md:
/// memory = 65536 KiB, iterations = 3, parallelism = 4, output = 32 bytes.
pub const ARGON2_MEMORY_KIB: u32 = 65_536;
pub const ARGON2_ITERATIONS: u32 = 3;
pub const ARGON2_PARALLELISM: u32 = 4;

/// How the 256-bit SQLCipher database key is obtained.
#[derive(Clone)]
pub enum SqliteKeySource {
    /// Argon2id(passphrase, salt_path) when a passphrase is given; otherwise the OS keychain.
    KeychainOrPassphrase {
        service: String,
        account: String,
        passphrase: Option<SecretString>,
        salt_path: PathBuf,
    },
    /// Derive directly from passphrase using Argon2id + sidecar salt file.
    Passphrase {
        passphrase: SecretString,
        salt_path: PathBuf,
    },
    /// Explicit 32-byte raw key (e.g. caller-managed or test).
    RawKey(Zeroizing<[u8; 32]>),
}

impl std::fmt::Debug for SqliteKeySource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::KeychainOrPassphrase {
                service,
                account,
                passphrase,
                salt_path,
            } => f
                .debug_struct("KeychainOrPassphrase")
                .field("service", service)
                .field("account", account)
                .field("passphrase", &passphrase.as_ref().map(|_| "[REDACTED]"))
                .field("salt_path", salt_path)
                .finish(),
            Self::Passphrase { salt_path, .. } => f
                .debug_struct("Passphrase")
                .field("passphrase", &"[REDACTED]")
                .field("salt_path", salt_path)
                .finish(),
            Self::RawKey(_) => f
                .debug_struct("RawKey")
                .field("key", &"[REDACTED]")
                .finish(),
        }
    }
}

/// Resolves the 32-byte SQLCipher key or fails closed with [`StoreError::WrongKey`].
pub fn resolve_db_key(
    source: &SqliteKeySource,
    db_exists: bool,
) -> Result<Zeroizing<[u8; 32]>, StoreError> {
    match source {
        SqliteKeySource::RawKey(key) => Ok(key.clone()),
        SqliteKeySource::Passphrase {
            passphrase,
            salt_path,
        } => derive_argon2id_key(passphrase.expose_secret().as_bytes(), salt_path, db_exists),
        SqliteKeySource::KeychainOrPassphrase {
            service,
            account,
            passphrase,
            salt_path,
        } => {
            // A supplied passphrase wins for a new database, and for one that was created
            // with it (its salt file exists). The keychain must never override that choice.
            if let Some(pass) = passphrase
                && (!db_exists || salt_path.exists())
            {
                return derive_argon2id_key(pass.expose_secret().as_bytes(), salt_path, db_exists);
            }
            keychain_key(service, account, db_exists)
        }
    }
}

/// Reads the key from the OS keychain, creating it only for a new database.
fn keychain_key(
    service: &str,
    account: &str,
    db_exists: bool,
) -> Result<Zeroizing<[u8; 32]>, StoreError> {
    let entry = keyring::Entry::new(service, account).map_err(|_| StoreError::WrongKey)?;
    match entry.get_password() {
        Ok(hex_key) => decode_hex_key(&hex_key),
        Err(keyring::Error::NoEntry) if !db_exists => {
            let mut key = Zeroizing::new([0u8; 32]);
            rand::thread_rng().fill_bytes(&mut *key);
            let hex_str = Zeroizing::new(hex::encode(*key));
            entry
                .set_password(&hex_str)
                .map_err(|_| StoreError::WrongKey)?;
            // Read back through a fresh handle: a store that keeps secrets only in this
            // handle (such as the mock backend) would lose the key at the next start.
            let stored = keyring::Entry::new(service, account)
                .and_then(|fresh| fresh.get_password())
                .map(Zeroizing::new)
                .map_err(|_| StoreError::WrongKey)?;
            if *stored != *hex_str {
                return Err(StoreError::WrongKey);
            }
            Ok(key)
        }
        Err(_) => Err(StoreError::WrongKey),
    }
}

fn decode_hex_key(hex_str: &str) -> Result<Zeroizing<[u8; 32]>, StoreError> {
    let bytes = Zeroizing::new(hex::decode(hex_str.trim()).map_err(|_| StoreError::WrongKey)?);
    if bytes.len() != 32 {
        return Err(StoreError::WrongKey);
    }
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&bytes);
    Ok(out)
}

/// Derives a 32-byte key via Argon2id (`m=65536`, `t=3`, `p=4`) using a 16-byte salt file.
pub fn derive_argon2id_key(
    passphrase: &[u8],
    salt_path: &Path,
    db_exists: bool,
) -> Result<Zeroizing<[u8; 32]>, StoreError> {
    let salt = load_or_create_salt(salt_path, db_exists)?;
    let params = Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_ITERATIONS,
        ARGON2_PARALLELISM,
        Some(32),
    )
    .map_err(|e| StoreError::Backend(format!("argon2 params: {e}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(passphrase, &salt, &mut *out)
        .map_err(|e| StoreError::Backend(format!("argon2 hash: {e}")))?;
    Ok(out)
}

fn load_or_create_salt(salt_path: &Path, db_exists: bool) -> Result<[u8; 16], StoreError> {
    if salt_path.exists() {
        let bytes = fs::read(salt_path)
            .map_err(|e| StoreError::Backend(format!("read salt {}: {e}", salt_path.display())))?;
        if bytes.len() != 16 {
            return Err(StoreError::WrongKey);
        }
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&bytes);
        return Ok(salt);
    }

    if db_exists {
        // Refusing to synthesize a fresh salt for an existing encrypted DB prevents silent failure.
        return Err(StoreError::WrongKey);
    }

    if let Some(parent) = salt_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| StoreError::Backend(format!("create salt dir: {e}")))?;
    }
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    fs::write(salt_path, salt)
        .map_err(|e| StoreError::Backend(format!("write salt {}: {e}", salt_path.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(salt_path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = uggla_core::private_fs::restrict_to_owner(salt_path);
    }
    Ok(salt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_source_debug_redacts_secrets_and_handles_fail_closed_errors() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir_path = dir.path().to_path_buf();
        let salt = dir_path.join("sub/db.salt");

        let k1 = SqliteKeySource::RawKey(Zeroizing::new([0x11; 32]));
        assert!(format!("{k1:?}").contains("[REDACTED]"));
        assert_eq!(*resolve_db_key(&k1, false).unwrap(), [0x11; 32]);

        let k2 = SqliteKeySource::Passphrase {
            passphrase: SecretString::from("hunter2".to_string()),
            salt_path: salt.clone(),
        };
        assert!(format!("{k2:?}").contains("[REDACTED]"));
        let derived1 = resolve_db_key(&k2, false).unwrap();
        let derived2 = resolve_db_key(&k2, true).unwrap();
        assert_eq!(*derived1, *derived2);

        // Missing salt when db_exists=true fails closed
        let missing_salt = dir_path.join("missing.salt");
        let k_missing = SqliteKeySource::Passphrase {
            passphrase: SecretString::from("hunter2".to_string()),
            salt_path: missing_salt,
        };
        assert_eq!(
            resolve_db_key(&k_missing, true).unwrap_err(),
            StoreError::WrongKey
        );

        // Wrong salt length fails closed
        let bad_salt = dir_path.join("bad.salt");
        fs::write(&bad_salt, b"short").unwrap();
        let k_bad_salt = SqliteKeySource::Passphrase {
            passphrase: SecretString::from("hunter2".to_string()),
            salt_path: bad_salt.clone(),
        };
        assert_eq!(
            resolve_db_key(&k_bad_salt, false).unwrap_err(),
            StoreError::WrongKey
        );

        // decode_hex_key guards
        assert_eq!(decode_hex_key("not-hex").unwrap_err(), StoreError::WrongKey);
        assert_eq!(decode_hex_key("abcd").unwrap_err(), StoreError::WrongKey);
        assert!(decode_hex_key(&hex::encode([0x55u8; 32])).is_ok());

        // KeychainOrPassphrase Debug redaction + missing passphrase when db_exists=true -> WrongKey
        let k3 = SqliteKeySource::KeychainOrPassphrase {
            service: "uggla-nonexistent-test".into(),
            account: "missing".into(),
            passphrase: None,
            salt_path: bad_salt,
        };
        assert!(format!("{k3:?}").contains("KeychainOrPassphrase"));
        assert_eq!(resolve_db_key(&k3, true).unwrap_err(), StoreError::WrongKey);
        let _ = fs::remove_dir_all(&dir_path);
    }

    #[test]
    fn passphrase_database_reopens_with_the_same_key() {
        let dir = tempfile::TempDir::new().unwrap();
        let source = || SqliteKeySource::KeychainOrPassphrase {
            service: "uggla-restart-test".into(),
            account: "restart".into(),
            passphrase: Some(SecretString::from("restart-passphrase".to_string())),
            salt_path: dir.path().join("db.salt"),
        };
        let first = resolve_db_key(&source(), false).unwrap();
        // A restart builds the source again and finds the database on disk.
        let second = resolve_db_key(&source(), true).unwrap();
        assert_eq!(*first, *second);
        assert!(dir.path().join("db.salt").exists());
    }
}
