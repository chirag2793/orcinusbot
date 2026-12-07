use std::fmt;

use chrono::{DateTime, Utc};
use orcinus_core::SubjectId;
use orcinus_store::{ApprovalRecord, audit};
use ring::rand::SystemRandom;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::ApprovalsError;

/// Computes the canonical 32-byte SHA-256 request hash binding an approval decision
/// to the exact `(run_id, step_no, tool_name, args_canonical, origin, tainted)` tuple.
#[must_use]
pub fn compute_request_hash(
    run_id: Uuid,
    step_no: i32,
    tool_name: &str,
    args_canonical: &[u8],
    origin: Option<&str>,
    tainted: bool,
) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"orcinus-approval-req-v1");
    h.update(run_id.as_bytes());
    h.update(step_no.to_be_bytes());
    h.update((tool_name.len() as u32).to_be_bytes());
    h.update(tool_name.as_bytes());
    h.update((args_canonical.len() as u32).to_be_bytes());
    h.update(args_canonical);
    match origin {
        Some(o) => {
            h.update([1u8]);
            h.update((o.len() as u32).to_be_bytes());
            h.update(o.as_bytes());
        }
        None => h.update([0u8]),
    }
    h.update([u8::from(tainted)]);
    h.finalize().into()
}

/// Canonical byte encoding signed by the approver's Ed25519 key.
#[must_use]
pub fn canonical_decision_bytes(
    approval_id: Uuid,
    request_hash: &[u8; 32],
    state: &str,
    decided_by: SubjectId,
    decided_at: DateTime<Utc>,
    decision_scope: &str,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(b"orcinus-approval-dec-v1");
    out.extend_from_slice(approval_id.as_bytes());
    out.extend_from_slice(request_hash);
    out.extend_from_slice(&(state.len() as u32).to_be_bytes());
    out.extend_from_slice(state.as_bytes());
    out.extend_from_slice(decided_by.as_uuid().as_bytes());
    let ts = audit::format_timestamp_rfc3339(decided_at);
    out.extend_from_slice(&(ts.len() as u32).to_be_bytes());
    out.extend_from_slice(ts.as_bytes());
    out.extend_from_slice(&(decision_scope.len() as u32).to_be_bytes());
    out.extend_from_slice(decision_scope.as_bytes());
    out
}

/// Ed25519 approval decision signer (session/owner key).
pub struct ApprovalSigner {
    key_pair: Ed25519KeyPair,
    pkcs8_der: Zeroizing<Vec<u8>>,
}

impl fmt::Debug for ApprovalSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApprovalSigner")
            .field(
                "public_key",
                &hex::encode(self.key_pair.public_key().as_ref()),
            )
            .field("private_key", &"[REDACTED]")
            .finish()
    }
}

impl ApprovalSigner {
    #[must_use]
    pub fn generate() -> Self {
        let rng = SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("system RNG available");
        let pkcs8_der = Zeroizing::new(pkcs8.as_ref().to_vec());
        let key_pair = Ed25519KeyPair::from_pkcs8(&pkcs8_der).expect("valid generated pkcs8");
        Self {
            key_pair,
            pkcs8_der,
        }
    }

    /// Rebuilds the same signing key from a stored or derived 32-byte seed, so decisions
    /// stay verifiable across restarts and between instances.
    pub fn from_seed(seed: &[u8; 32]) -> Result<Self, ApprovalsError> {
        // PKCS#8 v1 wrapper for an Ed25519 private key (RFC 8410).
        const PREFIX: [u8; 16] = [
            0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22,
            0x04, 0x20,
        ];
        let mut der = Zeroizing::new(PREFIX.to_vec());
        der.extend_from_slice(seed);
        let key_pair = Ed25519KeyPair::from_pkcs8_maybe_unchecked(&der)
            .map_err(|e| ApprovalsError::Signature(format!("invalid ed25519 seed: {e}")))?;
        Ok(Self {
            key_pair,
            pkcs8_der: der,
        })
    }

    pub fn from_pkcs8_bytes(pkcs8_der: &[u8]) -> Result<Self, ApprovalsError> {
        let der = Zeroizing::new(pkcs8_der.to_vec());
        let key_pair = Ed25519KeyPair::from_pkcs8(&der)
            .map_err(|e| ApprovalsError::Signature(format!("invalid pkcs8 ed25519 key: {e}")))?;
        Ok(Self {
            key_pair,
            pkcs8_der: der,
        })
    }

    #[must_use]
    pub fn pkcs8_bytes(&self) -> &[u8] {
        &self.pkcs8_der
    }

    #[must_use]
    pub fn verifying_key(&self) -> Vec<u8> {
        self.key_pair.public_key().as_ref().to_vec()
    }

    #[must_use]
    pub fn sign_decision(
        &self,
        approval_id: Uuid,
        request_hash: &[u8; 32],
        state: &str,
        decided_by: SubjectId,
        decided_at: DateTime<Utc>,
        decision_scope: &str,
    ) -> Vec<u8> {
        let msg = canonical_decision_bytes(
            approval_id,
            request_hash,
            state,
            decided_by,
            decided_at,
            decision_scope,
        );
        self.key_pair.sign(&msg).as_ref().to_vec()
    }
}

/// Verifies the Ed25519 `decision_sig` attached to an [`ApprovalRecord`].
pub fn verify_decision_signature(
    verifying_key_bytes: &[u8],
    record: &ApprovalRecord,
) -> Result<(), ApprovalsError> {
    let decided_by = record
        .decided_by
        .ok_or_else(|| ApprovalsError::Signature("missing decided_by".into()))?;
    let decided_at = record
        .decided_at
        .ok_or_else(|| ApprovalsError::Signature("missing decided_at".into()))?;
    let scope = record
        .decision_scope
        .as_deref()
        .ok_or_else(|| ApprovalsError::Signature("missing decision_scope".into()))?;
    let sig = record
        .decision_sig
        .as_deref()
        .ok_or_else(|| ApprovalsError::Signature("missing decision_sig".into()))?;

    let msg = canonical_decision_bytes(
        record.id,
        &record.request_hash,
        &record.state,
        decided_by,
        decided_at,
        scope,
    );
    let pk = UnparsedPublicKey::new(&ED25519, verifying_key_bytes);
    pk.verify(&msg, sig)
        .map_err(|_| ApprovalsError::Signature("ed25519 decision signature invalid".into()))
}
