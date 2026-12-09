use chrono::{DateTime, Duration, Utc};
use orcinus_store::{
    EventDeliveryRecord, EventDeliveryState, OrgScope, ProposalState, RoutineFireRecord,
    RoutineFireState, RunRecord, RunState, audit,
};
use uuid::Uuid;

use crate::error::SchedulerError;
use crate::events::source::{AppEvent, AwaySummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventBurstAction {
    Batch,
    Drop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventDisposition {
    Started { run_id: Uuid, tainted: bool },
    DuplicateIgnored,
    SelfCausedIgnored,
    MissingGrant,
    RateLimitedBatched,
    RateLimitedDropped,
    BudgetExceededDropped,
    SubscriptionDisabled,
}

pub struct EventEngine;

impl EventEngine {
    /// Evaluates grants, self-trigger suppression, event deduplication, rate/budget limits,
    /// and starts a tainted routine run (`FR-011`, `FR-012`, `SC-006`, `SC-007`).
    #[allow(clippy::too_many_arguments)]
    pub async fn ingest_event(
        scope: &dyn OrgScope,
        event: &AppEvent,
        subscription_id: Uuid,
        install_id: Uuid,
        session_id: Uuid,
        bot_actor_ids: &[String],
        required_tool: &str,
        on_burst: EventBurstAction,
        estimated_cost_micro_eur: i64,
        now: DateTime<Utc>,
    ) -> Result<EventDisposition, SchedulerError> {
        let norm_now = audit::normalize_timestamp(now);
        let Some(sub) = scope.events().get_subscription(subscription_id).await? else {
            return Err(SchedulerError::NotFound);
        };
        if !sub.enabled {
            return Ok(EventDisposition::SubscriptionDisabled);
        }

        // Prevent self-trigger loops (`FR-011` / `SC-006`)
        if event.self_caused || bot_actor_ids.iter().any(|id| id == &event.actor_id) {
            return Ok(EventDisposition::SelfCausedIgnored);
        }

        let Some(routine) = scope.routines().get(sub.routine_id).await? else {
            return Err(SchedulerError::NotFound);
        };
        if !routine.enabled {
            return Ok(EventDisposition::SubscriptionDisabled);
        }

        // Check duplicate event_id early before creating a RunRecord (`FR-011` / `SC-006`)
        if scope
            .events()
            .has_delivery(subscription_id, &event.event_id)
            .await?
        {
            return Ok(EventDisposition::DuplicateIgnored);
        }

        // Require active 005 connector grant before accepting events (`FR-011`)
        if !scope
            .connector_grants()
            .is_tool_granted(install_id, routine.bot_id, required_tool)
            .await?
        {
            return Ok(EventDisposition::MissingGrant);
        }

        // Rate limit per hour (`FR-012`)
        let started_hour = scope
            .events()
            .count_started_since(subscription_id, norm_now - Duration::hours(1))
            .await?;
        if started_hour >= u64::try_from(sub.max_per_hour.max(1)).unwrap_or(1) {
            let state = match on_burst {
                EventBurstAction::Batch => EventDeliveryState::Batched,
                EventBurstAction::Drop => EventDeliveryState::Dropped,
            };
            let fresh = scope
                .events()
                .record_delivery(EventDeliveryRecord {
                    subscription_id,
                    org_id: scope.org_id(),
                    event_id: event.event_id.clone(),
                    run_id: None,
                    state,
                    received_at: norm_now,
                })
                .await?;
            if !fresh {
                return Ok(EventDisposition::DuplicateIgnored);
            }
            return Ok(match on_burst {
                EventBurstAction::Batch => EventDisposition::RateLimitedBatched,
                EventBurstAction::Drop => EventDisposition::RateLimitedDropped,
            });
        }

        // Budget enforcement (`FR-012`)
        if let Some(budget_id) = routine.budget_id
            && let Some(budget) = scope.budgets().get(budget_id).await?
        {
            let rem = budget.cap_micro_eur - budget.spent_micro_eur - budget.reserved_micro_eur;
            if estimated_cost_micro_eur > rem {
                let _ = scope
                    .events()
                    .record_delivery(EventDeliveryRecord {
                        subscription_id,
                        org_id: scope.org_id(),
                        event_id: event.event_id.clone(),
                        run_id: None,
                        state: EventDeliveryState::Dropped,
                        received_at: norm_now,
                    })
                    .await?;
                return Ok(EventDisposition::BudgetExceededDropped);
            }
        }

        // Record delivery idempotently by `(subscription_id, event_id)`
        let run_id = Uuid::new_v4();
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
                // External event content is ALWAYS tainted (`FR-012`)
                tainted: true,
                created_at: norm_now,
                finished_at: None,
            })
            .await?;

        let fresh = scope
            .events()
            .record_delivery(EventDeliveryRecord {
                subscription_id,
                org_id: scope.org_id(),
                event_id: event.event_id.clone(),
                run_id: Some(run_id),
                state: EventDeliveryState::Started,
                received_at: norm_now,
            })
            .await?;
        if !fresh {
            // Roll back run state cleanly on duplicate redelivery
            let _ = scope
                .runs()
                .update_state(run_id, RunState::Cancelled, true, Some(norm_now))
                .await?;
            return Ok(EventDisposition::DuplicateIgnored);
        }

        let _ = scope
            .routines()
            .record_fire(RoutineFireRecord {
                routine_id: routine.id,
                org_id: scope.org_id(),
                due_at: norm_now,
                run_id: Some(run_id),
                state: RoutineFireState::Started,
                attempt: 0,
                claimed_by: None,
                claim_expires_at: None,
                next_attempt_at: None,
            })
            .await?;

        Ok(EventDisposition::Started {
            run_id,
            tainted: true,
        })
    }
}

/// Builds the "while you were away" summary for time-away review (`US7` acceptance #4).
pub async fn summarize_away_activity(
    scope: &dyn OrgScope,
    subscription_id: Uuid,
    since: DateTime<Utc>,
) -> Result<AwaySummary, SchedulerError> {
    let deliveries = scope
        .events()
        .list_deliveries(subscription_id, Some(since))
        .await?;
    let mut started_runs = 0usize;
    let mut batched_events = 0usize;
    let mut dropped_events = 0usize;
    for d in deliveries {
        match d.state {
            EventDeliveryState::Started => started_runs += 1,
            EventDeliveryState::Batched => batched_events += 1,
            EventDeliveryState::Dropped => dropped_events += 1,
        }
    }
    let waiting_proposals = scope
        .proposals()
        .list_proposals(None, Some(ProposalState::Open))
        .await?
        .len();
    Ok(AwaySummary {
        started_runs,
        batched_events,
        dropped_events,
        waiting_proposals,
    })
}
