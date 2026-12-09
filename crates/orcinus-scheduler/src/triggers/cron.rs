use chrono::{DateTime, Utc};
use orcinus_store::{OrgScope, RoutineFireRecord, RoutineFireState, RoutineRecord, audit};
use uuid::Uuid;

use crate::catchup::compute_catchup_dues;
use crate::cron::CronSchedule;
use crate::error::SchedulerError;

/// Computes and records any due cron fires for `routine` in `(after, now]` obeying R1 + R2 + R3.
/// Returns the timestamps newly inserted into `routine_fires`.
pub async fn enqueue_cron_dues(
    scope: &dyn OrgScope,
    routine: &RoutineRecord,
    expr: &str,
    last_due: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<Vec<DateTime<Utc>>, SchedulerError> {
    if !routine.enabled {
        return Ok(Vec::new());
    }
    let sched = CronSchedule::parse(expr, &routine.tz)?;
    let dues = compute_catchup_dues(
        &sched,
        last_due,
        now,
        routine.catchup,
        usize::try_from(routine.catchup_max.max(1)).unwrap_or(1),
    )?;
    let mut inserted = Vec::new();
    for due in dues {
        let ok = scope
            .routines()
            .record_fire(RoutineFireRecord {
                routine_id: routine.id,
                org_id: scope.org_id(),
                due_at: audit::normalize_timestamp(due),
                run_id: None,
                state: RoutineFireState::Pending,
                attempt: 0,
                claimed_by: None,
                claim_expires_at: None,
                next_attempt_at: None,
            })
            .await?;
        if ok {
            inserted.push(due);
        }
    }
    Ok(inserted)
}

/// Inserts a single deterministic `routine_fires` row (`R1` duplicate guard).
pub async fn enqueue_fire_at(
    scope: &dyn OrgScope,
    routine_id: Uuid,
    due_at: DateTime<Utc>,
) -> Result<bool, SchedulerError> {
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
