use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::zdr::{ProviderZdrMetadata, ZdrStatus};

/// Organization data residency requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrgResidency {
    Eu,
    Other,
}

impl OrgResidency {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Eu => "eu",
            Self::Other => "other",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "eu" => Some(Self::Eu),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// Admin-signed waiver permitting a non-EU or ZDR-unverified provider for an EU org.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiver {
    pub signed_by: Uuid,
    pub signed_at: DateTime<Utc>,
}

/// Result of evaluating provider residency and ZDR compliance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decision {
    Allow,
    AllowWithWaiver(Waiver),
    Block(BlockReason),
}

/// Reason a provider request was blocked (fail-closed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockReason {
    MissingMetadata,
    NonEuRegion,
    ZdrUnverified,
    InvalidWaiver,
}

/// Pure, deterministic, side-effect-free provider residency/ZDR decision.
#[must_use]
pub fn decide_provider(
    org: OrgResidency,
    meta: Option<&ProviderZdrMetadata>,
    waiver: Option<&Waiver>,
    now: DateTime<Utc>,
) -> Decision {
    let Some(meta) = meta else {
        return Decision::Block(BlockReason::MissingMetadata);
    };

    if org == OrgResidency::Other {
        return Decision::Allow;
    }

    if meta.region.is_eu() && meta.zdr_status == ZdrStatus::PlatformManagedZdr {
        return Decision::Allow;
    }

    if let Some(w) = waiver {
        if w.signed_by.is_nil() || w.signed_at > now {
            return Decision::Block(BlockReason::InvalidWaiver);
        }
        return Decision::AllowWithWaiver(w.clone());
    }

    if !meta.region.is_eu() {
        Decision::Block(BlockReason::NonEuRegion)
    } else {
        Decision::Block(BlockReason::ZdrUnverified)
    }
}
