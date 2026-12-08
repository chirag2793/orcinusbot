use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use orcinus_core::OrgId;
use orcinus_core::policy::{EnterprisePolicyLock, Surface, may_use_surface};
use orcinus_store::{DesktopRepo, PolicyLockStateRecord, StoreError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PolicyLockError {
    #[error("policy lock signature verification failed")]
    InvalidSignature,
    #[error("cached policy lock grace window expired; failing closed")]
    GraceExpired,
    #[error("surface disabled by enterprise policy lock: {0:?}")]
    Locked(Surface),
    #[error("malformed persisted policy lock payload: {0}")]
    Malformed(String),
    #[error("store error: {0}")]
    Store(#[from] StoreError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedPolicyDocument {
    pub org_id: OrgId,
    pub lock: EnterprisePolicyLock,
    pub issued_at: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub key_id: String,
    pub signature: Vec<u8>,
}

fn canonical_policy_bytes(
    org_id: OrgId,
    lock: &EnterprisePolicyLock,
    issued_at: DateTime<Utc>,
    valid_until: DateTime<Utc>,
) -> Vec<u8> {
    let payload = serde_json::json!({
        "v": 1,
        "org_id": org_id.as_uuid(),
        "lock": lock,
        "issued_at": orcinus_store::audit::format_timestamp_rfc3339(issued_at),
        "valid_until": orcinus_store::audit::format_timestamp_rfc3339(valid_until),
    });
    serde_json::to_vec(&payload).expect("canonical JSON serialization is infallible")
}

pub fn sign_policy_document(
    org_id: OrgId,
    lock: EnterprisePolicyLock,
    issued_at: DateTime<Utc>,
    valid_until: DateTime<Utc>,
    key_id: String,
    signing_key: &SigningKey,
) -> SignedPolicyDocument {
    let msg = canonical_policy_bytes(org_id, &lock, issued_at, valid_until);
    let sig = signing_key.sign(&msg);
    SignedPolicyDocument {
        org_id,
        lock,
        issued_at,
        valid_until,
        key_id,
        signature: sig.to_bytes().to_vec(),
    }
}

pub struct PolicyLockClient {
    verifying_key: VerifyingKey,
}

impl PolicyLockClient {
    #[must_use]
    pub const fn new(verifying_key: VerifyingKey) -> Self {
        Self { verifying_key }
    }

    pub fn verify_document(
        &self,
        doc: &SignedPolicyDocument,
        now: DateTime<Utc>,
    ) -> Result<(), PolicyLockError> {
        let sig_bytes: [u8; 64] = doc
            .signature
            .clone()
            .try_into()
            .map_err(|_| PolicyLockError::InvalidSignature)?;
        let sig = Signature::from_bytes(&sig_bytes);
        let msg = canonical_policy_bytes(doc.org_id, &doc.lock, doc.issued_at, doc.valid_until);
        self.verifying_key
            .verify(&msg, &sig)
            .map_err(|_| PolicyLockError::InvalidSignature)?;
        if now > doc.valid_until {
            return Err(PolicyLockError::GraceExpired);
        }
        Ok(())
    }

    pub async fn refresh_and_persist(
        &self,
        repo: &dyn DesktopRepo,
        doc: &SignedPolicyDocument,
        now: DateTime<Utc>,
    ) -> Result<(), PolicyLockError> {
        self.verify_document(doc, now)?;
        repo.upsert_policy_lock(PolicyLockStateRecord {
            org_id: doc.org_id,
            lock: serde_json::to_value(doc.lock)
                .map_err(|e| PolicyLockError::Malformed(e.to_string()))?,
            signature: doc.signature.clone(),
            fetched_at: doc.issued_at,
            valid_until: doc.valid_until,
        })
        .await?;
        Ok(())
    }

    pub async fn check_surface(
        &self,
        repo: &dyn DesktopRepo,
        surface: Surface,
        now: DateTime<Utc>,
    ) -> Result<(), PolicyLockError> {
        let Some(state) = repo.get_policy_lock().await? else {
            return Ok(());
        };
        let lock: EnterprisePolicyLock = serde_json::from_value(state.lock)
            .map_err(|e| PolicyLockError::Malformed(e.to_string()))?;
        let sig_bytes: [u8; 64] = state
            .signature
            .try_into()
            .map_err(|_| PolicyLockError::InvalidSignature)?;
        let sig = Signature::from_bytes(&sig_bytes);
        let msg = canonical_policy_bytes(state.org_id, &lock, state.fetched_at, state.valid_until);
        self.verifying_key
            .verify(&msg, &sig)
            .map_err(|_| PolicyLockError::InvalidSignature)?;

        if now > state.valid_until {
            return Err(PolicyLockError::GraceExpired);
        }

        may_use_surface(&lock, surface, true)
            .map(|_| ())
            .map_err(|_| PolicyLockError::Locked(surface))
    }
}
