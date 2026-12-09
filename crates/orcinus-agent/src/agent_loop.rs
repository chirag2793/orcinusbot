use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use chrono::{Duration as ChronoDuration, Utc};
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use orcinus_approvals::decision::{compute_request_hash, verify_decision_signature};
use orcinus_approvals::policy::{
    InitiatorKind, PolicyDecision, PolicyEffect, PolicyInput, RiskClass, evaluate,
};
use orcinus_approvals::queue::{ApprovalRequestInput, ApprovalService};
use orcinus_core::{ActorId, SandboxId, SubjectId};
use orcinus_llm::budget::{BudgetService, OnCapAction, ReserveOutcome};
use orcinus_llm::residency::decide_and_audit_provider_from_store;
use orcinus_llm::{
    ChatMessage, Delta, FinishReason, LlmError, LlmProvider, PriceTable, ProviderCallContext, Role,
    TokenUsage, ToolCall, ToolDefinition, stream_with_guard, usage_from_response,
};
use orcinus_store::{MessageRole, NewAudit, OrgScope, RunState, RunStepRecord, UsageRecord};
use orcinus_tools::rehydrate::rehydrate_text;
use orcinus_tools::tokenize::Tokenizer;
use orcinus_vault::VaultService;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::checkpoint::{
    RecoveryAction, StepIntent, StepKind, StepResult, classify_step_on_resume,
};
use crate::connector_dispatch::{
    ConnectorAuthOutcome, ConnectorDispatchContext, DispatchTarget, PreparedConnectorCall,
};
use crate::context::{AgentEvent, build_completion_request};
use crate::error::AgentError;
use crate::lease::ControlLeaseService;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolOutput {
    pub summary: String,
    pub raw_json: serde_json::Value,
    pub idempotent: bool,
    pub tainted: bool,
}

#[async_trait]
pub trait ToolExecutor: Send + Sync {
    fn definitions(&self) -> Vec<ToolDefinition>;
    fn is_idempotent(&self, tool_name: &str) -> bool;
    async fn execute(
        &self,
        call: &ToolCall,
        idempotency_key: &str,
    ) -> Result<ToolOutput, AgentError>;
}

#[derive(Debug, Clone)]
pub struct RunConfig {
    pub worker_id: String,
    pub provider_ctx: ProviderCallContext,
    pub model: String,
    pub system_prompt: Option<String>,
    pub max_steps: u32,
    pub sandbox_id: Option<SandboxId>,
}

fn wire_tool_name(name: &str) -> String {
    name.replacen(':', "__", 1)
}

fn internal_tool_name(name: String) -> String {
    name.replacen("__", ":", 1)
}

/// Governance options controlling `003` policy, taint-gated approvals, tokenization, verification, and `005` connector dispatch.
#[derive(Clone, Default)]
pub struct GovernanceContext {
    pub enforce_policy: bool,
    pub approval_verifying_key: Option<Vec<u8>>,
    pub approval_ttl_secs: i64,
    pub vault: Option<Arc<VaultService>>,
    pub local_llm_egress: bool,
    pub connector_dispatch: Option<Arc<ConnectorDispatchContext>>,
}

impl GovernanceContext {
    #[must_use]
    pub fn legacy_unrestricted() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn enforced(approval_verifying_key: Option<Vec<u8>>) -> Self {
        Self {
            enforce_policy: true,
            approval_verifying_key,
            approval_ttl_secs: 900,
            vault: None,
            local_llm_egress: false,
            connector_dispatch: None,
        }
    }

    #[must_use]
    pub fn with_vault_tokenization(
        mut self,
        vault: Arc<VaultService>,
        local_llm_egress: bool,
    ) -> Self {
        self.vault = Some(vault);
        self.local_llm_egress = local_llm_egress;
        self
    }

    #[must_use]
    pub fn with_connector_dispatch(mut self, dispatch: Arc<ConnectorDispatchContext>) -> Self {
        self.connector_dispatch = Some(dispatch);
        self
    }
}

enum ApprovalCheckOutcome {
    Approved(PolicyDecision),
    Suspended,
}

#[allow(clippy::too_many_arguments)]
async fn check_or_request_approval(
    scope: &dyn orcinus_store::OrgScope,
    gov: &GovernanceContext,
    run_id: Uuid,
    bot_id: Uuid,
    step_no: u32,
    tc: &ToolCall,
    risk_class: RiskClass,
    origin: Option<String>,
    run_tainted: bool,
    events: &Option<mpsc::UnboundedSender<AgentEvent>>,
    now: chrono::DateTime<Utc>,
) -> Result<ApprovalCheckOutcome, AgentError> {
    let req_hash = compute_request_hash(
        run_id,
        step_no as i32,
        &tc.name,
        tc.arguments_json.as_bytes(),
        origin.as_deref(),
        run_tainted,
    );
    let existing_approvals = scope.approvals().list_by_run(run_id).await?;
    let matching = existing_approvals
        .into_iter()
        .rfind(|a| a.step_no == step_no as i32 && a.request_hash == req_hash);
    match matching {
        Some(appr) if appr.state == "approved" => {
            if let Some(vk) = gov.approval_verifying_key.as_deref() {
                verify_decision_signature(vk, &appr).map_err(|e| {
                    AgentError::PolicyDenied(format!("invalid approval signature: {e}"))
                })?;
            }
            Ok(ApprovalCheckOutcome::Approved(PolicyDecision {
                effect: PolicyEffect::Allow,
                risk_class,
                matched_rule_ids: vec![appr.id],
                reason: "human approved".into(),
            }))
        }
        Some(appr)
            if appr.state == "denied" || appr.state == "expired" || appr.expires_at <= now =>
        {
            scope
                .runs()
                .update_state(run_id, RunState::Failed, run_tainted, Some(Utc::now()))
                .await?;
            Err(AgentError::PolicyDenied(
                "approval denied or expired".into(),
            ))
        }
        Some(_) => {
            scope
                .runs()
                .update_state(run_id, RunState::SuspendedApproval, run_tainted, None)
                .await?;
            emit(
                events,
                AgentEvent::RunState {
                    run_id,
                    state: RunState::SuspendedApproval,
                    reason: Some("awaiting_approval".into()),
                },
            );
            Ok(ApprovalCheckOutcome::Suspended)
        }
        None => {
            let ttl_secs = if gov.approval_ttl_secs > 0 {
                gov.approval_ttl_secs
            } else {
                900
            };
            ApprovalService::request_approval(
                scope,
                ApprovalRequestInput {
                    run_id,
                    step_no: step_no as i32,
                    request_hash: req_hash,
                    summary: format!(
                        "Execute tool `{}` (risk={})",
                        tc.name,
                        risk_class.as_db_str()
                    ),
                    risk_class: risk_class.as_db_str().into(),
                    origin,
                    tainted: run_tainted,
                    ttl: ChronoDuration::seconds(ttl_secs),
                    actor: SubjectId::from_uuid(bot_id),
                    now,
                },
            )
            .await
            .map_err(|e| AgentError::PolicyDenied(e.to_string()))?;
            scope
                .runs()
                .update_state(run_id, RunState::SuspendedApproval, run_tainted, None)
                .await?;
            emit(
                events,
                AgentEvent::RunState {
                    run_id,
                    state: RunState::SuspendedApproval,
                    reason: Some("awaiting_approval".into()),
                },
            );
            Ok(ApprovalCheckOutcome::Suspended)
        }
    }
}

fn extract_origin_hint(args_json: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(args_json).ok()?;
    val.get("origin")
        .or_else(|| val.get("url"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

static SECRET_RE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        Regex::new(
            r#"(?i)("(?:api_?key|secret|token|password|authorization|credential)"\s*:\s*)"[^"]*""#,
        )
        .unwrap(),
        Regex::new(r"\b(?:sk|rk|pk)-[A-Za-z0-9_\-]{6,}\b").unwrap(),
        Regex::new(r"(?i)bearer\s+[A-Za-z0-9_\-.=]{6,}").unwrap(),
    ]
});

/// Masks secrets/tokens before emitting trace events or storing summaries in event logs.
#[must_use]
pub fn redact_tool_args(raw_json: &str) -> String {
    let mut out = SECRET_RE[0]
        .replace_all(raw_json, "$1\"[REDACTED]\"")
        .to_string();
    out = SECRET_RE[1].replace_all(&out, "[REDACTED]").to_string();
    out = SECRET_RE[2]
        .replace_all(&out, "Bearer [REDACTED]")
        .to_string();
    out
}

fn emit(tx: &Option<mpsc::UnboundedSender<AgentEvent>>, ev: AgentEvent) {
    if let Some(sender) = tx {
        let _ = sender.send(ev);
    }
}

fn run_audit_hmac(run_id: Uuid, label: &str) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(b"orcinus-run-audit-salt-v1")
        .expect("static salt valid");
    mac.update(run_id.as_bytes());
    mac.update(label.as_bytes());
    mac.finalize().into_bytes().into()
}

fn append_replay_result(replay: &mut Vec<ChatMessage>, res: &StepResult) {
    if !res.assistant_text.is_empty() || !res.tool_calls.is_empty() {
        replay.push(ChatMessage {
            role: Role::Assistant,
            content: res.assistant_text.clone(),
            tool_call_id: None,
            tool_calls: res.tool_calls.clone(),
        });
    }
    if let Some(out) = &res.tool_output {
        replay.push(ChatMessage {
            role: Role::Tool,
            content: out.summary.clone(),
            tool_call_id: res.tool_calls.first().map(|c| c.id.clone()),
            tool_calls: vec![],
        });
    }
}

async fn check_cancel_or_lease(
    scope: &dyn OrgScope,
    run_id: Uuid,
    tainted: bool,
    sandbox_id: Option<SandboxId>,
    cancel: &CancellationToken,
    events: &Option<mpsc::UnboundedSender<AgentEvent>>,
) -> Result<Option<RunState>, AgentError> {
    if cancel.is_cancelled() {
        scope
            .runs()
            .update_state(run_id, RunState::Cancelled, tainted, Some(Utc::now()))
            .await?;
        emit(
            events,
            AgentEvent::RunState {
                run_id,
                state: RunState::Cancelled,
                reason: Some("cancelled".into()),
            },
        );
        return Ok(Some(RunState::Cancelled));
    }

    if let Some(sbx) = sandbox_id
        && ControlLeaseService::is_active(scope, sbx, Utc::now()).await?
    {
        scope
            .runs()
            .update_state(run_id, RunState::PausedLease, tainted, None)
            .await?;
        emit(
            events,
            AgentEvent::RunState {
                run_id,
                state: RunState::PausedLease,
                reason: Some("human holds control lease".into()),
            },
        );
        return Ok(Some(RunState::PausedLease));
    }

    Ok(None)
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_or_resume_run(
    scope: &dyn OrgScope,
    provider: &dyn LlmProvider,
    tools: &dyn ToolExecutor,
    run_id: Uuid,
    cfg: &RunConfig,
    price_table: &PriceTable,
    events: Option<mpsc::UnboundedSender<AgentEvent>>,
    cancel: CancellationToken,
) -> Result<RunState, AgentError> {
    execute_or_resume_run_governed(
        scope,
        provider,
        tools,
        run_id,
        cfg,
        price_table,
        events,
        cancel,
        &GovernanceContext::legacy_unrestricted(),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_or_resume_run_governed(
    scope: &dyn OrgScope,
    provider: &dyn LlmProvider,
    tools: &dyn ToolExecutor,
    run_id: Uuid,
    cfg: &RunConfig,
    price_table: &PriceTable,
    events: Option<mpsc::UnboundedSender<AgentEvent>>,
    cancel: CancellationToken,
    gov: &GovernanceContext,
) -> Result<RunState, AgentError> {
    let run = scope
        .runs()
        .get(run_id)
        .await?
        .ok_or(AgentError::RunNotFound(run_id))?;

    let mut run_tainted = run.tainted;
    scope
        .runs()
        .update_state(run_id, RunState::Running, run_tainted, None)
        .await?;
    emit(
        &events,
        AgentEvent::RunState {
            run_id,
            state: RunState::Running,
            reason: None,
        },
    );

    // Phase 1: Replay prior completed checkpoints and detect any in-flight step
    let existing = scope.steps().list_steps(run_id).await?;
    let mut replay_msgs: Vec<ChatMessage> = Vec::new();
    let mut pending_calls: Vec<ToolCall> = Vec::new();
    let mut pending_idem: Option<(RunStepRecord, StepIntent)> = None;
    let mut next_step_no: u32 = 1;

    for step in existing {
        next_step_no = next_step_no.max(step.step_no + 1);
        match classify_step_on_resume(&step, scope)? {
            RecoveryAction::SkipCompleted(res) => {
                run_tainted |= res.tainted;
                append_replay_result(&mut replay_msgs, &res);
                if let Some(out) = &res.tool_output {
                    if let Some(tc) = res.tool_calls.first() {
                        pending_calls.retain(|c| c.id != tc.id);
                    }
                    let _ = out;
                } else {
                    pending_calls = res.tool_calls;
                }
            }
            RecoveryAction::PauseNeedsAttention(_, intent) => {
                let reason = format!(
                    "non-idempotent step {} ({:?}) interrupted before commit",
                    step.step_no, intent.kind
                );
                scope
                    .runs()
                    .update_state(run_id, RunState::NeedsAttention, run_tainted, None)
                    .await?;
                let _ = scope
                    .audit()
                    .append(NewAudit {
                        id: None,
                        actor_uuid: ActorId::from_uuid(run.bot_id),
                        action_class: "run.needs_attention".into(),
                        payload_hmac: run_audit_hmac(run_id, &reason),
                        created_at: None,
                    })
                    .await;
                emit(
                    &events,
                    AgentEvent::RunState {
                        run_id,
                        state: RunState::NeedsAttention,
                        reason: Some(reason),
                    },
                );
                return Ok(RunState::NeedsAttention);
            }
            RecoveryAction::RetryIdempotent(rec, intent) => {
                pending_idem = Some((rec, intent));
                break;
            }
        }
    }

    // Phase 2: Complete any in-flight idempotent step WITHOUT writing a duplicate step row
    if let Some((rec, intent)) = pending_idem {
        if let Some(stopped) =
            check_cancel_or_lease(scope, run_id, run_tainted, cfg.sandbox_id, &cancel, &events)
                .await?
        {
            return Ok(stopped);
        }
        if intent.kind == StepKind::ToolCall
            && let Some(tc) = intent.tool_call
        {
            let out = tools.execute(&tc, &rec.idempotency_key).await?;
            run_tainted |= out.tainted;
            emit(
                &events,
                AgentEvent::ToolResult {
                    run_id,
                    call_id: tc.id.clone(),
                    tool: tc.name.clone(),
                    summary_redacted: redact_tool_args(&out.summary),
                    tainted: out.tainted,
                },
            );
            let res = StepResult {
                assistant_text: String::new(),
                tool_calls: vec![tc],
                tool_output: Some(out),
                tainted: run_tainted,
            };
            let res_enc = scope.seal_interim(&serde_json::to_vec(&res).unwrap())?;
            scope
                .steps()
                .record_result(run_id, rec.step_no, res_enc, Utc::now())
                .await?;
            append_replay_result(&mut replay_msgs, &res);
        }
    }

    // Phase 3: Checkpointed agent loop
    let mut tool_defs = tools.definitions();
    if let Some(cd) = gov.connector_dispatch.as_ref() {
        for def in cd.tool_definitions_for_bot(scope, run.bot_id).await? {
            if !tool_defs.iter().any(|existing| existing.name == def.name) {
                tool_defs.push(def);
            }
        }
    }
    let max_steps = cfg.max_steps.max(1);
    while next_step_no <= max_steps {
        if let Some(stopped) =
            check_cancel_or_lease(scope, run_id, run_tainted, cfg.sandbox_id, &cancel, &events)
                .await?
        {
            return Ok(stopped);
        }

        // Execute queued tool calls sequentially with step intent/result checkpoints
        if let Some(mut tc) = pending_calls.first().cloned() {
            let step_no = next_step_no;
            let now = Utc::now();
            let mut approved_decision: Option<PolicyDecision> = None;
            let mut prepared_connector: Option<(
                Arc<ConnectorDispatchContext>,
                PreparedConnectorCall,
            )> = None;
            let mut dispatch_search: Option<Arc<ConnectorDispatchContext>> = None;
            let mut is_idem = tools.is_idempotent(&tc.name);

            if let Some(cd) = gov.connector_dispatch.as_ref()
                && let Some(target) = cd.resolve_target(&tc.name)
            {
                match target {
                    DispatchTarget::Connector {
                        connector_id,
                        tool_name,
                        connector,
                    } => {
                        let actor = SubjectId::from_uuid(run.bot_id);
                        match cd
                            .authorize_connector_call(
                                scope,
                                &run,
                                actor,
                                &connector_id,
                                &tool_name,
                                Arc::clone(&connector),
                                run_tainted,
                                gov.enforce_policy,
                                false,
                                now,
                            )
                            .await
                        {
                            Ok(ConnectorAuthOutcome::Authorized(prepared)) => {
                                is_idem = prepared.classified.idempotent;
                                approved_decision = Some(prepared.decision.clone());
                                prepared_connector = Some((Arc::clone(cd), *prepared));
                            }
                            Ok(ConnectorAuthOutcome::ApprovalRequired {
                                risk_class,
                                origin,
                                reason: _,
                            }) => {
                                let eff_origin = extract_origin_hint(&tc.arguments_json).or(origin);
                                match check_or_request_approval(
                                    scope,
                                    gov,
                                    run_id,
                                    run.bot_id,
                                    step_no,
                                    &tc,
                                    risk_class,
                                    eff_origin,
                                    run_tainted,
                                    &events,
                                    now,
                                )
                                .await?
                                {
                                    ApprovalCheckOutcome::Suspended => {
                                        return Ok(RunState::SuspendedApproval);
                                    }
                                    ApprovalCheckOutcome::Approved(app_dec) => {
                                        match cd
                                            .authorize_connector_call(
                                                scope,
                                                &run,
                                                actor,
                                                &connector_id,
                                                &tool_name,
                                                connector,
                                                run_tainted,
                                                gov.enforce_policy,
                                                true,
                                                now,
                                            )
                                            .await
                                        {
                                            Ok(ConnectorAuthOutcome::Authorized(prepared)) => {
                                                is_idem = prepared.classified.idempotent;
                                                approved_decision = Some(app_dec);
                                                prepared_connector =
                                                    Some((Arc::clone(cd), *prepared));
                                            }
                                            Ok(ConnectorAuthOutcome::ApprovalRequired {
                                                reason,
                                                ..
                                            }) => {
                                                return Err(AgentError::PolicyDenied(reason));
                                            }
                                            Err(err) => {
                                                scope
                                                    .runs()
                                                    .update_state(
                                                        run_id,
                                                        RunState::Failed,
                                                        run_tainted,
                                                        Some(Utc::now()),
                                                    )
                                                    .await?;
                                                return Err(err);
                                            }
                                        }
                                    }
                                }
                            }
                            Err(err) => {
                                scope
                                    .runs()
                                    .update_state(
                                        run_id,
                                        RunState::Failed,
                                        run_tainted,
                                        Some(Utc::now()),
                                    )
                                    .await?;
                                return Err(err);
                            }
                        }
                    }
                    DispatchTarget::Search { .. } => {
                        is_idem = true;
                        if gov.enforce_policy {
                            let origin = extract_origin_hint(&tc.arguments_json);
                            let rules = scope
                                .policy_rules()
                                .list_applicable(Some(run.bot_id), now)
                                .await?;
                            let dec = evaluate(
                                &rules,
                                &PolicyInput {
                                    org_id: scope.org_id(),
                                    bot_id: run.bot_id,
                                    tool_name: tc.name.clone(),
                                    risk_class: Some(RiskClass::Read),
                                    origin: origin.clone(),
                                    tainted: run_tainted,
                                    initiator: InitiatorKind::Bot,
                                    now,
                                },
                            );
                            match dec.effect {
                                PolicyEffect::Deny => {
                                    scope
                                        .runs()
                                        .update_state(
                                            run_id,
                                            RunState::Failed,
                                            run_tainted,
                                            Some(Utc::now()),
                                        )
                                        .await?;
                                    return Err(AgentError::PolicyDenied(dec.reason));
                                }
                                PolicyEffect::Ask => {
                                    match check_or_request_approval(
                                        scope,
                                        gov,
                                        run_id,
                                        run.bot_id,
                                        step_no,
                                        &tc,
                                        dec.risk_class,
                                        origin,
                                        run_tainted,
                                        &events,
                                        now,
                                    )
                                    .await?
                                    {
                                        ApprovalCheckOutcome::Suspended => {
                                            return Ok(RunState::SuspendedApproval);
                                        }
                                        ApprovalCheckOutcome::Approved(app_dec) => {
                                            approved_decision = Some(app_dec);
                                        }
                                    }
                                }
                                PolicyEffect::Allow => {
                                    approved_decision = Some(dec);
                                }
                            }
                        }
                        dispatch_search = Some(Arc::clone(cd));
                    }
                }
            } else if gov.enforce_policy {
                let origin = extract_origin_hint(&tc.arguments_json);
                let rules = scope
                    .policy_rules()
                    .list_applicable(Some(run.bot_id), now)
                    .await?;
                let dec = evaluate(
                    &rules,
                    &PolicyInput {
                        org_id: scope.org_id(),
                        bot_id: run.bot_id,
                        tool_name: tc.name.clone(),
                        // Remembering writes only the bot's own memory, where anything
                        // untrusted waits for the owner.
                        // Starting a task changes nothing outside; its own steps are
                        // checked like any other.
                        risk_class: (tc.name == crate::automation::run_context::REMEMBER_TOOL
                            || tc.name == crate::tasks::START_TASK_TOOL)
                            .then_some(RiskClass::Read),
                        origin: origin.clone(),
                        tainted: run_tainted,
                        initiator: InitiatorKind::Bot,
                        now,
                    },
                );
                match dec.effect {
                    PolicyEffect::Deny => {
                        let _ = scope
                            .audit()
                            .append(NewAudit {
                                id: None,
                                actor_uuid: ActorId::from_uuid(run.bot_id),
                                action_class: "policy.denied".into(),
                                payload_hmac: run_audit_hmac(run_id, &tc.name),
                                created_at: None,
                            })
                            .await;
                        scope
                            .runs()
                            .update_state(run_id, RunState::Failed, run_tainted, Some(Utc::now()))
                            .await?;
                        return Err(AgentError::PolicyDenied(dec.reason));
                    }
                    PolicyEffect::Ask => {
                        match check_or_request_approval(
                            scope,
                            gov,
                            run_id,
                            run.bot_id,
                            step_no,
                            &tc,
                            dec.risk_class,
                            origin,
                            run_tainted,
                            &events,
                            now,
                        )
                        .await?
                        {
                            ApprovalCheckOutcome::Suspended => {
                                return Ok(RunState::SuspendedApproval);
                            }
                            ApprovalCheckOutcome::Approved(app_dec) => {
                                approved_decision = Some(app_dec);
                            }
                        }
                    }
                    PolicyEffect::Allow => {
                        approved_decision = Some(dec);
                    }
                }
            }

            // Shown in the trace: what the model asked for, before private values go back in.
            let args_shown = redact_tool_args(&tc.arguments_json);
            if let (Some(vault), Some(dec)) = (gov.vault.as_deref(), approved_decision.as_ref()) {
                tc.arguments_json = rehydrate_text(scope, vault, run_id, &tc.arguments_json, dec)
                    .await
                    .map_err(|e| AgentError::PolicyDenied(e.to_string()))?;
            } else {
                let _ = RiskClass::Read;
            }

            pending_calls.remove(0);
            next_step_no += 1;
            let idem_key = format!("{run_id}:{step_no}");

            let intent = StepIntent {
                kind: StepKind::ToolCall,
                model: cfg.model.clone(),
                tool_call: Some(tc.clone()),
            };
            let intent_enc = scope.seal_interim(&serde_json::to_vec(&intent).unwrap())?;
            scope
                .steps()
                .record_intent(RunStepRecord {
                    run_id,
                    org_id: scope.org_id(),
                    step_no,
                    kind: "tool_call".into(),
                    idempotency_key: idem_key.clone(),
                    idempotent: is_idem,
                    intent_enc,
                    result_enc: None,
                    started_at: Utc::now(),
                    finished_at: None,
                })
                .await?;

            emit(
                &events,
                AgentEvent::ToolCall {
                    run_id,
                    call_id: tc.id.clone(),
                    tool: tc.name.clone(),
                    args_redacted: args_shown,
                },
            );

            let out = if let Some((cd, prepared)) = prepared_connector {
                let mut conn_out = cd
                    .execute_prepared_call(
                        scope,
                        &run,
                        SubjectId::from_uuid(run.bot_id),
                        prepared,
                        &tc,
                        Utc::now(),
                    )
                    .await?;
                conn_out.tainted = true;
                conn_out
            } else if let Some(cd) = dispatch_search {
                let mut search_out = cd.execute_search_call(&tc).await?;
                search_out.tainted = true;
                search_out
            } else {
                tools.execute(&tc, &idem_key).await?
            };
            run_tainted |= out.tainted;
            let summary_redacted = redact_tool_args(&out.summary);
            emit(
                &events,
                AgentEvent::ToolResult {
                    run_id,
                    call_id: tc.id.clone(),
                    tool: tc.name.clone(),
                    summary_redacted: summary_redacted.clone(),
                    tainted: out.tainted,
                },
            );

            let msg_enc = scope.seal_interim(summary_redacted.as_bytes())?;
            let _ = scope
                .messages()
                .append(
                    run.session_id,
                    orcinus_core::SubjectId::from_uuid(run.bot_id),
                    MessageRole::Tool,
                    msg_enc,
                    "org_interim_kek_v1",
                    true,
                )
                .await?;

            let res = StepResult {
                assistant_text: String::new(),
                tool_calls: vec![tc],
                tool_output: Some(out),
                tainted: run_tainted,
            };
            let res_enc = scope.seal_interim(&serde_json::to_vec(&res).unwrap())?;
            scope
                .steps()
                .record_result(run_id, step_no, res_enc, Utc::now())
                .await?;
            append_replay_result(&mut replay_msgs, &res);
            continue;
        }

        // Otherwise execute next LLM completion step
        let step_no = next_step_no;
        next_step_no += 1;
        let idem_key = format!("{run_id}:{step_no}");
        let intent = StepIntent {
            kind: StepKind::LlmCall,
            model: cfg.model.clone(),
            tool_call: None,
        };
        let intent_enc = scope.seal_interim(&serde_json::to_vec(&intent).unwrap())?;
        scope
            .steps()
            .record_intent(RunStepRecord {
                run_id,
                org_id: scope.org_id(),
                step_no,
                kind: "llm_call".into(),
                idempotency_key: idem_key,
                idempotent: true,
                intent_enc,
                result_enc: None,
                started_at: Utc::now(),
                finished_at: None,
            })
            .await?;

        let mut req = build_completion_request(
            scope,
            run.session_id,
            cfg.model.clone(),
            cfg.system_prompt.clone(),
            tool_defs.clone(),
            &replay_msgs,
        )
        .await?;

        if let Some(vault) = gov.vault.as_deref()
            && !gov.local_llm_egress
        {
            let now = Utc::now();
            let sess = scope.sessions().get(run.session_id).await?;
            let subj = sess
                .map(|s| s.subject_id)
                .unwrap_or_else(|| SubjectId::from_uuid(run.bot_id));
            let expires_at = now + ChronoDuration::hours(24);
            for msg in &mut req.messages {
                if !msg.content.is_empty() {
                    msg.content = Tokenizer::tokenize_and_persist(
                        scope,
                        vault,
                        run_id,
                        subj,
                        &msg.content,
                        expires_at,
                        now,
                    )
                    .await
                    .map_err(|e| AgentError::PolicyDenied(e.to_string()))?;
                }
                for tc in &mut msg.tool_calls {
                    if !tc.arguments_json.is_empty() {
                        tc.arguments_json = Tokenizer::tokenize_and_persist(
                            scope,
                            vault,
                            run_id,
                            subj,
                            &tc.arguments_json,
                            expires_at,
                            now,
                        )
                        .await
                        .map_err(|e| AgentError::PolicyDenied(e.to_string()))?;
                    }
                }
            }
            if let Some(sys) = req.system.as_mut() {
                *sys = Tokenizer::tokenize_and_persist(
                    scope, vault, run_id, subj, sys, expires_at, now,
                )
                .await
                .map_err(|e| AgentError::PolicyDenied(e.to_string()))?;
            }
        }

        // Model APIs reject `:` in tool names. Only the request uses the wire form; policy,
        // approvals, audit and history keep `connector:tool`.
        for def in &mut req.tools {
            def.name = wire_tool_name(&def.name);
        }
        for tc in req.messages.iter_mut().flat_map(|m| &mut m.tool_calls) {
            tc.name = wire_tool_name(&tc.name);
        }

        if gov.enforce_policy && cfg.provider_ctx.waiver.is_none() {
            let pid = serde_json::to_string(&provider.kind())
                .unwrap_or_default()
                .trim_matches('"')
                .to_string();
            decide_and_audit_provider_from_store(
                scope,
                cfg.provider_ctx.org_residency,
                &pid,
                provider.metadata(),
                ActorId::from_uuid(run.bot_id),
                Utc::now(),
            )
            .await?;
        }

        let mut held_reservations: Vec<Uuid> = Vec::new();
        if gov.enforce_policy {
            let budgets = scope.budgets().list().await?;
            let now_b = Utc::now();
            let subj_b = SubjectId::from_uuid(run.bot_id);
            for b in budgets.into_iter().filter(|b| {
                b.scope == "org"
                    || (b.scope == "bot" && b.scope_id == Some(run.bot_id))
                    || (b.scope == "session" && b.scope_id == Some(run.session_id))
            }) {
                let est = 100i64;
                match BudgetService::reserve(scope, b.id, run_id, est, subj_b, now_b)
                    .await
                    .map_err(AgentError::Llm)?
                {
                    ReserveOutcome::Reserved(rec) => held_reservations.push(rec.id),
                    ReserveOutcome::CapReached { action, .. } => match action {
                        OnCapAction::Stop => {
                            for rid in &held_reservations {
                                let _ = BudgetService::release(scope, *rid).await;
                            }
                            scope
                                .runs()
                                .update_state(run_id, RunState::Failed, run_tainted, Some(now_b))
                                .await?;
                            return Err(AgentError::Llm(LlmError::BudgetCapReached {
                                budget_id: b.id,
                                action: "stop".into(),
                            }));
                        }
                        OnCapAction::Ask => {
                            let req_hash = compute_request_hash(
                                run_id,
                                step_no as i32,
                                "budget.cap",
                                b.id.as_bytes(),
                                None,
                                run_tainted,
                            );
                            let existing_approvals = scope.approvals().list_by_run(run_id).await?;
                            let approved = existing_approvals
                                .iter()
                                .rfind(|a| {
                                    a.step_no == step_no as i32 && a.request_hash == req_hash
                                })
                                .is_some_and(|a| a.state == "approved");
                            if !approved {
                                for rid in &held_reservations {
                                    let _ = BudgetService::release(scope, *rid).await;
                                }
                                let ttl_secs = if gov.approval_ttl_secs > 0 {
                                    gov.approval_ttl_secs
                                } else {
                                    900
                                };
                                ApprovalService::request_approval(
                                    scope,
                                    ApprovalRequestInput {
                                        run_id,
                                        step_no: step_no as i32,
                                        request_hash: req_hash,
                                        summary: format!("Budget cap reached for {}", b.id),
                                        risk_class: "budget_override".into(),
                                        origin: None,
                                        tainted: run_tainted,
                                        ttl: ChronoDuration::seconds(ttl_secs),
                                        actor: SubjectId::from_uuid(run.bot_id),
                                        now: now_b,
                                    },
                                )
                                .await
                                .map_err(|e| AgentError::PolicyDenied(e.to_string()))?;
                                scope
                                    .runs()
                                    .update_state(
                                        run_id,
                                        RunState::SuspendedApproval,
                                        run_tainted,
                                        None,
                                    )
                                    .await?;
                                emit(
                                    &events,
                                    AgentEvent::RunState {
                                        run_id,
                                        state: RunState::SuspendedApproval,
                                        reason: Some("budget_cap_approval_required".into()),
                                    },
                                );
                                return Ok(RunState::SuspendedApproval);
                            }
                        }
                        OnCapAction::Degrade => {
                            req.max_tokens = Some(req.max_tokens.unwrap_or(512).min(128));
                        }
                    },
                }
            }
        }

        let mut delta_stream =
            match stream_with_guard(provider, &cfg.provider_ctx, req, cancel.clone()).await {
                Ok(s) => s,
                Err(LlmError::Cancelled) => {
                    for rid in &held_reservations {
                        let _ = BudgetService::release(scope, *rid).await;
                    }
                    scope
                        .runs()
                        .update_state(run_id, RunState::Cancelled, run_tainted, Some(Utc::now()))
                        .await?;
                    return Ok(RunState::Cancelled);
                }
                Err(e) => {
                    for rid in &held_reservations {
                        let _ = BudgetService::release(scope, *rid).await;
                    }
                    return Err(AgentError::Llm(e));
                }
            };

        let mut assistant_text = String::new();
        let mut tool_builders: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
        let mut usage_tokens = TokenUsage::default();
        let mut finish_reason = FinishReason::Stop;

        while let Some(item) = delta_stream.next().await {
            match item {
                Ok(Delta::Text(chunk)) => {
                    assistant_text.push_str(&chunk);
                    emit(
                        &events,
                        AgentEvent::Delta {
                            run_id,
                            text: chunk,
                        },
                    );
                }
                Ok(Delta::ToolCallStart { index, id, name }) => {
                    tool_builders
                        .entry(index)
                        .or_insert_with(|| (id, name, String::new()));
                }
                Ok(Delta::ToolCallArgsDelta {
                    index,
                    json_fragment,
                }) => {
                    tool_builders
                        .entry(index)
                        .or_default()
                        .2
                        .push_str(&json_fragment);
                }
                Ok(Delta::Usage(u)) => {
                    usage_tokens = u;
                }
                Ok(Delta::Done(reason)) => {
                    finish_reason = reason;
                }
                Err(LlmError::Cancelled) => {
                    for rid in &held_reservations {
                        let _ = BudgetService::release(scope, *rid).await;
                    }
                    scope
                        .runs()
                        .update_state(run_id, RunState::Cancelled, run_tainted, Some(Utc::now()))
                        .await?;
                    return Ok(RunState::Cancelled);
                }
                Err(e) => {
                    for rid in &held_reservations {
                        let _ = BudgetService::release(scope, *rid).await;
                    }
                    scope
                        .runs()
                        .update_state(run_id, RunState::Failed, run_tainted, Some(Utc::now()))
                        .await?;
                    emit(
                        &events,
                        AgentEvent::Error {
                            run_id,
                            message: e.to_string(),
                        },
                    );
                    return Err(AgentError::Llm(e));
                }
            }
        }

        // Persist labelled usage figures cleanly (`computed` + `estimated`)
        let summary =
            usage_from_response(provider.kind(), &cfg.model, None, usage_tokens, price_table);
        let actual_cost = summary.cost_micro_eur.unwrap_or(0);
        for rid in &held_reservations {
            let _ = BudgetService::settle(scope, *rid, actual_cost).await;
        }
        scope
            .usage()
            .record(UsageRecord {
                id: Uuid::new_v4(),
                org_id: scope.org_id(),
                run_id: Some(run_id),
                provider: serde_json::to_string(&provider.kind())
                    .unwrap_or_default()
                    .trim_matches('"')
                    .to_string(),
                model: cfg.model.clone(),
                input_tokens: Some(usage_tokens.input_tokens as i64),
                output_tokens: Some(usage_tokens.output_tokens as i64),
                figure_kind: if summary.cost_micro_eur.is_some() {
                    "estimated".into()
                } else {
                    "computed".into()
                },
                cost_micro_eur: summary.cost_micro_eur,
                price_table_version: summary.price_table_version.clone(),
                created_at: Utc::now(),
            })
            .await?;
        emit(&events, AgentEvent::Usage { run_id, summary });

        let calls: Vec<ToolCall> = tool_builders
            .into_values()
            .map(|(id, name, arguments_json)| ToolCall {
                id,
                name: internal_tool_name(name),
                arguments_json,
            })
            .collect();

        let step_res = StepResult {
            assistant_text: assistant_text.clone(),
            tool_calls: calls.clone(),
            tool_output: None,
            tainted: run_tainted,
        };
        let res_enc = scope.seal_interim(&serde_json::to_vec(&step_res).unwrap())?;
        scope
            .steps()
            .record_result(run_id, step_no, res_enc, Utc::now())
            .await?;
        append_replay_result(&mut replay_msgs, &step_res);

        if calls.is_empty() && finish_reason != FinishReason::ToolUse {
            if !assistant_text.is_empty() {
                let enc = scope.seal_interim(assistant_text.as_bytes())?;
                let sess = scope.sessions().get(run.session_id).await?;
                let subj = sess
                    .map(|s| s.subject_id)
                    .unwrap_or_else(|| orcinus_core::SubjectId::from_uuid(run.bot_id));
                let _ = scope
                    .messages()
                    .append(
                        run.session_id,
                        subj,
                        MessageRole::Assistant,
                        enc,
                        "org_interim_kek_v1",
                        run_tainted,
                    )
                    .await?;
            }
            scope
                .runs()
                .update_state(run_id, RunState::Completed, run_tainted, Some(Utc::now()))
                .await?;
            emit(
                &events,
                AgentEvent::RunState {
                    run_id,
                    state: RunState::Completed,
                    reason: None,
                },
            );
            return Ok(RunState::Completed);
        }

        pending_calls = calls;
    }

    let _ = HashMap::<String, ()>::new();
    scope
        .runs()
        .update_state(run_id, RunState::Failed, run_tainted, Some(Utc::now()))
        .await?;
    Ok(RunState::Failed)
}

#[cfg(test)]
mod tool_name_tests {
    use super::*;

    #[test]
    fn connector_names_round_trip_through_the_model_form() {
        let wire = wire_tool_name("google-calendar:list_events");
        assert_eq!(wire, "google-calendar__list_events");
        assert_eq!(internal_tool_name(wire), "google-calendar:list_events");
        assert_eq!(internal_tool_name("web_search".into()), "web_search");
    }
}
