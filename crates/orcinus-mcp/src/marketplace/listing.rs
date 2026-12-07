//! Marketplace catalog listing publication and lookup (`FR-008`).

use chrono::{DateTime, Utc};
use orcinus_store::{
    ConnectorListingRecord, ConnectorReviewStatus, ConnectorVisibility, OrgScope, TrustRootRecord,
    audit,
};
use uuid::Uuid;

use crate::error::McpError;
use crate::manifest::{
    ConnectorManifest, ManifestSignature, SignedManifestEnvelope, VerificationOutcome,
    verify_manifest_signatures,
};

/// Publishes a validated connector listing into the catalog after verifying its digest
/// and optional signature + countersignature envelope against `trust_roots`.
pub async fn publish_listing(
    scope: &dyn OrgScope,
    manifest: &ConnectorManifest,
    envelope: &SignedManifestEnvelope,
    visibility: ConnectorVisibility,
    trust_roots: &[TrustRootRecord],
    now: DateTime<Utc>,
) -> Result<ConnectorListingRecord, McpError> {
    let digest = manifest.manifest_digest()?;
    if envelope.digest != digest {
        return Err(McpError::DigestMismatch);
    }

    let outcome = verify_manifest_signatures(
        manifest,
        envelope.signature.as_ref(),
        envelope.countersignature.as_ref(),
        trust_roots,
        now,
    )?;

    let review_status = match outcome {
        VerificationOutcome::Verified { .. } => ConnectorReviewStatus::Verified,
        VerificationOutcome::Unverified { .. } => ConnectorReviewStatus::Unreviewed,
    };

    let manifest_json = serde_json::to_value(manifest)
        .map_err(|e| McpError::InvalidManifest(format!("manifest json encode failed: {e}")))?;

    let sig_bytes = envelope
        .signature
        .as_ref()
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|e| McpError::SignatureVerification(format!("encode signature failed: {e}")))?;

    let ctr_bytes = envelope
        .countersignature
        .as_ref()
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|e| {
            McpError::SignatureVerification(format!("encode countersignature failed: {e}"))
        })?;

    let record = ConnectorListingRecord {
        id: Uuid::new_v4(),
        connector_id: manifest.connector.id.clone(),
        version: manifest.connector.version.clone(),
        manifest_digest: digest,
        manifest: manifest_json,
        publisher: manifest.connector.publisher.clone(),
        signature: sig_bytes,
        countersignature: ctr_bytes,
        review_status,
        visibility,
        created_at: audit::normalize_timestamp(now),
    };

    scope
        .connectors_catalog()
        .upsert_listing(record.clone())
        .await?;

    Ok(record)
}

/// Decodes an optional JSON-serialized [`ManifestSignature`] stored on a listing record.
pub fn decode_listing_signature(
    raw: Option<&[u8]>,
) -> Result<Option<ManifestSignature>, McpError> {
    raw.map(|bytes| {
        serde_json::from_slice::<ManifestSignature>(bytes).map_err(|e| {
            McpError::SignatureVerification(format!("corrupt stored manifest signature: {e}"))
        })
    })
    .transpose()
}

/// Lists catalog entries optionally filtered by `connector_id`.
pub async fn list_catalog(
    scope: &dyn OrgScope,
    connector_id: Option<&str>,
) -> Result<Vec<ConnectorListingRecord>, McpError> {
    Ok(scope
        .connectors_catalog()
        .list_listings(connector_id)
        .await?)
}
