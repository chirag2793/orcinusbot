use chrono::{DateTime, Utc};
use orcinus_store::{OrgScope, RoutineFireRecord, RoutineFireState, audit};
use uuid::Uuid;

use crate::error::SchedulerError;

/// Enqueues an event-triggered routine fire into `routine_fires` (`R1`).
pub async fn enqueue_event_fire(
    scope: &dyn OrgScope,
    routine_id: Uuid,
    due_at: DateTime<Utc>,
) -> Result<bool, SchedulerError> {
    let routine = scope
        .routines()
        .get(routine_id)
        .await?
        .ok_or(SchedulerError::NotFound)?;
    if !routine.enabled {
        return Ok(false);
    }
    scope
        .routines()
        .record_fire(RoutineFireRecord {
            routine_id,
            org_id: scope.org_id(),
            due_at: audit::normalize_timestamp(due_at),
            run_id: None,
            state: RoutineFireState::Pending,
            attempt: 0,
            claimed_by: None,
            claim_expires_at: None,
            next_attempt_at: None,
        })
        .await
        .map_err(SchedulerError::from)
}
