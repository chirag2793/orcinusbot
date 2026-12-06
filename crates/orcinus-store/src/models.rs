use chrono::{DateTime, Utc};
use orcinus_core::{ActorId, OrgId, OrgResidency, SubjectId, Waiver, ZdrStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganizationRecord {
    pub id: OrgId,
    pub residency: OrgResidency,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectKeyRecord {
    pub subject_id: SubjectId,
    pub org_id: OrgId,
    pub kms_key_ref: String,
    pub audit_salt_enc: Vec<u8>,
    pub rotated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderZdrPolicyRecord {
    pub org_id: OrgId,
    pub provider_id: String,
    pub region: String,
    pub zdr_status: ZdrStatus,
    pub waiver: Option<Waiver>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionPolicyRecord {
    pub org_id: OrgId,
    pub resource_kind: String,
    pub ttl_days: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAudit {
    pub id: Option<Uuid>,
    pub actor_uuid: ActorId,
    pub action_class: String,
    pub payload_hmac: [u8; 32],
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    pub id: Uuid,
    pub org_id: OrgId,
    pub seq: u64,
    pub actor_uuid: ActorId,
    pub action_class: String,
    pub payload_hmac: [u8; 32],
    pub prev_hash: [u8; 32],
    pub row_hash: [u8; 32],
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChainStatus {
    Valid,
    Broken { seq: u64, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainReport {
    pub checked_rows: u64,
    pub last_seq: Option<u64>,
    pub status: ChainStatus,
}

impl ChainReport {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        matches!(self.status, ChainStatus::Valid)
    }
}
