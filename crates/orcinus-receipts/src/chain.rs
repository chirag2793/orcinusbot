use chrono::{DateTime, Utc};
use orcinus_core::OrgId;
use orcinus_store::audit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::ReceiptError;

pub const GENESIS_RECEIPT_HASH: [u8; 32] = [0u8; 32];

/// Single hash-chained execution entry (`R8`). Contains cryptographic digests only (zero PII).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptEntry {
    #[serde(with = "hex_bytes32")]
    pub step_hash: [u8; 32],
    #[serde(with = "hex_bytes32")]
    pub policy_decision_hash: [u8; 32],
    #[serde(default, with = "opt_hex_bytes32")]
    pub approval_hash: Option<[u8; 32]>,
}

/// Zero-PII run metadata covered by `final_hash`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptRunMetadata {
    pub org_id: OrgId,
    pub run_id: Uuid,
    pub routine_id: Option<Uuid>,
    pub bot_id: Uuid,
    pub step_count: usize,
    pub created_at: DateTime<Utc>,
}

pub(crate) fn canonical_cbor<T: Serialize>(value: &T) -> Result<Vec<u8>, ReceiptError> {
    let mut out = Vec::new();
    ciborium::ser::into_writer(value, &mut out)
        .map_err(|e| ReceiptError::Serialization(e.to_string()))?;
    Ok(out)
}

/// Computes `h_i = SHA256("orcinus-receipt-v1" || h_{i-1} || canonical_cbor(entry_i))` across all entries.
pub fn compute_entries_chain_hash(entries: &[ReceiptEntry]) -> Result<[u8; 32], ReceiptError> {
    let mut acc = GENESIS_RECEIPT_HASH;
    for (idx, entry) in entries.iter().enumerate() {
        let entry_bytes = canonical_cbor(entry)?;
        let mut h = Sha256::new();
        h.update(b"orcinus-receipt-entry-v1");
        h.update(acc);
        h.update((idx as u64).to_be_bytes());
        h.update((entry_bytes.len() as u32).to_be_bytes());
        h.update(&entry_bytes);
        acc = h.finalize().into();
    }
    Ok(acc)
}

/// Computes `final_hash = SHA256("orcinus-receipt-final-v1" || entries_hash || canonical_cbor(metadata))`.
pub fn compute_final_hash(
    entries_hash: &[u8; 32],
    metadata: &ReceiptRunMetadata,
) -> Result<[u8; 32], ReceiptError> {
    let mut norm_meta = metadata.clone();
    norm_meta.created_at = audit::normalize_timestamp(norm_meta.created_at);
    let meta_bytes = canonical_cbor(&norm_meta)?;
    let mut h = Sha256::new();
    h.update(b"orcinus-receipt-final-v1");
    h.update(entries_hash);
    h.update((meta_bytes.len() as u32).to_be_bytes());
    h.update(&meta_bytes);
    Ok(h.finalize().into())
}

pub mod hex_bytes32 {
    use serde::{Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(val: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(val))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let s: String = de::Deserialize::deserialize(d)?;
        let bytes = hex::decode(s.trim()).map_err(de::Error::custom)?;
        bytes
            .try_into()
            .map_err(|_| de::Error::custom("expected 32-byte hex string"))
    }
}

pub mod opt_hex_bytes32 {
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(val: &Option<[u8; 32]>, s: S) -> Result<S::Ok, S::Error> {
        match val {
            Some(v) => s.serialize_some(&hex::encode(v)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[u8; 32]>, D::Error> {
        let opt: Option<String> = Option::deserialize(d)?;
        opt.map(|s| {
            let bytes = hex::decode(s.trim()).map_err(de::Error::custom)?;
            bytes
                .try_into()
                .map_err(|_| de::Error::custom("expected 32-byte hex string"))
        })
        .transpose()
    }
}
