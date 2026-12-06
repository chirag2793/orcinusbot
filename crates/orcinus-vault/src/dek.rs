use std::fmt;

use chrono::{DateTime, Utc};
use orcinus_core::{OrgId, SubjectId};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::envelope::PlaintextDek;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DekScope {
    Org,
    Subject(SubjectId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DekState {
    Active,
    Shredded,
}

impl DekState {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Shredded => "shredded",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "active" => Some(Self::Active),
            "shredded" => Some(Self::Shredded),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DekEnvelope {
    pub key_id: Uuid,
    pub org_id: OrgId,
    pub scope: DekScope,
    pub wrapped_dek: Vec<u8>,
    pub kek_ref: String,
    pub state: DekState,
    pub created_at: DateTime<Utc>,
    pub shredded_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for DekEnvelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DekEnvelope")
            .field("key_id", &self.key_id)
            .field("org_id", &self.org_id)
            .field("scope", &self.scope)
            .field("wrapped_dek", &"[REDACTED]")
            .field("kek_ref", &self.kek_ref)
            .field("state", &self.state)
            .field("created_at", &self.created_at)
            .field("shredded_at", &self.shredded_at)
            .finish()
    }
}

/// Generates a fresh 256-bit DEK from the OS CSPRNG.
#[must_use]
pub fn generate_dek() -> PlaintextDek {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let dek = PlaintextDek::from_bytes(bytes);
    zeroize::Zeroize::zeroize(&mut bytes);
    dek
}
