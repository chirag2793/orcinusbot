//! Store repository traits, migration validation, audit hash chain, and shared contract suite.

pub mod audit;
pub mod error;
pub mod migrations;
pub mod models;

#[cfg(feature = "contract")]
pub mod contract;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use orcinus_core::{OrgId, OrgResidency, SandboxId, SubjectId};
use secrecy::SecretString;
use uuid::Uuid;
use zeroize::Zeroizing;

pub use error::StoreError;
pub use models::{
    AuditRow, BotRecord, BotState, ChainReport, ChainStatus, ControlLeaseRecord, MessageRecord,
    MessageRole, NewAudit, OrganizationRecord, ProviderConnectionRecord, ProviderZdrPolicyRecord,
    RetentionPolicyRecord, RunRecord, RunState, RunStepRecord, SandboxRecord, SessionRecord,
    SubjectKeyRecord, UsageRecord,
};

pub const CORE_CRATE: &str = orcinus_core::CRATE_NAME;

#[async_trait]
pub trait Store: Send + Sync {
    async fn scope(&self, org: OrgId) -> Result<Box<dyn OrgScope>, StoreError>;
    async fn migrate(&self) -> Result<(), StoreError>;
    async fn health(&self) -> Result<(), StoreError>;
    async fn ensure_org(
        &self,
        org: OrgId,
        residency: OrgResidency,
    ) -> Result<OrganizationRecord, StoreError>;
    async fn list_org_ids(&self) -> Result<Vec<OrgId>, StoreError>;
}

pub trait OrgScope: Send + Sync {
    fn org_id(&self) -> OrgId;
    fn seal_interim(&self, plaintext: &[u8]) -> Result<Vec<u8>, StoreError>;
    fn unseal_interim(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, StoreError>;
    fn subject_keys(&self) -> &dyn SubjectKeyRepo;
    fn provider_policies(&self) -> &dyn ProviderPolicyRepo;
    fn retention(&self) -> &dyn RetentionRepo;
    fn audit(&self) -> &dyn AuditRepo;
    fn bots(&self) -> &dyn BotRepo;
    fn sandboxes(&self) -> &dyn SandboxRepo;
    fn sessions(&self) -> &dyn SessionRepo;
    fn messages(&self) -> &dyn MessageRepo;
    fn runs(&self) -> &dyn RunRepo;
    fn steps(&self) -> &dyn StepRepo;
    fn provider_connections(&self) -> &dyn ProviderConnectionRepo;
    fn usage(&self) -> &dyn UsageRepo;
    fn leases(&self) -> &dyn LeaseRepo;
}

#[async_trait]
pub trait SubjectKeyRepo: Send + Sync {
    async fn upsert(&self, record: SubjectKeyRecord) -> Result<(), StoreError>;
    async fn get(&self, subject_id: SubjectId) -> Result<Option<SubjectKeyRecord>, StoreError>;
    async fn list(&self) -> Result<Vec<SubjectKeyRecord>, StoreError>;
    async fn delete(&self, subject_id: SubjectId) -> Result<bool, StoreError>;
}

#[async_trait]
pub trait ProviderPolicyRepo: Send + Sync {
    async fn upsert(&self, record: ProviderZdrPolicyRecord) -> Result<(), StoreError>;
    async fn get(&self, provider_id: &str) -> Result<Option<ProviderZdrPolicyRecord>, StoreError>;
    async fn list(&self) -> Result<Vec<ProviderZdrPolicyRecord>, StoreError>;
    async fn delete(&self, provider_id: &str) -> Result<bool, StoreError>;
}

#[async_trait]
pub trait RetentionRepo: Send + Sync {
    async fn upsert(&self, record: RetentionPolicyRecord) -> Result<(), StoreError>;
    async fn get(&self, resource_kind: &str) -> Result<Option<RetentionPolicyRecord>, StoreError>;
    async fn list(&self) -> Result<Vec<RetentionPolicyRecord>, StoreError>;
    async fn delete(&self, resource_kind: &str) -> Result<bool, StoreError>;
}

#[async_trait]
pub trait AuditRepo: Send + Sync {
    async fn append(&self, entry: NewAudit) -> Result<AuditRow, StoreError>;
    async fn get_by_seq(&self, seq: u64) -> Result<Option<AuditRow>, StoreError>;
    async fn list_from(&self, from_seq: u64) -> Result<Vec<AuditRow>, StoreError>;
    async fn verify(&self, from_seq: u64) -> Result<ChainReport, StoreError>;
}

#[async_trait]
pub trait BotRepo: Send + Sync {
    async fn upsert(&self, record: BotRecord) -> Result<(), StoreError>;
    async fn get(&self, bot_id: Uuid) -> Result<Option<BotRecord>, StoreError>;
    async fn list(&self, include_archived: bool) -> Result<Vec<BotRecord>, StoreError>;
    async fn set_state(&self, bot_id: Uuid, state: BotState) -> Result<bool, StoreError>;
}

#[async_trait]
pub trait SandboxRepo: Send + Sync {
    async fn upsert(&self, record: SandboxRecord) -> Result<(), StoreError>;
    async fn get(&self, sandbox_id: SandboxId) -> Result<Option<SandboxRecord>, StoreError>;
    async fn list_by_bot(&self, bot_id: Uuid) -> Result<Vec<SandboxRecord>, StoreError>;
}

#[async_trait]
pub trait SessionRepo: Send + Sync {
    async fn create(&self, record: SessionRecord) -> Result<(), StoreError>;
    async fn get(&self, session_id: Uuid) -> Result<Option<SessionRecord>, StoreError>;
    async fn list_by_bot(
        &self,
        bot_id: Uuid,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<SessionRecord>, StoreError>;
}

#[async_trait]
pub trait MessageRepo: Send + Sync {
    async fn append(
        &self,
        session_id: Uuid,
        subject_id: SubjectId,
        role: MessageRole,
        content_enc: Vec<u8>,
        content_key_ref: &str,
        tainted: bool,
    ) -> Result<MessageRecord, StoreError>;
    async fn list_paginated(
        &self,
        session_id: Uuid,
        after_seq: u64,
        limit: u32,
    ) -> Result<Vec<MessageRecord>, StoreError>;
}

#[async_trait]
pub trait RunRepo: Send + Sync {
    async fn create(&self, record: RunRecord) -> Result<(), StoreError>;
    async fn get(&self, run_id: Uuid) -> Result<Option<RunRecord>, StoreError>;
    async fn claim_next(
        &self,
        worker_id: &str,
        now: DateTime<Utc>,
        lease_ttl_secs: i64,
    ) -> Result<Option<RunRecord>, StoreError>;
    async fn update_state(
        &self,
        run_id: Uuid,
        state: RunState,
        tainted: bool,
        finished_at: Option<DateTime<Utc>>,
    ) -> Result<bool, StoreError>;
    async fn list_by_session(&self, session_id: Uuid) -> Result<Vec<RunRecord>, StoreError>;
}

#[async_trait]
pub trait StepRepo: Send + Sync {
    async fn record_intent(&self, step: RunStepRecord) -> Result<(), StoreError>;
    async fn record_result(
        &self,
        run_id: Uuid,
        step_no: u32,
        result_enc: Vec<u8>,
        finished_at: DateTime<Utc>,
    ) -> Result<(), StoreError>;
    async fn list_steps(&self, run_id: Uuid) -> Result<Vec<RunStepRecord>, StoreError>;
}

#[async_trait]
pub trait ProviderConnectionRepo: Send + Sync {
    async fn upsert_encrypted(
        &self,
        id: Uuid,
        provider: &str,
        base_url: Option<&str>,
        api_key: Option<&SecretString>,
        key_ref: &str,
        label: Option<&str>,
    ) -> Result<ProviderConnectionRecord, StoreError>;
    async fn get_decrypted(
        &self,
        id: Uuid,
    ) -> Result<Option<(ProviderConnectionRecord, Option<Zeroizing<String>>)>, StoreError>;
    async fn list(&self) -> Result<Vec<ProviderConnectionRecord>, StoreError>;
    async fn delete(&self, id: Uuid) -> Result<bool, StoreError>;
}

#[async_trait]
pub trait UsageRepo: Send + Sync {
    async fn record(&self, record: UsageRecord) -> Result<(), StoreError>;
    async fn list_by_run(&self, run_id: Uuid) -> Result<Vec<UsageRecord>, StoreError>;
    async fn list_org(&self, limit: u32) -> Result<Vec<UsageRecord>, StoreError>;
}

#[async_trait]
pub trait LeaseRepo: Send + Sync {
    async fn try_acquire(
        &self,
        sandbox_id: SandboxId,
        holder_subject: SubjectId,
        now: DateTime<Utc>,
        ttl_secs: i64,
    ) -> Result<ControlLeaseRecord, StoreError>;
    async fn heartbeat(
        &self,
        lease_id: Uuid,
        holder_subject: SubjectId,
        now: DateTime<Utc>,
        ttl_secs: i64,
    ) -> Result<ControlLeaseRecord, StoreError>;
    async fn release(
        &self,
        lease_id: Uuid,
        holder_subject: SubjectId,
        reason: &str,
        now: DateTime<Utc>,
    ) -> Result<bool, StoreError>;
    async fn active_for_sandbox(
        &self,
        sandbox_id: SandboxId,
        now: DateTime<Utc>,
    ) -> Result<Option<ControlLeaseRecord>, StoreError>;
}
