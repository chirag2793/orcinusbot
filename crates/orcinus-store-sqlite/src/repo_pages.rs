use async_trait::async_trait;
use chrono::{DateTime, Utc};
use orcinus_core::OrgId;
use orcinus_store::{PageRecord, PageRepo, StoreError, audit};
use sqlx::{Row, sqlite::SqliteRow};
use uuid::Uuid;

use crate::{SqliteOrgScope, map_sqlx_error, parse_rfc3339_utc, parse_uuid_blob};

const COLUMNS: &str =
    "id, org_id, bot_id, slug, title_enc, content_enc, tainted, version, created_at, updated_at";

fn parse(r: &SqliteRow, org_id: OrgId) -> Result<PageRecord, StoreError> {
    Ok(PageRecord {
        id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
        org_id,
        bot_id: parse_uuid_blob(&r.get::<Vec<u8>, _>("bot_id"))?,
        slug: r.get("slug"),
        title_enc: r.get("title_enc"),
        content_enc: r.get("content_enc"),
        tainted: r.get::<i64, _>("tainted") != 0,
        version: u32::try_from(r.get::<i64, _>("version")).unwrap_or(u32::MAX),
        created_at: parse_rfc3339_utc(&r.get::<String, _>("created_at"))?,
        updated_at: parse_rfc3339_utc(&r.get::<String, _>("updated_at"))?,
    })
}

fn stamp(at: DateTime<Utc>) -> String {
    audit::format_timestamp_rfc3339(audit::normalize_timestamp(at))
}

#[async_trait]
impl PageRepo for SqliteOrgScope {
    async fn upsert(&self, rec: PageRecord) -> Result<PageRecord, StoreError> {
        // One statement, so two writers cannot both create version 1.
        sqlx::query(
            "INSERT INTO pages
             (id, org_id, bot_id, slug, title_enc, content_enc, tainted, version, created_at,
              updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?8)
             ON CONFLICT (org_id, bot_id, slug) DO UPDATE SET
               title_enc = excluded.title_enc,
               content_enc = excluded.content_enc,
               tainted = excluded.tainted,
               version = pages.version + 1,
               updated_at = excluded.updated_at",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.bot_id.as_bytes().as_slice())
        .bind(&rec.slug)
        .bind(&rec.title_enc)
        .bind(&rec.content_enc)
        .bind(i64::from(rec.tainted))
        .bind(stamp(rec.updated_at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        self.get_by_slug(rec.bot_id, &rec.slug)
            .await?
            .ok_or(StoreError::NotFound)
    }

    async fn get(&self, id: Uuid) -> Result<Option<PageRecord>, StoreError> {
        let sql = format!("SELECT {COLUMNS} FROM pages WHERE org_id = ?1 AND id = ?2");
        sqlx::query(&sql)
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(id.as_bytes().as_slice())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_error)?
            .map(|r| parse(&r, self.org_id))
            .transpose()
    }

    async fn get_by_slug(
        &self,
        bot_id: Uuid,
        slug: &str,
    ) -> Result<Option<PageRecord>, StoreError> {
        let sql =
            format!("SELECT {COLUMNS} FROM pages WHERE org_id = ?1 AND bot_id = ?2 AND slug = ?3");
        sqlx::query(&sql)
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(bot_id.as_bytes().as_slice())
            .bind(slug)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_error)?
            .map(|r| parse(&r, self.org_id))
            .transpose()
    }

    async fn list(&self, bot_id: Option<Uuid>) -> Result<Vec<PageRecord>, StoreError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM pages
             WHERE org_id = ?1 AND (?2 IS NULL OR bot_id = ?2)
             ORDER BY updated_at DESC, id"
        );
        sqlx::query(&sql)
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(bot_id.map(|b| b.as_bytes().to_vec()))
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_error)?
            .iter()
            .map(|r| parse(r, self.org_id))
            .collect()
    }

    async fn delete(&self, id: Uuid) -> Result<bool, StoreError> {
        let done = sqlx::query("DELETE FROM pages WHERE org_id = ?1 AND id = ?2")
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(id.as_bytes().as_slice())
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_error)?;
        Ok(done.rows_affected() == 1)
    }
}
