//! Spec 018 loops: small encrypted state documents keyed by kind and id.

use async_trait::async_trait;
use sqlx::Row;
use uggla_store::{LoopDocRecord, LoopDocRepo, StoreError, audit};
use uuid::Uuid;

use crate::{PgOrgScope, begin_scoped_tx, map_sqlx_error};

#[async_trait]
impl LoopDocRepo for PgOrgScope {
    async fn put(&self, rec: LoopDocRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO loop_docs (org_id, kind, id, body_enc, updated_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (org_id, kind, id) DO UPDATE SET
               body_enc = excluded.body_enc,
               updated_at = excluded.updated_at",
        )
        .bind(self.org_id.as_uuid())
        .bind(&rec.kind)
        .bind(rec.id)
        .bind(&rec.body_enc)
        .bind(audit::normalize_timestamp(rec.updated_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(&self, kind: &str, id: Uuid) -> Result<Option<LoopDocRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row =
            sqlx::query("SELECT body_enc, updated_at FROM loop_docs WHERE kind = $1 AND id = $2")
                .bind(kind)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| LoopDocRecord {
            org_id: self.org_id,
            kind: kind.to_string(),
            id,
            body_enc: r.get("body_enc"),
            updated_at: audit::normalize_timestamp(r.get("updated_at")),
        }))
    }

    async fn list(&self, kind: &str, limit: u32) -> Result<Vec<LoopDocRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, body_enc, updated_at FROM loop_docs
             WHERE kind = $1 ORDER BY updated_at DESC LIMIT $2",
        )
        .bind(kind)
        .bind(i64::from(limit))
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows
            .iter()
            .map(|r| LoopDocRecord {
                org_id: self.org_id,
                kind: kind.to_string(),
                id: r.get("id"),
                body_enc: r.get("body_enc"),
                updated_at: audit::normalize_timestamp(r.get("updated_at")),
            })
            .collect())
    }

    async fn delete(&self, kind: &str, id: Uuid) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let done = sqlx::query("DELETE FROM loop_docs WHERE kind = $1 AND id = $2")
            .bind(kind)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(done.rows_affected() > 0)
    }
}
