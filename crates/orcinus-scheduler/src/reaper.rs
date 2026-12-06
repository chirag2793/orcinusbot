use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use orcinus_store::{OrgScope, StoreError};
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum ReaperError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("object storage purge error: {0}")]
    ObjectPurge(String),
}

#[derive(Debug, Clone)]
pub struct ReaperConfig {
    /// Default retention window for media artifacts when no org policy overrides it (`FR-013`).
    pub default_media_ttl_days: u32,
    pub compaction_batch_size: u32,
}

impl Default for ReaperConfig {
    fn default() -> Self {
        Self {
            default_media_ttl_days: 7,
            compaction_batch_size: 500,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReaperOutcome {
    pub compacted_rows: u64,
    pub completed_erasure_requests: u64,
    pub purged_media_rows: u64,
    pub purged_objects: u64,
}

#[async_trait]
pub trait ObjectPurger: Send + Sync {
    async fn purge_prefix(&self, prefix: &str) -> Result<u64, ReaperError>;
    async fn purge_keys(&self, keys: &[String]) -> Result<u64, ReaperError>;
}

pub struct NoopObjectPurger;

#[async_trait]
impl ObjectPurger for NoopObjectPurger {
    async fn purge_prefix(&self, _prefix: &str) -> Result<u64, ReaperError> {
        Ok(0)
    }

    async fn purge_keys(&self, _keys: &[String]) -> Result<u64, ReaperError> {
        Ok(0)
    }
}

pub struct ReaperService;

impl ReaperService {
    /// Idempotently compacts tombstoned subject records and purges expired media artifacts (`FR-012`, `FR-013`).
    pub async fn run_once(
        scope: &dyn OrgScope,
        purger: &dyn ObjectPurger,
        cfg: &ReaperConfig,
        now: DateTime<Utc>,
    ) -> Result<ReaperOutcome, ReaperError> {
        let mut out = ReaperOutcome::default();
        let batch = cfg.compaction_batch_size.max(1);

        // 1. Async Step 4 compaction of tombstoned (`compacting`) erasure requests
        let incomplete = scope.erasures().list_incomplete().await?;
        for req in incomplete {
            if req.state != "compacting" {
                continue;
            }
            loop {
                let n = scope
                    .erasures()
                    .compact_tombstoned(req.subject_id, batch)
                    .await?;
                out.compacted_rows += n;
                if n < u64::from(batch) {
                    break;
                }
            }
            let prefix = format!("media/{}", req.subject_id.as_uuid());
            out.purged_objects += purger.purge_prefix(&prefix).await?;
            scope
                .erasures()
                .update_state(req.id, "done", req.tombstone_key.as_deref(), Some(now))
                .await?;
            out.completed_erasure_requests += 1;
        }

        // 2. Media retention TTL purge respecting per-org `retention_policies` (default 7 days for `media`)
        let policies = scope.retention().list().await?;
        let mut has_media_policy = false;
        for pol in policies {
            if pol.resource_kind == "media" {
                has_media_policy = true;
            }
            let (rows, objs) = Self::purge_kind(
                scope,
                purger,
                &pol.resource_kind,
                pol.ttl_days.max(0) as u32,
                batch,
                now,
            )
            .await?;
            out.purged_media_rows += rows;
            out.purged_objects += objs;
        }
        if !has_media_policy {
            let (rows, objs) = Self::purge_kind(
                scope,
                purger,
                "media",
                cfg.default_media_ttl_days,
                batch,
                now,
            )
            .await?;
            out.purged_media_rows += rows;
            out.purged_objects += objs;
        }

        Ok(out)
    }

    async fn purge_kind(
        scope: &dyn OrgScope,
        purger: &dyn ObjectPurger,
        resource_kind: &str,
        retention_days: u32,
        batch: u32,
        now: DateTime<Utc>,
    ) -> Result<(u64, u64), ReaperError> {
        let cutoff = now - Duration::days(i64::from(retention_days));
        let mut total_rows = 0u64;
        let mut total_objs = 0u64;
        loop {
            let expired = scope
                .media_artifacts()
                .list_expired(resource_kind, cutoff, batch)
                .await?;
            if expired.is_empty() {
                break;
            }
            let keys: Vec<String> = expired.iter().map(|m| m.s3_key.clone()).collect();
            let ids: Vec<Uuid> = expired.iter().map(|m| m.id).collect();
            // Purge S3 objects BEFORE deleting DB metadata so a crash mid-batch replays cleanly.
            total_objs += purger.purge_keys(&keys).await?;
            total_rows += scope.media_artifacts().delete_by_ids(&ids).await?;
            if ids.len() < batch as usize {
                break;
            }
        }
        Ok((total_rows, total_objs))
    }
}
