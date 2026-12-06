use std::fmt;

use chrono::{DateTime, Utc};
use orcinus_core::{ActorId, OrgId, OrgResidency, SandboxId, SubjectId, Waiver, ZdrStatus};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotState {
    Active,
    Archived,
    Deleting,
}

impl BotState {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
            Self::Deleting => "deleting",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "active" => Some(Self::Active),
            "archived" => Some(Self::Archived),
            "deleting" => Some(Self::Deleting),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub name: String,
    pub owner_subject: SubjectId,
    pub config: serde_json::Value,
    pub state: BotState,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxRecord {
    pub id: SandboxId,
    pub org_id: OrgId,
    pub bot_id: Uuid,
    pub driver: String,
    pub state: String,
    pub host_ref: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub bot_id: Uuid,
    pub subject_id: SubjectId,
    pub title: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    User,
    Assistant,
    Tool,
    System,
}

impl MessageRole {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
            Self::System => "system",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "user" => Some(Self::User),
            "assistant" => Some(Self::Assistant),
            "tool" => Some(Self::Tool),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub session_id: Uuid,
    pub subject_id: SubjectId,
    pub seq: u64,
    pub role: MessageRole,
    pub content_enc: Vec<u8>,
    pub content_key_ref: String,
    pub tainted: bool,
    pub created_at: DateTime<Utc>,
}

impl fmt::Debug for MessageRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MessageRecord")
            .field("id", &self.id)
            .field("org_id", &self.org_id)
            .field("session_id", &self.session_id)
            .field("seq", &self.seq)
            .field("role", &self.role)
            .field("content_enc_len", &self.content_enc.len())
            .field("content_key_ref", &self.content_key_ref)
            .field("tainted", &self.tainted)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Queued,
    Running,
    PausedLease,
    NeedsAttention,
    Completed,
    Failed,
    Cancelled,
}

impl RunState {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::PausedLease => "paused_lease",
            Self::NeedsAttention => "needs_attention",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "paused_lease" => Some(Self::PausedLease),
            "needs_attention" => Some(Self::NeedsAttention),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub session_id: Uuid,
    pub bot_id: Uuid,
    pub state: RunState,
    pub claimed_by: Option<String>,
    pub claim_expires_at: Option<DateTime<Utc>>,
    pub tainted: bool,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunStepRecord {
    pub run_id: Uuid,
    pub org_id: OrgId,
    pub step_no: u32,
    pub kind: String,
    pub idempotency_key: String,
    pub idempotent: bool,
    pub intent_enc: Vec<u8>,
    pub result_enc: Option<Vec<u8>>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for RunStepRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunStepRecord")
            .field("run_id", &self.run_id)
            .field("step_no", &self.step_no)
            .field("kind", &self.kind)
            .field("idempotency_key", &self.idempotency_key)
            .field("idempotent", &self.idempotent)
            .field("has_result", &self.result_enc.is_some())
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConnectionRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub provider: String,
    pub base_url: Option<String>,
    pub key_enc: Option<Vec<u8>>,
    pub key_ref: String,
    pub label: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl fmt::Debug for ProviderConnectionRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderConnectionRecord")
            .field("id", &self.id)
            .field("org_id", &self.org_id)
            .field("provider", &self.provider)
            .field("base_url", &self.base_url)
            .field("key_enc", &self.key_enc.as_ref().map(|_| "[REDACTED]"))
            .field("key_ref", &self.key_ref)
            .field("label", &self.label)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub run_id: Option<Uuid>,
    pub provider: String,
    pub model: String,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub figure_kind: String,
    pub cost_micro_eur: Option<i64>,
    pub price_table_version: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlLeaseRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub sandbox_id: SandboxId,
    pub holder_subject: SubjectId,
    pub acquired_at: DateTime<Utc>,
    pub heartbeat_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub released_at: Option<DateTime<Utc>>,
    pub release_reason: Option<String>,
}
