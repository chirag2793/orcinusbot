use sha2::{Digest, Sha256};

use crate::bundle::SkillBundle;
use crate::error::SkillError;

pub fn compute_bundle_digest(bundle: &SkillBundle) -> Result<[u8; 32], SkillError> {
    bundle.validate()?;
    let mut encoded = Vec::new();
    ciborium::ser::into_writer(bundle, &mut encoded)
        .map_err(|e| SkillError::InvalidBundle(e.to_string()))?;
    let mut h = Sha256::new();
    h.update(b"orcinus-skill-bundle-v1");
    h.update((encoded.len() as u64).to_be_bytes());
    h.update(&encoded);
    Ok(h.finalize().into())
}

pub fn verify_bundle_digest(bundle: &SkillBundle, expected: &[u8; 32]) -> Result<(), SkillError> {
    let actual = compute_bundle_digest(bundle)?;
    if &actual != expected {
        return Err(SkillError::DigestMismatch);
    }
    Ok(())
}
