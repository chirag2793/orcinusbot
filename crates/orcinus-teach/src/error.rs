use orcinus_skills::error::SkillError;
use orcinus_store::StoreError;
use orcinus_vault::VaultError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TeachError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("vault error: {0}")]
    Vault(#[from] VaultError),
    #[error("skill error: {0}")]
    Skill(#[from] SkillError),
    #[error("every taught step must bind to an accessibility ref (role, name, ax_path)")]
    MissingAccessibilityRef,
    #[error("proposal not found or not open")]
    ProposalNotOpen,
    #[error("serialization error: {0}")]
    Serialization(String),
}
