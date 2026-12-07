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
use sqlx::{Connection, Row, sqlite::SqliteRow};
use uuid::Uuid;

use crate::{SqliteOrgScope, map_sqlx_error, parse_rfc3339_utc, parse_uuid_blob};

fn parse_digest32(bytes: Vec<u8>, field: &str) -> Result<[u8; 32], StoreError> {
    bytes
        .try_into()
        .map_err(|_| StoreError::Backend(format!("invalid {field} length")))
}

fn parse_opt_uuid(bytes: Option<Vec<u8>>) -> Result<Option<Uuid>, StoreError> {
    bytes.as_deref().map(parse_uuid_blob).transpose()
}

fn parse_listing(r: &SqliteRow) -> Result<ConnectorListingRecord, StoreError> {
    let id_b: Vec<u8> = r.get("id");
    let digest_b: Vec<u8> = r.get("manifest_digest");
    let manifest_s: String = r.get("manifest");
    let status_s: String = r.get("review_status");
    let vis_s: String = r.get("visibility");
    let created_s: String = r.get("created_at");
    Ok(ConnectorListingRecord {
        id: parse_uuid_blob(&id_b)?,
        connector_id: r.get("connector_id"),
        version: r.get("version"),
        manifest_digest: parse_digest32(digest_b, "manifest_digest")?,
        manifest: serde_json::from_str(&manifest_s)
            .map_err(|e| StoreError::Backend(format!("invalid connector manifest JSON: {e}")))?,
        publisher: r.get("publisher"),
        signature: r.get("signature"),
        countersignature: r.get("countersignature"),
        review_status: ConnectorReviewStatus::from_db_str(&status_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid review_status {status_s}")))?,
        visibility: ConnectorVisibility::from_db_str(&vis_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid visibility {vis_s}")))?,
        created_at: parse_rfc3339_utc(&created_s)?,
    })
}

fn parse_install(r: &SqliteRow) -> Result<ConnectorInstallRecord, StoreError> {
    let id_b: Vec<u8> = r.get("id");
    let org_b: Vec<u8> = r.get("org_id");
    let listing_b: Vec<u8> = r.get("listing_id");
    let digest_b: Vec<u8> = r.get("pinned_digest");
    let trust_s: String = r.get("trust");
    let state_s: String = r.get("state");
    let tok_b: Option<Vec<u8>> = r.get("token_secret_id");
    let inst_by_b: Vec<u8> = r.get("installed_by");
    let created_s: String = r.get("created_at");
    Ok(ConnectorInstallRecord {
        id: parse_uuid_blob(&id_b)?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
        listing_id: parse_uuid_blob(&listing_b)?,
        pinned_digest: parse_digest32(digest_b, "pinned_digest")?,
        trust: ConnectorTrust::from_db_str(&trust_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid trust {trust_s}")))?,
        state: ConnectorInstallState::from_db_str(&state_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid install state {state_s}")))?,
        oauth_app_ref: r.get("oauth_app_ref"),
        token_secret_id: parse_opt_uuid(tok_b)?,
        installed_by: SubjectId::from_uuid(parse_uuid_blob(&inst_by_b)?),
        created_at: parse_rfc3339_utc(&created_s)?,
    })
}

fn parse_grant(r: &SqliteRow) -> Result<ConnectorGrantRecord, StoreError> {
    let id_b: Vec<u8> = r.get("id");
    let org_b: Vec<u8> = r.get("org_id");
    let inst_b: Vec<u8> = r.get("install_id");
    let bot_b: Vec<u8> = r.get("bot_id");
    let tools_s: String = r.get("tools_allowed");
    let gb_b: Vec<u8> = r.get("granted_by");
    let rev_s: Option<String> = r.get("revoked_at");
    let cr_s: String = r.get("created_at");
    let tools_allowed: Vec<String> = serde_json::from_str(&tools_s)
        .map_err(|e| StoreError::Backend(format!("invalid tools_allowed JSON: {e}")))?;
    Ok(ConnectorGrantRecord {
        id: parse_uuid_blob(&id_b)?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
        install_id: parse_uuid_blob(&inst_b)?,
        bot_id: parse_uuid_blob(&bot_b)?,
        tools_allowed,
        granted_by: SubjectId::from_uuid(parse_uuid_blob(&gb_b)?),
        revoked_at: rev_s.as_deref().map(parse_rfc3339_utc).transpose()?,
        created_at: parse_rfc3339_utc(&cr_s)?,
    })
}

fn parse_tool_risk(r: &SqliteRow) -> Result<ConnectorToolRiskRecord, StoreError> {
    let inst_b: Vec<u8> = r.get("install_id");
    let org_b: Vec<u8> = r.get("org_id");
    let idem_i: i64 = r.get("idempotent");
    Ok(ConnectorToolRiskRecord {
        install_id: parse_uuid_blob(&inst_b)?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
        tool: r.get("tool"),
        risk_class: r.get("risk_class"),
        idempotent: idem_i != 0,
    })
}

fn parse_rate_state(r: &SqliteRow) -> Result<ConnectorRateStateRecord, StoreError> {
    let inst_b: Vec<u8> = r.get("install_id");
    let org_b: Vec<u8> = r.get("org_id");
    let win_s: String = r.get("window_start");
    let calls_i: i64 = r.get("calls");
    let breaker_s: String = r.get("breaker");
    Ok(ConnectorRateStateRecord {
        install_id: parse_uuid_blob(&inst_b)?,
        org_id: OrgId::from_uuid(parse_uuid_blob(&org_b)?),
        tool: r.get("tool"),
        window_start: parse_rfc3339_utc(&win_s)?,
        calls: calls_i as i32,
        breaker: ConnectorBreakerState::from_db_str(&breaker_s)
            .ok_or_else(|| StoreError::Backend(format!("invalid breaker {breaker_s}")))?,
    })
}

fn parse_trust_root(r: &SqliteRow) -> Result<TrustRootRecord, StoreError> {
    let id_b: Vec<u8> = r.get("id");
    let valid_s: String = r.get("valid_from");
    let rev_s: Option<String> = r.get("revoked_at");
    Ok(TrustRootRecord {
        id: parse_uuid_blob(&id_b)?,
        name: r.get("name"),
        public_key: r.get("public_key"),
        valid_from: parse_rfc3339_utc(&valid_s)?,
        revoked_at: rev_s.as_deref().map(parse_rfc3339_utc).transpose()?,
    })
}

#[async_trait]
impl ConnectorCatalogRepo for SqliteOrgScope {
    async fn upsert_listing(&self, record: ConnectorListingRecord) -> Result<(), StoreError> {
        let _guard = self.append_lock.lock().await;
        let manifest_str = serde_json::to_string(&record.manifest)
            .map_err(|e| StoreError::Backend(format!("serialize connector manifest: {e}")))?;
        sqlx::query(
            "INSERT INTO connector_listings
               (id, connector_id, version, manifest_digest, manifest, publisher,
                signature, countersignature, review_status, visibility, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (connector_id, version) DO UPDATE
               SET manifest_digest = excluded.manifest_digest,
                   manifest = excluded.manifest,
                   publisher = excluded.publisher,
                   signature = excluded.signature,
                   countersignature = excluded.countersignature,
                   review_status = excluded.review_status,
                   visibility = excluded.visibility",
        )
        .bind(record.id.as_bytes().as_slice())
        .bind(&record.connector_id)
        .bind(&record.version)
        .bind(record.manifest_digest.as_slice())
        .bind(manifest_str)
        .bind(&record.publisher)
        .bind(&record.signature)
        .bind(&record.countersignature)
        .bind(record.review_status.as_db_str())
        .bind(record.visibility.as_db_str())
        .bind(audit::format_timestamp_rfc3339(record.created_at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_listing(&self, id: Uuid) -> Result<Option<ConnectorListingRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                    signature, countersignature, review_status, visibility, created_at
             FROM connector_listings WHERE id = ?1",
        )
        .bind(id.as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_listing).transpose()
    }

    async fn get_listing_by_version(
        &self,
        connector_id: &str,
        version: &str,
    ) -> Result<Option<ConnectorListingRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                    signature, countersignature, review_status, visibility, created_at
             FROM connector_listings WHERE connector_id = ?1 AND version = ?2",
        )
        .bind(connector_id)
        .bind(version)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_listing).transpose()
    }

    async fn list_listings(
        &self,
        connector_id: Option<&str>,
    ) -> Result<Vec<ConnectorListingRecord>, StoreError> {
        let rows = if let Some(cid) = connector_id {
            sqlx::query(
                "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                        signature, countersignature, review_status, visibility, created_at
                 FROM connector_listings WHERE connector_id = ?1
                 ORDER BY connector_id ASC, version ASC, created_at ASC",
            )
            .bind(cid)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_error)?
        } else {
            sqlx::query(
                "SELECT id, connector_id, version, manifest_digest, manifest, publisher,
                        signature, countersignature, review_status, visibility, created_at
                 FROM connector_listings
                 ORDER BY connector_id ASC, version ASC, created_at ASC",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_error)?
        };
        rows.iter().map(parse_listing).collect()
    }

    async fn upsert_trust_root(&self, record: TrustRootRecord) -> Result<(), StoreError> {
        let _guard = self.append_lock.lock().await;
        sqlx::query(
            "INSERT INTO trust_roots (id, name, public_key, valid_from, revoked_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE
               SET name = excluded.name,
                   public_key = excluded.public_key,
                   valid_from = excluded.valid_from,
                   revoked_at = excluded.revoked_at",
        )
        .bind(record.id.as_bytes().as_slice())
        .bind(&record.name)
        .bind(&record.public_key)
        .bind(audit::format_timestamp_rfc3339(record.valid_from))
        .bind(record.revoked_at.map(audit::format_timestamp_rfc3339))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn list_trust_roots(
        &self,
        include_revoked: bool,
    ) -> Result<Vec<TrustRootRecord>, StoreError> {
        let sql = if include_revoked {
            "SELECT id, name, public_key, valid_from, revoked_at
             FROM trust_roots ORDER BY valid_from ASC, id ASC"
        } else {
            "SELECT id, name, public_key, valid_from, revoked_at
             FROM trust_roots WHERE revoked_at IS NULL ORDER BY valid_from ASC, id ASC"
        };
        let rows = sqlx::query(sql)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_error)?;
        rows.iter().map(parse_trust_root).collect()
    }

    async fn revoke_trust_root(&self, id: Uuid, now: DateTime<Utc>) -> Result<bool, StoreError> {
        let _guard = self.append_lock.lock().await;
        let res = sqlx::query(
            "UPDATE trust_roots SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
        )
        .bind(id.as_bytes().as_slice())
        .bind(audit::format_timestamp_rfc3339(now))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }
}

#[async_trait]
impl ConnectorInstallRepo for SqliteOrgScope {
    async fn install(&self, record: ConnectorInstallRecord) -> Result<(), StoreError> {
        let _guard = self.append_lock.lock().await;
        sqlx::query(
            "INSERT INTO connector_installs
               (id, org_id, listing_id, pinned_digest, trust, state,
                oauth_app_ref, token_secret_id, installed_by, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(record.id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(record.listing_id.as_bytes().as_slice())
        .bind(record.pinned_digest.as_slice())
        .bind(record.trust.as_db_str())
        .bind(record.state.as_db_str())
        .bind(&record.oauth_app_ref)
        .bind(record.token_secret_id.map(|u| u.as_bytes().to_vec()))
        .bind(record.installed_by.as_uuid().as_bytes().as_slice())
        .bind(audit::format_timestamp_rfc3339(record.created_at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_install(&self, id: Uuid) -> Result<Option<ConnectorInstallRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, org_id, listing_id, pinned_digest, trust, state,
                    oauth_app_ref, token_secret_id, installed_by, created_at
             FROM connector_installs WHERE org_id = ?1 AND id = ?2",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(id.as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_install).transpose()
    }

    async fn get_install_by_listing(
        &self,
        listing_id: Uuid,
    ) -> Result<Option<ConnectorInstallRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT id, org_id, listing_id, pinned_digest, trust, state,
                    oauth_app_ref, token_secret_id, installed_by, created_at
             FROM connector_installs WHERE org_id = ?1 AND listing_id = ?2",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(listing_id.as_bytes().as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_install).transpose()
    }

    async fn list_installs(&self) -> Result<Vec<ConnectorInstallRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, listing_id, pinned_digest, trust, state,
                    oauth_app_ref, token_secret_id, installed_by, created_at
             FROM connector_installs WHERE org_id = ?1 ORDER BY created_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_install).collect()
    }

    async fn update_install_state(
        &self,
        id: Uuid,
        state: ConnectorInstallState,
        token_secret_id: Option<Uuid>,
    ) -> Result<bool, StoreError> {
        let _guard = self.append_lock.lock().await;
        let res = sqlx::query(
            "UPDATE connector_installs
             SET state = ?3,
                 token_secret_id = COALESCE(?4, token_secret_id)
             WHERE org_id = ?1 AND id = ?2",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(id.as_bytes().as_slice())
        .bind(state.as_db_str())
        .bind(token_secret_id.map(|u| u.as_bytes().to_vec()))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn update_pinned_listing(
        &self,
        id: Uuid,
        listing_id: Uuid,
        pinned_digest: [u8; 32],
        trust: ConnectorTrust,
    ) -> Result<bool, StoreError> {
        let _guard = self.append_lock.lock().await;
        let res = sqlx::query(
            "UPDATE connector_installs
             SET listing_id = ?3,
                 pinned_digest = ?4,
                 trust = ?5
             WHERE org_id = ?1 AND id = ?2",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(id.as_bytes().as_slice())
        .bind(listing_id.as_bytes().as_slice())
        .bind(pinned_digest.as_slice())
        .bind(trust.as_db_str())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn upsert_tool_risks(
        &self,
        records: Vec<ConnectorToolRiskRecord>,
    ) -> Result<(), StoreError> {
        if records.is_empty() {
            return Ok(());
        }
        let _guard = self.append_lock.lock().await;
        let mut conn = self.pool.acquire().await.map_err(map_sqlx_error)?;
        let mut tx = conn.begin().await.map_err(map_sqlx_error)?;
        for record in records {
            sqlx::query(
                "INSERT INTO connector_tool_risk (install_id, org_id, tool, risk_class, idempotent)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (install_id, tool) DO UPDATE
                   SET risk_class = excluded.risk_class,
                       idempotent = excluded.idempotent",
            )
            .bind(record.install_id.as_bytes().as_slice())
            .bind(self.org_id.as_uuid().as_bytes().as_slice())
            .bind(&record.tool)
            .bind(&record.risk_class)
            .bind(i64::from(record.idempotent))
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
        let rows = sqlx::query(
            "SELECT install_id, org_id, tool, risk_class, idempotent
             FROM connector_tool_risk WHERE org_id = ?1 AND install_id = ?2 ORDER BY tool ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(install_id.as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_tool_risk).collect()
    }

    async fn upsert_rate_state(&self, record: ConnectorRateStateRecord) -> Result<(), StoreError> {
        let _guard = self.append_lock.lock().await;
        sqlx::query(
            "INSERT INTO connector_rate_state (install_id, org_id, tool, window_start, calls, breaker)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (install_id, tool) DO UPDATE
               SET window_start = excluded.window_start,
                   calls = excluded.calls,
                   breaker = excluded.breaker",
        )
        .bind(record.install_id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(&record.tool)
        .bind(audit::format_timestamp_rfc3339(record.window_start))
        .bind(i64::from(record.calls))
        .bind(record.breaker.as_db_str())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn get_rate_state(
        &self,
        install_id: Uuid,
        tool: &str,
    ) -> Result<Option<ConnectorRateStateRecord>, StoreError> {
        let row = sqlx::query(
            "SELECT install_id, org_id, tool, window_start, calls, breaker
             FROM connector_rate_state WHERE org_id = ?1 AND install_id = ?2 AND tool = ?3",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(install_id.as_bytes().as_slice())
        .bind(tool)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        row.as_ref().map(parse_rate_state).transpose()
    }
}

#[async_trait]
impl ConnectorGrantRepo for SqliteOrgScope {
    async fn grant(&self, record: ConnectorGrantRecord) -> Result<(), StoreError> {
        let _guard = self.append_lock.lock().await;
        let tools_json = serde_json::to_string(&record.tools_allowed)
            .map_err(|e| StoreError::Backend(format!("serialize tools_allowed: {e}")))?;
        sqlx::query(
            "INSERT INTO connector_grants
               (id, org_id, install_id, bot_id, tools_allowed, granted_by, revoked_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )
        .bind(record.id.as_bytes().as_slice())
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(record.install_id.as_bytes().as_slice())
        .bind(record.bot_id.as_bytes().as_slice())
        .bind(tools_json)
        .bind(record.granted_by.as_uuid().as_bytes().as_slice())
        .bind(record.revoked_at.map(audit::format_timestamp_rfc3339))
        .bind(audit::format_timestamp_rfc3339(record.created_at))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn revoke(&self, grant_id: Uuid, now: DateTime<Utc>) -> Result<bool, StoreError> {
        let _guard = self.append_lock.lock().await;
        let res = sqlx::query(
            "UPDATE connector_grants SET revoked_at = ?3
             WHERE org_id = ?1 AND id = ?2 AND revoked_at IS NULL",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(grant_id.as_bytes().as_slice())
        .bind(audit::format_timestamp_rfc3339(now))
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(res.rows_affected() > 0)
    }

    async fn list_grants_for_bot(
        &self,
        bot_id: Uuid,
    ) -> Result<Vec<ConnectorGrantRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, install_id, bot_id, tools_allowed, granted_by, revoked_at, created_at
             FROM connector_grants WHERE org_id = ?1 AND bot_id = ?2 ORDER BY created_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(bot_id.as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_grant).collect()
    }

    async fn list_grants_for_install(
        &self,
        install_id: Uuid,
    ) -> Result<Vec<ConnectorGrantRecord>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, org_id, install_id, bot_id, tools_allowed, granted_by, revoked_at, created_at
             FROM connector_grants WHERE org_id = ?1 AND install_id = ?2 ORDER BY created_at ASC, id ASC",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(install_id.as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.iter().map(parse_grant).collect()
    }

    async fn is_tool_granted(
        &self,
        install_id: Uuid,
        bot_id: Uuid,
        tool: &str,
    ) -> Result<bool, StoreError> {
        let rows = sqlx::query(
            "SELECT tools_allowed
             FROM connector_grants
             WHERE org_id = ?1
               AND install_id = ?2
               AND bot_id = ?3
               AND revoked_at IS NULL",
        )
        .bind(self.org_id.as_uuid().as_bytes().as_slice())
        .bind(install_id.as_bytes().as_slice())
        .bind(bot_id.as_bytes().as_slice())
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        for row in rows {
            let tools_s: String = row.get("tools_allowed");
            let tools: Vec<String> = serde_json::from_str(&tools_s)
                .map_err(|e| StoreError::Backend(format!("invalid tools_allowed JSON: {e}")))?;
            if tools.iter().any(|t| t == tool || t == "*") {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
