//! Envelope-encrypted credential vault, DEK hierarchy, origin-bound secret fill, and GDPR erasure.

pub mod backend;
pub mod dek;
pub mod envelope;
pub mod error;

pub use backend::{
    AwsKmsBackend, AwsKmsConfig, LocalKeySource, LocalKeychainBackend, SecretsBackend,
};
pub use dek::{DekEnvelope, DekScope, DekState, generate_dek};
pub use envelope::{Envelope, PlaintextDek, SecretBytes, open_with_dek, seal_with_dek};
pub use error::VaultError;
