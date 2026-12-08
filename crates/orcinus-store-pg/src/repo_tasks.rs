use async_trait::async_trait;
use chrono::{DateTime, Utc};
use orcinus_store::{BackgroundTaskRecord, BackgroundTaskRepo, StoreError, audit};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use crate::{PgOrgScope, begin_scoped_tx, map_sqlx_error};

const COLUMNS: &str = "run_id, org_id, parent_session_id, parent_run_id, task_session_id, \
                       title_enc, created_at, reported_at";

fn parse(r: &PgRow) -> BackgroundTaskRecord {
    let reported: Option<DateTime<Utc>> = r.get("reported_at");
    BackgroundTaskRecord {
        run_id: r.get("run_id"),
        org_id: orcinus_core::OrgId::from_uuid(r.get("org_id")),
        parent_session_id: r.get("parent_session_id"),
        parent_run_id: r.get("parent_run_id"),
        task_session_id: r.get("task_session_id"),
        title_enc: r.get("title_enc"),
        created_at: audit::normalize_timestamp(r.get("created_at")),
        reported_at: reported.map(audit::normalize_timestamp),
    }
}

#[async_trait]
impl BackgroundTaskRepo for PgOrgScope {
    async fn insert(&self, rec: BackgroundTaskRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO background_tasks
             (run_id, org_id, parent_session_id, parent_run_id, task_session_id, title_enc,
              created_at, reported_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(rec.run_id)
        .bind(self.org_id.as_uuid())
        .bind(rec.parent_session_id)
        .bind(rec.parent_run_id)
        .bind(rec.task_session_id)
        .bind(&rec.title_enc)
        .bind(audit::normalize_timestamp(rec.created_at))
        .bind(rec.reported_at.map(audit::normalize_timestamp))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(&self, run_id: Uuid) -> Result<Option<BackgroundTaskRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let sql = format!("SELECT {COLUMNS} FROM background_tasks WHERE run_id = $1");
        let row = sqlx::query(&sql)
            .bind(run_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.as_ref().map(parse))
    }

    async fn list_by_parent(
        &self,
        parent_session_id: Uuid,
    ) -> Result<Vec<BackgroundTaskRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let sql = format!(
            "SELECT {COLUMNS} FROM background_tasks
             WHERE parent_session_id = $1 ORDER BY created_at, run_id"
        );
        let rows = sqlx::query(&sql)
            .bind(parent_session_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse).collect())
    }

    async fn task_session_ids(&self) -> Result<Vec<Uuid>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query("SELECT task_session_id FROM background_tasks")
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(|r| r.get("task_session_id")).collect())
    }

    async fn mark_reported(&self, run_id: Uuid, at: DateTime<Utc>) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let done = sqlx::query(
            "UPDATE background_tasks SET reported_at = $2
             WHERE run_id = $1 AND reported_at IS NULL",
        )
        .bind(run_id)
        .bind(audit::normalize_timestamp(at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(done.rows_affected() == 1)
    }
}
