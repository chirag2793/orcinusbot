//! The local edition's username and password.
//!
//! A fresh install has the default `admin` / `admin`, which only works from the same computer
//! and only until it has been changed: the first sign-in must pick a new password. The password
//! is kept as an Argon2id hash in a file next to the database, readable only by its owner.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

pub const DEFAULT_USERNAME: &str = "admin";
const DEFAULT_PASSWORD: &str = "admin";
pub const MIN_PASSWORD_CHARS: usize = 10;
const MAX_FIELD_CHARS: usize = 256;
/// After this many wrong passwords in a row, sign-in pauses for a while.
const MAX_FAILURES: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    username: String,
    /// Argon2id, in the standard `$argon2id$...` text form.
    password_hash: String,
    /// True until the owner has chosen their own password.
    must_change: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CredentialError {
    /// Wrong name or password.
    Invalid,
    /// Too many wrong attempts; try again shortly.
    Locked,
    /// The default password is only accepted from the same computer.
    DefaultFromElsewhere,
    /// The new password is not acceptable; the text says why.
    Weak(&'static str),
    Storage,
}

struct Inner {
    record: Record,
    failures: u32,
    locked_until: Option<Instant>,
}

/// The one owner's sign-in, shared by the web routes.
pub struct CredentialStore {
    path: Option<PathBuf>,
    inner: Mutex<Inner>,
}

fn hash(password: &str) -> Result<String, CredentialError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| CredentialError::Storage)
}

fn matches(stored: &str, password: &str) -> bool {
    PasswordHash::new(stored)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

pub(crate) fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?
    };
    // Limited to the owner before anything is written, so the secret is never readable by
    // other accounts, not even for a moment.
    #[cfg(not(unix))]
    let mut file = {
        let file = std::fs::File::create(&tmp)?;
        uggla_core::private_fs::restrict_to_owner(&tmp)?;
        file
    };
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)
}

impl CredentialStore {
    /// Reads the saved credentials, or creates the defaults on a first start. `None` keeps
    /// everything in memory, for tests.
    pub fn open(path: Option<PathBuf>) -> Result<Arc<Self>, CredentialError> {
        let record = match path.as_deref().filter(|p| p.exists()) {
            Some(existing) => {
                let text =
                    std::fs::read_to_string(existing).map_err(|_| CredentialError::Storage)?;
                serde_json::from_str(&text).map_err(|_| CredentialError::Storage)?
            }
            None => {
                let fresh = Record {
                    username: DEFAULT_USERNAME.into(),
                    password_hash: hash(DEFAULT_PASSWORD)?,
                    must_change: true,
                };
                if let Some(target) = &path {
                    let text = serde_json::to_string_pretty(&fresh)
                        .map_err(|_| CredentialError::Storage)?;
                    write_private(target, &text).map_err(|_| CredentialError::Storage)?;
                }
                fresh
            }
        };
        Ok(Arc::new(Self {
            path,
            inner: Mutex::new(Inner {
                record,
                failures: 0,
                locked_until: None,
            }),
        }))
    }

    /// True while the owner still has to choose a password.
    pub async fn must_change(&self) -> bool {
        self.inner.lock().await.record.must_change
    }

    /// Checks a name and password. The default password is refused unless `from_this_computer`.
    pub async fn verify(
        &self,
        username: &str,
        password: &str,
        from_this_computer: bool,
    ) -> Result<(), CredentialError> {
        let mut inner = self.inner.lock().await;
        if let Some(until) = inner.locked_until {
            if Instant::now() < until {
                return Err(CredentialError::Locked);
            }
            inner.locked_until = None;
            inner.failures = 0;
        }
        if username.chars().count() > MAX_FIELD_CHARS || password.chars().count() > MAX_FIELD_CHARS
        {
            return Err(CredentialError::Invalid);
        }
        // The hash is always checked, so a wrong name takes as long as a wrong password.
        let password_ok = matches(&inner.record.password_hash, password);
        let name_ok = subtle::ConstantTimeEq::ct_eq(
            username.trim().as_bytes(),
            inner.record.username.as_bytes(),
        )
        .into();
        if !(password_ok && name_ok) {
            inner.failures += 1;
            if inner.failures >= MAX_FAILURES {
                inner.locked_until = Some(Instant::now() + LOCKOUT);
            }
            return Err(CredentialError::Invalid);
        }
        if inner.record.must_change && !from_this_computer {
            return Err(CredentialError::DefaultFromElsewhere);
        }
        inner.failures = 0;
        Ok(())
    }

    /// Replaces the password (and optionally the name) after checking the current one.
    pub async fn change(
        &self,
        current_password: &str,
        new_username: Option<&str>,
        new_password: &str,
    ) -> Result<(), CredentialError> {
        let mut inner = self.inner.lock().await;
        if !matches(&inner.record.password_hash, current_password) {
            return Err(CredentialError::Invalid);
        }
        let username = new_username
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(&inner.record.username)
            .to_string();
        if username.chars().count() > MAX_FIELD_CHARS || username.chars().any(char::is_control) {
            return Err(CredentialError::Weak(
                "Choose a shorter name without special characters.",
            ));
        }
        if new_password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(CredentialError::Weak("Use at least 10 characters."));
        }
        if new_password.chars().count() > MAX_FIELD_CHARS {
            return Err(CredentialError::Weak("That password is too long."));
        }
        if new_password == current_password {
            return Err(CredentialError::Weak(
                "Choose a password you have not used before.",
            ));
        }
        let lowered = new_password.to_lowercase();
        if lowered == username.to_lowercase() || lowered.contains("admin") && lowered.len() < 14 {
            return Err(CredentialError::Weak("That password is too easy to guess."));
        }
        let record = Record {
            username,
            password_hash: hash(new_password)?,
            must_change: false,
        };
        if let Some(target) = &self.path {
            let text =
                serde_json::to_string_pretty(&record).map_err(|_| CredentialError::Storage)?;
            write_private(target, &text).map_err(|_| CredentialError::Storage)?;
        }
        inner.record = record;
        inner.failures = 0;
        Ok(())
    }

    pub async fn username(&self) -> String {
        self.inner.lock().await.record.username.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn default_login_works_only_from_this_computer_until_changed() {
        let store = CredentialStore::open(None).unwrap();
        assert!(store.must_change().await);
        assert_eq!(
            store.verify("admin", "admin", false).await,
            Err(CredentialError::DefaultFromElsewhere)
        );
        assert_eq!(store.verify("admin", "admin", true).await, Ok(()));
        assert_eq!(
            store.verify("admin", "wrong", true).await,
            Err(CredentialError::Invalid)
        );
    }

    #[tokio::test]
    async fn the_new_password_must_be_strong_and_replaces_the_default() {
        let store = CredentialStore::open(None).unwrap();
        assert!(matches!(
            store.change("admin", None, "short").await,
            Err(CredentialError::Weak(_))
        ));
        assert!(matches!(
            store.change("admin", None, "admin").await,
            Err(CredentialError::Weak(_))
        ));
        assert_eq!(
            store.change("wrong", None, "a-long-new-password").await,
            Err(CredentialError::Invalid)
        );
        store
            .change("admin", Some("chirag"), "a-long-new-password")
            .await
            .unwrap();
        assert!(!store.must_change().await);
        assert_eq!(
            store.verify("admin", "admin", true).await,
            Err(CredentialError::Invalid)
        );
        // A changed password works from anywhere.
        assert_eq!(
            store.verify("chirag", "a-long-new-password", false).await,
            Ok(())
        );
    }

    #[tokio::test]
    async fn repeated_wrong_passwords_lock_sign_in_for_a_while() {
        let store = CredentialStore::open(None).unwrap();
        for _ in 0..MAX_FAILURES {
            let _ = store.verify("admin", "nope", true).await;
        }
        assert_eq!(
            store.verify("admin", "admin", true).await,
            Err(CredentialError::Locked)
        );
    }

    #[tokio::test]
    async fn the_choice_survives_a_restart_and_the_file_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("credentials.json");
        let first = CredentialStore::open(Some(path.clone())).unwrap();
        first
            .change("admin", None, "a-long-new-password")
            .await
            .unwrap();
        let again = CredentialStore::open(Some(path.clone())).unwrap();
        assert!(!again.must_change().await);
        assert_eq!(
            again.verify("admin", "a-long-new-password", false).await,
            Ok(())
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("a-long-new-password"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}
