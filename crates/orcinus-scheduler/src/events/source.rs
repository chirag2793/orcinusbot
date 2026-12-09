use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::SchedulerError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventDeliveryMode {
    Push,
    Poll,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEvent {
    pub event_id: String,
    pub connector: String,
    pub kind: String,
    pub actor_id: String,
    pub self_caused: bool,
    pub summary: String,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPollPage {
    pub events: Vec<AppEvent>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwaySummary {
    pub started_runs: usize,
    pub batched_events: usize,
    pub dropped_events: usize,
    pub waiting_proposals: usize,
}

/// Connector event source (`R11` / `T034`): push where offered, cursor-based polling otherwise.
#[async_trait]
pub trait EventSource: Send + Sync {
    fn connector_id(&self) -> &str;
    fn mode(&self) -> EventDeliveryMode;
    async fn poll(&self, cursor: Option<&str>) -> Result<EventPollPage, SchedulerError>;
}

/// A fixed list of events, for tests. The server's sources poll connected apps.
pub struct StaticEventSource {
    connector: String,
    mode: EventDeliveryMode,
    events: Vec<AppEvent>,
}

impl StaticEventSource {
    #[must_use]
    pub fn new(
        connector: impl Into<String>,
        mode: EventDeliveryMode,
        events: Vec<AppEvent>,
    ) -> Self {
        Self {
            connector: connector.into(),
            mode,
            events,
        }
    }
}

#[async_trait]
impl EventSource for StaticEventSource {
    fn connector_id(&self) -> &str {
        &self.connector
    }

    fn mode(&self) -> EventDeliveryMode {
        self.mode
    }

    async fn poll(&self, cursor: Option<&str>) -> Result<EventPollPage, SchedulerError> {
        let start = cursor
            .and_then(|c| c.parse::<usize>().ok())
            .unwrap_or(0)
            .min(self.events.len());
        Ok(EventPollPage {
            events: self.events[start..].to_vec(),
            next_cursor: Some(self.events.len().to_string()),
        })
    }
}
