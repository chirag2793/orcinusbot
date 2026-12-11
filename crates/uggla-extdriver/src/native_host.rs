use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use tokio::sync::RwLock;
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings, Surface, may_use_surface};
use uuid::Uuid;

use crate::pairing::PairingRegistry;
use crate::protocol::{
    ExtActionKind, ExtDriverError, ExtMessage, validate_no_cookie_or_profile_access,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtDecision {
    AllowOnce,
    Deny,
}

#[async_trait]
pub trait ExtApprovalGate: Send + Sync {
    async fn approve_action(
        &self,
        bot_id: Uuid,
        tab_id: u64,
        origin: &str,
        action: ExtActionKind,
    ) -> Result<ExtDecision, String>;
}

/// Native messaging host verifying `EnterprisePolicyLock`, pinned extension IDs,
/// Ed25519 pairing keys, zero cookie/profile access, per-action approvals, and
/// instant revocation.
pub struct NativeMessagingHost {
    registry: Arc<PairingRegistry>,
    policy_lock: RwLock<EnterprisePolicyLock>,
    settings: RwLock<LocalSurfaceSettings>,
    approvals: Arc<dyn ExtApprovalGate>,
}

impl NativeMessagingHost {
    #[must_use]
    pub fn new(
        registry: Arc<PairingRegistry>,
        policy_lock: EnterprisePolicyLock,
        settings: LocalSurfaceSettings,
        approvals: Arc<dyn ExtApprovalGate>,
    ) -> Self {
        Self {
            registry,
            policy_lock: RwLock::new(policy_lock),
            settings: RwLock::new(settings),
            approvals,
        }
    }

    pub async fn set_policy_lock(&self, lock: EnterprisePolicyLock) {
        *self.policy_lock.write().await = lock;
        if lock.disable_chrome_ext {
            self.registry.revoke_all(Utc::now()).await;
        }
    }

    pub async fn set_enabled(&self, enabled: bool) -> Result<(), ExtDriverError> {
        if enabled {
            let lock = *self.policy_lock.read().await;
            if may_use_surface(&lock, Surface::ChromeExt, true).is_err() {
                return Err(ExtDriverError::PolicyLocked);
            }
        } else {
            self.registry.revoke_all(Utc::now()).await;
        }
        self.settings.write().await.chrome_ext_enabled = enabled;
        Ok(())
    }

    async fn check_surface_active(&self) -> Result<(), ExtDriverError> {
        let lock = *self.policy_lock.read().await;
        let settings = *self.settings.read().await;
        match may_use_surface(&lock, Surface::ChromeExt, settings.chrome_ext_enabled) {
            Err(_) => Err(ExtDriverError::PolicyLocked),
            Ok(false) => Err(ExtDriverError::NotEnabled),
            Ok(true) => Ok(()),
        }
    }

    pub async fn handle_message(&self, msg: ExtMessage) -> ExtMessage {
        match self.handle_inner(msg).await {
            Ok(reply) => reply,
            Err((req_id, err)) => ExtMessage::Error {
                request_id: req_id,
                code: error_code(&err).to_string(),
                message: err.to_string(),
            },
        }
    }

    async fn handle_inner(
        &self,
        msg: ExtMessage,
    ) -> Result<ExtMessage, (Option<Uuid>, ExtDriverError)> {
        self.check_surface_active().await.map_err(|e| (None, e))?;

        match msg {
            ExtMessage::Pair {
                pairing_code,
                extension_id,
                browser,
                public_key_hex,
            } => {
                let pk = hex::decode(&public_key_hex)
                    .map_err(|_| (None, ExtDriverError::InvalidPairing))?;
                let paired = self
                    .registry
                    .complete_pairing(&pairing_code, &extension_id, &browser, &pk, Utc::now())
                    .await
                    .map_err(|e| (None, e))?;
                Ok(ExtMessage::PairAck {
                    pairing_id: paired.id,
                    bot_id: paired.bot_id,
                })
            }
            ExtMessage::Hello {
                protocol_version,
                pairing_id,
                extension_id,
                nonce_hex,
                signature_hex,
            } => {
                if protocol_version != 1 {
                    return Err((
                        None,
                        ExtDriverError::Protocol(format!(
                            "unsupported protocol version {protocol_version}"
                        )),
                    ));
                }
                let paired = self
                    .registry
                    .verify_handshake(pairing_id, &extension_id, &nonce_hex, &signature_hex)
                    .await
                    .map_err(|e| (None, e))?;
                Ok(ExtMessage::HelloAck {
                    protocol_version: 1,
                    pairing_id: paired.id,
                    bot_id: paired.bot_id,
                })
            }
            ExtMessage::Act {
                request_id,
                pairing_id,
                tab_id,
                origin,
                action,
                payload,
            } => {
                let paired = self
                    .registry
                    .get_active(pairing_id)
                    .await
                    .map_err(|e| (Some(request_id), e))?;

                validate_no_cookie_or_profile_access(&origin, &payload)
                    .map_err(|e| (Some(request_id), e))?;

                let decision = tokio::select! {
                    () = paired.cancel_token.cancelled() => {
                        return Err((Some(request_id), ExtDriverError::Revoked(pairing_id)));
                    }
                    res = self.approvals.approve_action(paired.bot_id, tab_id, &origin, action) => {
                        res.map_err(|e| (Some(request_id), ExtDriverError::Denied(e)))?
                    }
                };

                if decision != ExtDecision::AllowOnce {
                    return Err((
                        Some(request_id),
                        ExtDriverError::Denied("user denied extension action".into()),
                    ));
                }

                // Re-check policy lock & revocation right before dispatching result.
                self.check_surface_active()
                    .await
                    .map_err(|e| (Some(request_id), e))?;
                if paired.cancel_token.is_cancelled() {
                    return Err((Some(request_id), ExtDriverError::Revoked(pairing_id)));
                }

                Ok(ExtMessage::Result {
                    request_id,
                    ok: true,
                    data: serde_json::json!({
                        "tab_id": tab_id,
                        "origin": origin,
                        "action": action,
                    }),
                })
            }
            ExtMessage::Revoke { pairing_id, reason } => {
                self.registry.revoke(pairing_id, Utc::now()).await;
                Ok(ExtMessage::Revoke { pairing_id, reason })
            }
            other => Err((
                None,
                ExtDriverError::Protocol(format!("unexpected host inbound message: {other:?}")),
            )),
        }
    }
}

const fn error_code(err: &ExtDriverError) -> &'static str {
    match err {
        ExtDriverError::PolicyLocked => "policy_locked",
        ExtDriverError::NotEnabled => "not_enabled",
        ExtDriverError::UnauthorizedExtensionId(_) => "unauthorized_extension_id",
        ExtDriverError::InvalidPairing => "invalid_pairing",
        ExtDriverError::Revoked(_) => "revoked",
        ExtDriverError::Denied(_) => "denied",
        ExtDriverError::ForbiddenCookieOrProfileAccess(_) => "forbidden_cookie_or_profile",
        ExtDriverError::Protocol(_) => "protocol_error",
    }
}
