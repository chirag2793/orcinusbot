use async_trait::async_trait;
use chrono::{DateTime, Utc};
use orcinus_core::OrgId;
use orcinus_store::audit;
use orcinus_store::{
    AppSettingRecord, DesktopRepo, GuestFormat, GuestImageRecord, GuestOs, ImportMode,
    ImportSessionRecord, ImportSource, PolicyLockStateRecord, StoreError, SttModelRecord,
    UpdateChannel, UpdateStateRecord,
};
use sqlx::{Row, postgres::PgRow};

use crate::{PgOrgScope, begin_scoped_tx, map_sqlx_error};

fn parse_bytes32(bytes: Vec<u8>, field: &str) -> Result<[u8; 32], StoreError> {
    bytes
        .try_into()
        .map_err(|_| StoreError::Backend(format!("invalid {field} length")))
}

fn parse_guest_image(r: &PgRow) -> Result<GuestImageRecord, StoreError> {
    let os_s: String = r.get("os");
    let fmt_s: String = r.get("format");
    let verified: Option<DateTime<Utc>> = r.get("verified_at");
    Ok(GuestImageRecord {
        id: r.get("id"),
        os: GuestOs::from_db_str(&os_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid guest os {os_s}")))?,
        version: r.get("version"),
        format: GuestFormat::from_db_str(&fmt_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid guest format {fmt_s}")))?,
        digest: parse_bytes32(r.get("digest"), "digest")?,
        signature: r.get("signature"),
        capabilities: r.get("capabilities"),
        local_path: r.get("local_path"),
        verified_at: verified.map(audit::normalize_timestamp),
    })
}

fn parse_stt_model(r: &PgRow) -> Result<SttModelRecord, StoreError> {
    let verified: Option<DateTime<Utc>> = r.get("verified_at");
    Ok(SttModelRecord {
        id: r.get("id"),
        size_bytes: r.get("size_bytes"),
        sha256: parse_bytes32(r.get("sha256"), "sha256")?,
        local_path: r.get("local_path"),
        verified_at: verified.map(audit::normalize_timestamp),
    })
}

#[async_trait]
impl DesktopRepo for PgOrgScope {
    async fn upsert_guest_image(&self, rec: GuestImageRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO guest_images
             (id, os, version, format, digest, signature, capabilities, local_path, verified_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (os, version, format) DO UPDATE
               SET id = EXCLUDED.id,
                   digest = EXCLUDED.digest,
                   signature = EXCLUDED.signature,
                   capabilities = EXCLUDED.capabilities,
                   local_path = EXCLUDED.local_path,
                   verified_at = EXCLUDED.verified_at",
        )
        .bind(rec.id)
        .bind(rec.os.as_db_str())
        .bind(&rec.version)
        .bind(rec.format.as_db_str())
        .bind(rec.digest.as_slice())
        .bind(&rec.signature)
        .bind(&rec.capabilities)
        .bind(&rec.local_path)
        .bind(rec.verified_at.map(audit::normalize_timestamp))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_guest_image(
        &self,
        os: GuestOs,
        version: &str,
        format: GuestFormat,
    ) -> Result<Option<GuestImageRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, os, version, format, digest, signature, capabilities, local_path, verified_at
             FROM guest_images
             WHERE os = $1 AND version = $2 AND format = $3",
        )
        .bind(os.as_db_str())
        .bind(version)
        .bind(format.as_db_str())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.as_ref().map(parse_guest_image).transpose()
    }

    async fn list_guest_images(&self) -> Result<Vec<GuestImageRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, os, version, format, digest, signature, capabilities, local_path, verified_at
             FROM guest_images
             ORDER BY os ASC, version ASC, format ASC",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.iter().map(parse_guest_image).collect()
    }

    async fn set_app_setting(&self, key: &str, value: serde_json::Value) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO app_settings (org_id, key, value)
             VALUES ($1, $2, $3)
             ON CONFLICT (org_id, key) DO UPDATE SET value = EXCLUDED.value",
        )
        .bind(self.org_id.as_uuid())
        .bind(key)
        .bind(&value)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_app_setting(&self, key: &str) -> Result<Option<AppSettingRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT org_id, key, value FROM app_settings WHERE org_id = $1 AND key = $2",
        )
        .bind(self.org_id.as_uuid())
        .bind(key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| AppSettingRecord {
            org_id: OrgId::from_uuid(r.get("org_id")),
            key: r.get("key"),
            value: r.get("value"),
        }))
    }

    async fn list_app_settings(&self) -> Result<Vec<AppSettingRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT org_id, key, value FROM app_settings WHERE org_id = $1 ORDER BY key ASC",
        )
        .bind(self.org_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows
            .into_iter()
            .map(|r| AppSettingRecord {
                org_id: OrgId::from_uuid(r.get("org_id")),
                key: r.get("key"),
                value: r.get("value"),
            })
            .collect())
    }

    async fn upsert_policy_lock(&self, rec: PolicyLockStateRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO policy_lock_state (org_id, lock, signature, fetched_at, valid_until)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (org_id) DO UPDATE
               SET lock = EXCLUDED.lock,
                   signature = EXCLUDED.signature,
                   fetched_at = EXCLUDED.fetched_at,
                   valid_until = EXCLUDED.valid_until",
        )
        .bind(rec.org_id.as_uuid())
        .bind(&rec.lock)
        .bind(&rec.signature)
        .bind(audit::normalize_timestamp(rec.fetched_at))
        .bind(audit::normalize_timestamp(rec.valid_until))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_policy_lock(&self) -> Result<Option<PolicyLockStateRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT org_id, lock, signature, fetched_at, valid_until
             FROM policy_lock_state WHERE org_id = $1",
        )
        .bind(self.org_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| PolicyLockStateRecord {
            org_id: OrgId::from_uuid(r.get("org_id")),
            lock: r.get("lock"),
            signature: r.get("signature"),
            fetched_at: audit::normalize_timestamp(r.get("fetched_at")),
            valid_until: audit::normalize_timestamp(r.get("valid_until")),
        }))
    }

    async fn upsert_stt_model(&self, rec: SttModelRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO stt_models (id, size_bytes, sha256, local_path, verified_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (id) DO UPDATE
               SET size_bytes = EXCLUDED.size_bytes,
                   sha256 = EXCLUDED.sha256,
                   local_path = EXCLUDED.local_path,
                   verified_at = EXCLUDED.verified_at",
        )
        .bind(&rec.id)
        .bind(rec.size_bytes)
        .bind(rec.sha256.as_slice())
        .bind(&rec.local_path)
        .bind(rec.verified_at.map(audit::normalize_timestamp))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_stt_model(&self, id: &str) -> Result<Option<SttModelRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, size_bytes, sha256, local_path, verified_at FROM stt_models WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.as_ref().map(parse_stt_model).transpose()
    }

    async fn list_stt_models(&self) -> Result<Vec<SttModelRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, size_bytes, sha256, local_path, verified_at
             FROM stt_models ORDER BY id ASC",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.iter().map(parse_stt_model).collect()
    }

    async fn record_import_session(&self, rec: ImportSessionRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO import_sessions (id, org_id, source, mode, item_count, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(rec.id)
        .bind(rec.org_id.as_uuid())
        .bind(rec.source.as_db_str())
        .bind(rec.mode.as_db_str())
        .bind(rec.item_count)
        .bind(audit::normalize_timestamp(rec.created_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_import_sessions(&self) -> Result<Vec<ImportSessionRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, source, mode, item_count, created_at
             FROM import_sessions WHERE org_id = $1 ORDER BY created_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.into_iter()
            .map(|r| {
                let src_s: String = r.get("source");
                let mode_s: String = r.get("mode");
                Ok(ImportSessionRecord {
                    id: r.get("id"),
                    org_id: OrgId::from_uuid(r.get("org_id")),
                    source: ImportSource::from_db_str(&src_s)
                        .ok_or_else(|| StoreError::Backend(format!("invalid source {src_s}")))?,
                    mode: ImportMode::from_db_str(&mode_s)
                        .ok_or_else(|| StoreError::Backend(format!("invalid mode {mode_s}")))?,
                    item_count: r.get("item_count"),
                    created_at: audit::normalize_timestamp(r.get("created_at")),
                })
            })
            .collect()
    }

    async fn upsert_update_state(&self, rec: UpdateStateRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO update_state
             (id, channel, last_manifest_version, last_manifest_pub_date, previous_bundle_path)
             VALUES (1, $1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE
               SET channel = EXCLUDED.channel,
                   last_manifest_version = EXCLUDED.last_manifest_version,
                   last_manifest_pub_date = EXCLUDED.last_manifest_pub_date,
                   previous_bundle_path = EXCLUDED.previous_bundle_path",
        )
        .bind(rec.channel.as_db_str())
        .bind(&rec.last_manifest_version)
        .bind(audit::normalize_timestamp(rec.last_manifest_pub_date))
        .bind(&rec.previous_bundle_path)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_update_state(&self) -> Result<Option<UpdateStateRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT channel, last_manifest_version, last_manifest_pub_date, previous_bundle_path
             FROM update_state WHERE id = 1",
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.map(|r| {
            let ch_s: String = r.get("channel");
            Ok(UpdateStateRecord {
                channel: UpdateChannel::from_db_str(&ch_s)
                    .ok_or_else(|| StoreError::Backend(format!("invalid update channel {ch_s}")))?,
                last_manifest_version: r.get("last_manifest_version"),
                last_manifest_pub_date: audit::normalize_timestamp(r.get("last_manifest_pub_date")),
                previous_bundle_path: r.get("previous_bundle_path"),
            })
        })
        .transpose()
    }
}
