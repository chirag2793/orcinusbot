use std::fs;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GuestCatalogError {
    #[error("guest catalog Ed25519 signature invalid")]
    InvalidSignature,
    #[error("guest image {os}/{version}/{format} not found in signed catalog")]
    NotFound {
        os: String,
        version: String,
        format: String,
    },
    #[error("guest image SHA-256 digest mismatch")]
    DigestMismatch,
    #[error("invalid guest catalog field: {0}")]
    InvalidCatalogEntry(String),
    #[error("guest image I/O error: {0}")]
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestCatalogEntry {
    pub os: String,
    pub version: String,
    pub format: String,
    pub sha256: [u8; 32],
    pub url: String,
    pub capabilities: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestCatalog {
    pub version: u32,
    pub images: Vec<GuestCatalogEntry>,
    pub signature: Vec<u8>,
}

fn canonical_catalog_bytes(catalog: &GuestCatalog) -> Vec<u8> {
    let entries: Vec<serde_json::Value> = catalog
        .images
        .iter()
        .map(|img| {
            serde_json::json!({
                "os": img.os,
                "version": img.version,
                "format": img.format,
                "sha256": hex::encode(img.sha256),
                "url": img.url,
                "capabilities": img.capabilities,
            })
        })
        .collect();
    serde_json::to_vec(&serde_json::json!({
        "version": catalog.version,
        "images": entries,
    }))
    .expect("canonical JSON serialization is infallible")
}

#[must_use]
pub fn sign_guest_catalog(mut catalog: GuestCatalog, signing_key: &SigningKey) -> GuestCatalog {
    let msg = canonical_catalog_bytes(&catalog);
    catalog.signature = signing_key.sign(&msg).to_bytes().to_vec();
    catalog
}

fn validate_slug(value: &str, field: &str) -> Result<(), GuestCatalogError> {
    if value.is_empty()
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
        || value.contains("..")
    {
        return Err(GuestCatalogError::InvalidCatalogEntry(format!(
            "unsafe {field}: {value}"
        )));
    }
    Ok(())
}

pub struct GuestImageVerifier {
    verifying_key: VerifyingKey,
    cache_dir: PathBuf,
}

impl GuestImageVerifier {
    #[must_use]
    pub fn new(verifying_key: VerifyingKey, cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            verifying_key,
            cache_dir: cache_dir.into(),
        }
    }

    pub fn verify_catalog(&self, catalog: &GuestCatalog) -> Result<(), GuestCatalogError> {
        let sig_bytes: [u8; 64] = catalog
            .signature
            .clone()
            .try_into()
            .map_err(|_| GuestCatalogError::InvalidSignature)?;
        let sig = Signature::from_bytes(&sig_bytes);
        let msg = canonical_catalog_bytes(catalog);
        self.verifying_key
            .verify(&msg, &sig)
            .map_err(|_| GuestCatalogError::InvalidSignature)
    }

    pub fn install_verified_bytes(
        &self,
        catalog: &GuestCatalog,
        os: &str,
        version: &str,
        format: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, GuestCatalogError> {
        self.verify_catalog(catalog)?;
        validate_slug(os, "os")?;
        validate_slug(version, "version")?;
        validate_slug(format, "format")?;

        let entry = catalog
            .images
            .iter()
            .find(|e| e.os == os && e.version == version && e.format == format)
            .ok_or_else(|| GuestCatalogError::NotFound {
                os: os.to_string(),
                version: version.to_string(),
                format: format.to_string(),
            })?;

        let actual: [u8; 32] = Sha256::digest(bytes).into();
        if actual != entry.sha256 {
            return Err(GuestCatalogError::DigestMismatch);
        }

        fs::create_dir_all(&self.cache_dir).map_err(|e| GuestCatalogError::Io(e.to_string()))?;
        let dest = self.cache_dir.join(format!("{os}-{version}-{format}.img"));
        let tmp = self
            .cache_dir
            .join(format!(".{os}-{version}-{format}.img.part"));
        fs::write(&tmp, bytes).map_err(|e| GuestCatalogError::Io(e.to_string()))?;
        fs::rename(&tmp, &dest).map_err(|e| GuestCatalogError::Io(e.to_string()))?;
        Ok(dest)
    }

    pub fn sideload_from_file(
        &self,
        catalog: &GuestCatalog,
        os: &str,
        version: &str,
        format: &str,
        local_blob: &Path,
    ) -> Result<PathBuf, GuestCatalogError> {
        let bytes = fs::read(local_blob).map_err(|e| GuestCatalogError::Io(e.to_string()))?;
        self.install_verified_bytes(catalog, os, version, format, &bytes)
    }
}
