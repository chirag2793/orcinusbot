//! Spec 017: conversation summaries and notes, and runs the user paused.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::Row;
use uggla_store::{
    RunPauseRepo, SessionNoteKind, SessionNoteRecord, SessionNoteRepo, StoreError, audit,
};
use uuid::Uuid;

use crate::{PgOrgScope, begin_scoped_tx, map_sqlx_error};

#[async_trait]
impl SessionNoteRepo for PgOrgScope {
    async fn upsert(&self, rec: SessionNoteRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO session_notes
             (org_id, session_id, kind, body_enc, covers_seq, tainted, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (org_id, session_id, kind) DO UPDATE SET
               body_enc = excluded.body_enc,
               covers_seq = excluded.covers_seq,
               tainted = excluded.tainted,
               updated_at = excluded.updated_at",
        )
        .bind(self.org_id.as_uuid())
        .bind(rec.session_id)
        .bind(rec.kind.as_db_str())
        .bind(&rec.body_enc)
        .bind(i64::try_from(rec.covers_seq).unwrap_or(i64::MAX))
        .bind(rec.tainted)
        .bind(audit::normalize_timestamp(rec.updated_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(
        &self,
        session_id: Uuid,
        kind: SessionNoteKind,
    ) -> Result<Option<SessionNoteRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT body_enc, covers_seq, tainted, updated_at FROM session_notes
             WHERE session_id = $1 AND kind = $2",
        )
        .bind(session_id)
        .bind(kind.as_db_str())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| SessionNoteRecord {
            org_id: self.org_id,
            session_id,
            kind,
            body_enc: r.get("body_enc"),
            covers_seq: u64::try_from(r.get::<i64, _>("covers_seq")).unwrap_or(0),
            tainted: r.get("tainted"),
            updated_at: audit::normalize_timestamp(r.get("updated_at")),
        }))
    }
}

#[async_trait]
impl RunPauseRepo for PgOrgScope {
    async fn pause(&self, run_id: Uuid, at: DateTime<Utc>) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "INSERT INTO run_pauses (org_id, run_id, requested_at) VALUES ($1, $2, $3)
             ON CONFLICT (org_id, run_id) DO NOTHING",
        )
        .bind(self.org_id.as_uuid())
        .bind(run_id)
        .bind(audit::normalize_timestamp(at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn resume(&self, run_id: Uuid) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query("DELETE FROM run_pauses WHERE run_id = $1")
            .bind(run_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn is_paused(&self, run_id: Uuid) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query("SELECT 1 AS one FROM run_pauses WHERE run_id = $1")
            .bind(run_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.is_some())
    }
}
