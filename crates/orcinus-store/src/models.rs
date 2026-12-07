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
    pub chain_key_version: u32,
    pub created_at: DateTime<Utc>,
}

/// Chain-key rotation policy (`R3` / `FR-015`): default annual (365 days) or on compromise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainKeyRotationPolicy {
    pub max_age_days: i64,
}

impl Default for ChainKeyRotationPolicy {
    fn default() -> Self {
        Self { max_age_days: 365 }
    }
}

impl ChainKeyRotationPolicy {
    #[must_use]
    pub fn needs_rotation(&self, key_created_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
        now.signed_duration_since(key_created_at).num_days() >= self.max_age_days.max(1)
    }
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
    SuspendedApproval,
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
            Self::SuspendedApproval => "suspended_approval",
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
            "suspended_approval" => Some(Self::SuspendedApproval),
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

// --- 003-vault-policy-approvals records ---

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DekEnvelopeRecord {
    pub key_id: Uuid,
    pub org_id: OrgId,
    pub scope: String,
    pub subject_id: Option<SubjectId>,
    pub wrapped_dek: Vec<u8>,
    pub kek_ref: String,
    pub state: String,
    pub created_at: DateTime<Utc>,
    pub shredded_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for DekEnvelopeRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DekEnvelopeRecord")
            .field("key_id", &self.key_id)
            .field("org_id", &self.org_id)
            .field("scope", &self.scope)
            .field("subject_id", &self.subject_id)
            .field("wrapped_dek", &"[REDACTED]")
            .field("kek_ref", &self.kek_ref)
            .field("state", &self.state)
            .finish()
    }
}

/// Write-only input for storing a sealed secret; never returned by read APIs.
#[derive(Clone, PartialEq, Eq)]
pub struct NewSecretRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub handle: String,
    pub kind: String,
    pub value_enc: Vec<u8>,
    pub key_id: Uuid,
    pub origin_pattern: String,
    pub created_at: DateTime<Utc>,
}

impl fmt::Debug for NewSecretRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewSecretRecord")
            .field("id", &self.id)
            .field("org_id", &self.org_id)
            .field("handle", &self.handle)
            .field("kind", &self.kind)
            .field("value_enc", &"[REDACTED]")
            .field("key_id", &self.key_id)
            .field("origin_pattern", &self.origin_pattern)
            .finish()
    }
}

/// Metadata-only projection of `secrets` (structurally omits `value_enc`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretMetadataRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub handle: String,
    pub kind: String,
    pub key_id: Uuid,
    pub origin_pattern: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretGrantRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub secret_id: Uuid,
    pub bot_id: Uuid,
    pub granted_by: SubjectId,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyRuleRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub bot_id: Option<Uuid>,
    pub tool_glob: String,
    pub risk_class: String,
    pub origin_matcher: Option<String>,
    pub taint_condition: String,
    pub effect: String,
    pub taint_safe: bool,
    pub scope: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_by: SubjectId,
    pub version: i32,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub run_id: Uuid,
    pub step_no: i32,
    pub request_hash: [u8; 32],
    pub summary: String,
    pub risk_class: String,
    pub origin: Option<String>,
    pub tainted: bool,
    pub state: String,
    pub expires_at: DateTime<Utc>,
    pub decided_by: Option<SubjectId>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decision_scope: Option<String>,
    pub decision_sig: Option<Vec<u8>>,
    pub created_at: DateTime<Utc>,
}

impl fmt::Debug for ApprovalRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApprovalRecord")
            .field("id", &self.id)
            .field("org_id", &self.org_id)
            .field("run_id", &self.run_id)
            .field("step_no", &self.step_no)
            .field("risk_class", &self.risk_class)
            .field("tainted", &self.tainted)
            .field("state", &self.state)
            .field("decision_scope", &self.decision_scope)
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenMapRecord {
    pub run_id: Uuid,
    pub org_id: OrgId,
    pub map_enc: Vec<u8>,
    pub key_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

impl fmt::Debug for TokenMapRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenMapRecord")
            .field("run_id", &self.run_id)
            .field("org_id", &self.org_id)
            .field("map_enc", &"[REDACTED]")
            .field("key_id", &self.key_id)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub scope: String,
    pub scope_id: Option<Uuid>,
    pub period: String,
    pub cap_micro_eur: i64,
    pub spent_micro_eur: i64,
    pub reserved_micro_eur: i64,
    pub on_cap: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetReservationRecord {
    pub id: Uuid,
    pub budget_id: Uuid,
    pub run_id: Uuid,
    pub amount_micro_eur: i64,
    pub state: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErasureRequestRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub subject_id: SubjectId,
    pub requested_by: SubjectId,
    pub state: String,
    pub tombstone_key: Option<String>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaArtifactRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub subject_id: SubjectId,
    pub session_id: Option<Uuid>,
    pub s3_key: String,
    pub resource_kind: String,
    pub created_at: DateTime<Utc>,
    pub tombstoned: bool,
}

// --- 005-connector-framework records ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorReviewStatus {
    Unreviewed,
    InReview,
    Verified,
    Rejected,
    Revoked,
}

impl ConnectorReviewStatus {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Unreviewed => "unreviewed",
            Self::InReview => "in_review",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
            Self::Revoked => "revoked",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "unreviewed" => Some(Self::Unreviewed),
            "in_review" => Some(Self::InReview),
            "verified" => Some(Self::Verified),
            "rejected" => Some(Self::Rejected),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorVisibility {
    FirstParty,
    Public,
    Org,
}

impl ConnectorVisibility {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::FirstParty => "first_party",
            Self::Public => "public",
            Self::Org => "org",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "first_party" => Some(Self::FirstParty),
            "public" => Some(Self::Public),
            "org" => Some(Self::Org),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorTrust {
    Verified,
    Unverified,
}

impl ConnectorTrust {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Unverified => "unverified",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "verified" => Some(Self::Verified),
            "unverified" => Some(Self::Unverified),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorInstallState {
    Installed,
    Connected,
    NeedsReauth,
    Disabled,
}

impl ConnectorInstallState {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Connected => "connected",
            Self::NeedsReauth => "needs_reauth",
            Self::Disabled => "disabled",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "installed" => Some(Self::Installed),
            "connected" => Some(Self::Connected),
            "needs_reauth" => Some(Self::NeedsReauth),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorBreakerState {
    Closed,
    Open,
    HalfOpen,
}

impl ConnectorBreakerState {
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Open => "open",
            Self::HalfOpen => "half_open",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "closed" => Some(Self::Closed),
            "open" => Some(Self::Open),
            "half_open" => Some(Self::HalfOpen),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorListingRecord {
    pub id: Uuid,
    pub connector_id: String,
    pub version: String,
    pub manifest_digest: [u8; 32],
    pub manifest: serde_json::Value,
    pub publisher: String,
    pub signature: Option<Vec<u8>>,
    pub countersignature: Option<Vec<u8>>,
    pub review_status: ConnectorReviewStatus,
    pub visibility: ConnectorVisibility,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorInstallRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub listing_id: Uuid,
    pub pinned_digest: [u8; 32],
    pub trust: ConnectorTrust,
    pub state: ConnectorInstallState,
    pub oauth_app_ref: Option<String>,
    pub token_secret_id: Option<Uuid>,
    pub installed_by: SubjectId,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorGrantRecord {
    pub id: Uuid,
    pub org_id: OrgId,
    pub install_id: Uuid,
    pub bot_id: Uuid,
    pub tools_allowed: Vec<String>,
    pub granted_by: SubjectId,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorToolRiskRecord {
    pub install_id: Uuid,
    pub org_id: OrgId,
    pub tool: String,
    pub risk_class: String,
    pub idempotent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorRateStateRecord {
    pub install_id: Uuid,
    pub org_id: OrgId,
    pub tool: String,
    pub window_start: DateTime<Utc>,
    pub calls: i32,
    pub breaker: ConnectorBreakerState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustRootRecord {
    pub id: Uuid,
    pub name: String,
    pub public_key: Vec<u8>,
    pub valid_from: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}
