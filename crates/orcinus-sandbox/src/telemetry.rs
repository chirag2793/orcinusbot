use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Utc};
use orcinus_core::SandboxId;
use regex::Regex;

use crate::protocol::TelemetrySpan;

pub const DEFAULT_MAX_SPAN_BYTES: usize = 8 * 1024;
pub const DEFAULT_RATE_PER_SEC: f64 = 100.0;
pub const DEFAULT_BURST: f64 = 200.0;

#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    pub allowed_keys: HashSet<String>,
    pub max_span_bytes: usize,
    pub spans_per_sec: f64,
    pub burst: f64,
    pub future_clock_skew_ms: i64,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        let allowed_keys = [
            "http.method",
            "http.status_code",
            "sandbox.op",
            "exec.exit_code",
            "browser.action",
            "duration_ms",
            "error.kind",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();

        Self {
            allowed_keys,
            max_span_bytes: DEFAULT_MAX_SPAN_BYTES,
            spans_per_sec: DEFAULT_RATE_PER_SEC,
            burst: DEFAULT_BURST,
            future_clock_skew_ms: 5_000,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DroppedCounters {
    pub forged_host_attr: u64,
    pub unknown_attr: u64,
    pub oversize: u64,
    pub invalid_time: u64,
    pub rate_limited: u64,
}

#[derive(Debug, Clone)]
struct TokenBucket {
    tokens: f64,
    last_refill: DateTime<Utc>,
}

impl TokenBucket {
    fn new(burst: f64, now: DateTime<Utc>) -> Self {
        Self {
            tokens: burst,
            last_refill: now,
        }
    }

    fn take(&mut self, rate: f64, burst: f64, now: DateTime<Utc>) -> bool {
        let elapsed_secs = (now - self.last_refill).num_milliseconds().max(0) as f64 / 1000.0;
        self.tokens = (self.tokens + elapsed_secs * rate).min(burst);
        self.last_refill = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Host-boundary telemetry validator, rate limiter, and PII/secret scrubber.
pub struct TelemetryScrubber {
    cfg: TelemetryConfig,
    buckets: HashMap<SandboxId, TokenBucket>,
    drops: HashMap<SandboxId, DroppedCounters>,
    email_re: Regex,
    phone_re: Regex,
    token_re: Regex,
}

impl TelemetryScrubber {
    #[must_use]
    pub fn new(cfg: TelemetryConfig) -> Self {
        Self {
            cfg,
            buckets: HashMap::new(),
            drops: HashMap::new(),
            email_re: Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap(),
            phone_re: Regex::new(r"\+?\d[\d\s\-().]{7,}\d").unwrap(),
            token_re: Regex::new(
                r"(?i)(sk-[A-Za-z0-9_\-]{10,}|gh[pousr]_[A-Za-z0-9]{10,}|AKIA[0-9A-Z]{16}|Bearer\s+[A-Za-z0-9._\-]+)",
            )
            .unwrap(),
        }
    }

    #[must_use]
    pub fn drops(&self, sandbox_id: SandboxId) -> DroppedCounters {
        self.drops.get(&sandbox_id).copied().unwrap_or_default()
    }

    /// Validates, rate-limits, and scrubs guest telemetry spans at the host boundary.
    pub fn ingest(
        &mut self,
        sandbox_id: SandboxId,
        spans: Vec<TelemetrySpan>,
        now: DateTime<Utc>,
    ) -> Vec<TelemetrySpan> {
        let now_ms = now.timestamp_millis();
        let mut accepted = Vec::new();

        for mut span in spans {
            if let Some(reason) = self.validate_span(&span, now_ms) {
                let counters = self.drops.entry(sandbox_id).or_default();
                match reason {
                    DropReason::ForgedHostAttr => counters.forged_host_attr += 1,
                    DropReason::UnknownAttr => counters.unknown_attr += 1,
                    DropReason::Oversize => counters.oversize += 1,
                    DropReason::InvalidTime => counters.invalid_time += 1,
                }
                let scrubbed_name = self.scrub_str(&span.name);
                tracing::warn!(%sandbox_id, ?reason, span_name = %scrubbed_name, "dropped non-conforming guest telemetry");
                continue;
            }

            let bucket = self
                .buckets
                .entry(sandbox_id)
                .or_insert_with(|| TokenBucket::new(self.cfg.burst, now));
            if !bucket.take(self.cfg.spans_per_sec, self.cfg.burst, now) {
                let counters = self.drops.entry(sandbox_id).or_default();
                counters.rate_limited += 1;
                tracing::warn!(%sandbox_id, "dropped rate-limited guest telemetry");
                continue;
            }

            span.name = self.scrub_str(&span.name);
            let mut scrubbed_attrs = BTreeMap::new();
            for (k, v) in span.attrs {
                scrubbed_attrs.insert(k, self.scrub_str(&v));
            }
            span.attrs = scrubbed_attrs;
            accepted.push(span);
        }

        accepted
    }

    fn validate_span(&self, span: &TelemetrySpan, now_ms: i64) -> Option<DropReason> {
        if span.end_unix_ms < span.start_unix_ms
            || span.end_unix_ms > now_ms + self.cfg.future_clock_skew_ms
        {
            return Some(DropReason::InvalidTime);
        }

        for k in span.attrs.keys() {
            if is_forged_host_key(k) {
                return Some(DropReason::ForgedHostAttr);
            }
            if !self.cfg.allowed_keys.contains(k) {
                return Some(DropReason::UnknownAttr);
            }
        }

        let mut encoded = Vec::new();
        if ciborium::ser::into_writer(span, &mut encoded).is_err()
            || encoded.len() > self.cfg.max_span_bytes
        {
            return Some(DropReason::Oversize);
        }

        None
    }

    fn scrub_str(&self, input: &str) -> String {
        let s1 = self.email_re.replace_all(input, "[REDACTED]");
        let s2 = self.token_re.replace_all(&s1, "[REDACTED]");
        self.phone_re.replace_all(&s2, "[REDACTED]").into_owned()
    }
}

#[derive(Debug, Clone, Copy)]
enum DropReason {
    ForgedHostAttr,
    UnknownAttr,
    Oversize,
    InvalidTime,
}

fn is_forged_host_key(key: &str) -> bool {
    key == "org_id"
        || key.starts_with("org.")
        || key.starts_with("tenant.")
        || key.starts_with("host.")
}
