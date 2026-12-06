use std::fmt;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::VaultError;

const ENVELOPE_VERSION: u8 = 1;
const NONCE_LEN: usize = 24;
const KEY_ID_LEN: usize = 16;

/// Plaintext 256-bit DEK held in zeroize-on-drop memory with redacted `Debug`.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct PlaintextDek([u8; 32]);

impl fmt::Debug for PlaintextDek {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PlaintextDek").field(&"[REDACTED]").finish()
    }
}

impl PlaintextDek {
    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Plaintext secret buffer held in zeroize-on-drop memory with redacted `Debug`.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretBytes(Vec<u8>);

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretBytes")
            .field("len", &self.0.len())
            .field("value", &"[REDACTED]")
            .finish()
    }
}

impl SecretBytes {
    #[must_use]
    pub fn from_vec(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn from_zeroizing(mut z: Zeroizing<Vec<u8>>) -> Self {
        let taken = std::mem::take(&mut *z);
        Self(taken)
    }

    #[must_use]
    pub fn expose_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn expose_utf8(&self) -> Result<&str, VaultError> {
        std::str::from_utf8(&self.0)
            .map_err(|e| VaultError::InvalidInput(format!("secret is not valid UTF-8: {e}")))
    }
}

/// XChaCha20-Poly1305 authenticated encryption envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub key_id: Uuid,
    pub nonce: [u8; NONCE_LEN],
    pub ciphertext: Vec<u8>,
}

impl Envelope {
    /// Encodes as `version(1) || key_id(16) || nonce(24) || ciphertext`.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + KEY_ID_LEN + NONCE_LEN + self.ciphertext.len());
        out.push(ENVELOPE_VERSION);
        out.extend_from_slice(self.key_id.as_bytes());
        out.extend_from_slice(&self.nonce);
        out.extend_from_slice(&self.ciphertext);
        out
    }

    /// Decodes from `version(1) || key_id(16) || nonce(24) || ciphertext`.
    pub fn from_bytes(raw: &[u8]) -> Result<Self, VaultError> {
        let min_len = 1 + KEY_ID_LEN + NONCE_LEN + 16;
        if raw.len() < min_len {
            return Err(VaultError::WrongKey);
        }
        if raw[0] != ENVELOPE_VERSION {
            return Err(VaultError::WrongKey);
        }
        let key_id_bytes: [u8; KEY_ID_LEN] = raw[1..1 + KEY_ID_LEN]
            .try_into()
            .map_err(|_| VaultError::WrongKey)?;
        let nonce: [u8; NONCE_LEN] = raw[1 + KEY_ID_LEN..1 + KEY_ID_LEN + NONCE_LEN]
            .try_into()
            .map_err(|_| VaultError::WrongKey)?;
        let ciphertext = raw[1 + KEY_ID_LEN + NONCE_LEN..].to_vec();
        Ok(Self {
            key_id: Uuid::from_bytes(key_id_bytes),
            nonce,
            ciphertext,
        })
    }
}

/// Encrypts `plaintext` with `dek` under XChaCha20-Poly1305 binding `aad` and `key_id`.
pub fn seal_with_dek(
    dek: &PlaintextDek,
    key_id: Uuid,
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Envelope, VaultError> {
    let cipher = XChaCha20Poly1305::new_from_slice(dek.as_bytes())
        .map_err(|e| VaultError::Crypto(format!("cipher init: {e}")))?;
    let mut nonce = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce);
    let mut full_aad = Vec::with_capacity(KEY_ID_LEN + aad.len());
    full_aad.extend_from_slice(key_id.as_bytes());
    full_aad.extend_from_slice(aad);
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad: &full_aad,
            },
        )
        .map_err(|e| VaultError::Crypto(format!("encrypt: {e}")))?;
    Ok(Envelope {
        key_id,
        nonce,
        ciphertext,
    })
}

/// Decrypts `envelope` with `dek`, failing closed with [`VaultError::WrongKey`] on mismatch.
pub fn open_with_dek(
    dek: &PlaintextDek,
    aad: &[u8],
    envelope: &Envelope,
) -> Result<SecretBytes, VaultError> {
    let cipher = XChaCha20Poly1305::new_from_slice(dek.as_bytes())
        .map_err(|e| VaultError::Crypto(format!("cipher init: {e}")))?;
    let mut full_aad = Vec::with_capacity(KEY_ID_LEN + aad.len());
    full_aad.extend_from_slice(envelope.key_id.as_bytes());
    full_aad.extend_from_slice(aad);
    let plain = cipher
        .decrypt(
            XNonce::from_slice(&envelope.nonce),
            Payload {
                msg: &envelope.ciphertext,
                aad: &full_aad,
            },
        )
        .map_err(|_| VaultError::WrongKey)?;
    Ok(SecretBytes::from_vec(plain))
}
