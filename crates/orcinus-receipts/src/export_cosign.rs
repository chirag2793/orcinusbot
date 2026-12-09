use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::error::ReceiptError;
use crate::sign::{SignedReceipt, verify_signed_receipt};

pub const COSIGN_BUNDLE_MEDIA_TYPE: &str = "application/vnd.dev.sigstore.bundle+json;version=0.1";
pub const ORCINUS_RECEIPT_INTOTO_TYPE: &str = "application/vnd.orcinus.receipt+json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CosignBundle {
    pub media_type: String,
    pub verification_material: CosignVerificationMaterial,
    pub dsse_envelope: CosignDsseEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CosignVerificationMaterial {
    pub public_key_hint: String,
    pub public_key_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CosignDsseEnvelope {
    pub payload_type: String,
    pub payload_b64: String,
    pub signatures: Vec<CosignSignatureEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CosignSignatureEntry {
    pub keyid: String,
    pub sig_b64: String,
}

/// Exports a `SignedReceipt` as a cosign/Sigstore-compatible bundle (`R8`).
pub fn export_cosign_bundle(
    receipt: &SignedReceipt,
    pubkey_bytes: &[u8; 32],
) -> Result<CosignBundle, ReceiptError> {
    verify_signed_receipt(receipt, pubkey_bytes)?;
    let payload_bytes =
        serde_json::to_vec(receipt).map_err(|e| ReceiptError::Serialization(e.to_string()))?;
    Ok(CosignBundle {
        media_type: COSIGN_BUNDLE_MEDIA_TYPE.to_string(),
        verification_material: CosignVerificationMaterial {
            public_key_hint: receipt.key_id.clone(),
            public_key_hex: hex::encode(pubkey_bytes),
        },
        dsse_envelope: CosignDsseEnvelope {
            payload_type: ORCINUS_RECEIPT_INTOTO_TYPE.to_string(),
            payload_b64: STANDARD.encode(payload_bytes),
            signatures: vec![CosignSignatureEntry {
                keyid: receipt.key_id.clone(),
                sig_b64: receipt.signature_b64.clone(),
            }],
        },
    })
}

/// Offline verification of an exported cosign bundle against a trusted Ed25519 public key.
pub fn verify_cosign_bundle(
    bundle: &CosignBundle,
    pubkey_bytes: &[u8; 32],
) -> Result<SignedReceipt, ReceiptError> {
    if bundle.media_type != COSIGN_BUNDLE_MEDIA_TYPE {
        return Err(ReceiptError::VerificationFailed(format!(
            "unexpected mediaType {}",
            bundle.media_type
        )));
    }
    let payload = STANDARD
        .decode(bundle.dsse_envelope.payload_b64.trim())
        .map_err(|e| ReceiptError::VerificationFailed(format!("invalid payload_b64: {e}")))?;
    let receipt: SignedReceipt = serde_json::from_slice(&payload)
        .map_err(|e| ReceiptError::VerificationFailed(format!("invalid receipt payload: {e}")))?;
    verify_signed_receipt(&receipt, pubkey_bytes)?;
    let sig_match = bundle
        .dsse_envelope
        .signatures
        .iter()
        .any(|s| s.keyid == receipt.key_id && s.sig_b64 == receipt.signature_b64);
    if !sig_match {
        return Err(ReceiptError::VerificationFailed(
            "bundle signature entry does not match receipt".into(),
        ));
    }
    Ok(receipt)
}
