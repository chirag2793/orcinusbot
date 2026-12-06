use hmac::{Hmac, Mac};
use orcinus_core::SandboxId;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use thiserror::Error;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;
const DERIVED_CRED_DOMAIN: &[u8] = b"orcinus-derived-cred-v1";

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CredError {
    #[error("forbidden derived credential scope: {0}")]
    ForbiddenScope(String),
    #[error("invalid ttl or timestamps")]
    InvalidExpiry,
    #[error("credential verification failed: {0}")]
    VerificationFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DerivedCredentialClaims {
    pub token_id: Uuid,
    pub org_id: orcinus_core::OrgId,
    pub bot_id: Uuid,
    pub sandbox_id: SandboxId,
    pub scopes: Vec<String>,
    pub issued_at_unix: i64,
    pub expires_at_unix: i64,
}

#[derive(Clone)]
pub struct DerivedCredentialAuthority {
    signing_key: [u8; 32],
}

impl std::fmt::Debug for DerivedCredentialAuthority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DerivedCredentialAuthority")
            .field("key", &"[REDACTED]")
            .finish()
    }
}

fn scope_forbidden(scope: &str) -> bool {
    let lower = scope.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower.starts_with("llm:")
        || lower.starts_with("provider:")
        || lower.contains("api_key")
        || lower.contains("kms")
}

impl DerivedCredentialAuthority {
    #[must_use]
    pub fn new(signing_key: [u8; 32]) -> Self {
        Self { signing_key }
    }

    fn compute_tag(&self, payload: &[u8]) -> [u8; 32] {
        let mut mac = <HmacSha256 as Mac>::new_from_slice(&self.signing_key)
            .expect("32-byte key valid for HMAC");
        mac.update(DERIVED_CRED_DOMAIN);
        mac.update(payload);
        mac.finalize().into_bytes().into()
    }

    pub fn issue(&self, claims: &DerivedCredentialClaims) -> Result<String, CredError> {
        if claims.expires_at_unix <= claims.issued_at_unix {
            return Err(CredError::InvalidExpiry);
        }
        if claims.scopes.is_empty() {
            return Err(CredError::ForbiddenScope("empty scopes".into()));
        }
        for s in &claims.scopes {
            if scope_forbidden(s) {
                return Err(CredError::ForbiddenScope(s.clone()));
            }
        }
        let payload = serde_json::to_vec(claims)
            .map_err(|e| CredError::VerificationFailed(format!("serialize claims: {e}")))?;
        let tag = self.compute_tag(&payload);
        Ok(format!("{}.{}", hex::encode(payload), hex::encode(tag)))
    }

    pub fn verify(
        &self,
        token: &str,
        required_scope: &str,
        expected_bot: Uuid,
        expected_sandbox: SandboxId,
        now_unix: i64,
    ) -> Result<DerivedCredentialClaims, CredError> {
        let (payload_hex, tag_hex) = token
            .split_once('.')
            .ok_or_else(|| CredError::VerificationFailed("malformed token format".into()))?;
        let payload = hex::decode(payload_hex)
            .map_err(|_| CredError::VerificationFailed("invalid payload encoding".into()))?;
        let tag = hex::decode(tag_hex)
            .map_err(|_| CredError::VerificationFailed("invalid tag encoding".into()))?;
        let expected_tag = self.compute_tag(&payload);
        if tag.len() != 32 || !bool::from(expected_tag.ct_eq(&tag)) {
            return Err(CredError::VerificationFailed("signature mismatch".into()));
        }

        let claims: DerivedCredentialClaims = serde_json::from_slice(&payload)
            .map_err(|_| CredError::VerificationFailed("corrupt claims".into()))?;
        if now_unix < claims.issued_at_unix || now_unix > claims.expires_at_unix {
            return Err(CredError::VerificationFailed(
                "token expired or not yet active".into(),
            ));
        }
        if claims.bot_id != expected_bot || claims.sandbox_id != expected_sandbox {
            return Err(CredError::VerificationFailed(
                "bot/sandbox binding mismatch".into(),
            ));
        }
        if !claims.scopes.iter().any(|s| s == required_scope) {
            return Err(CredError::ForbiddenScope(required_scope.to_string()));
        }
        Ok(claims)
    }
}
