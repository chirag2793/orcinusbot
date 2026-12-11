use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use uggla_core::{ActorId, SubjectId};
use uggla_store::{ApprovalRecord, NewAudit, OrgScope, PolicyRuleRecord, StoreError, audit};
use uuid::Uuid;

use crate::decision::{ApprovalSigner, verify_decision_signature};
use crate::error::ApprovalsError;

#[derive(Debug, Clone)]
pub struct ApprovalRequestInput {
    pub run_id: Uuid,
    pub step_no: i32,
    pub request_hash: [u8; 32],
    pub summary: String,
    pub risk_class: String,
    pub origin: Option<String>,
    pub tainted: bool,
    pub ttl: Duration,
    pub actor: SubjectId,
    pub now: DateTime<Utc>,
}

#[derive(Serialize)]
struct ApprovalAuditPayload<'a> {
    approval_id: Uuid,
    run_id: Uuid,
    step_no: i32,
    action: &'a str,
    state: &'a str,
    tainted: bool,
}

async fn audit_hmac(
    scope: &dyn OrgScope,
    payload: &ApprovalAuditPayload<'_>,
) -> Result<[u8; 32], ApprovalsError> {
    audit::scoped_payload_hmac(scope.audit(), payload)
        .await
        .map_err(ApprovalsError::Store)
}

pub struct ApprovalService;

impl ApprovalService {
    pub async fn request_approval(
        scope: &dyn OrgScope,
        input: ApprovalRequestInput,
    ) -> Result<ApprovalRecord, ApprovalsError> {
        let ttl = if input.ttl.num_seconds() <= 0 {
            Duration::minutes(5)
        } else {
            input.ttl
        };
        let now = audit::normalize_timestamp(input.now);
        let id = Uuid::new_v4();
        let rec = ApprovalRecord {
            id,
            org_id: scope.org_id(),
            run_id: input.run_id,
            step_no: input.step_no,
            request_hash: input.request_hash,
            summary: input.summary,
            risk_class: input.risk_class,
            origin: input.origin,
            tainted: input.tainted,
            state: "pending".into(),
            expires_at: audit::normalize_timestamp(now + ttl),
            decided_by: None,
            decided_at: None,
            decision_scope: None,
            decision_sig: None,
            created_at: now,
        };
        scope.approvals().create(rec.clone()).await?;

        let phmac = audit_hmac(
            scope,
            &ApprovalAuditPayload {
                approval_id: id,
                run_id: input.run_id,
                step_no: input.step_no,
                action: "request",
                state: "pending",
                tainted: input.tainted,
            },
        )
        .await?;
        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::from_uuid(input.actor.as_uuid()),
                action_class: "approval.requested".into(),
                payload_hmac: phmac,
                created_at: Some(now),
            })
            .await?;
        Ok(rec)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn decide_approval(
        scope: &dyn OrgScope,
        approval_id: Uuid,
        approve: bool,
        decision_scope: &str,
        signer: &ApprovalSigner,
        decided_by: SubjectId,
        expected_request_hash: [u8; 32],
        always_rule_target: Option<(&str, Option<&str>)>,
        now: DateTime<Utc>,
    ) -> Result<ApprovalRecord, ApprovalsError> {
        if !matches!(decision_scope, "once" | "run" | "always") {
            return Err(ApprovalsError::InvalidInput(format!(
                "invalid decision_scope `{decision_scope}`"
            )));
        }
        let state = if approve { "approved" } else { "denied" };
        let norm_now = audit::normalize_timestamp(now);
        let sig = signer.sign_decision(
            approval_id,
            &expected_request_hash,
            state,
            decided_by,
            norm_now,
            decision_scope,
        );

        let updated = scope
            .approvals()
            .decide(
                approval_id,
                state,
                decided_by,
                norm_now,
                decision_scope,
                &sig,
                &expected_request_hash,
            )
            .await
            .map_err(|e| match e {
                StoreError::Conflict(m) => ApprovalsError::Conflict(m),
                other => ApprovalsError::Store(other),
            })?;

        verify_decision_signature(&signer.verifying_key(), &updated)?;

        if approve && decision_scope == "always" {
            let (tool_glob, origin_matcher) = always_rule_target.unwrap_or(("*", None));
            let run = scope.runs().get(updated.run_id).await?;
            let bot_id = run.map(|r| r.bot_id);
            scope
                .policy_rules()
                .upsert(PolicyRuleRecord {
                    id: Uuid::new_v4(),
                    org_id: scope.org_id(),
                    bot_id,
                    tool_glob: tool_glob.to_string(),
                    risk_class: updated.risk_class.clone(),
                    origin_matcher: origin_matcher.map(str::to_string),
                    taint_condition: "untainted".into(),
                    effect: "allow".into(),
                    taint_safe: false, // R9: "always" rules NEVER bypass taint automatically
                    scope: "always".into(),
                    expires_at: Some(norm_now + Duration::days(30)),
                    created_by: decided_by,
                    version: 1,
                })
                .await?;
        }

        let phmac = audit_hmac(
            scope,
            &ApprovalAuditPayload {
                approval_id,
                run_id: updated.run_id,
                step_no: updated.step_no,
                action: "decide",
                state,
                tainted: updated.tainted,
            },
        )
        .await?;
        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::from_uuid(decided_by.as_uuid()),
                action_class: "approval.decided".into(),
                payload_hmac: phmac,
                created_at: Some(norm_now),
            })
            .await?;

        Ok(updated)
    }
}
