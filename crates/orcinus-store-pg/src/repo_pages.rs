use async_trait::async_trait;
use orcinus_store::{PageRecord, PageRepo, StoreError, audit};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use crate::{PgOrgScope, begin_scoped_tx, map_sqlx_error};

const COLUMNS: &str =
    "id, org_id, bot_id, slug, title_enc, content_enc, tainted, version, created_at, updated_at";

fn parse(r: &PgRow) -> PageRecord {
    PageRecord {
        id: r.get("id"),
        org_id: orcinus_core::OrgId::from_uuid(r.get("org_id")),
        bot_id: r.get("bot_id"),
        slug: r.get("slug"),
        title_enc: r.get("title_enc"),
        content_enc: r.get("content_enc"),
        tainted: r.get("tainted"),
        version: u32::try_from(r.get::<i32, _>("version")).unwrap_or(u32::MAX),
        created_at: audit::normalize_timestamp(r.get("created_at")),
        updated_at: audit::normalize_timestamp(r.get("updated_at")),
    }
}

#[async_trait]
impl PageRepo for PgOrgScope {
    async fn upsert(&self, rec: PageRecord) -> Result<PageRecord, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let sql = format!(
            "INSERT INTO pages
             (id, org_id, bot_id, slug, title_enc, content_enc, tainted, version, created_at,
              updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 1, $8, $8)
             ON CONFLICT (org_id, bot_id, slug) DO UPDATE SET
               title_enc = excluded.title_enc,
               content_enc = excluded.content_enc,
               tainted = excluded.tainted,
               version = pages.version + 1,
               updated_at = excluded.updated_at
             RETURNING {COLUMNS}"
        );
        let row = sqlx::query(&sql)
            .bind(rec.id)
            .bind(self.org_id.as_uuid())
            .bind(rec.bot_id)
            .bind(&rec.slug)
            .bind(&rec.title_enc)
            .bind(&rec.content_enc)
            .bind(rec.tainted)
            .bind(audit::normalize_timestamp(rec.updated_at))
            .fetch_one(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(parse(&row))
    }

    async fn get(&self, id: Uuid) -> Result<Option<PageRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let sql = format!("SELECT {COLUMNS} FROM pages WHERE id = $1");
        let row = sqlx::query(&sql)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.as_ref().map(parse))
    }

    async fn get_by_slug(
        &self,
        bot_id: Uuid,
        slug: &str,
    ) -> Result<Option<PageRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let sql = format!("SELECT {COLUMNS} FROM pages WHERE bot_id = $1 AND slug = $2");
        let row = sqlx::query(&sql)
            .bind(bot_id)
            .bind(slug)
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.as_ref().map(parse))
    }

    async fn list(&self, bot_id: Option<Uuid>) -> Result<Vec<PageRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let sql = format!(
            "SELECT {COLUMNS} FROM pages WHERE ($1::uuid IS NULL OR bot_id = $1)
             ORDER BY updated_at DESC, id"
        );
        let rows = sqlx::query(&sql)
            .bind(bot_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse).collect())
    }

    async fn delete(&self, id: Uuid) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let done = sqlx::query("DELETE FROM pages WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(done.rows_affected() == 1)
    }
}
