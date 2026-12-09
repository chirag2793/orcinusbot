use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use orcinus_store::{OrgScope, RoutineFireRecord, RoutineRecord, RunRecord, RunState, audit};
use uuid::Uuid;

use crate::error::SchedulerError;
use crate::retry::next_retry_delay_secs;
use crate::routine::RetryPolicy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConcurrencyPolicy {
    QueueWhenFull,
    SkipWhenFull,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchOutcome {
    Started { run_id: Uuid, due_at: DateTime<Utc> },
    QueuedConcurrency { due_at: DateTime<Utc> },
    SkippedConcurrency { due_at: DateTime<Utc> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryOutcome {
    ScheduledRetry {
        attempt: i32,
        next_attempt_at: DateTime<Utc>,
    },
    TerminalFailed {
        attempt: i32,
    },
}

/// Decides which conversation a fire runs in, and whether the run starts tainted. Called
/// before the run row exists, so no executor can see a run without its prompt.
#[async_trait]
pub trait FirePreparer: Send + Sync {
    async fn prepare(
        &self,
        scope: &dyn OrgScope,
        routine: &RoutineRecord,
        fire: &RoutineFireRecord,
    ) -> Result<(Uuid, bool), SchedulerError>;
}

struct FixedSession(Uuid);

#[async_trait]
impl FirePreparer for FixedSession {
    async fn prepare(
        &self,
        _scope: &dyn OrgScope,
        _routine: &RoutineRecord,
        _fire: &RoutineFireRecord,
    ) -> Result<(Uuid, bool), SchedulerError> {
        Ok((self.0, false))
    }
}

pub struct ClaimEngine;

impl ClaimEngine {
    /// Atomically claims the next due fire (`SKIP LOCKED` in PG / `BEGIN IMMEDIATE` in SQLite),
    /// checks `max_concurrent`, and creates a `RunRecord` on dispatch.
    pub async fn claim_and_dispatch(
        scope: &dyn OrgScope,
        worker_id: &str,
        session_id: Uuid,
        now: DateTime<Utc>,
        lease_ttl_secs: i64,
        concurrency: ConcurrencyPolicy,
    ) -> Result<Option<DispatchOutcome>, SchedulerError> {
        Self::claim_and_dispatch_with(
            scope,
            worker_id,
            &FixedSession(session_id),
            now,
            lease_ttl_secs,
            |_| concurrency,
        )
        .await
    }

    /// As [`Self::claim_and_dispatch`], with the session chosen per fire and the concurrency
    /// behaviour chosen per routine.
    pub async fn claim_and_dispatch_with(
        scope: &dyn OrgScope,
        worker_id: &str,
        preparer: &dyn FirePreparer,
        now: DateTime<Utc>,
        lease_ttl_secs: i64,
        concurrency: impl Fn(&RoutineRecord) -> ConcurrencyPolicy + Send,
    ) -> Result<Option<DispatchOutcome>, SchedulerError> {
        let Some(fire) = scope
            .routines()
            .claim_next_fire(worker_id, now, lease_ttl_secs)
            .await?
        else {
            return Ok(None);
        };

        let Some(routine) = scope.routines().get(fire.routine_id).await? else {
            scope
                .routines()
                .mark_fire_skipped(fire.routine_id, fire.due_at)
                .await?;
            return Ok(Some(DispatchOutcome::SkippedConcurrency {
                due_at: fire.due_at,
            }));
        };

        let active = scope
            .routines()
            .count_active_runs_for_routine(routine.id)
            .await?;
        let max_conc = u64::try_from(routine.max_concurrent.max(1)).unwrap_or(1);
        if active >= max_conc {
            match concurrency(&routine) {
                ConcurrencyPolicy::SkipWhenFull => {
                    scope
                        .routines()
                        .mark_fire_skipped(routine.id, fire.due_at)
                        .await?;
                    return Ok(Some(DispatchOutcome::SkippedConcurrency {
                        due_at: fire.due_at,
                    }));
                }
                ConcurrencyPolicy::QueueWhenFull => {
                    // Release lease cleanly without advancing attempt count so another worker
                    // retries once an active slot frees up.
                    let retry_at = audit::normalize_timestamp(now + Duration::seconds(1));
                    scope
                        .routines()
                        .schedule_fire_retry(
                            routine.id,
                            fire.due_at,
                            worker_id,
                            fire.attempt,
                            retry_at,
                        )
                        .await?;
                    return Ok(Some(DispatchOutcome::QueuedConcurrency {
                        due_at: fire.due_at,
                    }));
                }
            }
        }

        let (session_id, tainted) = preparer.prepare(scope, &routine, &fire).await?;
        let run_id = Uuid::new_v4();
        let norm_now = audit::normalize_timestamp(now);
        scope
            .runs()
            .create(RunRecord {
                id: run_id,
                org_id: scope.org_id(),
                session_id,
                bot_id: routine.bot_id,
                state: RunState::Queued,
                claimed_by: None,
                claim_expires_at: None,
                tainted,
                created_at: norm_now,
                finished_at: None,
            })
            .await?;

        let started = scope
            .routines()
            .mark_fire_started(routine.id, fire.due_at, worker_id, run_id)
            .await?;
        if !started {
            return Err(SchedulerError::InvalidConfig(
                "claimed fire lost lease before mark_fire_started".into(),
            ));
        }

        Ok(Some(DispatchOutcome::Started {
            run_id,
            due_at: fire.due_at,
        }))
    }

    /// Transitions a failed fire to retry backoff or terminal `failed`.
    pub async fn record_fire_failure(
        scope: &dyn OrgScope,
        routine: &RoutineRecord,
        fire: &RoutineFireRecord,
        worker_id: &str,
        now: DateTime<Utc>,
    ) -> Result<RetryOutcome, SchedulerError> {
        let policy = RetryPolicy::from_json(&routine.retry);
        let next_attempt = fire.attempt + 1;
        if let Some(delay_s) = next_retry_delay_secs(&policy, fire.attempt) {
            let next_at = audit::normalize_timestamp(now + Duration::seconds(delay_s as i64));
            scope
                .routines()
                .schedule_fire_retry(routine.id, fire.due_at, worker_id, next_attempt, next_at)
                .await?;
            Ok(RetryOutcome::ScheduledRetry {
                attempt: next_attempt,
                next_attempt_at: next_at,
            })
        } else {
            scope
                .routines()
                .mark_fire_failed(routine.id, fire.due_at, next_attempt)
                .await?;
            Ok(RetryOutcome::TerminalFailed {
                attempt: next_attempt,
            })
        }
    }
}
