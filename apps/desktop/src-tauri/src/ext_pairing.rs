use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use uggla_core::policy::Surface;
use uggla_store::DesktopRepo;
use uuid::Uuid;

use crate::policy_lock::{PolicyLockClient, PolicyLockError};

/// Desktop pairing UX state issued before connecting the Chrome extension (`011` T008).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopPairingPrompt {
    pub bot_id: Uuid,
    pub pairing_code: String,
    pub native_host_name: String,
    pub expires_at: DateTime<Utc>,
}

/// Issues a one-time extension pairing code from Uggla Desktop only when `ChromeExt`
/// is not locked by `EnterprisePolicyLock`.
pub async fn prepare_extension_pairing_prompt(
    policy_client: &PolicyLockClient,
    repo: &dyn DesktopRepo,
    bot_id: Uuid,
    now: DateTime<Utc>,
) -> Result<DesktopPairingPrompt, PolicyLockError> {
    policy_client
        .check_surface(repo, Surface::ChromeExt, now)
        .await?;
    let mut raw = [0u8; 6];
    rand::thread_rng().fill_bytes(&mut raw);
    let code = format!("UGG-{}", hex::encode(raw).to_ascii_uppercase());
    Ok(DesktopPairingPrompt {
        bot_id,
        pairing_code: code,
        native_host_name: "com.uggla.extdriver".into(),
        expires_at: now + Duration::minutes(5),
    })
}
