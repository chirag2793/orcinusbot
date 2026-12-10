use serde::{Deserialize, Serialize};

/// Cloud/provider region classification for residency enforcement.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Region {
    EuCentral1,
    OtherEu(String),
    NonEu(String),
    Unknown,
}

impl Region {
    /// Parses a provider region string fail-closed.
    ///
    /// Recognized EU member-state regions map to `EuCentral1` or `OtherEu`.
    /// Recognized non-EU regions (including UK `eu-west-2` and Switzerland `eu-central-2`)
    /// map to `NonEu`. Any unrecognized string maps to `Unknown`, which is blocked for EU orgs.
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let norm = raw.trim().to_ascii_lowercase();
        match norm.as_str() {
            "eu-central-1" => Self::EuCentral1,
            "eu-west-1" | "eu-west-3" | "eu-north-1" | "eu-south-1" | "eu-south-2"
            | "germanywestcentral" | "westeurope" | "northeurope" | "francecentral"
            | "swedencentral" | "italynorth" | "spaincentral" | "europe-west1" | "europe-west3"
            | "europe-west4" | "europe-west9" | "europe-north1" | "europe-southwest1"
            | "europe-west8" | "europe-west10" | "europe-west12" => Self::OtherEu(norm),
            "eu-west-2" | "eu-central-2" | "europe-west2" | "europe-west6" | "uksouth"
            | "switzerlandnorth" => Self::NonEu(norm),
            s if s.starts_with("us-")
                || s.starts_with("ap-")
                || s.starts_with("ca-")
                || s.starts_with("sa-")
                || s.starts_with("me-")
                || s.starts_with("af-")
                || s.starts_with("il-") =>
            {
                Self::NonEu(norm)
            }
            _ => Self::Unknown,
        }
    }

    /// Returns `true` only when the region is confirmed to be inside the EU.
    #[must_use]
    pub const fn is_eu(&self) -> bool {
        matches!(self, Self::EuCentral1 | Self::OtherEu(_))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::EuCentral1 => "eu-central-1",
            Self::OtherEu(s) | Self::NonEu(s) => s.as_str(),
            Self::Unknown => "unknown",
        }
    }
}

/// Zero-data-retention posture for an LLM provider configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZdrStatus {
    PlatformManagedZdr,
    ByoKeyUnverified,
}

impl ZdrStatus {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::PlatformManagedZdr => "platform_managed_zdr",
            Self::ByoKeyUnverified => "byo_key_unverified",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "platform_managed_zdr" => Some(Self::PlatformManagedZdr),
            "byo_key_unverified" => Some(Self::ByoKeyUnverified),
            _ => None,
        }
    }
}

/// Provider region and ZDR posture evaluated by [`crate::residency::decide_provider`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderZdrMetadata {
    pub region: Region,
    pub zdr_status: ZdrStatus,
}
