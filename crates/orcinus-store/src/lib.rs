//! Store repository traits, migration validation, audit hash chain, and shared contract suite.

pub mod audit;
pub mod error;
pub mod migrations;
pub mod models;

#[cfg(feature = "contract")]
pub mod contract;

use async_trait::async_trait;
use orcinus_core::{OrgId, OrgResidency, SubjectId};

pub use error::StoreError;
pub use models::{
    AuditRow, ChainReport, ChainStatus, NewAudit, OrganizationRecord, ProviderZdrPolicyRecord,
    RetentionPolicyRecord, SubjectKeyRecord,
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
}

pub trait OrgScope: Send + Sync {
    fn org_id(&self) -> OrgId;
    fn subject_keys(&self) -> &dyn SubjectKeyRepo;
    fn provider_policies(&self) -> &dyn ProviderPolicyRepo;
    fn retention(&self) -> &dyn RetentionRepo;
    fn audit(&self) -> &dyn AuditRepo;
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
