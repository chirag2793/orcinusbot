use chrono::{DateTime, Utc};
use orcinus_core::SubjectId;
use orcinus_skills::bundle::SkillBundle;
use orcinus_skills::loader::SkillStoreService;
use orcinus_store::{OrgScope, ProposalRecord, ProposalState, SkillVersionRecord};
use orcinus_vault::{Envelope, VaultService, open_with_dek};
use uuid::Uuid;

use crate::error::TeachError;

pub struct ProposalService;

impl ProposalService {
    /// Opens the proposed skill, so the owner can read exactly what they would approve.
    pub async fn read_bundle(
        scope: &dyn OrgScope,
        vault: &VaultService,
        prop: &ProposalRecord,
    ) -> Result<SkillBundle, TeachError> {
        let key_id: Uuid = prop
            .evidence
            .get("key_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or(TeachError::ProposalNotOpen)?;
        let env_rec = scope
            .dek_envelopes()
            .get(key_id)
            .await?
            .ok_or(TeachError::ProposalNotOpen)?;
        let dek = vault.unwrap_envelope(&env_rec).await?;
        let env = Envelope::from_bytes(&prop.diff_enc)?;
        let bundle_bytes = open_with_dek(&dek, b"proposal-diff", &env)?;
        serde_json::from_slice(bundle_bytes.expose_bytes())
            .map_err(|e| TeachError::Serialization(e.to_string()))
    }

    /// Approves an open `teach_skill` proposal, unseals the compiled `SkillBundle`,
    /// publishes an immutable `skill_versions` row, and pins it on `target_id` (`bot_id`).
    pub async fn approve_teach_skill(
        scope: &dyn OrgScope,
        vault: &VaultService,
        proposal_id: Uuid,
        decided_by: SubjectId,
        now: DateTime<Utc>,
    ) -> Result<SkillVersionRecord, TeachError> {
        let prop = scope
            .proposals()
            .get_proposal(proposal_id)
            .await?
            .ok_or(TeachError::ProposalNotOpen)?;
        if prop.state != ProposalState::Open {
            return Err(TeachError::ProposalNotOpen);
        }
        let bundle = Self::read_bundle(scope, vault, &prop).await?;

        let updated = scope
            .proposals()
            .decide_proposal(proposal_id, ProposalState::Approved, decided_by, now)
            .await?;
        if !updated {
            return Err(TeachError::ProposalNotOpen);
        }

        let version = SkillStoreService::publish_bundle(scope, &bundle, decided_by, now).await?;
        SkillStoreService::allow_bot_skill(scope, prop.target_id, version.skill_id, version.id)
            .await?;
        Ok(version)
    }

    pub async fn reject_proposal(
        scope: &dyn OrgScope,
        proposal_id: Uuid,
        decided_by: SubjectId,
        now: DateTime<Utc>,
    ) -> Result<bool, TeachError> {
        Ok(scope
            .proposals()
            .decide_proposal(proposal_id, ProposalState::Rejected, decided_by, now)
            .await?)
    }
}
