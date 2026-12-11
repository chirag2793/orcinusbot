//! Spec 011: GPU pools/devices, native guest metadata, Local-PC grants,
//! Chrome extension pairings, and policy-locked surface enablement.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{Row, sqlite::SqliteRow};
use uggla_core::{OrgId, SandboxId, SubjectId};
use uggla_store::{
    ExtensionPairingRecord, ExtraSurfacesRepo, GpuDeviceRecord, GpuDeviceState, GpuIsolationKind,
    GpuPoolRecord, GuestImageExtraMetadata, LocalPcGrantMode, LocalPcGrantRecord,
    SandboxDeviceRecord, SandboxHostRecord, StoreError, SurfaceEnablementRecord, audit,
};
use uuid::Uuid;

use crate::{SqliteOrgScope, map_sqlx_error, parse_rfc3339_utc, parse_uuid_blob};

fn stamp(at: DateTime<Utc>) -> String {
    audit::format_timestamp_rfc3339(audit::normalize_timestamp(at))
}

fn parse_gpu_pool(r: &SqliteRow) -> Result<GpuPoolRecord, StoreError> {
    let iso_s: String = r.get("isolation_kind");
    Ok(GpuPoolRecord {
        id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("org_id"))?),
        name: r.get("name"),
        isolation_kind: GpuIsolationKind::from_db_str(&iso_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid isolation_kind {iso_s}")))?,
        gpu_class: r.get("gpu_class"),
        multi_tenant: r.get::<i64, _>("multi_tenant") != 0,
    })
}

fn parse_gpu_device(r: &SqliteRow) -> Result<GpuDeviceRecord, StoreError> {
    let state_s: String = r.get("state");
    Ok(GpuDeviceRecord {
        id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("org_id"))?),
        pool_id: parse_uuid_blob(&r.get::<Vec<u8>, _>("pool_id"))?,
        host_id: parse_uuid_blob(&r.get::<Vec<u8>, _>("host_id"))?,
        vendor: r.get("vendor"),
        model: r.get("model"),
        mem_mb: r.get::<i64, _>("mem_mb") as i32,
        state: GpuDeviceState::from_db_str(&state_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid gpu device state {state_s}")))?,
    })
}

fn parse_local_pc_grant(r: &SqliteRow) -> Result<LocalPcGrantRecord, StoreError> {
    let mode_s: String = r.get("mode");
    let revoked_s: Option<String> = r.get("revoked_at");
    let created_s: String = r.get("created_at");
    Ok(LocalPcGrantRecord {
        id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("org_id"))?),
        bot_id: parse_uuid_blob(&r.get::<Vec<u8>, _>("bot_id"))?,
        root_path: r.get("root_path"),
        canonical_root: r.get("canonical_root"),
        mode: LocalPcGrantMode::from_db_str(&mode_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid local_pc mode {mode_s}")))?,
        granted_by: SubjectId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("granted_by"))?),
        revoked_at: revoked_s.as_deref().map(parse_rfc3339_utc).transpose()?,
        created_at: parse_rfc3339_utc(&created_s)?,
    })
}

fn parse_extension_pairing(r: &SqliteRow) -> Result<ExtensionPairingRecord, StoreError> {
    let paired_s: String = r.get("paired_at");
    let last_s: Option<String> = r.get("last_seen");
    let rev_s: Option<String> = r.get("revoked_at");
    Ok(ExtensionPairingRecord {
        id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("org_id"))?),
        bot_id: parse_uuid_blob(&r.get::<Vec<u8>, _>("bot_id"))?,
        extension_id: r.get("extension_id"),
        browser: r.get("browser"),
        pairing_public_key: r.get("pairing_public_key"),
        paired_by: SubjectId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("paired_by"))?),
        paired_at: parse_rfc3339_utc(&paired_s)?,
        last_seen: last_s.as_deref().map(parse_rfc3339_utc).transpose()?,
        revoked_at: rev_s.as_deref().map(parse_rfc3339_utc).transpose()?,
    })
}

fn parse_surface_enablement(r: &SqliteRow) -> Result<SurfaceEnablementRecord, StoreError> {
    let enabled_by_b: Option<Vec<u8>> = r.get("enabled_by");
    let enabled_at_s: Option<String> = r.get("enabled_at");
    Ok(SurfaceEnablementRecord {
        org_id: OrgId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("org_id"))?),
        bot_id: parse_uuid_blob(&r.get::<Vec<u8>, _>("bot_id"))?,
        surface: r.get("surface"),
        enabled: r.get::<i64, _>("enabled") != 0,
        enabled_by: enabled_by_b
            .as_deref()
            .map(parse_uuid_blob)
            .transpose()?
            .map(SubjectId::from_uuid),
        enabled_at: enabled_at_s.as_deref().map(parse_rfc3339_utc).transpose()?,
        locked_by_policy: r.get::<i64, _>("locked_by_policy") != 0,
    })
}

#[async_trait]
impl ExtraSurfacesRepo for SqliteOrgScope {
    async fn upsert_sandbox_host(&self, rec: SandboxHostRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO sandbox_hosts
             (id, az, isolation, pool, capacity_vms, state, image_version, last_heartbeat)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (id) DO UPDATE SET
               az = excluded.az,
               isolation = excluded.isolation,
               pool = excluded.pool,
               capacity_vms = excluded.capacity_vms,
               state = excluded.state,
               image_version = excluded.image_version,
               last_heartbeat = excluded.last_heartbeat",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(&rec.az)
        .bind(&rec.isolation)
        .bind(&rec.pool)
        .bind(i64::from(rec.capacity_vms))
        .bind(&rec.state)
        .bind(&rec.image_version)
        .bind(stamp(rec.last_heartbeat))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_sandbox_host(&self, id: Uuid) -> Result<Option<SandboxHostRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, az, isolation, pool, capacity_vms, state, image_version, last_heartbeat
             FROM sandbox_hosts WHERE id = ?1",
        )
        .bind(id.as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.map(|r| {
            Ok(SandboxHostRecord {
                id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
                az: r.get("az"),
                isolation: r.get("isolation"),
                pool: r.get("pool"),
                capacity_vms: r.get::<i64, _>("capacity_vms") as i32,
                state: r.get("state"),
                image_version: r.get("image_version"),
                last_heartbeat: parse_rfc3339_utc(&r.get::<String, _>("last_heartbeat"))?,
            })
        })
        .transpose()
    }

    async fn upsert_gpu_pool(&self, rec: GpuPoolRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO gpu_pools (id, org_id, name, isolation_kind, gpu_class, multi_tenant)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET
               name = excluded.name,
               isolation_kind = excluded.isolation_kind,
               gpu_class = excluded.gpu_class,
               multi_tenant = excluded.multi_tenant",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(&rec.name)
        .bind(rec.isolation_kind.as_db_str())
        .bind(&rec.gpu_class)
        .bind(i64::from(rec.multi_tenant))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_gpu_pools(&self) -> Result<Vec<GpuPoolRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, name, isolation_kind, gpu_class, multi_tenant
             FROM gpu_pools WHERE org_id = ?1 ORDER BY name ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_gpu_pool).collect()
    }

    async fn upsert_gpu_device(&self, rec: GpuDeviceRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO gpu_devices (id, org_id, pool_id, host_id, vendor, model, mem_mb, state)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (id) DO UPDATE SET
               pool_id = excluded.pool_id,
               host_id = excluded.host_id,
               vendor = excluded.vendor,
               model = excluded.model,
               mem_mb = excluded.mem_mb,
               state = excluded.state",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.pool_id.as_bytes().as_slice())
        .bind(rec.host_id.as_bytes().as_slice())
        .bind(&rec.vendor)
        .bind(&rec.model)
        .bind(i64::from(rec.mem_mb))
        .bind(rec.state.as_db_str())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_gpu_devices(&self) -> Result<Vec<GpuDeviceRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, pool_id, host_id, vendor, model, mem_mb, state
             FROM gpu_devices WHERE org_id = ?1 ORDER BY id ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_gpu_device).collect()
    }

    async fn set_gpu_device_state(
        &self,
        device_id: Uuid,
        state: GpuDeviceState,
    ) -> Result<bool, StoreError> {
        let res = sqlx::query("UPDATE gpu_devices SET state = ?1 WHERE id = ?2 AND org_id = ?3")
            .bind(state.as_db_str())
            .bind(device_id.as_bytes().as_slice())
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn assign_sandbox_device(&self, rec: SandboxDeviceRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO sandbox_devices (sandbox_id, org_id, device_id, assigned_at, released_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(rec.sandbox_id.as_uuid().as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.device_id.as_bytes().as_slice())
        .bind(stamp(rec.assigned_at))
        .bind(rec.released_at.map(stamp))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn release_sandbox_device(
        &self,
        sandbox_id: SandboxId,
        device_id: Uuid,
        released_at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let res = sqlx::query(
            "UPDATE sandbox_devices SET released_at = ?1
             WHERE sandbox_id = ?2 AND device_id = ?3 AND org_id = ?4 AND released_at IS NULL",
        )
        .bind(stamp(released_at))
        .bind(sandbox_id.as_uuid().as_bytes().as_slice())
        .bind(device_id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn list_sandbox_devices(
        &self,
        sandbox_id: SandboxId,
    ) -> Result<Vec<SandboxDeviceRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT sandbox_id, org_id, device_id, assigned_at, released_at
             FROM sandbox_devices WHERE org_id = ?1 AND sandbox_id = ?2 ORDER BY assigned_at ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(sandbox_id.as_uuid().as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.into_iter()
            .map(|r| {
                let rel_s: Option<String> = r.get("released_at");
                let ass_s: String = r.get("assigned_at");
                Ok(SandboxDeviceRecord {
                    sandbox_id: SandboxId::from_uuid(parse_uuid_blob(
                        &r.get::<Vec<u8>, _>("sandbox_id"),
                    )?),
                    org_id: OrgId::from_uuid(parse_uuid_blob(&r.get::<Vec<u8>, _>("org_id"))?),
                    device_id: parse_uuid_blob(&r.get::<Vec<u8>, _>("device_id"))?,
                    assigned_at: parse_rfc3339_utc(&ass_s)?,
                    released_at: rel_s.as_deref().map(parse_rfc3339_utc).transpose()?,
                })
            })
            .collect()
    }

    async fn set_guest_image_metadata(
        &self,
        meta: GuestImageExtraMetadata,
    ) -> Result<bool, StoreError> {
        let res = sqlx::query(
            "UPDATE guest_images SET license_note = ?1, requires_hardware = ?2 WHERE id = ?3",
        )
        .bind(&meta.license_note)
        .bind(&meta.requires_hardware)
        .bind(meta.id.as_bytes().as_slice())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn get_guest_image_metadata(
        &self,
        image_id: Uuid,
    ) -> Result<Option<GuestImageExtraMetadata>, StoreError> {
        let row = sqlx::query(
            "SELECT id, license_note, requires_hardware FROM guest_images WHERE id = ?1",
        )
        .bind(image_id.as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.map(|r| {
            Ok(GuestImageExtraMetadata {
                id: parse_uuid_blob(&r.get::<Vec<u8>, _>("id"))?,
                license_note: r.get("license_note"),
                requires_hardware: r.get("requires_hardware"),
            })
        })
        .transpose()
    }

    async fn insert_local_pc_grant(&self, rec: LocalPcGrantRecord) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO local_pc_grants
             (id, org_id, bot_id, root_path, canonical_root, mode, granted_by, revoked_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.bot_id.as_bytes().as_slice())
        .bind(&rec.root_path)
        .bind(&rec.canonical_root)
        .bind(rec.mode.as_db_str())
        .bind(rec.granted_by.as_uuid().as_bytes().as_slice())
        .bind(rec.revoked_at.map(stamp))
        .bind(stamp(rec.created_at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_local_pc_grants(
        &self,
        bot_id: Uuid,
    ) -> Result<Vec<LocalPcGrantRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, bot_id, root_path, canonical_root, mode, granted_by, revoked_at, created_at
             FROM local_pc_grants WHERE org_id = ?1 AND bot_id = ?2 ORDER BY created_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(bot_id.as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_local_pc_grant).collect()
    }

    async fn revoke_local_pc_grant(
        &self,
        grant_id: Uuid,
        revoked_at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let res = sqlx::query(
            "UPDATE local_pc_grants SET revoked_at = ?1
             WHERE id = ?2 AND org_id = ?3 AND revoked_at IS NULL",
        )
        .bind(stamp(revoked_at))
        .bind(grant_id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn insert_extension_pairing(
        &self,
        rec: ExtensionPairingRecord,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO extension_pairings
             (id, org_id, bot_id, extension_id, browser, pairing_public_key, paired_by, paired_at, last_seen, revoked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(rec.id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.bot_id.as_bytes().as_slice())
        .bind(&rec.extension_id)
        .bind(&rec.browser)
        .bind(&rec.pairing_public_key)
        .bind(rec.paired_by.as_uuid().as_bytes().as_slice())
        .bind(stamp(rec.paired_at))
        .bind(rec.last_seen.map(stamp))
        .bind(rec.revoked_at.map(stamp))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_extension_pairing(
        &self,
        id: Uuid,
    ) -> Result<Option<ExtensionPairingRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, org_id, bot_id, extension_id, browser, pairing_public_key, paired_by, paired_at, last_seen, revoked_at
             FROM extension_pairings WHERE org_id = ?1 AND id = ?2",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(id.as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_extension_pairing).transpose()
    }

    async fn list_extension_pairings(
        &self,
        bot_id: Uuid,
    ) -> Result<Vec<ExtensionPairingRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, bot_id, extension_id, browser, pairing_public_key, paired_by, paired_at, last_seen, revoked_at
             FROM extension_pairings WHERE org_id = ?1 AND bot_id = ?2 ORDER BY paired_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(bot_id.as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_extension_pairing).collect()
    }

    async fn revoke_extension_pairing(
        &self,
        id: Uuid,
        revoked_at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let res = sqlx::query(
            "UPDATE extension_pairings SET revoked_at = ?1
             WHERE id = ?2 AND org_id = ?3 AND revoked_at IS NULL",
        )
        .bind(stamp(revoked_at))
        .bind(id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn upsert_surface_enablement(
        &self,
        rec: SurfaceEnablementRecord,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO surface_enablement
             (org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (org_id, bot_id, surface) DO UPDATE SET
               enabled = excluded.enabled,
               enabled_by = excluded.enabled_by,
               enabled_at = excluded.enabled_at,
               locked_by_policy = excluded.locked_by_policy",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(rec.bot_id.as_bytes().as_slice())
        .bind(&rec.surface)
        .bind(i64::from(rec.enabled))
        .bind(rec.enabled_by.map(|s| s.as_uuid().as_bytes().to_vec()))
        .bind(rec.enabled_at.map(stamp))
        .bind(i64::from(rec.locked_by_policy))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_surface_enablement(
        &self,
        bot_id: Uuid,
        surface: &str,
    ) -> Result<Option<SurfaceEnablementRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy
             FROM surface_enablement WHERE org_id = ?1 AND bot_id = ?2 AND surface = ?3",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(bot_id.as_bytes().as_slice())
        .bind(surface)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_surface_enablement).transpose()
    }

    async fn list_surface_enablements(
        &self,
        bot_id: Option<Uuid>,
    ) -> Result<Vec<SurfaceEnablementRecord>, StoreError> {
        let rows = match bot_id {
            Some(bid) => {
                sqlx::query(
                    "SELECT org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy
                     FROM surface_enablement WHERE org_id = ?1 AND bot_id = ?2 ORDER BY surface ASC",
                )
                .bind(self.org_id.as_uuid().as_bytes().as_slice())
                .bind(bid.as_bytes().as_slice())
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_error)?
            }
            None => {
                sqlx::query(
                    "SELECT org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy
                     FROM surface_enablement WHERE org_id = ?1 ORDER BY bot_id ASC, surface ASC",
                )
                .bind(self.org_id.as_uuid().as_bytes().as_slice())
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_error)?
            }
        };
        rows.iter().map(parse_surface_enablement).collect()
    }
}
