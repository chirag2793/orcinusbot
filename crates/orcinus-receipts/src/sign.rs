use std::collections::BTreeMap;
use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use orcinus_store::{OrgScope, ReceiptRecord, audit};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::chain::{
    ReceiptEntry, ReceiptRunMetadata, canonical_cbor, compute_entries_chain_hash,
    compute_final_hash, hex_bytes32,
};
use crate::error::ReceiptError;

pub trait ReceiptSignerBackend: Send + Sync {
    fn active_key_id(&self) -> &str;
    fn sign_digest(&self, key_id: &str, msg: &[u8]) -> Result<Vec<u8>, ReceiptError>;
    fn verifying_key_bytes(&self, key_id: &str) -> Result<[u8; 32], ReceiptError>;
}

/// Keyring supporting KMS/keychain-backed Ed25519 keys and non-destructive key rotation.
pub struct InMemoryReceiptKeyring {
    active_key_id: String,
    keys: BTreeMap<String, Zeroizing<[u8; 32]>>,
}

impl fmt::Debug for InMemoryReceiptKeyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InMemoryReceiptKeyring")
            .field("active_key_id", &self.active_key_id)
            .field("key_count", &self.keys.len())
            .finish()
    }
}

impl InMemoryReceiptKeyring {
    #[must_use]
    pub fn from_secret_seed(key_id: impl Into<String>, seed: [u8; 32]) -> Self {
        let kid = key_id.into();
        let mut keys = BTreeMap::new();
        keys.insert(kid.clone(), Zeroizing::new(seed));
        Self {
            active_key_id: kid,
            keys,
        }
    }

    #[must_use]
    pub fn generate(key_id: impl Into<String>) -> Self {
        let mut seed = Zeroizing::new([0u8; 32]);
        let id = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        seed[..16].copy_from_slice(id.as_bytes());
        seed[16..].copy_from_slice(id2.as_bytes());
        let sk = SigningKey::from_bytes(&seed);
        Self::from_secret_seed(key_id, sk.to_bytes())
    }

    pub fn rotate_seed(&mut self, new_key_id: impl Into<String>, new_seed: [u8; 32]) {
        let kid = new_key_id.into();
        self.keys.insert(kid.clone(), Zeroizing::new(new_seed));
        self.active_key_id = kid;
    }

    pub fn rotate_generate(&mut self, new_key_id: impl Into<String>) {
        let mut seed = Zeroizing::new([0u8; 32]);
        let id = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        seed[..16].copy_from_slice(id.as_bytes());
        seed[16..].copy_from_slice(id2.as_bytes());
        self.rotate_seed(new_key_id, *seed);
    }

    #[must_use]
    pub fn verifying_key_bytes(&self, key_id: &str) -> Option<[u8; 32]> {
        self.keys
            .get(key_id)
            .map(|seed| SigningKey::from_bytes(seed).verifying_key().to_bytes())
    }
}

impl ReceiptSignerBackend for InMemoryReceiptKeyring {
    fn active_key_id(&self) -> &str {
        &self.active_key_id
    }

    fn sign_digest(&self, key_id: &str, msg: &[u8]) -> Result<Vec<u8>, ReceiptError> {
        let seed = self
            .keys
            .get(key_id)
            .ok_or_else(|| ReceiptError::UnknownKey(key_id.to_string()))?;
        let sk = SigningKey::from_bytes(seed);
        let sig: Signature = sk.sign(msg);
        Ok(sig.to_bytes().to_vec())
    }

    fn verifying_key_bytes(&self, key_id: &str) -> Result<[u8; 32], ReceiptError> {
        self.verifying_key_bytes(key_id)
            .ok_or_else(|| ReceiptError::UnknownKey(key_id.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedReceipt {
    pub version: u32,
    pub id: Uuid,
    #[serde(with = "hex_bytes32")]
    pub entries_hash: [u8; 32],
    #[serde(with = "hex_bytes32")]
    pub final_hash: [u8; 32],
    pub key_id: String,
    pub algo: String,
    pub signature_b64: String,
    pub metadata: ReceiptRunMetadata,
    pub entries: Vec<ReceiptEntry>,
    pub created_at: DateTime<Utc>,
}

/// Canonical payload signed by Ed25519: binds `id`, `final_hash`, `key_id`, and `created_at`.
#[derive(Serialize)]
struct SignedEnvelope<'a> {
    domain: &'static str,
    receipt_id: Uuid,
    final_hash: &'a [u8; 32],
    key_id: &'a str,
    created_at_rfc3339: String,
}

pub fn canonical_signing_message(
    receipt_id: Uuid,
    final_hash: &[u8; 32],
    key_id: &str,
    created_at: DateTime<Utc>,
) -> Result<Vec<u8>, ReceiptError> {
    canonical_cbor(&SignedEnvelope {
        domain: "orcinus-receipt-sig-v1",
        receipt_id,
        final_hash,
        key_id,
        created_at_rfc3339: audit::format_timestamp_rfc3339(created_at),
    })
}

pub struct ReceiptBuilder;

impl ReceiptBuilder {
    pub fn build_and_sign(
        signer: &dyn ReceiptSignerBackend,
        mut metadata: ReceiptRunMetadata,
        entries: Vec<ReceiptEntry>,
    ) -> Result<SignedReceipt, ReceiptError> {
        metadata.step_count = entries.len();
        metadata.created_at = audit::normalize_timestamp(metadata.created_at);
        let entries_hash = compute_entries_chain_hash(&entries)?;
        let final_hash = compute_final_hash(&entries_hash, &metadata)?;
        let key_id = signer.active_key_id().to_string();
        let created_at = metadata.created_at;
        let id = Uuid::new_v4();
        let msg = canonical_signing_message(id, &final_hash, &key_id, created_at)?;
        let sig_bytes = signer.sign_digest(&key_id, &msg)?;
        Ok(SignedReceipt {
            version: 1,
            id,
            entries_hash,
            final_hash,
            key_id,
            algo: "ed25519".into(),
            signature_b64: STANDARD.encode(&sig_bytes),
            metadata,
            entries,
            created_at,
        })
    }
}

/// Verifies hash chain, metadata binding, and Ed25519 signature completely offline (`SC-002`).
pub fn verify_signed_receipt(
    receipt: &SignedReceipt,
    pubkey_bytes: &[u8; 32],
) -> Result<(), ReceiptError> {
    if receipt.version != 1 {
        return Err(ReceiptError::VerificationFailed(format!(
            "unsupported receipt version {}",
            receipt.version
        )));
    }
    if receipt.algo != "ed25519" {
        return Err(ReceiptError::VerificationFailed(format!(
            "unsupported algo {}",
            receipt.algo
        )));
    }
    if receipt.metadata.step_count != receipt.entries.len() {
        return Err(ReceiptError::VerificationFailed(
            "metadata step_count mismatch".into(),
        ));
    }

    let recomputed_entries = compute_entries_chain_hash(&receipt.entries)?;
    if recomputed_entries != receipt.entries_hash {
        return Err(ReceiptError::VerificationFailed(
            "entries_hash chain mismatch".into(),
        ));
    }

    let recomputed_final = compute_final_hash(&recomputed_entries, &receipt.metadata)?;
    if recomputed_final != receipt.final_hash {
        return Err(ReceiptError::VerificationFailed(
            "final_hash metadata mismatch".into(),
        ));
    }

    let sig_raw = STANDARD
        .decode(receipt.signature_b64.trim())
        .map_err(|e| ReceiptError::VerificationFailed(format!("invalid base64 sig: {e}")))?;
    let sig = Signature::from_slice(&sig_raw)
        .map_err(|e| ReceiptError::VerificationFailed(format!("invalid ed25519 sig len: {e}")))?;
    let vk = VerifyingKey::from_bytes(pubkey_bytes)
        .map_err(|e| ReceiptError::VerificationFailed(format!("invalid ed25519 pubkey: {e}")))?;
    let msg = canonical_signing_message(
        receipt.id,
        &recomputed_final,
        &receipt.key_id,
        receipt.created_at,
    )?;
    vk.verify_strict(&msg, &sig)
        .map_err(|e| ReceiptError::VerificationFailed(format!("signature invalid: {e}")))?;
    Ok(())
}

/// Persists a signed zero-PII receipt into the immutable `receipts` store table.
pub async fn persist_receipt(
    scope: &dyn OrgScope,
    receipt: &SignedReceipt,
) -> Result<ReceiptRecord, ReceiptError> {
    let sig_bytes = STANDARD
        .decode(receipt.signature_b64.trim())
        .map_err(|e| ReceiptError::Serialization(e.to_string()))?;
    let body =
        serde_json::to_value(receipt).map_err(|e| ReceiptError::Serialization(e.to_string()))?;
    let rec = ReceiptRecord {
        id: receipt.id,
        org_id: receipt.metadata.org_id,
        run_id: receipt.metadata.run_id,
        entries_hash: receipt.entries_hash,
        final_hash: receipt.final_hash,
        signature: sig_bytes,
        key_id: receipt.key_id.clone(),
        algo: receipt.algo.clone(),
        body,
        created_at: receipt.created_at,
    };
    scope.receipts().insert(rec.clone()).await?;
    Ok(rec)
}
