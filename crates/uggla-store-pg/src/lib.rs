//! Hosted PostgreSQL store implementation with TLS 1.3 enforcement and row-level security.

mod repo_002;
mod repo_003;
mod repo_005;
mod repo_006;
mod repo_007;
mod repo_011;
mod repo_013;
mod repo_017;
mod repo_018;
mod repo_pages;
mod repo_tasks;
mod tls;

use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use sqlx::{Executor, PgPool, Postgres, Row, Transaction};
use uggla_core::{ActorId, OrgId, OrgResidency, SubjectId, Waiver, ZdrStatus};
use uggla_store::audit::{self, AuditKeyWrapper, GENESIS_PREV_HASH};
use uggla_store::migrations::{self, migration_checksum};
use uggla_store::{
    ApprovalRepo, AuditRepo, AuditRow, BackgroundTaskRepo, BotRepo, BudgetRepo, ChainReport,
    ComputerRepo, ConnectorCatalogRepo, ConnectorGrantRepo, ConnectorInstallRepo, DekEnvelopeRepo,
    DesktopRepo, ErasureRepo, EventRepo, LeaseRepo, MediaArtifactRepo, MemoryRepo, MessageRepo,
    NewAudit, OrgScope, OrganizationRecord, PageRepo, PolicyRuleRepo, ProposalRepo,
    ProviderConnectionRepo, ProviderPolicyRepo, ProviderZdrPolicyRecord, ReceiptRepo,
    RetentionPolicyRecord, RetentionRepo, RoutineRepo, RunRepo, SandboxRepo, SecretGrantRepo,
    SecretRepo, SessionRepo, SkillRepo, StepRepo, Store, StoreError, SubjectKeyRecord,
    SubjectKeyRepo, TokenMapRepo, UsageRepo,
};
use uuid::Uuid;
use zeroize::Zeroizing;

pub const STORE_BACKEND: &str = "postgres";

pub fn edition_marker() -> &'static str {
    uggla_core::CRATE_NAME
}

#[derive(Clone)]
pub struct PgStoreConfig {
    /// Connection string for the unprivileged runtime role (`uggla_app`, `NOBYPASSRLS`).
    pub app_url: String,
    /// Optional provisioning/owner URL (`uggla_owner`) used for `migrate()` and `ensure_org()`.
    pub provisioning_url: Option<String>,
    /// Optional PEM-encoded CA bundle used for `sslmode=verify-full` and TLS 1.3 pinning.
    pub ca_pem: Option<Vec<u8>>,
    /// 32-byte KEK used to wrap per-org audit chain keys stored in `org_audit_keys`.
    pub audit_kek: [u8; 32],
    pub max_connections: u32,
}

impl std::fmt::Debug for PgStoreConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PgStoreConfig")
            .field("app_url", &"[REDACTED]")
            .field(
                "provisioning_url",
                &self.provisioning_url.as_ref().map(|_| "[REDACTED]"),
            )
            .field("has_ca_pem", &self.ca_pem.is_some())
            .field("audit_kek", &"[REDACTED]")
            .field("max_connections", &self.max_connections)
            .finish()
    }
}

pub struct PgStore {
    app_pool: PgPool,
    provisioning_pool: PgPool,
    key_wrapper: Arc<AuditKeyWrapper>,
}

impl PgStore {
    pub async fn connect(cfg: PgStoreConfig) -> Result<Self, StoreError> {
        let app_opts = build_tls_connect_options(&cfg.app_url, cfg.ca_pem.as_deref())?;
        let host = app_opts.get_host().to_string();
        let port = app_opts.get_port();

        // Enforce TLS 1.3 handshake before opening pool (refuses TLS 1.2 / plaintext servers).
        tls::verify_tls13_endpoint(&host, port, cfg.ca_pem.as_deref()).await?;

        let app_pool = connect_tls13_pool(app_opts, cfg.max_connections.max(2)).await?;
        let provisioning_pool = match cfg.provisioning_url {
            Some(ref prov_url) => {
                let prov_opts = build_tls_connect_options(prov_url, cfg.ca_pem.as_deref())?;
                connect_tls13_pool(prov_opts, 4).await?
            }
            None => app_pool.clone(),
        };

        Ok(Self {
            app_pool,
            provisioning_pool,
            key_wrapper: Arc::new(AuditKeyWrapper::new(cfg.audit_kek)),
        })
    }

    #[must_use]
    pub fn app_pool(&self) -> &PgPool {
        &self.app_pool
    }

    #[must_use]
    pub fn provisioning_pool(&self) -> &PgPool {
        &self.provisioning_pool
    }

    async fn migrate_impl(&self) -> Result<(), StoreError> {
        let exists: bool =
            sqlx::query_scalar("SELECT to_regclass('public.schema_migrations') IS NOT NULL")
                .fetch_one(&self.provisioning_pool)
                .await
                .map_err(map_sqlx_error)?;

        let applied: Vec<(u32, Vec<u8>)> = if exists {
            let rows =
                sqlx::query("SELECT version, checksum FROM schema_migrations ORDER BY version")
                    .fetch_all(&self.provisioning_pool)
                    .await
                    .map_err(map_sqlx_error)?;
            rows.into_iter()
                .map(|r| {
                    let v: i32 = r.get("version");
                    let c: Vec<u8> = r.get("checksum");
                    (v as u32, c)
                })
                .collect()
        } else {
            Vec::new()
        };

        let pending = migrations::pending_migrations(&applied, true)?;
        for m in pending {
            let mut tx = self
                .provisioning_pool
                .begin()
                .await
                .map_err(map_sqlx_error)?;
            (&mut *tx).execute(m.pg_sql).await.map_err(map_sqlx_error)?;
            let checksum = migration_checksum(m.pg_sql);
            sqlx::query("INSERT INTO schema_migrations (version, checksum) VALUES ($1, $2)")
                .bind(m.version as i32)
                .bind(checksum.as_slice())
                .execute(&mut *tx)
                .await
                .map_err(map_sqlx_error)?;
            tx.commit().await.map_err(map_sqlx_error)?;
        }
        Ok(())
    }
}

fn build_tls_connect_options(
    url: &str,
    ca_pem: Option<&[u8]>,
) -> Result<PgConnectOptions, StoreError> {
    let mut opts = PgConnectOptions::from_str(url)
        .map_err(|e| StoreError::Backend(format!("parse postgres url: {e}")))?
        .ssl_mode(PgSslMode::VerifyFull);
    if let Some(pem) = ca_pem {
        opts = opts.ssl_root_cert_from_pem(pem.to_vec());
    }
    Ok(opts)
}

async fn connect_tls13_pool(opts: PgConnectOptions, max_conns: u32) -> Result<PgPool, StoreError> {
    PgPoolOptions::new()
        .max_connections(max_conns)
        .after_connect(|conn, _meta| {
            Box::pin(async move {
                let row =
                    sqlx::query("SELECT version FROM pg_stat_ssl WHERE pid = pg_backend_pid()")
                        .fetch_optional(&mut *conn)
                        .await?;
                let tls_ver: Option<String> = row.and_then(|r| r.try_get("version").ok());
                if tls_ver.as_deref() != Some("TLSv1.3") {
                    return Err(sqlx::Error::Protocol(format!(
                        "refused postgres session with TLS version {tls_ver:?}; TLSv1.3 required"
                    )));
                }
                Ok(())
            })
        })
        .connect_with(opts)
        .await
        .map_err(map_sqlx_error)
}

fn map_sqlx_error(err: sqlx::Error) -> StoreError {
    if let sqlx::Error::Database(ref db_err) = err {
        let code = db_err.code().unwrap_or_default();
        let msg = db_err.message().to_string();
        if msg.contains("audit is append-only") {
            return StoreError::AuditImmutable(msg);
        }
        return match code.as_ref() {
            "23505" => StoreError::Conflict(msg),
            "23514" | "23502" | "23503" => StoreError::Constraint(msg),
            "42501" => {
                if msg.contains("table audit") {
                    StoreError::AuditImmutable(msg)
                } else {
                    StoreError::TenantMissing
                }
            }
            "P0001" => StoreError::AuditImmutable(msg),
            _ => StoreError::Backend(msg),
        };
    }
    StoreError::Backend(err.to_string())
}

async fn begin_scoped_tx(
    pool: &PgPool,
    org_id: OrgId,
) -> Result<Transaction<'_, Postgres>, StoreError> {
    let mut tx = pool.begin().await.map_err(map_sqlx_error)?;
    sqlx::query("SELECT set_config('app.org_id', $1, true)")
        .bind(org_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
    Ok(tx)
}

#[async_trait]
impl Store for PgStore {
    async fn scope(&self, org: OrgId) -> Result<Box<dyn OrgScope>, StoreError> {
        Ok(Box::new(PgOrgScope {
            org_id: org,
            app_pool: self.app_pool.clone(),
            key_wrapper: Arc::clone(&self.key_wrapper),
        }))
    }

    async fn migrate(&self) -> Result<(), StoreError> {
        self.migrate_impl().await
    }

    async fn health(&self) -> Result<(), StoreError> {
        let one: i32 = sqlx::query_scalar("SELECT 1")
            .fetch_one(&self.app_pool)
            .await
            .map_err(map_sqlx_error)?;
        if one != 1 {
            return Err(StoreError::Backend("unexpected health check result".into()));
        }
        Ok(())
    }

    async fn ensure_org(
        &self,
        org: OrgId,
        residency: OrgResidency,
    ) -> Result<OrganizationRecord, StoreError> {
        let mut tx = self
            .provisioning_pool
            .begin()
            .await
            .map_err(map_sqlx_error)?;
        sqlx::query("SELECT set_config('app.org_id', $1, true)")
            .bind(org.to_string())
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;

        let row = sqlx::query(
            "INSERT INTO organizations (id, residency) VALUES ($1, $2)
             ON CONFLICT (id) DO UPDATE SET residency = organizations.residency
             RETURNING id, residency, created_at",
        )
        .bind(org.as_uuid())
        .bind(residency.as_db_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;

        let res_str: String = row.get("residency");
        Ok(OrganizationRecord {
            id: OrgId::from_uuid(row.get("id")),
            residency: OrgResidency::from_db_str(&res_str)
                .ok_or_else(|| StoreError::Backend(format!("invalid residency {res_str}")))?,
            created_at: row.get("created_at"),
        })
    }

    async fn list_org_ids(&self) -> Result<Vec<OrgId>, StoreError> {
        let rows = sqlx::query("SELECT id FROM organizations ORDER BY created_at ASC")
            .fetch_all(&self.provisioning_pool)
            .await
            .map_err(map_sqlx_error)?;
        Ok(rows
            .into_iter()
            .map(|r| OrgId::from_uuid(r.get("id")))
            .collect())
    }
}

struct PgOrgScope {
    org_id: OrgId,
    app_pool: PgPool,
    key_wrapper: Arc<AuditKeyWrapper>,
}

impl OrgScope for PgOrgScope {
    fn org_id(&self) -> OrgId {
        self.org_id
    }

    fn subject_keys(&self) -> &dyn SubjectKeyRepo {
        self
    }

    fn provider_policies(&self) -> &dyn ProviderPolicyRepo {
        self
    }

    fn retention(&self) -> &dyn RetentionRepo {
        self
    }

    fn audit(&self) -> &dyn AuditRepo {
        self
    }

    fn seal_interim(&self, plaintext: &[u8]) -> Result<Vec<u8>, StoreError> {
        self.key_wrapper.encrypt_blob(plaintext)
    }

    fn unseal_interim(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, StoreError> {
        self.key_wrapper.decrypt_blob(ciphertext)
    }

    fn bots(&self) -> &dyn BotRepo {
        self
    }

    fn sandboxes(&self) -> &dyn SandboxRepo {
        self
    }

    fn sessions(&self) -> &dyn SessionRepo {
        self
    }

    fn messages(&self) -> &dyn MessageRepo {
        self
    }

    fn runs(&self) -> &dyn RunRepo {
        self
    }

    fn steps(&self) -> &dyn StepRepo {
        self
    }

    fn provider_connections(&self) -> &dyn ProviderConnectionRepo {
        self
    }

    fn usage(&self) -> &dyn UsageRepo {
        self
    }

    fn leases(&self) -> &dyn LeaseRepo {
        self
    }

    fn dek_envelopes(&self) -> &dyn DekEnvelopeRepo {
        self
    }

    fn secrets(&self) -> &dyn SecretRepo {
        self
    }

    fn secret_grants(&self) -> &dyn SecretGrantRepo {
        self
    }

    fn policy_rules(&self) -> &dyn PolicyRuleRepo {
        self
    }

    fn approvals(&self) -> &dyn ApprovalRepo {
        self
    }

    fn token_maps(&self) -> &dyn TokenMapRepo {
        self
    }

    fn budgets(&self) -> &dyn BudgetRepo {
        self
    }

    fn erasures(&self) -> &dyn ErasureRepo {
        self
    }

    fn media_artifacts(&self) -> &dyn MediaArtifactRepo {
        self
    }

    fn connectors_catalog(&self) -> &dyn ConnectorCatalogRepo {
        self
    }

    fn connector_installs(&self) -> &dyn ConnectorInstallRepo {
        self
    }

    fn connector_grants(&self) -> &dyn ConnectorGrantRepo {
        self
    }

    fn routines(&self) -> &dyn RoutineRepo {
        self
    }

    fn memories(&self) -> &dyn MemoryRepo {
        self
    }

    fn skills(&self) -> &dyn SkillRepo {
        self
    }

    fn receipts(&self) -> &dyn ReceiptRepo {
        self
    }

    fn events(&self) -> &dyn EventRepo {
        self
    }

    fn proposals(&self) -> &dyn ProposalRepo {
        self
    }

    fn desktop(&self) -> &dyn DesktopRepo {
        self
    }

    fn background_tasks(&self) -> &dyn BackgroundTaskRepo {
        self
    }

    fn pages(&self) -> &dyn PageRepo {
        self
    }

    fn computer(&self) -> &dyn ComputerRepo {
        self
    }

    fn session_notes(&self) -> &dyn uggla_store::SessionNoteRepo {
        self
    }

    fn run_pauses(&self) -> &dyn uggla_store::RunPauseRepo {
        self
    }

    fn loop_docs(&self) -> &dyn uggla_store::LoopDocRepo {
        self
    }

    fn extra_surfaces(&self) -> &dyn uggla_store::ExtraSurfacesRepo {
        self
    }
}

#[async_trait]
impl SubjectKeyRepo for PgOrgScope {
    async fn upsert(&self, record: SubjectKeyRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO subject_keys (subject_id, org_id, kms_key_ref, audit_salt_enc, rotated_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (subject_id) DO UPDATE
               SET kms_key_ref = EXCLUDED.kms_key_ref,
                   audit_salt_enc = EXCLUDED.audit_salt_enc,
                   rotated_at = EXCLUDED.rotated_at",
        )
        .bind(record.subject_id.as_uuid())
        .bind(record.org_id.as_uuid())
        .bind(&record.kms_key_ref)
        .bind(&record.audit_salt_enc)
        .bind(audit::normalize_timestamp(record.rotated_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(&self, subject_id: SubjectId) -> Result<Option<SubjectKeyRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT subject_id, org_id, kms_key_ref, audit_salt_enc, rotated_at
             FROM subject_keys WHERE subject_id = $1",
        )
        .bind(subject_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| SubjectKeyRecord {
            subject_id: SubjectId::from_uuid(r.get("subject_id")),
            org_id: OrgId::from_uuid(r.get("org_id")),
            kms_key_ref: r.get("kms_key_ref"),
            audit_salt_enc: r.get("audit_salt_enc"),
            rotated_at: audit::normalize_timestamp(r.get("rotated_at")),
        }))
    }

    async fn list(&self) -> Result<Vec<SubjectKeyRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT subject_id, org_id, kms_key_ref, audit_salt_enc, rotated_at
             FROM subject_keys ORDER BY subject_id",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows
            .into_iter()
            .map(|r| SubjectKeyRecord {
                subject_id: SubjectId::from_uuid(r.get("subject_id")),
                org_id: OrgId::from_uuid(r.get("org_id")),
                kms_key_ref: r.get("kms_key_ref"),
                audit_salt_enc: r.get("audit_salt_enc"),
                rotated_at: audit::normalize_timestamp(r.get("rotated_at")),
            })
            .collect())
    }

    async fn delete(&self, subject_id: SubjectId) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query("DELETE FROM subject_keys WHERE subject_id = $1")
            .bind(subject_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }
}

#[async_trait]
impl ProviderPolicyRepo for PgOrgScope {
    async fn upsert(&self, record: ProviderZdrPolicyRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let (waiver_by, waiver_at) = match &record.waiver {
            Some(w) => (
                Some(w.signed_by),
                Some(audit::normalize_timestamp(w.signed_at)),
            ),
            None => (None, None),
        };
        sqlx::query(
            "INSERT INTO provider_zdr_policies
               (org_id, provider_id, region, zdr_status, waiver_signed_by, waiver_signed_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (org_id, provider_id) DO UPDATE
               SET region = EXCLUDED.region,
                   zdr_status = EXCLUDED.zdr_status,
                   waiver_signed_by = EXCLUDED.waiver_signed_by,
                   waiver_signed_at = EXCLUDED.waiver_signed_at",
        )
        .bind(record.org_id.as_uuid())
        .bind(&record.provider_id)
        .bind(&record.region)
        .bind(record.zdr_status.as_db_str())
        .bind(waiver_by)
        .bind(waiver_at)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(&self, provider_id: &str) -> Result<Option<ProviderZdrPolicyRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT org_id, provider_id, region, zdr_status, waiver_signed_by, waiver_signed_at
             FROM provider_zdr_policies WHERE provider_id = $1",
        )
        .bind(provider_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.map(row_to_provider_policy).transpose()
    }

    async fn list(&self) -> Result<Vec<ProviderZdrPolicyRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT org_id, provider_id, region, zdr_status, waiver_signed_by, waiver_signed_at
             FROM provider_zdr_policies ORDER BY provider_id",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.into_iter().map(row_to_provider_policy).collect()
    }

    async fn delete(&self, provider_id: &str) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query("DELETE FROM provider_zdr_policies WHERE provider_id = $1")
            .bind(provider_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }
}

fn row_to_provider_policy(r: sqlx::postgres::PgRow) -> Result<ProviderZdrPolicyRecord, StoreError> {
    let status_str: String = r.get("zdr_status");
    let zdr_status = ZdrStatus::from_db_str(&status_str)
        .ok_or_else(|| StoreError::Backend(format!("invalid zdr_status {status_str}")))?;
    let waiver_by: Option<Uuid> = r.get("waiver_signed_by");
    let waiver_at: Option<DateTime<Utc>> = r.get("waiver_signed_at");
    let waiver = match (waiver_by, waiver_at) {
        (Some(by), Some(at)) => Some(Waiver {
            signed_by: by,
            signed_at: audit::normalize_timestamp(at),
        }),
        _ => None,
    };
    Ok(ProviderZdrPolicyRecord {
        org_id: OrgId::from_uuid(r.get("org_id")),
        provider_id: r.get("provider_id"),
        region: r.get("region"),
        zdr_status,
        waiver,
    })
}

#[async_trait]
impl RetentionRepo for PgOrgScope {
    async fn upsert(&self, record: RetentionPolicyRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO retention_policies (org_id, resource_kind, ttl_days)
             VALUES ($1, $2, $3)
             ON CONFLICT (org_id, resource_kind) DO UPDATE
               SET ttl_days = EXCLUDED.ttl_days",
        )
        .bind(record.org_id.as_uuid())
        .bind(&record.resource_kind)
        .bind(record.ttl_days)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get(&self, resource_kind: &str) -> Result<Option<RetentionPolicyRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT org_id, resource_kind, ttl_days FROM retention_policies WHERE resource_kind = $1",
        )
        .bind(resource_kind)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(row.map(|r| RetentionPolicyRecord {
            org_id: OrgId::from_uuid(r.get("org_id")),
            resource_kind: r.get("resource_kind"),
            ttl_days: r.get("ttl_days"),
        }))
    }

    async fn list(&self) -> Result<Vec<RetentionPolicyRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT org_id, resource_kind, ttl_days FROM retention_policies ORDER BY resource_kind",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows
            .into_iter()
            .map(|r| RetentionPolicyRecord {
                org_id: OrgId::from_uuid(r.get("org_id")),
                resource_kind: r.get("resource_kind"),
                ttl_days: r.get("ttl_days"),
            })
            .collect())
    }

    async fn delete(&self, resource_kind: &str) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query("DELETE FROM retention_policies WHERE resource_kind = $1")
            .bind(resource_kind)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }
}

impl PgOrgScope {
    async fn get_or_create_active_chain_key_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<(u32, zeroize::Zeroizing<[u8; 32]>), StoreError> {
        let existing = sqlx::query(
            "SELECT version, chain_key_enc FROM org_audit_keys
             WHERE org_id = $1 ORDER BY version DESC LIMIT 1",
        )
        .bind(self.org_id.as_uuid())
        .fetch_optional(&mut **tx)
        .await
        .map_err(map_sqlx_error)?;

        if let Some(row) = existing {
            let ver: i32 = row.get("version");
            let wrapped: Vec<u8> = row.get("chain_key_enc");
            return Ok((ver as u32, self.key_wrapper.unwrap(&wrapped)?));
        }

        let (_plain, wrapped) = self.key_wrapper.generate_wrapped_key()?;
        sqlx::query(
            "INSERT INTO org_audit_keys (org_id, version, chain_key_enc) VALUES ($1, 1, $2)
             ON CONFLICT (org_id, version) DO NOTHING",
        )
        .bind(self.org_id.as_uuid())
        .bind(&wrapped)
        .execute(&mut **tx)
        .await
        .map_err(map_sqlx_error)?;

        let row = sqlx::query(
            "SELECT version, chain_key_enc FROM org_audit_keys
             WHERE org_id = $1 ORDER BY version DESC LIMIT 1",
        )
        .bind(self.org_id.as_uuid())
        .fetch_one(&mut **tx)
        .await
        .map_err(map_sqlx_error)?;
        let ver: i32 = row.get("version");
        let stored: Vec<u8> = row.get("chain_key_enc");
        Ok((ver as u32, self.key_wrapper.unwrap(&stored)?))
    }
}

#[async_trait]
impl AuditRepo for PgOrgScope {
    async fn append(&self, entry: NewAudit) -> Result<AuditRow, StoreError> {
        let id = entry.id.unwrap_or_else(Uuid::new_v4);
        let created_at = audit::normalize_timestamp(entry.created_at.unwrap_or_else(Utc::now));

        for attempt in 0..32u32 {
            let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
            let (chain_key_version, chain_key) =
                self.get_or_create_active_chain_key_tx(&mut tx).await?;

            let tail = sqlx::query(
                "SELECT seq, row_hash FROM audit WHERE org_id = $1 ORDER BY seq DESC LIMIT 1",
            )
            .bind(self.org_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;

            let (seq, prev_hash) = match tail {
                Some(r) => {
                    let s: i64 = r.get("seq");
                    let h: Vec<u8> = r.get("row_hash");
                    let prev: [u8; 32] = h
                        .try_into()
                        .map_err(|_| StoreError::Backend("invalid prev_hash length".into()))?;
                    ((s as u64) + 1, prev)
                }
                None => (1u64, GENESIS_PREV_HASH),
            };

            let row_hash = audit::compute_row_hash(
                &chain_key,
                seq,
                id,
                entry.actor_uuid,
                &entry.action_class,
                &entry.payload_hmac,
                &prev_hash,
                created_at,
            );

            let insert_res = sqlx::query(
                "INSERT INTO audit
                   (id, org_id, seq, actor_uuid, action_class, payload_hmac, prev_hash, row_hash, chain_key_version, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(id)
            .bind(self.org_id.as_uuid())
            .bind(seq as i64)
            .bind(entry.actor_uuid.as_uuid())
            .bind(&entry.action_class)
            .bind(entry.payload_hmac.as_slice())
            .bind(prev_hash.as_slice())
            .bind(row_hash.as_slice())
            .bind(chain_key_version as i32)
            .bind(created_at)
            .execute(&mut *tx)
            .await;

            match insert_res {
                Ok(_) => {
                    tx.commit().await.map_err(map_sqlx_error)?;
                    return Ok(AuditRow {
                        id,
                        org_id: self.org_id,
                        seq,
                        actor_uuid: entry.actor_uuid,
                        action_class: entry.action_class,
                        payload_hmac: entry.payload_hmac,
                        prev_hash,
                        row_hash,
                        chain_key_version,
                        created_at,
                    });
                }
                Err(e) => {
                    let mapped = map_sqlx_error(e);
                    if matches!(mapped, StoreError::Conflict(_)) && attempt < 31 {
                        drop(tx);
                        continue;
                    }
                    return Err(mapped);
                }
            }
        }

        Err(StoreError::Conflict(
            "audit append contention retry limit exceeded".into(),
        ))
    }

    async fn get_by_seq(&self, seq: u64) -> Result<Option<AuditRow>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, org_id, seq, actor_uuid, action_class, payload_hmac, prev_hash, row_hash, chain_key_version, created_at
             FROM audit WHERE org_id = $1 AND seq = $2",
        )
        .bind(self.org_id.as_uuid())
        .bind(seq as i64)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.map(row_to_audit).transpose()
    }

    async fn list_from(&self, from_seq: u64) -> Result<Vec<AuditRow>, StoreError> {
        let start = from_seq.max(1) as i64;
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, seq, actor_uuid, action_class, payload_hmac, prev_hash, row_hash, chain_key_version, created_at
             FROM audit WHERE org_id = $1 AND seq >= $2 ORDER BY seq ASC",
        )
        .bind(self.org_id.as_uuid())
        .bind(start)
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.into_iter().map(row_to_audit).collect()
    }

    async fn verify(&self, from_seq: u64) -> Result<ChainReport, StoreError> {
        let start = from_seq.max(1);
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let key_rows = sqlx::query(
            "SELECT version, chain_key_enc FROM org_audit_keys WHERE org_id = $1 ORDER BY version ASC",
        )
        .bind(self.org_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        if key_rows.is_empty() {
            tx.commit().await.map_err(map_sqlx_error)?;
            return Ok(ChainReport {
                checked_rows: 0,
                last_seq: None,
                status: uggla_store::ChainStatus::Valid,
            });
        }
        let mut keys = BTreeMap::new();
        for kr in key_rows {
            let ver: i32 = kr.get("version");
            let wrapped: Vec<u8> = kr.get("chain_key_enc");
            keys.insert(ver as u32, self.key_wrapper.unwrap(&wrapped)?);
        }
        tx.commit().await.map_err(map_sqlx_error)?;

        let prior = if start > 1 {
            self.get_by_seq(start - 1).await?
        } else {
            None
        };
        let rows = self.list_from(start).await?;
        Ok(audit::verify_chain_multi_epoch(
            &keys,
            self.org_id,
            start,
            &rows,
            prior.as_ref(),
        ))
    }

    async fn rotate_chain_key(&self) -> Result<u32, StoreError> {
        for attempt in 0..16u32 {
            let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
            let max_ver: Option<i32> =
                sqlx::query_scalar("SELECT MAX(version) FROM org_audit_keys WHERE org_id = $1")
                    .bind(self.org_id.as_uuid())
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(map_sqlx_error)?;
            let next_ver = max_ver.unwrap_or(0) + 1;
            let (_plain, wrapped) = self.key_wrapper.generate_wrapped_key()?;
            let res = sqlx::query(
                "INSERT INTO org_audit_keys (org_id, version, chain_key_enc) VALUES ($1, $2, $3)",
            )
            .bind(self.org_id.as_uuid())
            .bind(next_ver)
            .bind(&wrapped)
            .execute(&mut *tx)
            .await;

            match res {
                Ok(_) => {
                    tx.commit().await.map_err(map_sqlx_error)?;
                    return Ok(next_ver as u32);
                }
                Err(e) => {
                    let mapped = map_sqlx_error(e);
                    if matches!(mapped, StoreError::Conflict(_)) && attempt < 15 {
                        drop(tx);
                        continue;
                    }
                    return Err(mapped);
                }
            }
        }
        Err(StoreError::Conflict("chain key rotation contention".into()))
    }

    async fn payload_salt(&self) -> Result<zeroize::Zeroizing<[u8; 32]>, StoreError> {
        // Ensures version 1 exists, then derives from it so the salt survives key rotation.
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        self.get_or_create_active_chain_key_tx(&mut tx).await?;
        let wrapped: Vec<u8> = sqlx::query_scalar(
            "SELECT chain_key_enc FROM org_audit_keys WHERE org_id = $1 ORDER BY version ASC LIMIT 1",
        )
        .bind(self.org_id.as_uuid())
        .fetch_one(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        let chain_key = self.key_wrapper.unwrap(&wrapped)?;
        Ok(audit::derive_payload_salt(&chain_key))
    }

    async fn chain_key_versions(&self) -> Result<Vec<u32>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows: Vec<i32> = sqlx::query_scalar(
            "SELECT version FROM org_audit_keys WHERE org_id = $1 ORDER BY version ASC",
        )
        .bind(self.org_id.as_uuid())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.into_iter().map(|v| v as u32).collect())
    }
}

fn row_to_audit(r: sqlx::postgres::PgRow) -> Result<AuditRow, StoreError> {
    let payload_vec: Vec<u8> = r.get("payload_hmac");
    let prev_vec: Vec<u8> = r.get("prev_hash");
    let row_vec: Vec<u8> = r.get("row_hash");
    let seq_i64: i64 = r.get("seq");
    let ver_i32: i32 = r.get("chain_key_version");
    Ok(AuditRow {
        id: r.get("id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        seq: seq_i64 as u64,
        actor_uuid: ActorId::from_uuid(r.get("actor_uuid")),
        action_class: r.get("action_class"),
        payload_hmac: payload_vec
            .try_into()
            .map_err(|_| StoreError::Backend("invalid payload_hmac len".into()))?,
        prev_hash: prev_vec
            .try_into()
            .map_err(|_| StoreError::Backend("invalid prev_hash len".into()))?,
        row_hash: row_vec
            .try_into()
            .map_err(|_| StoreError::Backend("invalid row_hash len".into()))?,
        chain_key_version: ver_i32 as u32,
        created_at: audit::normalize_timestamp(r.get("created_at")),
    })
}
