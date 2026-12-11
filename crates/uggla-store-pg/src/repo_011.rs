//! Spec 011: GPU pools/devices, native guest metadata, Local-PC grants,
//! Chrome extension pairings, and policy-locked surface enablement.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{Row, postgres::PgRow};
use uggla_core::{OrgId, SandboxId, SubjectId};
use uggla_store::{
    ExtensionPairingRecord, ExtraSurfacesRepo, GpuDeviceRecord, GpuDeviceState, GpuIsolationKind,
    GpuPoolRecord, GuestImageExtraMetadata, LocalPcGrantMode, LocalPcGrantRecord,
    SandboxDeviceRecord, SandboxHostRecord, StoreError, SurfaceEnablementRecord, audit,
};
use uuid::Uuid;

use crate::{PgOrgScope, begin_scoped_tx, map_sqlx_error};

fn parse_gpu_pool(r: &PgRow) -> Result<GpuPoolRecord, StoreError> {
    let iso_s: String = r.get("isolation_kind");
    Ok(GpuPoolRecord {
        id: r.get("id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        name: r.get("name"),
        isolation_kind: GpuIsolationKind::from_db_str(&iso_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid isolation_kind {iso_s}")))?,
        gpu_class: r.get("gpu_class"),
        multi_tenant: r.get("multi_tenant"),
    })
}

fn parse_gpu_device(r: &PgRow) -> Result<GpuDeviceRecord, StoreError> {
    let state_s: String = r.get("state");
    Ok(GpuDeviceRecord {
        id: r.get("id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        pool_id: r.get("pool_id"),
        host_id: r.get("host_id"),
        vendor: r.get("vendor"),
        model: r.get("model"),
        mem_mb: r.get("mem_mb"),
        state: GpuDeviceState::from_db_str(&state_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid gpu device state {state_s}")))?,
    })
}

fn parse_local_pc_grant(r: &PgRow) -> Result<LocalPcGrantRecord, StoreError> {
    let mode_s: String = r.get("mode");
    let revoked: Option<DateTime<Utc>> = r.get("revoked_at");
    Ok(LocalPcGrantRecord {
        id: r.get("id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        bot_id: r.get("bot_id"),
        root_path: r.get("root_path"),
        canonical_root: r.get("canonical_root"),
        mode: LocalPcGrantMode::from_db_str(&mode_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid local_pc mode {mode_s}")))?,
        granted_by: SubjectId::from_uuid(r.get("granted_by")),
        revoked_at: revoked.map(audit::normalize_timestamp),
        created_at: audit::normalize_timestamp(r.get("created_at")),
    })
}

fn parse_extension_pairing(r: &PgRow) -> ExtensionPairingRecord {
    let last_seen: Option<DateTime<Utc>> = r.get("last_seen");
    let revoked_at: Option<DateTime<Utc>> = r.get("revoked_at");
    ExtensionPairingRecord {
        id: r.get("id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        bot_id: r.get("bot_id"),
        extension_id: r.get("extension_id"),
        browser: r.get("browser"),
        pairing_public_key: r.get("pairing_public_key"),
        paired_by: SubjectId::from_uuid(r.get("paired_by")),
        paired_at: audit::normalize_timestamp(r.get("paired_at")),
        last_seen: last_seen.map(audit::normalize_timestamp),
        revoked_at: revoked_at.map(audit::normalize_timestamp),
    }
}

fn parse_surface_enablement(r: &PgRow) -> SurfaceEnablementRecord {
    let enabled_by: Option<Uuid> = r.get("enabled_by");
    let enabled_at: Option<DateTime<Utc>> = r.get("enabled_at");
    SurfaceEnablementRecord {
        org_id: OrgId::from_uuid(r.get("org_id")),
        bot_id: r.get("bot_id"),
        surface: r.get("surface"),
        enabled: r.get("enabled"),
        enabled_by: enabled_by.map(SubjectId::from_uuid),
        enabled_at: enabled_at.map(audit::normalize_timestamp),
        locked_by_policy: r.get("locked_by_policy"),
    }
}

#[async_trait]
impl ExtraSurfacesRepo for PgOrgScope {
    async fn upsert_sandbox_host(&self, rec: SandboxHostRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO sandbox_hosts
             (id, az, isolation, pool, capacity_vms, state, image_version, last_heartbeat)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (id) DO UPDATE SET
               az = EXCLUDED.az,
               isolation = EXCLUDED.isolation,
               pool = EXCLUDED.pool,
               capacity_vms = EXCLUDED.capacity_vms,
               state = EXCLUDED.state,
               image_version = EXCLUDED.image_version,
               last_heartbeat = EXCLUDED.last_heartbeat",
        )
        .bind(rec.id)
        .bind(&rec.az)
        .bind(&rec.isolation)
        .bind(&rec.pool)
        .bind(rec.capacity_vms)
        .bind(&rec.state)
        .bind(&rec.image_version)
        .bind(audit::normalize_timestamp(rec.last_heartbeat))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_sandbox_host(&self, id: Uuid) -> Result<Option<SandboxHostRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, az, isolation, pool, capacity_vms, state, image_version, last_heartbeat
             FROM sandbox_hosts WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| SandboxHostRecord {
            id: r.get("id"),
            az: r.get("az"),
            isolation: r.get("isolation"),
            pool: r.get("pool"),
            capacity_vms: r.get("capacity_vms"),
            state: r.get("state"),
            image_version: r.get("image_version"),
            last_heartbeat: audit::normalize_timestamp(r.get("last_heartbeat")),
        }))
    }

    async fn upsert_gpu_pool(&self, rec: GpuPoolRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO gpu_pools (id, org_id, name, isolation_kind, gpu_class, multi_tenant)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET
               name = EXCLUDED.name,
               isolation_kind = EXCLUDED.isolation_kind,
               gpu_class = EXCLUDED.gpu_class,
               multi_tenant = EXCLUDED.multi_tenant",
        )
        .bind(rec.id)
        .bind(self.org_id.as_uuid())
        .bind(&rec.name)
        .bind(rec.isolation_kind.as_db_str())
        .bind(&rec.gpu_class)
        .bind(rec.multi_tenant)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_gpu_pools(&self) -> Result<Vec<GpuPoolRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, name, isolation_kind, gpu_class, multi_tenant
             FROM gpu_pools WHERE org_id = $1 ORDER BY name ASC",
        )
        .bind(self.org_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.iter().map(parse_gpu_pool).collect()
    }

    async fn upsert_gpu_device(&self, rec: GpuDeviceRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO gpu_devices (id, org_id, pool_id, host_id, vendor, model, mem_mb, state)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (id) DO UPDATE SET
               pool_id = EXCLUDED.pool_id,
               host_id = EXCLUDED.host_id,
               vendor = EXCLUDED.vendor,
               model = EXCLUDED.model,
               mem_mb = EXCLUDED.mem_mb,
               state = EXCLUDED.state",
        )
        .bind(rec.id)
        .bind(self.org_id.as_uuid())
        .bind(rec.pool_id)
        .bind(rec.host_id)
        .bind(&rec.vendor)
        .bind(&rec.model)
        .bind(rec.mem_mb)
        .bind(rec.state.as_db_str())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_gpu_devices(&self) -> Result<Vec<GpuDeviceRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, pool_id, host_id, vendor, model, mem_mb, state
             FROM gpu_devices WHERE org_id = $1 ORDER BY id ASC",
        )
        .bind(self.org_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.iter().map(parse_gpu_device).collect()
    }

    async fn set_gpu_device_state(
        &self,
        device_id: Uuid,
        state: GpuDeviceState,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query("UPDATE gpu_devices SET state = $1 WHERE id = $2 AND org_id = $3")
            .bind(state.as_db_str())
            .bind(device_id)
            .bind(self.org_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn assign_sandbox_device(&self, rec: SandboxDeviceRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO sandbox_devices (sandbox_id, org_id, device_id, assigned_at, released_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(rec.sandbox_id.as_uuid())
        .bind(self.org_id.as_uuid())
        .bind(rec.device_id)
        .bind(audit::normalize_timestamp(rec.assigned_at))
        .bind(rec.released_at.map(audit::normalize_timestamp))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn release_sandbox_device(
        &self,
        sandbox_id: SandboxId,
        device_id: Uuid,
        released_at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE sandbox_devices SET released_at = $1
             WHERE sandbox_id = $2 AND device_id = $3 AND org_id = $4 AND released_at IS NULL",
        )
        .bind(audit::normalize_timestamp(released_at))
        .bind(sandbox_id.as_uuid())
        .bind(device_id)
        .bind(self.org_id.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn list_sandbox_devices(
        &self,
        sandbox_id: SandboxId,
    ) -> Result<Vec<SandboxDeviceRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT sandbox_id, org_id, device_id, assigned_at, released_at
             FROM sandbox_devices WHERE org_id = $1 AND sandbox_id = $2 ORDER BY assigned_at ASC",
        )
        .bind(self.org_id.as_uuid())
        .bind(sandbox_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let rel: Option<DateTime<Utc>> = r.get("released_at");
                SandboxDeviceRecord {
                    sandbox_id: SandboxId::from_uuid(r.get("sandbox_id")),
                    org_id: OrgId::from_uuid(r.get("org_id")),
                    device_id: r.get("device_id"),
                    assigned_at: audit::normalize_timestamp(r.get("assigned_at")),
                    released_at: rel.map(audit::normalize_timestamp),
                }
            })
            .collect())
    }

    async fn set_guest_image_metadata(
        &self,
        meta: GuestImageExtraMetadata,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE guest_images SET license_note = $1, requires_hardware = $2 WHERE id = $3",
        )
        .bind(&meta.license_note)
        .bind(&meta.requires_hardware)
        .bind(meta.id)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn get_guest_image_metadata(
        &self,
        image_id: Uuid,
    ) -> Result<Option<GuestImageExtraMetadata>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, license_note, requires_hardware FROM guest_images WHERE id = $1",
        )
        .bind(image_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| GuestImageExtraMetadata {
            id: r.get("id"),
            license_note: r.get("license_note"),
            requires_hardware: r.get("requires_hardware"),
        }))
    }

    async fn insert_local_pc_grant(&self, rec: LocalPcGrantRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO local_pc_grants
             (id, org_id, bot_id, root_path, canonical_root, mode, granted_by, revoked_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(rec.id)
        .bind(self.org_id.as_uuid())
        .bind(rec.bot_id)
        .bind(&rec.root_path)
        .bind(&rec.canonical_root)
        .bind(rec.mode.as_db_str())
        .bind(rec.granted_by.as_uuid())
        .bind(rec.revoked_at.map(audit::normalize_timestamp))
        .bind(audit::normalize_timestamp(rec.created_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_local_pc_grants(
        &self,
        bot_id: Uuid,
    ) -> Result<Vec<LocalPcGrantRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, bot_id, root_path, canonical_root, mode, granted_by, revoked_at, created_at
             FROM local_pc_grants WHERE org_id = $1 AND bot_id = $2 ORDER BY created_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid())
        .bind(bot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.iter().map(parse_local_pc_grant).collect()
    }

    async fn revoke_local_pc_grant(
        &self,
        grant_id: Uuid,
        revoked_at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE local_pc_grants SET revoked_at = $1
             WHERE id = $2 AND org_id = $3 AND revoked_at IS NULL",
        )
        .bind(audit::normalize_timestamp(revoked_at))
        .bind(grant_id)
        .bind(self.org_id.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn insert_extension_pairing(
        &self,
        rec: ExtensionPairingRecord,
    ) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO extension_pairings
             (id, org_id, bot_id, extension_id, browser, pairing_public_key, paired_by, paired_at, last_seen, revoked_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(rec.id)
        .bind(self.org_id.as_uuid())
        .bind(rec.bot_id)
        .bind(&rec.extension_id)
        .bind(&rec.browser)
        .bind(&rec.pairing_public_key)
        .bind(rec.paired_by.as_uuid())
        .bind(audit::normalize_timestamp(rec.paired_at))
        .bind(rec.last_seen.map(audit::normalize_timestamp))
        .bind(rec.revoked_at.map(audit::normalize_timestamp))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_extension_pairing(
        &self,
        id: Uuid,
    ) -> Result<Option<ExtensionPairingRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, org_id, bot_id, extension_id, browser, pairing_public_key, paired_by, paired_at, last_seen, revoked_at
             FROM extension_pairings WHERE org_id = $1 AND id = $2",
        )
        .bind(self.org_id.as_uuid())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.as_ref().map(parse_extension_pairing))
    }

    async fn list_extension_pairings(
        &self,
        bot_id: Uuid,
    ) -> Result<Vec<ExtensionPairingRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, bot_id, extension_id, browser, pairing_public_key, paired_by, paired_at, last_seen, revoked_at
             FROM extension_pairings WHERE org_id = $1 AND bot_id = $2 ORDER BY paired_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid())
        .bind(bot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse_extension_pairing).collect())
    }

    async fn revoke_extension_pairing(
        &self,
        id: Uuid,
        revoked_at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE extension_pairings SET revoked_at = $1
             WHERE id = $2 AND org_id = $3 AND revoked_at IS NULL",
        )
        .bind(audit::normalize_timestamp(revoked_at))
        .bind(id)
        .bind(self.org_id.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn upsert_surface_enablement(
        &self,
        rec: SurfaceEnablementRecord,
    ) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO surface_enablement
             (org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (org_id, bot_id, surface) DO UPDATE SET
               enabled = EXCLUDED.enabled,
               enabled_by = EXCLUDED.enabled_by,
               enabled_at = EXCLUDED.enabled_at,
               locked_by_policy = EXCLUDED.locked_by_policy",
        )
        .bind(self.org_id.as_uuid())
        .bind(rec.bot_id)
        .bind(&rec.surface)
        .bind(rec.enabled)
        .bind(rec.enabled_by.map(|s| s.as_uuid()))
        .bind(rec.enabled_at.map(audit::normalize_timestamp))
        .bind(rec.locked_by_policy)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_surface_enablement(
        &self,
        bot_id: Uuid,
        surface: &str,
    ) -> Result<Option<SurfaceEnablementRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy
             FROM surface_enablement WHERE org_id = $1 AND bot_id = $2 AND surface = $3",
        )
        .bind(self.org_id.as_uuid())
        .bind(bot_id)
        .bind(surface)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.as_ref().map(parse_surface_enablement))
    }

    async fn list_surface_enablements(
        &self,
        bot_id: Option<Uuid>,
    ) -> Result<Vec<SurfaceEnablementRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = match bot_id {
            Some(bid) => {
                sqlx::query(
                    "SELECT org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy
                     FROM surface_enablement WHERE org_id = $1 AND bot_id = $2 ORDER BY surface ASC",
                )
                .bind(self.org_id.as_uuid())
                .bind(bid)
                .fetch_all(&mut *tx)
                .await
                .map_err(map_sqlx_error)?
            }
            None => {
                sqlx::query(
                    "SELECT org_id, bot_id, surface, enabled, enabled_by, enabled_at, locked_by_policy
                     FROM surface_enablement WHERE org_id = $1 ORDER BY bot_id ASC, surface ASC",
                )
                .bind(self.org_id.as_uuid())
                .fetch_all(&mut *tx)
                .await
                .map_err(map_sqlx_error)?
            }
        };
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse_surface_enablement).collect())
    }
}
