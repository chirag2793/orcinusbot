use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaintSource {
    UserDirect,
    WebPage { origin: String },
    ExternalEmail,
    FileUntrusted,
    ShellOutput,
    UnknownToolOutput,
}

impl TaintSource {
    #[must_use]
    pub const fn is_untrusted(&self) -> bool {
        !matches!(self, Self::UserDirect)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaintLabel {
    pub tainted: bool,
    pub sources: Vec<TaintSource>,
    pub labeled_at: DateTime<Utc>,
}

impl TaintLabel {
    #[must_use]
    pub fn untainted(now: DateTime<Utc>) -> Self {
        Self {
            tainted: false,
            sources: vec![TaintSource::UserDirect],
            labeled_at: now,
        }
    }

    #[must_use]
    pub fn from_source(source: TaintSource, now: DateTime<Utc>) -> Self {
        Self {
            tainted: source.is_untrusted(),
            sources: vec![source],
            labeled_at: now,
        }
    }

    pub fn merge(&mut self, other: &Self) {
        self.tainted |= other.tainted;
        for src in &other.sources {
            if !self.sources.contains(src) {
                self.sources.push(src.clone());
            }
        }
        if other.labeled_at > self.labeled_at {
            self.labeled_at = other.labeled_at;
        }
    }
}

/// Structurally taint-labelled tool output (`FR-006`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaintedToolOutput {
    pub tool_name: String,
    pub payload: Value,
    pub label: TaintLabel,
}

impl TaintedToolOutput {
    #[must_use]
    pub fn from_untrusted(
        tool_name: impl Into<String>,
        source: TaintSource,
        payload: Value,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            tool_name: tool_name.into(),
            payload,
            label: TaintLabel::from_source(source, now),
        }
    }
}

/// Monotonic taint propagation into run state: once tainted, a run never becomes untainted.
#[must_use]
pub const fn propagate_taint(existing_run_tainted: bool, label: &TaintLabel) -> bool {
    existing_run_tainted || label.tainted
}
