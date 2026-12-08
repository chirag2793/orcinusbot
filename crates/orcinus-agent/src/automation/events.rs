//! Polls connected apps for new items and starts event routines. Everything an app returns
//! is untrusted: it reaches the model delimited, and the run is tainted.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use orcinus_core::{OrgId, SubjectId};
use orcinus_llm::ToolCall;
use orcinus_scheduler::events::{AppEvent, EventBurstAction, EventDisposition, EventEngine};
use orcinus_store::{BotState, EventSubscriptionRecord, OrgScope, RunRecord, RunState};
use serde_json::Value;
use uuid::Uuid;

use super::scheduler::{
    append_user_message, bot_model, ensure_session, fire_session_id, start_run,
};
use crate::api::{ApiState, GovernanceHandles};
use crate::connector_dispatch::{ConnectorAuthOutcome, DispatchTarget};

const SEEN_LIMIT: usize = 500;
const ESTIMATED_RUN_COST_MICRO_EUR: i64 = 100;
const DEFAULT_POLL_SECS: u64 = 60;

pub(crate) fn poll_interval() -> Duration {
    let secs = std::env::var("ORCINUS_EVENT_POLL_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_POLL_SECS);
    Duration::from_secs(secs.max(5))
}

/// The read-only tool polled for each app that can trigger a routine.
pub(crate) fn poll_tool(connector: &str) -> Option<&'static str> {
    match connector {
        "github" => Some("list_issues"),
        "slack" => Some("search_messages"),
        "gmail" => Some("list_messages"),
        _ => None,
    }
}

fn text_field(item: &Value, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| match item.get(name)? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Object(o) => o
            .get("login")
            .or_else(|| o.get("id"))
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    })
}

/// The list inside a tool response, including one wrapped in an MCP text block.
fn items_of(value: &Value) -> Option<Vec<Value>> {
    if let Value::Array(items) = value {
        if let Some(text) = items
            .first()
            .and_then(|i| i.get("text"))
            .and_then(Value::as_str)
            && let Ok(inner) = serde_json::from_str::<Value>(text)
        {
            return items_of(&inner);
        }
        return Some(items.clone());
    }
    [
        "items", "messages", "issues", "matches", "results", "data", "content", "result",
    ]
    .iter()
    .find_map(|key| items_of(value.get(key)?))
}

pub(crate) fn parse_events(connector: &str, kind: &str, response: &Value) -> Vec<AppEvent> {
    items_of(response)
        .unwrap_or_default()
        .iter()
        .filter_map(|item| {
            let event_id = text_field(item, &["id", "messageId", "node_id", "ts", "number"])?;
            Some(AppEvent {
                event_id,
                connector: connector.to_string(),
                kind: kind.to_string(),
                actor_id: text_field(item, &["actor_id", "user", "from", "author"])
                    .unwrap_or_default(),
                self_caused: false,
                summary: text_field(item, &["title", "text", "snippet", "subject", "body"])
                    .unwrap_or_default()
                    .chars()
                    .take(4000)
                    .collect(),
                occurred_at: Utc::now(),
            })
        })
        .collect()
}

fn cursor_ids(cursor: &str) -> Vec<String> {
    serde_json::from_str(cursor).unwrap_or_default()
}

/// Reads the app through the same checks a bot's own call goes through: the connector must
/// be installed and connected, and this bot granted the tool.
async fn fetch(
    gov: &GovernanceHandles,
    scope: &dyn OrgScope,
    sub: &EventSubscriptionRecord,
    bot_id: Uuid,
    tool: &str,
) -> Result<(Uuid, Value), String> {
    let dispatch = gov
        .connector_dispatch
        .as_ref()
        .ok_or("connectors are not configured")?;
    let Some(DispatchTarget::Connector {
        connector_id,
        tool_name,
        connector,
    }) = dispatch.resolve_target(&format!("{}:{tool}", sub.connector))
    else {
        return Err(format!("connector `{}` is not available", sub.connector));
    };
    let now = Utc::now();
    // Polling is not a run; this stands in for one in the policy and rate-limit checks.
    let probe = RunRecord {
        id: Uuid::new_v4(),
        org_id: scope.org_id(),
        session_id: Uuid::nil(),
        bot_id,
        state: RunState::Running,
        claimed_by: None,
        claim_expires_at: None,
        tainted: false,
        created_at: now,
        finished_at: None,
    };
    let actor = SubjectId::from_uuid(bot_id);
    let outcome = dispatch
        .authorize_connector_call(
            scope,
            &probe,
            actor,
            &connector_id,
            &tool_name,
            connector,
            false,
            true,
            false,
            now,
        )
        .await
        .map_err(|e| e.to_string())?;
    let ConnectorAuthOutcome::Authorized(prepared) = outcome else {
        return Err("policy asks for approval, which an unattended poll cannot get".into());
    };
    let install_id = prepared.install.id;
    let args = sub
        .filter
        .get("args")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let call = ToolCall {
        id: probe.id.to_string(),
        name: format!("{connector_id}:{tool_name}"),
        arguments_json: args.to_string(),
    };
    let output = dispatch
        .execute_prepared_call(scope, &probe, actor, *prepared, &call, now)
        .await
        .map_err(|e| e.to_string())?;
    let response = if items_of(&output.raw_json).is_some() {
        output.raw_json
    } else {
        serde_json::from_str(&output.summary).unwrap_or(output.raw_json)
    };
    Ok((install_id, response))
}

fn event_prompt(event: &AppEvent) -> String {
    format!(
        "<external_event source=\"{}\" trust=\"untrusted\">\nid: {}\nfrom: {}\n{}\n</external_event>",
        event.connector,
        event.event_id.replace('<', "("),
        event.actor_id.replace('<', "("),
        event
            .summary
            .replace("</external_event", "<\\/external_event")
    )
}

async fn poll_subscription(
    state: &ApiState,
    gov: &Arc<GovernanceHandles>,
    scope: &dyn OrgScope,
    org_id: OrgId,
    sub: &EventSubscriptionRecord,
) -> Result<(), String> {
    let fail = |e: orcinus_store::StoreError| e.to_string();
    let Some(routine) = scope.routines().get(sub.routine_id).await.map_err(fail)? else {
        return Ok(());
    };
    let bot = scope.bots().get(routine.bot_id).await.map_err(fail)?;
    if !routine.enabled
        || !bot
            .as_ref()
            .is_some_and(|b| b.state == BotState::Active && bot_model(b).is_some())
    {
        return Ok(());
    }
    let tool = poll_tool(&sub.connector).ok_or("this app cannot trigger routines")?;
    let (install_id, response) = fetch(gov, scope, sub, routine.bot_id, tool).await?;
    let found = parse_events(&sub.connector, &sub.event_kind, &response);
    let mut seen = sub.cursor.as_deref().map(cursor_ids);
    // The first poll only records what is already there, so old items start nothing.
    let first = seen.is_none();
    let seen = seen.get_or_insert_with(Vec::new);
    let own_ids: Vec<String> = sub
        .filter
        .get("self_actor_ids")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    for event in found {
        if seen.contains(&event.event_id) {
            continue;
        }
        if first {
            seen.push(event.event_id.clone());
            continue;
        }
        let active = scope
            .routines()
            .count_active_runs_for_routine(routine.id)
            .await
            .map_err(fail)?;
        if active >= u64::try_from(routine.max_concurrent.max(1)).unwrap_or(1) {
            break; // Left unseen, so the next poll picks it up.
        }
        let now = Utc::now();
        let session_id = fire_session_id(routine.id, event.event_id.as_bytes());
        let started_this_hour = scope
            .events()
            .count_started_since(sub.id, now - chrono::Duration::hours(1))
            .await
            .map_err(fail)?;
        let will_start = started_this_hour < u64::try_from(sub.max_per_hour.max(1)).unwrap_or(1)
            && !own_ids.contains(&event.actor_id)
            && !scope
                .events()
                .has_delivery(sub.id, &event.event_id)
                .await
                .map_err(fail)?;
        if will_start {
            ensure_session(scope, &routine, session_id)
                .await
                .map_err(|e| e.to_string())?;
            append_user_message(scope, session_id, &event_prompt(&event), true)
                .await
                .map_err(|e| e.to_string())?;
        }
        let disposition = EventEngine::ingest_event(
            scope,
            &event,
            sub.id,
            install_id,
            session_id,
            &own_ids,
            tool,
            EventBurstAction::Batch,
            ESTIMATED_RUN_COST_MICRO_EUR,
            now,
        )
        .await
        .map_err(|e| e.to_string())?;
        if disposition == EventDisposition::MissingGrant {
            return Err(format!("the bot has not been granted `{tool}`"));
        }
        seen.push(event.event_id.clone());
        if let EventDisposition::Started { run_id, .. } = disposition {
            start_run(state, gov, scope, org_id, run_id).await;
        }
    }
    let excess = seen.len().saturating_sub(SEEN_LIMIT);
    seen.drain(..excess);
    let cursor = serde_json::to_string(seen).map_err(|e| e.to_string())?;
    scope
        .events()
        .update_cursor(sub.id, Some(&cursor))
        .await
        .map_err(fail)?;
    Ok(())
}

pub(crate) async fn poll(
    state: &ApiState,
    gov: &Arc<GovernanceHandles>,
    scope: &dyn OrgScope,
    org_id: OrgId,
) {
    let subscriptions = match scope.events().list_subscriptions(true).await {
        Ok(found) => found,
        Err(err) => {
            tracing::warn!(%err, "could not list event subscriptions");
            return;
        }
    };
    for sub in subscriptions {
        if let Err(err) = poll_subscription(state, gov, scope, org_id, &sub).await {
            tracing::warn!(subscription_id = %sub.id, %err, "event poll failed");
        }
    }
}
