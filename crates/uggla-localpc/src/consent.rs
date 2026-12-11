use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uggla_approvals::policy::{PolicyEffect, RiskClass, RuleScope};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalPcOpKind {
    ListDir,
    ReadFile,
    CreateFile,
    OverwriteFile,
    DeleteFile,
}

impl LocalPcOpKind {
    #[must_use]
    pub const fn is_destructive_or_overwrite(self) -> bool {
        matches!(self, Self::OverwriteFile | Self::DeleteFile)
    }

    #[must_use]
    pub const fn as_tool_name(self) -> &'static str {
        match self {
            Self::ListDir => "local_pc.list_dir",
            Self::ReadFile => "local_pc.read_file",
            Self::CreateFile => "local_pc.create_file",
            Self::OverwriteFile => "local_pc.overwrite_file",
            Self::DeleteFile => "local_pc.delete_file",
        }
    }
}

/// Classifies local-PC operations into Constitution II / R4 risk classes.
#[must_use]
pub const fn classify_localpc_risk(kind: LocalPcOpKind) -> RiskClass {
    match kind {
        LocalPcOpKind::ListDir | LocalPcOpKind::ReadFile => RiskClass::Read,
        LocalPcOpKind::CreateFile | LocalPcOpKind::OverwriteFile => RiskClass::ExternalWrite,
        LocalPcOpKind::DeleteFile => RiskClass::Irreversible,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentAction {
    pub bot_id: Uuid,
    pub grant_id: Uuid,
    pub op: LocalPcOpKind,
    pub path_hmac_hex: String,
    pub risk_class: RiskClass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    ApprovedOnce,
    /// Only valid for non-delete, non-overwrite operations (`ListDir`, `ReadFile`, `CreateFile`).
    ApprovedAlways,
    Denied,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ConsentError {
    #[error("always-allow is forbidden for delete or overwrite operations")]
    AlwaysAllowForbidden,
    #[error("per-action approval denied or missing")]
    Denied,
}

/// Enforces R4 / T006: every local-PC action goes through approval, and delete/overwrite
/// MUST NOT use `always-allow` (`RuleScope::Always` / `ApprovedAlways`).
#[async_trait]
pub trait ConsentVerifier: Send + Sync {
    async fn request_approval(&self, action: &ConsentAction) -> Result<ApprovalDecision, String>;
}

/// Validates a returned approval decision against Constitution II & R4 invariants.
pub fn validate_approval_decision(
    op: LocalPcOpKind,
    decision: ApprovalDecision,
    requested_scope: Option<RuleScope>,
) -> Result<PolicyEffect, ConsentError> {
    if op.is_destructive_or_overwrite()
        && (decision == ApprovalDecision::ApprovedAlways
            || requested_scope == Some(RuleScope::Always))
    {
        return Err(ConsentError::AlwaysAllowForbidden);
    }
    match decision {
        ApprovalDecision::ApprovedOnce | ApprovalDecision::ApprovedAlways => {
            Ok(PolicyEffect::Allow)
        }
        ApprovalDecision::Denied => Err(ConsentError::Denied),
    }
}
