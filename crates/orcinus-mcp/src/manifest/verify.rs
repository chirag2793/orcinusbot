//! Ed25519 manifest signature, countersignature, downgrade/replay protection,
//! and trust-root management/rotation (`R3` / `FR-008`).

use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use orcinus_core::{ActorId, SubjectId};
use orcinus_store::{NewAudit, OrgScope, TrustRootRecord, audit};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::McpError;
use crate::manifest::schema::{ConnectorManifest, SemVer};

const TRUST_ROOT_AUDIT_SALT: [u8; 32] = *b"orcinus-mcp-trust-root-salt-v1!!";

#[derive(Serialize)]
struct TrustRootAuditPayload<'a> {
    action: &'a str,
    old_root_id: Option<Uuid>,
    new_root_id: Uuid,
}

mod sig_bytes_serde {
    use serde::{Deserializer, Serializer, de};

    pub fn serialize<S>(bytes: &[u8; 64], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&hex::encode(bytes))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<[u8; 64], D::Error>
    where
        D: Deserializer<'de>,
    {
        struct HexOrBytes;
        impl<'de> de::Visitor<'de> for HexOrBytes {
            type Value = [u8; 64];

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("64-byte ed25519 signature as 128-char hex string or byte sequence")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                let decoded = hex::decode(v).map_err(de::Error::custom)?;
                decoded
                    .try_into()
                    .map_err(|_| de::Error::custom("signature must be 64 bytes"))
            }

            fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                v.try_into()
                    .map_err(|_| de::Error::custom("signature must be 64 bytes"))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: de::SeqAccess<'de>,
            {
                let mut out = [0u8; 64];
                for (idx, slot) in out.iter_mut().enumerate() {
                    *slot = seq
                        .next_element()?
                        .ok_or_else(|| de::Error::invalid_length(idx, &self))?;
                }
                if seq.next_element::<u8>()?.is_some() {
                    return Err(de::Error::custom("signature exceeds 64 bytes"));
                }
                Ok(out)
            }
        }
        deserializer.deserialize_any(HexOrBytes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignatureRole {
    Publisher,
    Countersigner,
}

impl SignatureRole {
    const fn domain_tag(self) -> &'static [u8] {
        match self {
            Self::Publisher => b"orcinus-manifest-publisher-sig-v1",
            Self::Countersigner => b"orcinus-manifest-countersigner-sig-v1",
        }
    }
}

/// Detached Ed25519 signature or countersignature over a canonical manifest digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSignature {
    pub key_id: Uuid,
    pub signer: String,
    #[serde(with = "sig_bytes_serde")]
    pub signature: [u8; 64],
    pub signed_at: DateTime<Utc>,
    pub seq_or_version: u64,
}

/// Bundle carrying canonical manifest TOML, its SHA-256 digest, and optional signatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedManifestEnvelope {
    pub manifest_toml: String,
    pub digest: [u8; 32],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<ManifestSignature>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countersignature: Option<ManifestSignature>,
}

/// Outcome of verifying a manifest and its signature envelope against trust roots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerificationOutcome {
    Verified {
        digest: [u8; 32],
        publisher_key_id: Uuid,
        countersigner_key_id: Uuid,
        seq_or_version: u64,
    },
    Unverified {
        digest: [u8; 32],
    },
}

#[must_use]
fn build_signing_payload(
    digest: &[u8; 32],
    connector_id: &str,
    version: &str,
    role: SignatureRole,
    seq_or_version: u64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(role.domain_tag());
    out.extend_from_slice(digest);
    out.extend_from_slice(&(connector_id.len() as u32).to_be_bytes());
    out.extend_from_slice(connector_id.as_bytes());
    out.extend_from_slice(&(version.len() as u32).to_be_bytes());
    out.extend_from_slice(version.as_bytes());
    out.extend_from_slice(&seq_or_version.to_be_bytes());
    out
}

/// Signs a validated [`ConnectorManifest`] as the publisher.
pub fn sign_manifest(
    manifest: &ConnectorManifest,
    signing_key: &SigningKey,
    key_id: Uuid,
    signer: impl Into<String>,
    seq_or_version: u64,
    signed_at: DateTime<Utc>,
) -> Result<ManifestSignature, McpError> {
    let digest = manifest.manifest_digest()?;
    let payload = build_signing_payload(
        &digest,
        &manifest.connector.id,
        &manifest.connector.version,
        SignatureRole::Publisher,
        seq_or_version,
    );
    let sig: Signature = signing_key.sign(&payload);
    Ok(ManifestSignature {
        key_id,
        signer: signer.into(),
        signature: sig.to_bytes(),
        signed_at: audit::normalize_timestamp(signed_at),
        seq_or_version,
    })
}

/// Countersigns a publisher-signed [`ConnectorManifest`] after marketplace review.
pub fn countersign_manifest(
    manifest: &ConnectorManifest,
    publisher_sig: &ManifestSignature,
    countersigning_key: &SigningKey,
    key_id: Uuid,
    signer: impl Into<String>,
    seq_or_version: u64,
    signed_at: DateTime<Utc>,
) -> Result<ManifestSignature, McpError> {
    if seq_or_version < publisher_sig.seq_or_version {
        return Err(McpError::DowngradeOrReplay(
            "countersignature seq_or_version precedes publisher signature".into(),
        ));
    }
    let digest = manifest.manifest_digest()?;
    let mut payload = build_signing_payload(
        &digest,
        &manifest.connector.id,
        &manifest.connector.version,
        SignatureRole::Countersigner,
        seq_or_version,
    );
    payload.extend_from_slice(&publisher_sig.signature);
    let sig: Signature = countersigning_key.sign(&payload);
    Ok(ManifestSignature {
        key_id,
        signer: signer.into(),
        signature: sig.to_bytes(),
        signed_at: audit::normalize_timestamp(signed_at),
        seq_or_version,
    })
}

fn find_active_verifying_key(
    key_id: Uuid,
    trust_roots: &[TrustRootRecord],
    now: DateTime<Utc>,
) -> Result<VerifyingKey, McpError> {
    let root = trust_roots
        .iter()
        .find(|r| r.id == key_id)
        .ok_or_else(|| {
            McpError::SignatureVerification(format!("unknown trust root key_id {key_id}"))
        })?;
    if root.valid_from > now {
        return Err(McpError::SignatureVerification(format!(
            "trust root {key_id} is not yet valid"
        )));
    }
    if root.revoked_at.is_some_and(|rev| rev <= now) {
        return Err(McpError::SignatureVerification(format!(
            "trust root {key_id} has been revoked"
        )));
    }
    let pk_bytes: [u8; 32] = root.public_key.as_slice().try_into().map_err(|_| {
        McpError::SignatureVerification(format!("trust root {key_id} has invalid key length"))
    })?;
    VerifyingKey::from_bytes(&pk_bytes).map_err(|e| {
        McpError::SignatureVerification(format!("invalid ed25519 trust root {key_id}: {e}"))
    })
}

/// Verifies publisher signature and marketplace countersignature against `trust_roots`.
///
/// - Unsigned manifests (`sig == None && countersig == None`) return [`VerificationOutcome::Unverified`].
/// - Partial signatures (signature without countersignature or vice versa), tampered digests,
///   unknown/revoked/not-yet-valid trust roots, or cryptographic mismatches return `Err`.
pub fn verify_manifest_signatures(
    manifest: &ConnectorManifest,
    sig: Option<&ManifestSignature>,
    countersig: Option<&ManifestSignature>,
    trust_roots: &[TrustRootRecord],
    now: DateTime<Utc>,
) -> Result<VerificationOutcome, McpError> {
    let digest = manifest.manifest_digest()?;

    match (sig, countersig) {
        (None, None) => Ok(VerificationOutcome::Unverified { digest }),
        (None, Some(_)) => Err(McpError::SignatureVerification(
            "countersignature present without publisher signature".into(),
        )),
        (Some(_), None) => Err(McpError::SignatureVerification(
            "missing required marketplace countersignature".into(),
        )),
        (Some(pub_sig), Some(ctr_sig)) => {
            let pub_vk = find_active_verifying_key(pub_sig.key_id, trust_roots, now)?;
            let pub_payload = build_signing_payload(
                &digest,
                &manifest.connector.id,
                &manifest.connector.version,
                SignatureRole::Publisher,
                pub_sig.seq_or_version,
            );
            let pub_ed_sig = Signature::from_bytes(&pub_sig.signature);
            pub_vk
                .verify_strict(&pub_payload, &pub_ed_sig)
                .map_err(|_| {
                    McpError::SignatureVerification("publisher ed25519 signature invalid".into())
                })?;

            let ctr_vk = find_active_verifying_key(ctr_sig.key_id, trust_roots, now)?;
            let mut ctr_payload = build_signing_payload(
                &digest,
                &manifest.connector.id,
                &manifest.connector.version,
                SignatureRole::Countersigner,
                ctr_sig.seq_or_version,
            );
            ctr_payload.extend_from_slice(&pub_sig.signature);
            let ctr_ed_sig = Signature::from_bytes(&ctr_sig.signature);
            ctr_vk
                .verify_strict(&ctr_payload, &ctr_ed_sig)
                .map_err(|_| {
                    McpError::SignatureVerification(
                        "countersignature ed25519 signature invalid".into(),
                    )
                })?;

            if ctr_sig.seq_or_version < pub_sig.seq_or_version {
                return Err(McpError::DowngradeOrReplay(
                    "countersignature sequence precedes publisher signature".into(),
                ));
            }

            Ok(VerificationOutcome::Verified {
                digest,
                publisher_key_id: pub_sig.key_id,
                countersigner_key_id: ctr_sig.key_id,
                seq_or_version: pub_sig.seq_or_version,
            })
        }
    }
}

/// Checks that a candidate manifest update is neither a SemVer downgrade nor a sequence replay
/// against an already-installed version/sequence.
pub fn check_no_downgrade_or_replay(
    installed_version: &str,
    installed_seq: Option<u64>,
    candidate_version: &str,
    candidate_seq: Option<u64>,
) -> Result<(), McpError> {
    let old_ver = SemVer::parse(installed_version)?;
    let new_ver = SemVer::parse(candidate_version)?;
    if new_ver < old_ver {
        return Err(McpError::DowngradeOrReplay(format!(
            "candidate version {candidate_version} is older than installed {installed_version}"
        )));
    }
    if let (Some(prev_s), Some(cand_s)) = (installed_seq, candidate_seq) {
        if cand_s < prev_s {
            return Err(McpError::DowngradeOrReplay(format!(
                "candidate seq {cand_s} is lower than installed seq {prev_s}"
            )));
        }
        if new_ver == old_ver && cand_s == prev_s {
            return Err(McpError::DowngradeOrReplay(format!(
                "replay of already-installed version {candidate_version} seq {cand_s}"
            )));
        }
    }
    Ok(())
}

/// Verifies manifest signatures and checks against an installed version/sequence to reject
/// downgrades and replays.
pub fn verify_manifest_against_installed(
    manifest: &ConnectorManifest,
    sig: Option<&ManifestSignature>,
    countersig: Option<&ManifestSignature>,
    trust_roots: &[TrustRootRecord],
    installed_version: &str,
    installed_seq: Option<u64>,
    now: DateTime<Utc>,
) -> Result<VerificationOutcome, McpError> {
    let outcome = verify_manifest_signatures(manifest, sig, countersig, trust_roots, now)?;
    let cand_seq = sig.map(|s| s.seq_or_version);
    check_no_downgrade_or_replay(
        installed_version,
        installed_seq,
        &manifest.connector.version,
        cand_seq,
    )?;
    Ok(outcome)
}

/// Manages trust-root registration and rotation with zero-PII audit logging.
pub struct TrustRootManager;

impl TrustRootManager {
    /// Registers a new active Ed25519 trust root in the catalog and records an audit event.
    pub async fn register_trust_root(
        scope: &dyn OrgScope,
        id: Uuid,
        name: impl Into<String>,
        public_key: [u8; 32],
        valid_from: DateTime<Utc>,
        actor: SubjectId,
        now: DateTime<Utc>,
    ) -> Result<TrustRootRecord, McpError> {
        // Validate curve point before persisting.
        VerifyingKey::from_bytes(&public_key)
            .map_err(|e| McpError::SignatureVerification(format!("invalid public key: {e}")))?;

        let norm_valid = audit::normalize_timestamp(valid_from);
        let norm_now = audit::normalize_timestamp(now);
        let record = TrustRootRecord {
            id,
            name: name.into(),
            public_key: public_key.to_vec(),
            valid_from: norm_valid,
            revoked_at: None,
        };
        scope
            .connectors_catalog()
            .upsert_trust_root(record.clone())
            .await?;

        let hmac = audit::compute_payload_hmac(
            &TRUST_ROOT_AUDIT_SALT,
            &TrustRootAuditPayload {
                action: "connector.trust_root.register",
                old_root_id: None,
                new_root_id: id,
            },
        )?;
        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::from_uuid(actor.as_uuid()),
                action_class: "connector.trust_root.register".into(),
                payload_hmac: hmac,
                created_at: Some(norm_now),
            })
            .await?;

        Ok(record)
    }

    /// Rotates a trust root by revoking `old_root_id` and registering a new root,
    /// preserving a zero-PII audit trail.
    pub async fn rotate_trust_root(
        scope: &dyn OrgScope,
        old_root_id: Uuid,
        new_root_id: Uuid,
        new_name: impl Into<String>,
        new_public_key: [u8; 32],
        actor: SubjectId,
        now: DateTime<Utc>,
    ) -> Result<TrustRootRecord, McpError> {
        VerifyingKey::from_bytes(&new_public_key).map_err(|e| {
            McpError::SignatureVerification(format!("invalid new public key: {e}"))
        })?;

        let norm_now = audit::normalize_timestamp(now);
        let revoked = scope
            .connectors_catalog()
            .revoke_trust_root(old_root_id, norm_now)
            .await?;
        if !revoked {
            return Err(McpError::SignatureVerification(format!(
                "trust root {old_root_id} not found or already revoked"
            )));
        }

        let new_record = TrustRootRecord {
            id: new_root_id,
            name: new_name.into(),
            public_key: new_public_key.to_vec(),
            valid_from: norm_now,
            revoked_at: None,
        };
        scope
            .connectors_catalog()
            .upsert_trust_root(new_record.clone())
            .await?;

        let hmac = audit::compute_payload_hmac(
            &TRUST_ROOT_AUDIT_SALT,
            &TrustRootAuditPayload {
                action: "connector.trust_root.rotate",
                old_root_id: Some(old_root_id),
                new_root_id,
            },
        )?;
        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::from_uuid(actor.as_uuid()),
                action_class: "connector.trust_root.rotate".into(),
                payload_hmac: hmac,
                created_at: Some(norm_now),
            })
            .await?;

        Ok(new_record)
    }
}
