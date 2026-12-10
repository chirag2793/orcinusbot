//! Spec 017: conversation summaries and notes, and runs the user paused.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::Row;
use uggla_store::{
    RunPauseRepo, SessionNoteKind, SessionNoteRecord, SessionNoteRepo, StoreError, audit,
};
use uuid::Uuid;

use crate::{SqliteOrgScope, map_sqlx_error, parse_rfc3339_utc};

fn stamp(at: DateTime<Utc>) -> String {
    audit::format_timestamp_rfc3339(audit::normalize_timestamp(at))
}

#[async_trait]
impl SessionNoteRepo for SqliteOrgScope {
    async fn upsert(&self, rec: SessionNoteRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO session_notes
             (org_id, session_id, kind, body_enc, covers_seq, tainted, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (org_id, session_id, kind) DO UPDATE SET
               body_enc = excluded.body_enc,
               covers_seq = excluded.covers_seq,
               tainted = excluded.tainted,
               updated_at = excluded.updated_at",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.session_id.as_bytes().as_slice())
        .bind(rec.kind.as_db_str())
        .bind(&rec.body_enc)
        .bind(i64::try_from(rec.covers_seq).unwrap_or(i64::MAX))
        .bind(i64::from(rec.tainted))
        .bind(stamp(rec.updated_at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(
        &self,
        session_id: Uuid,
        kind: SessionNoteKind,
    ) -> Result<Option<SessionNoteRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT body_enc, covers_seq, tainted, updated_at FROM session_notes
             WHERE org_id = ?1 AND session_id = ?2 AND kind = ?3",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(session_id.as_bytes().as_slice())
        .bind(kind.as_db_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.map(|r| {
            Ok(SessionNoteRecord {
                org_id: self.org_id,
                session_id,
                kind,
                body_enc: r.get("body_enc"),
                covers_seq: u64::try_from(r.get::<i64, _>("covers_seq")).unwrap_or(0),
                tainted: r.get::<i64, _>("tainted") != 0,
                updated_at: parse_rfc3339_utc(&r.get::<String, _>("updated_at"))?,
            })
        })
        .transpose()
    }
}

#[async_trait]
impl RunPauseRepo for SqliteOrgScope {
    async fn pause(&self, run_id: Uuid, at: DateTime<Utc>) -> Result<bool, StoreError> {
        let res = sqlx::query(
            "INSERT INTO run_pauses (org_id, run_id, requested_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (org_id, run_id) DO NOTHING",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(run_id.as_bytes().as_slice())
        .bind(stamp(at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn resume(&self, run_id: Uuid) -> Result<bool, StoreError> {
        let res = sqlx::query("DELETE FROM run_pauses WHERE org_id = ?1 AND run_id = ?2")
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(run_id.as_bytes().as_slice())
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn is_paused(&self, run_id: Uuid) -> Result<bool, StoreError> {
        let row = sqlx::query("SELECT 1 FROM run_pauses WHERE org_id = ?1 AND run_id = ?2")
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(run_id.as_bytes().as_slice())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_error)?;
        Ok(row.is_some())
    }
}
