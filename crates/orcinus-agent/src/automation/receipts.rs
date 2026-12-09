//! One signed receipt per finished run: digests of what was stored, never the content.

use orcinus_receipts::{ReceiptBuilder, ReceiptEntry, ReceiptRunMetadata, persist_receipt};
use orcinus_store::{ApprovalRecord, OrgScope, ReceiptRecord, RunState, RunStepRecord};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::Automation;

pub(crate) const fn is_finished(state: RunState) -> bool {
    matches!(
        state,
        RunState::Completed | RunState::Failed | RunState::Cancelled
    )
}

fn digest(domain: &str, parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new().chain_update(domain.as_bytes());
    for part in parts {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn step_hash(step: &RunStepRecord) -> [u8; 32] {
    digest(
        "orcinus-step-v1",
        &[
            &step.step_no.to_be_bytes(),
            step.kind.as_bytes(),
            &step.intent_enc,
            step.result_enc.as_deref().unwrap_or_default(),
        ],
    )
}

/// The decision is read from the approval records: a step with none was allowed outright.
fn policy_hash(approval: Option<&ApprovalRecord>) -> [u8; 32] {
    match approval {
        Some(a) => digest("orcinus-policy-v1", &[b"ask", a.risk_class.as_bytes()]),
        None => digest("orcinus-policy-v1", &[b"allow"]),
    }
}

fn approval_hash(approval: &ApprovalRecord) -> [u8; 32] {
    digest(
        "orcinus-approval-v1",
        &[
            &approval.request_hash,
            approval.state.as_bytes(),
            approval.decision_sig.as_deref().unwrap_or_default(),
        ],
    )
}

fn entry(step_hash: [u8; 32], approval: Option<&ApprovalRecord>) -> ReceiptEntry {
    ReceiptEntry {
        step_hash,
        policy_decision_hash: policy_hash(approval),
        approval_hash: approval.map(approval_hash),
    }
}

/// Returns the run's receipt, writing it first if the run has finished and has none.
/// `None` means the run is unknown or still going.
pub(crate) async fn settle(
    scope: &dyn OrgScope,
    automation: &Automation,
    run_id: Uuid,
) -> Result<Option<ReceiptRecord>, String> {
    let fail = |e: orcinus_store::StoreError| e.to_string();
    if let Some(existing) = scope.receipts().get_by_run(run_id).await.map_err(fail)? {
        return Ok(Some(existing));
    }
    let Some(run) = scope.runs().get(run_id).await.map_err(fail)? else {
        return Ok(None);
    };
    if !is_finished(run.state) {
        return Ok(None);
    }
    let steps = scope.steps().list_steps(run_id).await.map_err(fail)?;
    let approvals = scope.approvals().list_by_run(run_id).await.map_err(fail)?;
    let mut entries: Vec<ReceiptEntry> = steps
        .iter()
        .map(|step| {
            let approval = approvals
                .iter()
                .rfind(|a| i64::from(a.step_no) == i64::from(step.step_no));
            entry(step_hash(step), approval)
        })
        .collect();
    // Calls that were refused or left unanswered never became steps, but were asked for.
    for approval in &approvals {
        if !steps
            .iter()
            .any(|s| i64::from(s.step_no) == i64::from(approval.step_no))
        {
            let hash = digest("orcinus-unexecuted-v1", &[&approval.step_no.to_be_bytes()]);
            entries.push(entry(hash, Some(approval)));
        }
    }
    let routine_id = scope
        .routines()
        .get_fire_by_run(run_id)
        .await
        .map_err(fail)?
        .map(|fire| fire.routine_id);
    let metadata = ReceiptRunMetadata {
        org_id: run.org_id,
        run_id,
        routine_id,
        bot_id: run.bot_id,
        step_count: entries.len(),
        created_at: chrono::Utc::now(),
    };
    let signed = ReceiptBuilder::build_and_sign(&automation.receipts, metadata, entries)
        .map_err(|e| e.to_string())?;
    match persist_receipt(scope, &signed).await {
        Ok(record) => Ok(Some(record)),
        // Another process finished the same run first; its receipt stands.
        Err(err) => match scope.receipts().get_by_run(run_id).await.map_err(fail)? {
            Some(existing) => Ok(Some(existing)),
            None => Err(err.to_string()),
        },
    }
}

/// [`settle`] for paths that cannot report a failure; the receipt is retried when read.
pub(crate) async fn settle_quietly(scope: &dyn OrgScope, automation: &Automation, run_id: Uuid) {
    if let Err(err) = settle(scope, automation, run_id).await {
        tracing::warn!(%run_id, %err, "could not write the run receipt");
    }
}
