use async_trait::async_trait;
use chrono::{DateTime, Utc};
use orcinus_core::{OrgId, SubjectId};
use orcinus_store::audit;
use orcinus_store::{
    ConnectorBreakerState, ConnectorCatalogRepo, ConnectorGrantRecord, ConnectorGrantRepo,
    ConnectorInstallRecord, ConnectorInstallRepo, ConnectorInstallState, ConnectorListingRecord,
    ConnectorRateStateRecord, ConnectorReviewStatus, ConnectorToolRiskRecord, ConnectorTrust,
    ConnectorVisibility, StoreError, TrustRootRecord,
};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use crate::{PgOrgScope, begin_scoped_tx, map_sqlx_error};

fn parse_digest32(bytes: Vec<u8>, field: &str) -> Result<[u8; 32], StoreError> {
    bytes
        .try_into()
        .map_err(|_| StoreError::Backend(format!("invalid {field} length")))
}

fn parse_listing(r: &PgRow) -> Result<ConnectorListingRecord, StoreError> {
    let status_str: String = r.get("review_status");
    let vis_str: String = r.get("visibility");
    Ok(ConnectorListingRecord {
        id: r.get("id"),
        connector_id: r.get("connector_id"),
        version: r.get("version"),
        manifest_digest: parse_digest32(r.get("manifest_digest"), "manifest_digest")?,
        manifest: r.get("manifest"),
        publisher: r.get("publisher"),
        signature: r.get("signature"),
        countersignature: r.get("countersignature"),
        review_status: ConnectorReviewStatus::from_db_str(&status_str)
            .ok_or_else(|| StoreError::Backend(format!("invalid review_status {status_str}")))?,
        visibility: ConnectorVisibility::from_db_str(&vis_str)
            .ok_or_else(|| StoreError::Backend(format!("invalid visibility {vis_str}")))?,
        created_at: audit::normalize_timestamp(r.get("created_at")),
    })
}

fn parse_install(r: &PgRow) -> Result<ConnectorInstallRecord, StoreError> {
    let trust_str: String = r.get("trust");
    let state_str: String = r.get("state");
    Ok(ConnectorInstallRecord {
        id: r.get("id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        listing_id: r.get("listing_id"),
        pinned_digest: parse_digest32(r.get("pinned_digest"), "pinned_digest")?,
        trust: ConnectorTrust::from_db_str(&trust_str)
            .ok_or_else(|| StoreError::Backend(format!("invalid trust {trust_str}")))?,
        state: ConnectorInstallState::from_db_str(&state_str)
            .ok_or_else(|| StoreError::Backend(format!("invalid install state {state_str}")))?,
        oauth_app_ref: r.get("oauth_app_ref"),
        token_secret_id: r.get("token_secret_id"),
        installed_by: SubjectId::from_uuid(r.get("installed_by")),
        created_at: audit::normalize_timestamp(r.get("created_at")),
    })
}

fn parse_grant(r: &PgRow) -> ConnectorGrantRecord {
    let rev: Option<DateTime<Utc>> = r.get("revoked_at");
    ConnectorGrantRecord {
        id: r.get("id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        install_id: r.get("install_id"),
        bot_id: r.get("bot_id"),
        tools_allowed: r.get("tools_allowed"),
        granted_by: SubjectId::from_uuid(r.get("granted_by")),
        revoked_at: rev.map(audit::normalize_timestamp),
        created_at: audit::normalize_timestamp(r.get("created_at")),
    }
}

fn parse_tool_risk(r: &PgRow) -> ConnectorToolRiskRecord {
    ConnectorToolRiskRecord {
        install_id: r.get("install_id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        tool: r.get("tool"),
        risk_class: r.get("risk_class"),
        idempotent: r.get("idempotent"),
    }
}

fn parse_rate_state(r: &PgRow) -> Result<ConnectorRateStateRecord, StoreError> {
    let breaker_str: String = r.get("breaker");
    Ok(ConnectorRateStateRecord {
        install_id: r.get("install_id"),
        org_id: OrgId::from_uuid(r.get("org_id")),
        tool: r.get("tool"),
        window_start: audit::normalize_timestamp(r.get("window_start")),
        calls: r.get("calls"),
        breaker: ConnectorBreakerState::from_db_str(&breaker_str)
            .ok_or_else(|| StoreError::Backend(format!("invalid breaker {breaker_str}")))?,
    })
}

fn parse_trust_root(r: &PgRow) -> TrustRootRecord {
    let rev: Option<DateTime<Utc>> = r.get("revoked_at");
    TrustRootRecord {
        id: r.get("id"),
        name: r.get("name"),
        public_key: r.get("public_key"),
        valid_from: audit::normalize_timestamp(r.get("valid_from")),
        revoked_at: rev.map(audit::normalize_timestamp),
    }
}

#[async_trait]
impl ConnectorCatalogRepo for PgOrgScope {
    async fn upsert_listing(&self, record: ConnectorListingRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO connector_listings
               (id, connector_id, version, manifest_digest, manifest, publisher,
                signature, countersignature, review_status, visibility, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT (connector_id, version) DO UPDATE
               SET manifest_digest = EXCLUDED.manifest_digest,
                   manifest = EXCLUDED.manifest,
                   publisher = EXCLUDED.publisher,
                   signature = EXCLUDED.signature,
                   countersignature = EXCLUDED.countersignature,
                   review_status = EXCLUDED.review_status,
                   visibility = EXCLUDED.visibility",
        )
        .bind(record.id)
        .bind(&record.connector_id)
        .bind(&record.version)
        .bind(record.manifest_digest.as_slice())
        .bind(&record.manifest)
        .bind(&record.publisher)
        .bind(&record.signature)
        .bind(&record.countersignature)
        .bind(record.review_status.as_db_str())
        .bind(record.visibility.as_db_str())
        .bind(audit::normalize_timestamp(record.created_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_listing(&self, id: Uuid) -> Result<Option<ConnectorListingRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                    signature, countersignature, review_status, visibility, created_at
             FROM connector_listings WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.as_ref().map(parse_listing).transpose()
    }

    async fn get_listing_by_version(
        &self,
        connector_id: &str,
        version: &str,
    ) -> Result<Option<ConnectorListingRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                    signature, countersignature, review_status, visibility, created_at
             FROM connector_listings WHERE connector_id = $1 AND version = $2",
        )
        .bind(connector_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.as_ref().map(parse_listing).transpose()
    }

    async fn list_listings(
        &self,
        connector_id: Option<&str>,
    ) -> Result<Vec<ConnectorListingRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = if let Some(cid) = connector_id {
            sqlx::query(
                "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                        signature, countersignature, review_status, visibility, created_at
                 FROM connector_listings WHERE connector_id = $1
                 ORDER BY connector_id ASC, version ASC, created_at ASC",
            )
            .bind(cid)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx_error)?
        } else {
            sqlx::query(
                "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                        signature, countersignature, review_status, visibility, created_at
                 FROM connector_listings
                 ORDER BY connector_id ASC, version ASC, created_at ASC",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx_error)?
        };
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.iter().map(parse_listing).collect()
    }

    async fn upsert_trust_root(&self, record: TrustRootRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO trust_roots (id, name, public_key, valid_from, revoked_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (id) DO UPDATE
               SET name = EXCLUDED.name,
                   public_key = EXCLUDED.public_key,
                   valid_from = EXCLUDED.valid_from,
                   revoked_at = EXCLUDED.revoked_at",
        )
        .bind(record.id)
        .bind(&record.name)
        .bind(&record.public_key)
        .bind(audit::normalize_timestamp(record.valid_from))
        .bind(record.revoked_at.map(audit::normalize_timestamp))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_trust_roots(
        &self,
        include_revoked: bool,
    ) -> Result<Vec<TrustRootRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let sql = if include_revoked {
            "SELECT id, name, public_key, valid_from, revoked_at
             FROM trust_roots ORDER BY valid_from ASC, id ASC"
        } else {
            "SELECT id, name, public_key, valid_from, revoked_at
             FROM trust_roots WHERE revoked_at IS NULL ORDER BY valid_from ASC, id ASC"
        };
        let rows = sqlx::query(sql)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse_trust_root).collect())
    }

    async fn revoke_trust_root(&self, id: Uuid, now: DateTime<Utc>) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE trust_roots SET revoked_at = $2 WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(id)
        .bind(audit::normalize_timestamp(now))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }
}

#[async_trait]
impl ConnectorInstallRepo for PgOrgScope {
    async fn install(&self, record: ConnectorInstallRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO connector_installs
               (id, org_id, listing_id, pinned_digest, trust, state,
                oauth_app_ref, token_secret_id, installed_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(record.id)
        .bind(record.org_id.as_uuid())
        .bind(record.listing_id)
        .bind(record.pinned_digest.as_slice())
        .bind(record.trust.as_db_str())
        .bind(record.state.as_db_str())
        .bind(&record.oauth_app_ref)
        .bind(record.token_secret_id)
        .bind(record.installed_by.as_uuid())
        .bind(audit::normalize_timestamp(record.created_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_install(&self, id: Uuid) -> Result<Option<ConnectorInstallRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, org_id, listing_id, pinned_digest, trust, state,
                    oauth_app_ref, token_secret_id, installed_by, created_at
             FROM connector_installs WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.as_ref().map(parse_install).transpose()
    }

    async fn get_install_by_listing(
        &self,
        listing_id: Uuid,
    ) -> Result<Option<ConnectorInstallRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT id, org_id, listing_id, pinned_digest, trust, state,
                    oauth_app_ref, token_secret_id, installed_by, created_at
             FROM connector_installs WHERE listing_id = $1",
        )
        .bind(listing_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.as_ref().map(parse_install).transpose()
    }

    async fn list_installs(&self) -> Result<Vec<ConnectorInstallRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, listing_id, pinned_digest, trust, state,
                    oauth_app_ref, token_secret_id, installed_by, created_at
             FROM connector_installs ORDER BY created_at ASC, id ASC",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        rows.iter().map(parse_install).collect()
    }

    async fn update_install_state(
        &self,
        id: Uuid,
        state: ConnectorInstallState,
        token_secret_id: Option<Uuid>,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE connector_installs
             SET state = $2,
                 token_secret_id = COALESCE($3, token_secret_id)
             WHERE id = $1",
        )
        .bind(id)
        .bind(state.as_db_str())
        .bind(token_secret_id)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn update_pinned_listing(
        &self,
        id: Uuid,
        listing_id: Uuid,
        pinned_digest: [u8; 32],
        trust: ConnectorTrust,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE connector_installs
             SET listing_id = $2,
                 pinned_digest = $3,
                 trust = $4
             WHERE id = $1",
        )
        .bind(id)
        .bind(listing_id)
        .bind(pinned_digest.as_slice())
        .bind(trust.as_db_str())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn upsert_tool_risks(
        &self,
        records: Vec<ConnectorToolRiskRecord>,
    ) -> Result<(), StoreError> {
        if records.is_empty() {
            return Ok(());
        }
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        for record in records {
            sqlx::query(
                "INSERT INTO connector_tool_risk (install_id, org_id, tool, risk_class, idempotent)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (install_id, tool) DO UPDATE
                   SET risk_class = EXCLUDED.risk_class,
                       idempotent = EXCLUDED.idempotent",
            )
            .bind(record.install_id)
            .bind(record.org_id.as_uuid())
            .bind(&record.tool)
            .bind(&record.risk_class)
            .bind(record.idempotent)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        }
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_tool_risks(
        &self,
        install_id: Uuid,
    ) -> Result<Vec<ConnectorToolRiskRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT install_id, org_id, tool, risk_class, idempotent
             FROM connector_tool_risk WHERE install_id = $1 ORDER BY tool ASC",
        )
        .bind(install_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse_tool_risk).collect())
    }

    async fn upsert_rate_state(&self, record: ConnectorRateStateRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO connector_rate_state (install_id, org_id, tool, window_start, calls, breaker)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (install_id, tool) DO UPDATE
               SET window_start = EXCLUDED.window_start,
                   calls = EXCLUDED.calls,
                   breaker = EXCLUDED.breaker",
        )
        .bind(record.install_id)
        .bind(record.org_id.as_uuid())
        .bind(&record.tool)
        .bind(audit::normalize_timestamp(record.window_start))
        .bind(record.calls)
        .bind(record.breaker.as_db_str())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_rate_state(
        &self,
        install_id: Uuid,
        tool: &str,
    ) -> Result<Option<ConnectorRateStateRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let row = sqlx::query(
            "SELECT install_id, org_id, tool, window_start, calls, breaker
             FROM connector_rate_state WHERE install_id = $1 AND tool = $2",
        )
        .bind(install_id)
        .bind(tool)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        row.as_ref().map(parse_rate_state).transpose()
    }
}

#[async_trait]
impl ConnectorGrantRepo for PgOrgScope {
    async fn grant(&self, record: ConnectorGrantRecord) -> Result<(), StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        sqlx::query(
            "INSERT INTO connector_grants
               (id, org_id, install_id, bot_id, tools_allowed, granted_by, revoked_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(record.id)
        .bind(record.org_id.as_uuid())
        .bind(record.install_id)
        .bind(record.bot_id)
        .bind(&record.tools_allowed)
        .bind(record.granted_by.as_uuid())
        .bind(record.revoked_at.map(audit::normalize_timestamp))
        .bind(audit::normalize_timestamp(record.created_at))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn revoke(&self, grant_id: Uuid, now: DateTime<Utc>) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let res = sqlx::query(
            "UPDATE connector_grants SET revoked_at = $2 WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(grant_id)
        .bind(audit::normalize_timestamp(now))
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn list_grants_for_bot(
        &self,
        bot_id: Uuid,
    ) -> Result<Vec<ConnectorGrantRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, install_id, bot_id, tools_allowed, granted_by, revoked_at, created_at
             FROM connector_grants WHERE bot_id = $1 ORDER BY created_at ASC, id ASC",
        )
        .bind(bot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse_grant).collect())
    }

    async fn list_grants_for_install(
        &self,
        install_id: Uuid,
    ) -> Result<Vec<ConnectorGrantRecord>, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let rows = sqlx::query(
            "SELECT id, org_id, install_id, bot_id, tools_allowed, granted_by, revoked_at, created_at
             FROM connector_grants WHERE install_id = $1 ORDER BY created_at ASC, id ASC",
        )
        .bind(install_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(rows.iter().map(parse_grant).collect())
    }

    async fn is_tool_granted(
        &self,
        install_id: Uuid,
        bot_id: Uuid,
        tool: &str,
    ) -> Result<bool, StoreError> {
        let mut tx = begin_scoped_tx(&self.app_pool, self.org_id).await?;
        let granted: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM connector_grants
               WHERE install_id = $1
                 AND bot_id = $2
                 AND revoked_at IS NULL
                 AND ($3 = ANY(tools_allowed) OR '*' = ANY(tools_allowed))
             )",
        )
        .bind(install_id)
        .bind(bot_id)
        .bind(tool)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(granted)
    }
}
