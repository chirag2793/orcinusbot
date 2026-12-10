//! Connector manifest parsing, canonical digest, signature verification, and trust-root rotation.

pub mod schema;
pub mod verify;

pub use schema::{
    AuthKind, ConnectorManifest, ConnectorMetadata, ManifestAuth, ManifestEgress,
    ManifestPermissions, ManifestTool, ManifestTransport, SemVer, TransportKind,
};
pub use verify::{
    ManifestSignature, SignedManifestEnvelope, TrustRootManager, VerificationOutcome,
    check_no_downgrade_or_replay, countersign_manifest, sign_manifest,
    verify_manifest_against_installed, verify_manifest_signatures,
};
