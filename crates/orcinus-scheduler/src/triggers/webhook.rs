use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use orcinus_store::{OrgScope, audit};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::error::SchedulerError;
use crate::triggers::cron::enqueue_fire_at;

type HmacSha256 = Hmac<Sha256>;

fn signing_input(timestamp_secs: i64, body: &[u8]) -> Vec<u8> {
    let prefix = format!("v1:{timestamp_secs}:");
    let mut out = Vec::with_capacity(prefix.len() + body.len());
    out.extend_from_slice(prefix.as_bytes());
    out.extend_from_slice(body);
    out
}

/// Computes `sha256=<hex>` HMAC over `v1:{timestamp_secs}:{body}`.
#[must_use]
pub fn sign_webhook_payload(secret: &[u8], timestamp_secs: i64, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC handles arbitrary key size");
    mac.update(&signing_input(timestamp_secs, body));
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

/// Verifies webhook HMAC header and timestamp skew using constant-time comparison.
pub fn verify_webhook_signature(
    secret: &[u8],
    timestamp_secs: i64,
    body: &[u8],
    header_sig: &str,
    now_secs: i64,
    max_skew_secs: i64,
) -> Result<(), SchedulerError> {
    if secret.is_empty() || (now_secs - timestamp_secs).abs() > max_skew_secs.max(0) {
        return Err(SchedulerError::WebhookAuthFailed);
    }
    let hex_part = header_sig
        .trim()
        .strip_prefix("sha256=")
        .ok_or(SchedulerError::WebhookAuthFailed)?;
    let provided = hex::decode(hex_part).map_err(|_| SchedulerError::WebhookAuthFailed)?;
    if provided.len() != 32 {
        return Err(SchedulerError::WebhookAuthFailed);
    }
    let mut mac =
        HmacSha256::new_from_slice(secret).map_err(|_| SchedulerError::WebhookAuthFailed)?;
    mac.update(&signing_input(timestamp_secs, body));
    let expected = mac.finalize().into_bytes();
    if expected.as_slice().ct_eq(provided.as_slice()).unwrap_u8() != 1 {
        return Err(SchedulerError::WebhookAuthFailed);
    }
    Ok(())
}

/// Authenticates and deduplicates a delivery (`R1` idempotency key table). Returns the due
/// time to enqueue, or `None` for a duplicate or a disabled routine.
#[allow(clippy::too_many_arguments)]
pub async fn accept_webhook(
    scope: &dyn OrgScope,
    routine_id: Uuid,
    idempotency_key: &str,
    secret: &[u8],
    timestamp_secs: i64,
    body: &[u8],
    header_sig: &str,
    now: DateTime<Utc>,
    max_skew_secs: i64,
) -> Result<Option<DateTime<Utc>>, SchedulerError> {
    verify_webhook_signature(
        secret,
        timestamp_secs,
        body,
        header_sig,
        now.timestamp(),
        max_skew_secs,
    )?;

    let routine = scope
        .routines()
        .get(routine_id)
        .await?
        .ok_or(SchedulerError::NotFound)?;
    if !routine.enabled {
        return Ok(None);
    }

    let norm_now = audit::normalize_timestamp(now);
    let fresh = scope
        .routines()
        .record_webhook_delivery(routine_id, idempotency_key, norm_now)
        .await?;
    Ok(fresh.then_some(norm_now))
}

/// [`accept_webhook`] followed by enqueueing the fire.
#[allow(clippy::too_many_arguments)]
pub async fn ingest_webhook(
    scope: &dyn OrgScope,
    routine_id: Uuid,
    idempotency_key: &str,
    secret: &[u8],
    timestamp_secs: i64,
    body: &[u8],
    header_sig: &str,
    now: DateTime<Utc>,
    max_skew_secs: i64,
) -> Result<Option<DateTime<Utc>>, SchedulerError> {
    let Some(due) = accept_webhook(
        scope,
        routine_id,
        idempotency_key,
        secret,
        timestamp_secs,
        body,
        header_sig,
        now,
        max_skew_secs,
    )
    .await?
    else {
        return Ok(None);
    };
    let inserted = enqueue_fire_at(scope, routine_id, due).await?;
    Ok(inserted.then_some(due))
}
