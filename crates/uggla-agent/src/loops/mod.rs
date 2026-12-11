//! Spec 018 loops: what sits around the agent loop.
//!
//! - [`goal`]: a run, task or routine can carry a goal: what "done" means.
//! - [`checks`]: deterministic checks over what a run produced (from the goal or its skills).
//! - [`gate`]: the verification loop. When the model gives a final answer, the gate runs the
//!   checks, asks a cheap evaluator model and, when asked for, a fresh-context reviewer. A run
//!   that misses its goal goes back to work, up to a cap. A goal with a metric keeps its best
//!   attempt (hill climbing within a run).
//! - [`policy`]: the company AI policy loop. Repeated human approvals become rule suggestions,
//!   rules nobody uses are flagged and changes since the last review are reported. A person
//!   always decides; nothing here changes a rule on its own.
//! - [`trace`]: a run as OpenTelemetry spans (OTLP/JSON), with an optional exporter.
//! - [`evals`]: replays recorded runs against their goal checks.
//! - [`experiments`]: hill climbing across runs. Prompt and model variants are scored on a fixed
//!   set of recorded cases and a person promotes the winner. Experiments never touch policy and
//!   their runs never act: they get no tools.

pub mod checks;
pub mod evals;
pub mod experiments;
pub mod gate;
pub mod goal;
pub(crate) mod model;
pub mod policy;
pub(crate) mod routes;
pub mod trace;

use chrono::Utc;
use serde::Serialize;
use serde::de::DeserializeOwned;
use uggla_store::{LoopDocRecord, OrgScope};
use uuid::Uuid;

use crate::error::AgentError;

/// Reads one sealed loop document.
pub(crate) async fn get_doc<T: DeserializeOwned>(
    scope: &dyn OrgScope,
    kind: &str,
    id: Uuid,
) -> Result<Option<T>, AgentError> {
    let Some(rec) = scope.loop_docs().get(kind, id).await? else {
        return Ok(None);
    };
    let bytes = scope.unseal_interim(&rec.body_enc)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| AgentError::CorruptCheckpoint(format!("loop document {kind}: {e}")))
}

/// Writes one sealed loop document, replacing any with the same kind and id.
pub(crate) async fn put_doc<T: Serialize>(
    scope: &dyn OrgScope,
    kind: &str,
    id: Uuid,
    body: &T,
) -> Result<(), AgentError> {
    let bytes = serde_json::to_vec(body)
        .map_err(|e| AgentError::CorruptCheckpoint(format!("encode loop document: {e}")))?;
    scope
        .loop_docs()
        .put(LoopDocRecord {
            org_id: scope.org_id(),
            kind: kind.to_string(),
            id,
            body_enc: scope.seal_interim(&bytes)?,
            updated_at: Utc::now(),
        })
        .await?;
    Ok(())
}

/// Lists documents of one kind, newest first. Documents that no longer decode are skipped.
pub(crate) async fn list_docs<T: DeserializeOwned>(
    scope: &dyn OrgScope,
    kind: &str,
    limit: u32,
) -> Result<Vec<(Uuid, T)>, AgentError> {
    let mut out = Vec::new();
    for rec in scope.loop_docs().list(kind, limit).await? {
        let Ok(bytes) = scope.unseal_interim(&rec.body_enc) else {
            continue;
        };
        if let Ok(body) = serde_json::from_slice(&bytes) {
            out.push((rec.id, body));
        }
    }
    Ok(out)
}

/// A stable id derived from a label and parts, for documents keyed by content.
pub(crate) fn derived_id(label: &[u8], parts: &[&[u8]]) -> Uuid {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(label);
    for p in parts {
        h.update((p.len() as u64).to_be_bytes());
        h.update(p);
    }
    let digest = h.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    uuid::Builder::from_random_bytes(bytes).into_uuid()
}

/// Cuts `text` to at most `max` characters, marking the cut.
pub(crate) fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str(" …[cut]");
    out
}
