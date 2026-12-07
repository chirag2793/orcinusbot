//! Per `(OrgId, connector_id, tool)` token-bucket rate limiter, `429 Retry-After`
//! parsing with bounded jitter, and circuit breaker (`R7` / `FR-005`).

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use governor::clock::{Clock, DefaultClock};
use governor::state::keyed::DefaultKeyedStateStore;
use governor::{Quota, RateLimiter};
use orcinus_core::OrgId;
use orcinus_store::{ConnectorBreakerState, ConnectorRateStateRecord, OrgScope, audit};
use rand::Rng;
use uuid::Uuid;

use crate::error::McpError;

/// Key scoping rate limits and circuit breakers per `(org, connector_id, tool)`.
pub type RateLimitKey = (OrgId, String, String);

/// Configuration for [`ConnectorRateLimiter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitConfig {
    pub requests_per_minute: u32,
    pub burst: u32,
    pub failure_threshold: u32,
    pub open_duration_secs: i64,
    pub max_retry_after_secs: u64,
    pub max_jitter_ms: u64,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            requests_per_minute: 60,
            burst: 10,
            failure_threshold: 5,
            open_duration_secs: 30,
            max_retry_after_secs: 300,
            max_jitter_ms: 500,
        }
    }
}

/// Circuit-breaker state tracked per `(OrgId, connector_id, tool)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitBreaker {
    Closed { consecutive_failures: u32 },
    Open { until: DateTime<Utc> },
    HalfOpen,
}

impl Default for CircuitBreaker {
    fn default() -> Self {
        Self::Closed {
            consecutive_failures: 0,
        }
    }
}

impl CircuitBreaker {
    #[must_use]
    pub const fn as_store_state(&self) -> ConnectorBreakerState {
        match self {
            Self::Closed { .. } => ConnectorBreakerState::Closed,
            Self::Open { .. } => ConnectorBreakerState::Open,
            Self::HalfOpen => ConnectorBreakerState::HalfOpen,
        }
    }
}

#[derive(Debug, Default)]
struct KeyRuntimeState {
    breaker: CircuitBreaker,
    retry_until: Option<DateTime<Utc>>,
    calls_in_window: i32,
    window_start: Option<DateTime<Utc>>,
}

/// Parses an HTTP `Retry-After` header value (integer seconds or RFC 2822 / IMF-fixdate HTTP date),
/// clamps to `max_secs`, and adds bounded random jitter `[0..=max_jitter_ms]`.
#[must_use]
pub fn parse_retry_after(
    header_value: &str,
    now: DateTime<Utc>,
    max_secs: u64,
    max_jitter_ms: u64,
) -> Duration {
    let trimmed = header_value.trim();
    let base_secs = if let Ok(secs) = trimmed.parse::<u64>() {
        secs.min(max_secs)
    } else if let Ok(dt) = DateTime::parse_from_rfc2822(trimmed) {
        let delta = dt
            .with_timezone(&Utc)
            .signed_duration_since(now)
            .num_seconds();
        u64::try_from(delta.max(0)).unwrap_or(0).min(max_secs)
    } else if let Ok(ndt) =
        chrono::NaiveDateTime::parse_from_str(trimmed, "%a, %d %b %Y %H:%M:%S GMT")
    {
        let dt = ndt.and_utc();
        let delta = dt.signed_duration_since(now).num_seconds();
        u64::try_from(delta.max(0)).unwrap_or(0).min(max_secs)
    } else {
        1
    };

    let jitter_ms = if max_jitter_ms > 0 {
        rand::thread_rng().gen_range(0..=max_jitter_ms)
    } else {
        0
    };
    Duration::from_secs(base_secs) + Duration::from_millis(jitter_ms)
}

/// Per `(OrgId, connector_id, tool)` rate limiter + circuit breaker.
pub struct ConnectorRateLimiter {
    config: RateLimitConfig,
    limiter: RateLimiter<RateLimitKey, DefaultKeyedStateStore<RateLimitKey>, DefaultClock>,
    states: Mutex<HashMap<RateLimitKey, KeyRuntimeState>>,
}

impl ConnectorRateLimiter {
    /// Builds a new [`ConnectorRateLimiter`] with `config`.
    #[must_use]
    pub fn new(config: RateLimitConfig) -> Self {
        let rpm = NonZeroU32::new(config.requests_per_minute.max(1)).expect("non-zero");
        let burst = NonZeroU32::new(config.burst.max(1)).expect("non-zero");
        let quota = Quota::per_minute(rpm).allow_burst(burst);
        Self {
            config,
            limiter: RateLimiter::keyed(quota),
            states: Mutex::new(HashMap::new()),
        }
    }

    /// Checks circuit breaker, `429 Retry-After` cooldown, and `governor` token bucket.
    pub fn check(&self, key: &RateLimitKey, now: DateTime<Utc>) -> Result<(), McpError> {
        {
            let mut guard = self
                .states
                .lock()
                .map_err(|_| McpError::Transport("rate limiter mutex poisoned".into()))?;
            let st = guard.entry(key.clone()).or_default();

            match st.breaker {
                CircuitBreaker::Open { until } => {
                    if now < until {
                        return Err(McpError::CircuitOpen);
                    }
                    st.breaker = CircuitBreaker::HalfOpen;
                }
                CircuitBreaker::Closed { .. } | CircuitBreaker::HalfOpen => {}
            }

            if let Some(retry_until) = st.retry_until {
                if now < retry_until {
                    let secs = retry_until.signed_duration_since(now).num_seconds().max(1) as u64;
                    return Err(McpError::RateLimited {
                        retry_after_secs: secs,
                    });
                }
                st.retry_until = None;
            }
        }

        if let Err(not_until) = self.limiter.check_key(key) {
            let wait = not_until.wait_time_from(DefaultClock::default().now());
            let secs = wait.as_secs().max(1);
            return Err(McpError::RateLimited {
                retry_after_secs: secs,
            });
        }

        if let Ok(mut guard) = self.states.lock() {
            let st = guard.entry(key.clone()).or_default();
            st.calls_in_window = st.calls_in_window.saturating_add(1);
            if st.window_start.is_none() {
                st.window_start = Some(audit::normalize_timestamp(now));
            }
        }
        Ok(())
    }

    /// Records a successful call, closing the circuit breaker.
    pub fn record_success(&self, key: &RateLimitKey) {
        if let Ok(mut guard) = self.states.lock() {
            let st = guard.entry(key.clone()).or_default();
            st.breaker = CircuitBreaker::Closed {
                consecutive_failures: 0,
            };
            st.retry_until = None;
        }
    }

    /// Records a transient upstream failure, opening the circuit breaker once `failure_threshold`
    /// consecutive failures occur (or immediately from `HalfOpen`).
    pub fn record_failure(&self, key: &RateLimitKey, now: DateTime<Utc>) -> CircuitBreaker {
        let Ok(mut guard) = self.states.lock() else {
            return CircuitBreaker::Closed {
                consecutive_failures: 0,
            };
        };
        let st = guard.entry(key.clone()).or_default();
        let next = match st.breaker {
            CircuitBreaker::Closed {
                consecutive_failures,
            } => {
                let count = consecutive_failures.saturating_add(1);
                if count >= self.config.failure_threshold.max(1) {
                    CircuitBreaker::Open {
                        until: now + chrono::Duration::seconds(self.config.open_duration_secs),
                    }
                } else {
                    CircuitBreaker::Closed {
                        consecutive_failures: count,
                    }
                }
            }
            CircuitBreaker::HalfOpen => CircuitBreaker::Open {
                until: now + chrono::Duration::seconds(self.config.open_duration_secs),
            },
            CircuitBreaker::Open { until } => CircuitBreaker::Open { until },
        };
        st.breaker = next;
        next
    }

    /// Records an upstream HTTP 429 response, applying `Retry-After` + bounded jitter
    /// and returning [`McpError::RateLimited`].
    pub fn record_upstream_429(
        &self,
        key: &RateLimitKey,
        retry_after_header: Option<&str>,
        now: DateTime<Utc>,
    ) -> McpError {
        let wait = match retry_after_header {
            Some(hdr) => parse_retry_after(
                hdr,
                now,
                self.config.max_retry_after_secs,
                self.config.max_jitter_ms,
            ),
            None => {
                let jitter = if self.config.max_jitter_ms > 0 {
                    rand::thread_rng().gen_range(0..=self.config.max_jitter_ms)
                } else {
                    0
                };
                Duration::from_secs(1) + Duration::from_millis(jitter)
            }
        };

        let retry_secs = wait.as_secs().max(1);
        if let Ok(mut guard) = self.states.lock() {
            let st = guard.entry(key.clone()).or_default();
            let chrono_wait = chrono::Duration::from_std(wait).unwrap_or_else(|_| {
                chrono::Duration::seconds(self.config.max_retry_after_secs as i64)
            });
            st.retry_until = Some(now + chrono_wait);
        }
        McpError::RateLimited {
            retry_after_secs: retry_secs,
        }
    }

    /// Returns the current circuit breaker state for `key`.
    #[must_use]
    pub fn breaker_state(&self, key: &RateLimitKey) -> CircuitBreaker {
        self.states
            .lock()
            .ok()
            .and_then(|g| g.get(key).map(|s| s.breaker))
            .unwrap_or_default()
    }

    /// Persists the current rate/breaker state for `(install_id, tool)` to `connector_rate_state`.
    pub async fn persist_state(
        &self,
        scope: &dyn OrgScope,
        install_id: Uuid,
        connector_id: &str,
        tool: &str,
        now: DateTime<Utc>,
    ) -> Result<(), McpError> {
        let key = (scope.org_id(), connector_id.to_string(), tool.to_string());
        let (window_start, calls, breaker) = {
            let guard = self
                .states
                .lock()
                .map_err(|_| McpError::Transport("rate limiter mutex poisoned".into()))?;
            match guard.get(&key) {
                Some(st) => (
                    st.window_start
                        .unwrap_or_else(|| audit::normalize_timestamp(now)),
                    st.calls_in_window,
                    st.breaker.as_store_state(),
                ),
                None => (
                    audit::normalize_timestamp(now),
                    0,
                    ConnectorBreakerState::Closed,
                ),
            }
        };

        scope
            .connector_installs()
            .upsert_rate_state(ConnectorRateStateRecord {
                install_id,
                org_id: scope.org_id(),
                tool: tool.to_string(),
                window_start,
                calls,
                breaker,
            })
            .await?;
        Ok(())
    }

    /// Hydrates breaker state from `connector_rate_state` if present.
    pub async fn load_state(
        &self,
        scope: &dyn OrgScope,
        install_id: Uuid,
        connector_id: &str,
        tool: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<ConnectorRateStateRecord>, McpError> {
        let rec = scope
            .connector_installs()
            .get_rate_state(install_id, tool)
            .await?;
        if let Some(ref r) = rec {
            let key = (scope.org_id(), connector_id.to_string(), tool.to_string());
            if let Ok(mut guard) = self.states.lock() {
                let st = guard.entry(key).or_default();
                st.calls_in_window = r.calls;
                st.window_start = Some(r.window_start);
                st.breaker = match r.breaker {
                    ConnectorBreakerState::Closed => CircuitBreaker::Closed {
                        consecutive_failures: 0,
                    },
                    ConnectorBreakerState::Open => CircuitBreaker::Open {
                        until: now + chrono::Duration::seconds(self.config.open_duration_secs),
                    },
                    ConnectorBreakerState::HalfOpen => CircuitBreaker::HalfOpen,
                };
            }
        }
        Ok(rec)
    }
}
