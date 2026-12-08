use async_trait::async_trait;
use orcinus_core::OrgId;
use orcinus_store::audit;
use orcinus_store::{
    AppSettingRecord, DesktopRepo, GuestFormat, GuestImageRecord, GuestOs, ImportMode,
    ImportSessionRecord, ImportSource, PolicyLockStateRecord, StoreError, SttModelRecord,
    UpdateChannel, UpdateStateRecord,
};
use sqlx::{Row, sqlite::SqliteRow};

use crate::{SqliteOrgScope, map_sqlx_error, parse_rfc3339_utc, parse_uuid_blob};

fn parse_bytes32(bytes: Vec<u8>, field: &str) -> Result<[u8; 32], StoreError> {
    bytes
        .try_into()
        .map_err(|_| StoreError::Backend(format!("invalid {field} length")))
}

fn parse_guest_image(r: &SqliteRow) -> Result<GuestImageRecord, StoreError> {
    let id_b: Vec<u8> = r.get("id");
    let os_s: String = r.get("os");
    let fmt_s: String = r.get("format");
    let caps_s: String = r.get("capabilities");
    let ver_s: Option<String> = r.get("verified_at");
    Ok(GuestImageRecord {
        id: parse_uuid_blob(&id_b)?,
        os: GuestOs::from_db_str(&os_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid guest os {os_s}")))?,
        version: r.get("version"),
        format: GuestFormat::from_db_str(&fmt_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid guest format {fmt_s}")))?,
        digest: parse_bytes32(r.get("digest"), "digest")?,
        signature: r.get("signature"),
        capabilities: serde_json::from_str(&caps_s)
            .map_err(|e| StoreError::Backend(format!("invalid capabilities JSON: {e}")))?,
        local_path: r.get("local_path"),
        verified_at: ver_s.as_deref().map(parse_rfc3339_utc).transpose()?,
    })
}

fn parse_stt_model(r: &SqliteRow) -> Result<SttModelRecord, StoreError> {
    let ver_s: Option<String> = r.get("verified_at");
    Ok(SttModelRecord {
        id: r.get("id"),
        size_bytes: r.get("size_bytes"),
        sha256: parse_bytes32(r.get("sha256"), "sha256")?,
        local_path: r.get("local_path"),
        verified_at: ver_s.as_deref().map(parse_rfc3339_utc).transpose()?,
    })
}

#[async_trait]
impl DesktopRepo for SqliteOrgScope {
    async fn upsert_guest_image(&self, rec: GuestImageRecord) -> Result<(), StoreError> {
        let caps_s = serde_json::to_string(&rec.capabilities)
            .map_err(|e| StoreError::Backend(format!("serialize capabilities: {e}")))?;
        let ver_s = rec
            .verified_at
            .map(|dt| audit::format_timestamp_rfc3339(audit::normalize_timestamp(dt)));
        sqlx::query(
            "INSERT INTO guest_images
             (id, os, version, format, digest, signature, capabilities, local_path, verified_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (os, version, format) DO UPDATE
               SET id = excluded.id,
                   digest = excluded.digest,
                   signature = excluded.signature,
                   capabilities = excluded.capabilities,
                   local_path = excluded.local_path,
                   verified_at = excluded.verified_at",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(rec.os.as_db_str())
        .bind(&rec.version)
        .bind(rec.format.as_db_str())
        .bind(rec.digest.as_slice())
        .bind(&rec.signature)
        .bind(&caps_s)
        .bind(&rec.local_path)
        .bind(&ver_s)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_guest_image(
        &self,
        os: GuestOs,
        version: &str,
        format: GuestFormat,
    ) -> Result<Option<GuestImageRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, os, version, format, digest, signature, capabilities, local_path, verified_at
             FROM guest_images
             WHERE os = ?1 AND version = ?2 AND format = ?3",
        )
        .bind(os.as_db_str())
        .bind(version)
        .bind(format.as_db_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_guest_image).transpose()
    }

    async fn list_guest_images(&self) -> Result<Vec<GuestImageRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, os, version, format, digest, signature, capabilities, local_path, verified_at
             FROM guest_images
             ORDER BY os ASC, version ASC, format ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_guest_image).collect()
    }

    async fn set_app_setting(&self, key: &str, value: serde_json::Value) -> Result<(), StoreError> {
        let val_s = serde_json::to_string(&value)
            .map_err(|e| StoreError::Backend(format!("serialize setting: {e}")))?;
        sqlx::query(
            "INSERT INTO app_settings (org_id, key, value)
             VALUES (?1, ?2, ?3)
             ON CONFLICT (org_id, key) DO UPDATE SET value = excluded.value",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(key)
        .bind(&val_s)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_app_setting(&self, key: &str) -> Result<Option<AppSettingRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT org_id, key, value FROM app_settings WHERE org_id = ?1 AND key = ?2",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(key)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.map(|r| {
            let org_b: Vec<u8> = r.get("org_id");
            let val_s: String = r.get("value");
            Ok(AppSettingRecord {
                org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
                key: r.get("key"),
                value: serde_json::from_str(&val_s)
                    .map_err(|e| StoreError::Backend(format!("invalid setting JSON: {e}")))?,
            })
        })
        .transpose()
    }

    async fn list_app_settings(&self) -> Result<Vec<AppSettingRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT org_id, key, value FROM app_settings WHERE org_id = ?1 ORDER BY key ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.into_iter()
            .map(|r| {
                let org_b: Vec<u8> = r.get("org_id");
                let val_s: String = r.get("value");
                Ok(AppSettingRecord {
                    org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
                    key: r.get("key"),
                    value: serde_json::from_str(&val_s)
                        .map_err(|e| StoreError::Backend(format!("invalid setting JSON: {e}")))?,
                })
            })
            .collect()
    }

    async fn upsert_policy_lock(&self, rec: PolicyLockStateRecord) -> Result<(), StoreError> {
        // Postgres row security refuses this; SQLite has none, so check here.
        if rec.org_id != self.org_id {
            return Err(StoreError::Constraint(
                "policy lock belongs to another org".into(),
            ));
        }
        let lock_s = serde_json::to_string(&rec.lock)
            .map_err(|e| StoreError::Backend(format!("serialize policy lock: {e}")))?;
        let fetched_s = audit::format_timestamp_rfc3339(audit::normalize_timestamp(rec.fetched_at));
        let valid_s = audit::format_timestamp_rfc3339(audit::normalize_timestamp(rec.valid_until));
        sqlx::query(
            "INSERT INTO policy_lock_state (org_id, lock, signature, fetched_at, valid_until)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (org_id) DO UPDATE
               SET lock = excluded.lock,
                   signature = excluded.signature,
                   fetched_at = excluded.fetched_at,
                   valid_until = excluded.valid_until",
        )
        .bind(rec.org_id.as_uuid().as_bytes().as_slice())
        .bind(&lock_s)
        .bind(&rec.signature)
        .bind(&fetched_s)
        .bind(&valid_s)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_policy_lock(&self) -> Result<Option<PolicyLockStateRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT org_id, lock, signature, fetched_at, valid_until
             FROM policy_lock_state WHERE org_id = ?1",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.map(|r| {
            let org_b: Vec<u8> = r.get("org_id");
            let lock_s: String = r.get("lock");
            let fetched_s: String = r.get("fetched_at");
            let valid_s: String = r.get("valid_until");
            Ok(PolicyLockStateRecord {
                org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
                lock: serde_json::from_str(&lock_s)
                    .map_err(|e| StoreError::Backend(format!("invalid policy lock JSON: {e}")))?,
                signature: r.get("signature"),
                fetched_at: parse_rfc3339_utc(&fetched_s)?,
                valid_until: parse_rfc3339_utc(&valid_s)?,
            })
        })
        .transpose()
    }

    async fn upsert_stt_model(&self, rec: SttModelRecord) -> Result<(), StoreError> {
        let ver_s = rec
            .verified_at
            .map(|dt| audit::format_timestamp_rfc3339(audit::normalize_timestamp(dt)));
        sqlx::query(
            "INSERT INTO stt_models (id, size_bytes, sha256, local_path, verified_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE
               SET size_bytes = excluded.size_bytes,
                   sha256 = excluded.sha256,
                   local_path = excluded.local_path,
                   verified_at = excluded.verified_at",
        )
        .bind(&rec.id)
        .bind(rec.size_bytes)
        .bind(rec.sha256.as_slice())
        .bind(&rec.local_path)
        .bind(&ver_s)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_stt_model(&self, id: &str) -> Result<Option<SttModelRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, size_bytes, sha256, local_path, verified_at FROM stt_models WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_stt_model).transpose()
    }

    async fn list_stt_models(&self) -> Result<Vec<SttModelRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, size_bytes, sha256, local_path, verified_at
             FROM stt_models ORDER BY id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_stt_model).collect()
    }

    async fn record_import_session(&self, rec: ImportSessionRecord) -> Result<(), StoreError> {
        let created_s = audit::format_timestamp_rfc3339(audit::normalize_timestamp(rec.created_at));
        sqlx::query(
            "INSERT INTO import_sessions (id, org_id, source, mode, item_count, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(rec.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.source.as_db_str())
        .bind(rec.mode.as_db_str())
        .bind(rec.item_count)
        .bind(&created_s)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_import_sessions(&self) -> Result<Vec<ImportSessionRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, source, mode, item_count, created_at
             FROM import_sessions WHERE org_id = ?1 ORDER BY created_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.into_iter()
            .map(|r| {
                let id_b: Vec<u8> = r.get("id");
                let org_b: Vec<u8> = r.get("org_id");
                let src_s: String = r.get("source");
                let mode_s: String = r.get("mode");
                let cr_s: String = r.get("created_at");
                Ok(ImportSessionRecord {
                    id: parse_uuid_blob(&id_b)?,
                    org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
                    source: ImportSource::from_db_str(&src_s)
                        .ok_or_else(|| StoreError::Backend(format!("invalid source {src_s}")))?,
                    mode: ImportMode::from_db_str(&mode_s)
                        .ok_or_else(|| StoreError::Backend(format!("invalid mode {mode_s}")))?,
                    item_count: r.get::<i64, _>("item_count") as i32,
                    created_at: parse_rfc3339_utc(&cr_s)?,
                })
            })
            .collect()
    }

    async fn upsert_update_state(&self, rec: UpdateStateRecord) -> Result<(), StoreError> {
        let pub_s =
            audit::format_timestamp_rfc3339(audit::normalize_timestamp(rec.last_manifest_pub_date));
        sqlx::query(
            "INSERT INTO update_state
             (id, channel, last_manifest_version, last_manifest_pub_date, previous_bundle_path)
             VALUES (1, ?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE
               SET channel = excluded.channel,
                   last_manifest_version = excluded.last_manifest_version,
                   last_manifest_pub_date = excluded.last_manifest_pub_date,
                   previous_bundle_path = excluded.previous_bundle_path",
        )
        .bind(rec.channel.as_db_str())
        .bind(&rec.last_manifest_version)
        .bind(&pub_s)
        .bind(&rec.previous_bundle_path)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_update_state(&self) -> Result<Option<UpdateStateRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT channel, last_manifest_version, last_manifest_pub_date, previous_bundle_path
             FROM update_state WHERE id = 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.map(|r| {
            let ch_s: String = r.get("channel");
            let pub_s: String = r.get("last_manifest_pub_date");
            Ok(UpdateStateRecord {
                channel: UpdateChannel::from_db_str(&ch_s)
                    .ok_or_else(|| StoreError::Backend(format!("invalid update channel {ch_s}")))?,
                last_manifest_version: r.get("last_manifest_version"),
                last_manifest_pub_date: parse_rfc3339_utc(&pub_s)?,
                previous_bundle_path: r.get("previous_bundle_path"),
            })
        })
        .transpose()
    }
}
