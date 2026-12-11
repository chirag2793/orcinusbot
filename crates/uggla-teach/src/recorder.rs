use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uggla_core::SubjectId;
use uggla_skills::bundle::{SkillBundle, SkillManifest};
use uggla_store::{
    OrgScope, ProposalKind, ProposalRecord, ProposalState, TeachRecordingRecord, audit,
};
use uggla_vault::{DekScope, VaultService, seal_with_dek};
use uuid::Uuid;

use crate::error::TeachError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilityRef {
    pub role: String,
    pub name: String,
    pub ax_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordedActionKind {
    Click,
    TypeText,
    Select,
    Navigate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawTakeControlEvent {
    pub kind: RecordedActionKind,
    pub accessibility_ref: Option<AccessibilityRef>,
    pub fallback_coords: Option<(i32, i32)>,
    pub typed_text: Option<String>,
    pub is_secret_field: bool,
    pub snapshot_diff_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanitizedTeachStep {
    pub kind: RecordedActionKind,
    pub accessibility_ref: AccessibilityRef,
    pub value_redacted: bool,
    pub typed_text: Option<String>,
    pub snapshot_diff_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaughtProposalDraft {
    pub recording_id: Uuid,
    pub proposal_id: Uuid,
    pub bundle: SkillBundle,
    pub compiled_steps: Vec<SanitizedTeachStep>,
}

fn looks_like_secret_ref(a: &AccessibilityRef) -> bool {
    let lower_name = a.name.to_ascii_lowercase();
    let lower_path = a.ax_path.to_ascii_lowercase();
    lower_name.contains("password")
        || lower_name.contains("secret")
        || lower_name.contains("token")
        || lower_name.contains("api key")
        || lower_path.contains("password")
}

pub struct TeachRecorder;

impl TeachRecorder {
    /// Compiles take-control events into a sanitized skill proposal bound to accessibility refs:
    /// - Rejects coordinates-only steps (`MissingAccessibilityRef`)
    /// - Strips/omits typed values on secret/password fields before any persistence
    /// - Saves nothing into `skills` until explicit owner approval (`FR-013`, `R12`).
    #[allow(clippy::too_many_arguments)]
    pub async fn record_and_propose(
        scope: &dyn OrgScope,
        vault: &VaultService,
        bot_id: Uuid,
        recorded_by: SubjectId,
        skill_name: &str,
        raw_events: &[RawTakeControlEvent],
        tainted: bool,
        now: DateTime<Utc>,
    ) -> Result<TaughtProposalDraft, TeachError> {
        if raw_events.is_empty() {
            return Err(TeachError::MissingAccessibilityRef);
        }
        let mut compiled_steps = Vec::with_capacity(raw_events.len());
        let mut evidence_diffs = Vec::with_capacity(raw_events.len());

        for ev in raw_events {
            let Some(ax) = &ev.accessibility_ref else {
                return Err(TeachError::MissingAccessibilityRef);
            };
            if ax.role.trim().is_empty()
                || ax.name.trim().is_empty()
                || ax.ax_path.trim().is_empty()
            {
                return Err(TeachError::MissingAccessibilityRef);
            }
            let secret_input = ev.is_secret_field || looks_like_secret_ref(ax);
            let sanitized_text = if secret_input {
                None
            } else {
                ev.typed_text.clone()
            };
            let step = SanitizedTeachStep {
                kind: ev.kind,
                accessibility_ref: ax.clone(),
                value_redacted: secret_input,
                typed_text: sanitized_text,
                snapshot_diff_summary: ev.snapshot_diff_summary.clone(),
            };
            evidence_diffs.push(serde_json::json!({
                "kind": step.kind,
                "role": step.accessibility_ref.role,
                "name": step.accessibility_ref.name,
                "ax_path": step.accessibility_ref.ax_path,
                "value_redacted": step.value_redacted,
                "snapshot_diff": step.snapshot_diff_summary,
            }));
            compiled_steps.push(step);
        }

        let instructions = compiled_steps
            .iter()
            .enumerate()
            .map(|(i, s)| {
                format!(
                    "{}. {:?} role={} name=\"{}\" path={}",
                    i + 1,
                    s.kind,
                    s.accessibility_ref.role,
                    s.accessibility_ref.name,
                    s.accessibility_ref.ax_path
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        let bundle = SkillBundle::new(
            SkillManifest {
                name: skill_name.to_string(),
                version_label: "0.1.0-taught".into(),
                description: format!("Taught workflow with {} steps", compiled_steps.len()),
                declared_permissions: serde_json::json!({"mode": "taught_ui_replay"}),
                checks: Vec::new(),
            },
            instructions,
        );

        let (env_rec, dek) = vault
            .ensure_dek(scope, DekScope::Subject(recorded_by), now)
            .await?;
        let norm_now = audit::normalize_timestamp(now);
        let proposal_id = Uuid::new_v4();
        let recording_id = Uuid::new_v4();

        let bundle_json =
            serde_json::to_vec(&bundle).map_err(|e| TeachError::Serialization(e.to_string()))?;
        let steps_json = serde_json::to_vec(&compiled_steps)
            .map_err(|e| TeachError::Serialization(e.to_string()))?;

        let diff_sealed = seal_with_dek(&dek, env_rec.key_id, b"proposal-diff", &bundle_json)?;
        let events_sealed = seal_with_dek(&dek, env_rec.key_id, b"teach-events", &steps_json)?;

        scope
            .proposals()
            .create_proposal(ProposalRecord {
                id: proposal_id,
                org_id: scope.org_id(),
                kind: ProposalKind::TeachSkill,
                target_id: bot_id,
                diff_enc: diff_sealed.to_bytes(),
                evidence: serde_json::json!({
                    "key_id": env_rec.key_id,
                    "steps": evidence_diffs,
                }),
                tainted,
                state: ProposalState::Open,
                decided_by: None,
                decided_at: None,
                created_at: norm_now,
            })
            .await?;

        scope
            .proposals()
            .create_teach_recording(TeachRecordingRecord {
                id: recording_id,
                org_id: scope.org_id(),
                bot_id,
                recorded_by,
                events_enc: events_sealed.to_bytes(),
                key_id: env_rec.key_id,
                proposal_id: Some(proposal_id),
                expires_at: norm_now + Duration::days(30),
                created_at: norm_now,
            })
            .await?;

        Ok(TaughtProposalDraft {
            recording_id,
            proposal_id,
            bundle,
            compiled_steps,
        })
    }
}
