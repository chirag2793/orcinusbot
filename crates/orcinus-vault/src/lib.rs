//! Envelope-encrypted credential vault, DEK hierarchy, origin-bound secret fill, and GDPR erasure.

pub mod backend;
pub mod dek;
pub mod envelope;
pub mod erasure;
pub mod error;
pub mod fill;
pub mod grants;
pub mod tombstone;

pub use backend::{
    AwsKmsBackend, AwsKmsConfig, LocalKeySource, LocalKeychainBackend, SecretsBackend,
};
pub use dek::{DekEnvelope, DekScope, DekState, generate_dek};
pub use envelope::{Envelope, PlaintextDek, SecretBytes, open_with_dek, seal_with_dek};
pub use erasure::{ErasureFailurePoint, ErasureReceipt, ErasureService};
pub use error::VaultError;
pub use fill::FillRelease;
pub use grants::VaultService;
pub use orcinus_core::origin;
pub use tombstone::{
    FileTombstoneStore, InMemoryTombstoneStore, S3TombstoneConfig, S3TombstoneStore,
    TombstoneRecord, TombstoneReplayer, TombstoneStore,
};
