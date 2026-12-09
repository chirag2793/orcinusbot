use chrono::{DateTime, Utc};
use orcinus_core::SubjectId;
use orcinus_store::{BotSkillAllowRecord, OrgScope, SkillVersionRecord, audit};
use uuid::Uuid;

use crate::allowlist::ensure_skill_allowed;
use crate::bundle::{EffectiveCapabilityGrants, SkillBundle};
use crate::digest::{compute_bundle_digest, verify_bundle_digest};
use crate::error::SkillError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSkill {
    pub version: SkillVersionRecord,
    pub bundle: SkillBundle,
    pub grants: EffectiveCapabilityGrants,
}

const INLINE: &str = "inline:";

fn encode_inline(bundle: &SkillBundle) -> Result<String, SkillError> {
    let json =
        serde_json::to_string(bundle).map_err(|e| SkillError::InvalidBundle(e.to_string()))?;
    Ok(format!("{INLINE}{json}"))
}

/// Reads the bundle stored with a version and checks it against the pinned digest.
pub fn stored_bundle(version: &SkillVersionRecord) -> Result<SkillBundle, SkillError> {
    let json = version
        .content_ref
        .strip_prefix(INLINE)
        .ok_or(SkillError::NotFound)?;
    let bundle: SkillBundle =
        serde_json::from_str(json).map_err(|e| SkillError::InvalidBundle(e.to_string()))?;
    verify_bundle_digest(&bundle, &version.digest)?;
    Ok(bundle)
}

pub struct SkillStoreService;

impl SkillStoreService {
    /// Publishes an immutable, digest-pinned skill version (`FR-006`).
    pub async fn publish_bundle(
        scope: &dyn OrgScope,
        bundle: &SkillBundle,
        created_by: SubjectId,
        now: DateTime<Utc>,
    ) -> Result<SkillVersionRecord, SkillError> {
        bundle.validate()?;
        let digest = compute_bundle_digest(bundle)?;
        let skill = scope
            .skills()
            .create_or_get_skill(Uuid::new_v4(), &bundle.manifest.name)
            .await?;
        let existing = scope.skills().list_versions(skill.id).await?;
        let next_ver = existing.iter().map(|v| v.version).max().unwrap_or(0) + 1;
        let rec = SkillVersionRecord {
            id: Uuid::new_v4(),
            skill_id: skill.id,
            org_id: scope.org_id(),
            version: next_ver,
            digest,
            content_ref: encode_inline(bundle)?,
            permissions_declared: bundle.manifest.declared_permissions.clone(),
            created_by,
            created_at: audit::normalize_timestamp(now),
        };
        scope.skills().publish_version(rec.clone()).await?;
        Ok(rec)
    }

    pub async fn allow_bot_skill(
        scope: &dyn OrgScope,
        bot_id: Uuid,
        skill_id: Uuid,
        pinned_version_id: Uuid,
    ) -> Result<(), SkillError> {
        let ver = scope
            .skills()
            .get_version(pinned_version_id)
            .await?
            .ok_or(SkillError::NotFound)?;
        if ver.skill_id != skill_id {
            return Err(SkillError::NotAllowlisted);
        }
        scope
            .skills()
            .allow_bot_skill(BotSkillAllowRecord {
                bot_id,
                org_id: scope.org_id(),
                skill_id,
                pinned_version_id,
            })
            .await?;
        Ok(())
    }

    /// Verifies allowlist, pinned version, immutable digest, and enforces empty capability grants.
    pub async fn load_for_bot(
        scope: &dyn OrgScope,
        bot_id: Uuid,
        skill_id: Uuid,
        version_id: Uuid,
        bundle: &SkillBundle,
    ) -> Result<LoadedSkill, SkillError> {
        let _allow = ensure_skill_allowed(scope, bot_id, skill_id, version_id).await?;
        let ver = scope
            .skills()
            .get_version(version_id)
            .await?
            .ok_or(SkillError::NotFound)?;
        if ver.skill_id != skill_id {
            return Err(SkillError::NotAllowlisted);
        }
        verify_bundle_digest(bundle, &ver.digest)?;
        Ok(LoadedSkill {
            version: ver,
            bundle: bundle.clone(),
            grants: bundle.effective_capability_grants(),
        })
    }
}
