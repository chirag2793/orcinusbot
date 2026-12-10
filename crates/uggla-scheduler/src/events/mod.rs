pub mod adapters;
pub mod source;

pub use adapters::{EventBurstAction, EventDisposition, EventEngine, summarize_away_activity};
pub use source::{
    AppEvent, AwaySummary, EventDeliveryMode, EventPollPage, EventSource, StaticEventSource,
};
