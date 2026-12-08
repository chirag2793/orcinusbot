use async_trait::async_trait;
use chrono::{DateTime, Utc};
use orcinus_core::OrgId;
use orcinus_store::{BackgroundTaskRecord, BackgroundTaskRepo, StoreError, audit};
use sqlx::{Row, sqlite::SqliteRow};
use uuid::Uuid;

use crate::{SqliteOrgScope, map_sqlx_error, parse_rfc3339_utc, parse_uuid_blob};

const COLUMNS: &str = "run_id, org_id, parent_session_id, parent_run_id, task_session_id, \
                       title_enc, created_at, reported_at";

fn parse(r: &SqliteRow, org_id: OrgId) -> Result<BackgroundTaskRecord, StoreError> {
    let id = |column: &str| parse_uuid_blob(&r.get::<Vec<u8>, _>(column));
    let reported: Option<String> = r.get("reported_at");
    Ok(BackgroundTaskRecord {
        run_id: id("run_id")?,
        org_id,
        parent_session_id: id("parent_session_id")?,
        parent_run_id: id("parent_run_id")?,
        task_session_id: id("task_session_id")?,
        title_enc: r.get("title_enc"),
        created_at: parse_rfc3339_utc(&r.get::<String, _>("created_at"))?,
        reported_at: reported.as_deref().map(parse_rfc3339_utc).transpose()?,
    })
}

fn stamp(at: DateTime<Utc>) -> String {
    audit::format_timestamp_rfc3339(audit::normalize_timestamp(at))
}

#[async_trait]
impl BackgroundTaskRepo for SqliteOrgScope {
    async fn insert(&self, rec: BackgroundTaskRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO background_tasks
             (run_id, org_id, parent_session_id, parent_run_id, task_session_id, title_enc,
              created_at, reported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )
        .bind(rec.run_id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.parent_session_id.as_bytes().as_slice())
        .bind(rec.parent_run_id.as_bytes().as_slice())
        .bind(rec.task_session_id.as_bytes().as_slice())
        .bind(&rec.title_enc)
        .bind(stamp(rec.created_at))
        .bind(rec.reported_at.map(stamp))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(&self, run_id: Uuid) -> Result<Option<BackgroundTaskRecord>, StoreError> {
        let sql =
            format!("SELECT {COLUMNS} FROM background_tasks WHERE org_id = ?1 AND run_id = ?2");
        sqlx::query(&sql)
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(run_id.as_bytes().as_slice())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_error)?
            .map(|r| parse(&r, self.org_id))
            .transpose()
    }

    async fn list_by_parent(
        &self,
        parent_session_id: Uuid,
    ) -> Result<Vec<BackgroundTaskRecord>, StoreError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM background_tasks
             WHERE org_id = ?1 AND parent_session_id = ?2 ORDER BY created_at, run_id"
        );
        sqlx::query(&sql)
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(parent_session_id.as_bytes().as_slice())
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_error)?
            .iter()
            .map(|r| parse(r, self.org_id))
            .collect()
    }

    async fn task_session_ids(&self) -> Result<Vec<Uuid>, StoreError> {
        sqlx::query("SELECT task_session_id FROM background_tasks WHERE org_id = ?1")
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_error)?
            .iter()
            .map(|r| parse_uuid_blob(&r.get::<Vec<u8>, _>("task_session_id")))
            .collect()
    }

    async fn mark_reported(&self, run_id: Uuid, at: DateTime<Utc>) -> Result<bool, StoreError> {
        let done = sqlx::query(
            "UPDATE background_tasks SET reported_at = ?3
             WHERE org_id = ?1 AND run_id = ?2 AND reported_at IS NULL",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(run_id.as_bytes().as_slice())
        .bind(stamp(at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(done.rows_affected() == 1)
    }
}
