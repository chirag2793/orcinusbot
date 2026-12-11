//! Spec 018 loops: small encrypted state documents keyed by kind and id.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::Row;
use uggla_store::{LoopDocRecord, LoopDocRepo, StoreError, audit};
use uuid::Uuid;

use crate::{SqliteOrgScope, map_sqlx_error, parse_rfc3339_utc, parse_uuid_blob};

fn stamp(at: DateTime<Utc>) -> String {
    audit::format_timestamp_rfc3339(audit::normalize_timestamp(at))
}

#[async_trait]
impl LoopDocRepo for SqliteOrgScope {
    async fn put(&self, rec: LoopDocRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO loop_docs (org_id, kind, id, body_enc, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (org_id, kind, id) DO UPDATE SET
               body_enc = excluded.body_enc,
               updated_at = excluded.updated_at",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(&rec.kind)
        .bind(rec.id.as_bytes().as_slice())
        .bind(&rec.body_enc)
        .bind(stamp(rec.updated_at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(&self, kind: &str, id: Uuid) -> Result<Option<LoopDocRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT body_enc, updated_at FROM loop_docs
             WHERE org_id = ?1 AND kind = ?2 AND id = ?3",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(kind)
        .bind(id.as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.map(|r| {
            Ok(LoopDocRecord {
                org_id: self.org_id,
                kind: kind.to_string(),
                id,
                body_enc: r.get("body_enc"),
                updated_at: parse_rfc3339_utc(&r.get::<String, _>("updated_at"))?,
            })
        })
        .transpose()
    }

    async fn list(&self, kind: &str, limit: u32) -> Result<Vec<LoopDocRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, body_enc, updated_at FROM loop_docs
             WHERE org_id = ?1 AND kind = ?2 ORDER BY updated_at DESC LIMIT ?3",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(kind)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter()
            .map(|r| {
                Ok(LoopDocRecord {
                    org_id: self.org_id,
                    kind: kind.to_string(),
                    id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
                    body_enc: r.get("body_enc"),
                    updated_at: parse_rfc3339_utc(&r.get::<String, _>("updated_at"))?,
                })
            })
            .collect()
    }

    async fn delete(&self, kind: &str, id: Uuid) -> Result<bool, StoreError> {
        let done = sqlx::query("DELETE FROM loop_docs WHERE org_id = ?1 AND kind = ?2 AND id = ?3")
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(kind)
            .bind(id.as_bytes().as_slice())
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_error)?;
        Ok(done.rows_affected() > 0)
    }
}
