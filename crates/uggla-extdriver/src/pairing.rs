use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::protocol::ExtDriverError;

/// Only permissions permitted in Uggla's MV3 Chrome extension (`R5`).
pub const ALLOWED_MV3_PERMISSIONS: &[&str] = &["activeTab", "scripting", "nativeMessaging"];

/// Permissions explicitly banned from Uggla's MV3 manifest (`R5`, `T007`).
pub const FORBIDDEN_MV3_PERMISSIONS: &[&str] = &[
    "cookies",
    "webRequest",
    "webRequestBlocking",
    "declarativeNetRequest",
    "history",
    "bookmarks",
    "downloads",
    "debugger",
    "management",
    "privacy",
    "proxy",
    "tabs",
    "<all_urls>",
];

/// Validates Chrome extension IDs (32 lowercase letters `a..=p`, CRX ID format).
#[must_use]
pub fn is_valid_chrome_extension_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Audits a Chrome MV3 `manifest.json` value against least-privilege rules (`R5`, `T007`).
pub fn audit_manifest_permissions(manifest: &serde_json::Value) -> Result<(), ExtDriverError> {
    if manifest.get("manifest_version").and_then(|v| v.as_u64()) != Some(3) {
        return Err(ExtDriverError::Protocol(
            "manifest_version must be 3".into(),
        ));
    }

    let perms = manifest
        .get("permissions")
        .and_then(|v| v.as_array())
        .ok_or_else(|| ExtDriverError::Protocol("missing permissions array".into()))?;

    let allowed: BTreeSet<&str> = ALLOWED_MV3_PERMISSIONS.iter().copied().collect();
    let forbidden: BTreeSet<&str> = FORBIDDEN_MV3_PERMISSIONS.iter().copied().collect();

    for p in perms {
        let Some(name) = p.as_str() else {
            return Err(ExtDriverError::Protocol("non-string permission".into()));
        };
        if forbidden.contains(name) || !allowed.contains(name) {
            return Err(ExtDriverError::Protocol(format!(
                "disallowed manifest permission: {name}"
            )));
        }
    }

    // Blanket host_permissions are forbidden; origins must be requested per-origin via optional_host_permissions.
    if let Some(hp) = manifest.get("host_permissions").and_then(|v| v.as_array())
        && !hp.is_empty()
    {
        return Err(ExtDriverError::Protocol(
            "static host_permissions forbidden; use optional_host_permissions".into(),
        ));
    }

    if let Some(cs) = manifest.get("content_scripts").and_then(|v| v.as_array())
        && !cs.is_empty()
    {
        return Err(ExtDriverError::Protocol(
            "static all-site content_scripts forbidden; inject via activeTab/scripting".into(),
        ));
    }

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingChallenge {
    pub code: String,
    pub bot_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PairedExtension {
    pub id: Uuid,
    pub bot_id: Uuid,
    pub extension_id: String,
    pub browser: String,
    pub verifying_key: VerifyingKey,
    pub paired_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub cancel_token: CancellationToken,
}

pub struct PairingRegistry {
    pinned_extension_ids: BTreeSet<String>,
    challenges: Mutex<HashMap<String, PairingChallenge>>,
    pairings: Mutex<HashMap<Uuid, PairedExtension>>,
}

impl PairingRegistry {
    #[must_use]
    pub fn new(pinned_extension_ids: impl IntoIterator<Item = String>) -> Arc<Self> {
        Arc::new(Self {
            pinned_extension_ids: pinned_extension_ids.into_iter().collect(),
            challenges: Mutex::new(HashMap::new()),
            pairings: Mutex::new(HashMap::new()),
        })
    }

    pub async fn create_challenge(
        &self,
        bot_id: Uuid,
        code: String,
        ttl_secs: i64,
        now: DateTime<Utc>,
    ) -> PairingChallenge {
        let ch = PairingChallenge {
            code: code.clone(),
            bot_id,
            expires_at: now + Duration::seconds(ttl_secs.max(1)),
        };
        self.challenges.lock().await.insert(code, ch.clone());
        ch
    }

    pub async fn complete_pairing(
        &self,
        code: &str,
        extension_id: &str,
        browser: &str,
        public_key_bytes: &[u8],
        now: DateTime<Utc>,
    ) -> Result<PairedExtension, ExtDriverError> {
        if !is_valid_chrome_extension_id(extension_id)
            || !self.pinned_extension_ids.contains(extension_id)
        {
            return Err(ExtDriverError::UnauthorizedExtensionId(
                extension_id.to_string(),
            ));
        }

        let challenge = self
            .challenges
            .lock()
            .await
            .remove(code)
            .ok_or(ExtDriverError::InvalidPairing)?;
        if now > challenge.expires_at {
            return Err(ExtDriverError::InvalidPairing);
        }

        let pk: [u8; 32] = public_key_bytes
            .try_into()
            .map_err(|_| ExtDriverError::InvalidPairing)?;
        let verifying_key =
            VerifyingKey::from_bytes(&pk).map_err(|_| ExtDriverError::InvalidPairing)?;

        let paired = PairedExtension {
            id: Uuid::new_v4(),
            bot_id: challenge.bot_id,
            extension_id: extension_id.to_string(),
            browser: browser.to_string(),
            verifying_key,
            paired_at: now,
            revoked_at: None,
            cancel_token: CancellationToken::new(),
        };
        self.pairings.lock().await.insert(paired.id, paired.clone());
        Ok(paired)
    }

    pub async fn verify_handshake(
        &self,
        pairing_id: Uuid,
        extension_id: &str,
        nonce_hex: &str,
        signature_hex: &str,
    ) -> Result<PairedExtension, ExtDriverError> {
        if !self.pinned_extension_ids.contains(extension_id) {
            return Err(ExtDriverError::UnauthorizedExtensionId(
                extension_id.to_string(),
            ));
        }
        let paired = self
            .pairings
            .lock()
            .await
            .get(&pairing_id)
            .cloned()
            .ok_or(ExtDriverError::InvalidPairing)?;
        if paired.revoked_at.is_some() || paired.cancel_token.is_cancelled() {
            return Err(ExtDriverError::Revoked(pairing_id));
        }
        if paired.extension_id != extension_id {
            return Err(ExtDriverError::UnauthorizedExtensionId(
                extension_id.to_string(),
            ));
        }

        let nonce = hex::decode(nonce_hex).map_err(|_| ExtDriverError::InvalidPairing)?;
        let sig_raw = hex::decode(signature_hex).map_err(|_| ExtDriverError::InvalidPairing)?;
        let sig_bytes: [u8; 64] = sig_raw
            .try_into()
            .map_err(|_| ExtDriverError::InvalidPairing)?;
        let sig = Signature::from_bytes(&sig_bytes);
        let msg = format!("{pairing_id}:{extension_id}:{}", hex::encode(&nonce));
        paired
            .verifying_key
            .verify(msg.as_bytes(), &sig)
            .map_err(|_| ExtDriverError::InvalidPairing)?;
        Ok(paired)
    }

    pub async fn get_active(&self, pairing_id: Uuid) -> Result<PairedExtension, ExtDriverError> {
        let paired = self
            .pairings
            .lock()
            .await
            .get(&pairing_id)
            .cloned()
            .ok_or(ExtDriverError::Revoked(pairing_id))?;
        if paired.revoked_at.is_some() || paired.cancel_token.is_cancelled() {
            return Err(ExtDriverError::Revoked(pairing_id));
        }
        Ok(paired)
    }

    pub async fn revoke(&self, pairing_id: Uuid, now: DateTime<Utc>) -> bool {
        let mut map = self.pairings.lock().await;
        if let Some(p) = map.get_mut(&pairing_id) {
            p.revoked_at = Some(now);
            p.cancel_token.cancel();
            return true;
        }
        false
    }

    pub async fn revoke_all(&self, now: DateTime<Utc>) {
        let mut map = self.pairings.lock().await;
        for p in map.values_mut() {
            p.revoked_at = Some(now);
            p.cancel_token.cancel();
        }
    }
}
