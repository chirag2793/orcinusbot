use crate::routine::RetryPolicy;

/// Returns the backoff delay (in seconds) for the next attempt, or `None` when
/// retries are exhausted (`failed_attempt >= policy.max`).
#[must_use]
pub fn next_retry_delay_secs(policy: &RetryPolicy, failed_attempt: i32) -> Option<u64> {
    if policy.max <= 0 || failed_attempt >= policy.max {
        return None;
    }
    let idx = usize::try_from(failed_attempt).unwrap_or(0);
    if policy.backoff_s.is_empty() {
        return Some(30);
    }
    Some(policy.backoff_s[idx.min(policy.backoff_s.len() - 1)])
}
