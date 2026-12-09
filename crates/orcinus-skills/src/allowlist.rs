use orcinus_store::{BotSkillAllowRecord, OrgScope};
use uuid::Uuid;

use crate::error::SkillError;

/// Checks per-bot allowlist and pinned version equality (`FR-006`).
pub async fn ensure_skill_allowed(
    scope: &dyn OrgScope,
    bot_id: Uuid,
    skill_id: Uuid,
    version_id: Uuid,
) -> Result<BotSkillAllowRecord, SkillError> {
    let allowed = scope.skills().list_bot_allowed_skills(bot_id).await?;
    allowed
        .into_iter()
        .find(|a| a.skill_id == skill_id && a.pinned_version_id == version_id)
        .ok_or(SkillError::NotAllowlisted)
}
