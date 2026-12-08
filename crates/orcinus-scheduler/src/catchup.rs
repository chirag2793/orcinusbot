use std::collections::VecDeque;

use chrono::{DateTime, Utc};
use orcinus_store::RoutineCatchup;

use crate::cron::CronSchedule;
use crate::error::SchedulerError;

/// A bound on how far a long outage is walked: more than a year of minute-by-minute fires.
const WALK_LIMIT: usize = 600_000;

/// Computes due timestamps in `(last_due, now]` according to `R3` catch-up policy:
/// - `Skip`: returns `[]`
/// - `RunOnce`: returns at most `[latest_due]`
/// - `RunAll`: returns the latest `catchup_max.max(1)` dues, oldest first
///
/// The limit keeps the latest fires, so the next call resumes after them and nothing older
/// is replayed later.
pub fn compute_catchup_dues(
    schedule: &CronSchedule,
    last_due: DateTime<Utc>,
    now: DateTime<Utc>,
    policy: RoutineCatchup,
    catchup_max: usize,
) -> Result<Vec<DateTime<Utc>>, SchedulerError> {
    let keep = match policy {
        RoutineCatchup::Skip => return Ok(Vec::new()),
        RoutineCatchup::RunOnce => 1,
        RoutineCatchup::RunAll => catchup_max.max(1),
    };

    let mut dues = VecDeque::new();
    let mut cursor = last_due;
    for _ in 0..WALK_LIMIT {
        let Some(next) = schedule.next_due(cursor)? else {
            break;
        };
        if next > now {
            break;
        }
        if dues.len() == keep {
            dues.pop_front();
        }
        dues.push_back(next);
        cursor = next;
    }
    Ok(dues.into())
}
