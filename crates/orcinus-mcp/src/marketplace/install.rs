//! Org-scoped connector installation, digest pinning, `EnterprisePolicyLock` & edition
//! enforcement, update-as-proposal, and per-bot tool grants (`FR-007`, `FR-008`).

use chrono::{DateTime, Utc};
use orcinus_core::{ActorId, Edition, EnterprisePolicyLock, SubjectId, Surface, may_enable};
use orcinus_store::{
    ConnectorGrantRecord, ConnectorInstallRecord, ConnectorInstallState, ConnectorListingRecord,
    ConnectorReviewStatus, ConnectorToolRiskRecord, ConnectorTrust, NewAudit, OrgScope,
    TrustRootRecord, audit,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::McpError;
use crate::manifest::{
    ConnectorManifest, VerificationOutcome, verify_manifest_against_installed,
    verify_manifest_signatures,
};
use crate::marketplace::listing::decode_listing_signature;
use crate::risk::classify_tool_risk;

const MARKETPLACE_AUDIT_SALT: [u8; 32] = *b"orcinus-mcp-marketplace-salt-v1!";

#[derive(Serialize)]
struct MarketplaceAuditPayload<'a> {
    action: &'a str,
    install_id: Uuid,
    listing_id: Uuid,
    bot_id: Option<Uuid>,
    trust: &'a str,
}

/// Proposed connector update requiring explicit admin acceptance before pinning changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProposal {
    pub install_id: Uuid,
    pub current_listing_id: Uuid,
    pub current_version: String,
    pub candidate_listing_id: Uuid,
    pub candidate_version: String,
    pub candidate_digest: [u8; 32],
    pub candidate_trust: ConnectorTrust,
    pub proposed_at: DateTime<Utc>,
}

fn evaluate_listing_trust(
    listing: &ConnectorListingRecord,
    manifest: &ConnectorManifest,
    trust_roots: &[TrustRootRecord],
    edition: Edition,
    policy_lock: &EnterprisePolicyLock,
    now: DateTime<Utc>,
) -> Result<ConnectorTrust, McpError> {
    if matches!(
        listing.review_status,
        ConnectorReviewStatus::Rejected | ConnectorReviewStatus::Revoked
    ) {
        return Err(McpError::SignatureVerification(
            "connector listing is rejected or revoked".into(),
        ));
    }

    let sig = decode_listing_signature(listing.signature.as_deref())?;
    let ctr = decode_listing_signature(listing.countersignature.as_deref())?;

    let outcome =
        verify_manifest_signatures(manifest, sig.as_ref(), ctr.as_ref(), trust_roots, now)?;

    let trust = match outcome {
        VerificationOutcome::Verified { .. }
            if listing.review_status == ConnectorReviewStatus::Verified =>
        {
            ConnectorTrust::Verified
        }
        VerificationOutcome::Verified { .. } => {
            return Err(McpError::SignatureVerification(
                "listing review_status is not verified".into(),
            ));
        }
        VerificationOutcome::Unverified { .. } => ConnectorTrust::Unverified,
    };

    if trust == ConnectorTrust::Unverified {
        if may_enable(policy_lock, Surface::UnverifiedMarketplace).is_err() {
            return Err(McpError::PolicyLocked(
                "enterprise policy lock requires verified marketplace connectors".into(),
            ));
        }
        if edition == Edition::Hosted {
            return Err(McpError::UnverifiedBlockedInHosted);
        }
    }

    Ok(trust)
}

fn build_tool_risk_rows(
    install_id: Uuid,
    org_id: orcinus_core::OrgId,
    manifest: &ConnectorManifest,
    trust: ConnectorTrust,
) -> Vec<ConnectorToolRiskRecord> {
    manifest
        .tools()
        .iter()
        .map(|mt| {
            let risk_class = if trust == ConnectorTrust::Unverified {
                // Local unverified installs are forced to read-only at the risk-table level.
                "read".to_string()
            } else {
                classify_tool_risk(Some(mt), mt.read_only_hint, trust)
                    .risk_class
                    .as_db_str()
                    .to_string()
            };
            ConnectorToolRiskRecord {
                install_id,
                org_id,
                tool: mt.name.clone(),
                risk_class,
                idempotent: mt.idempotent,
            }
        })
        .collect()
}

/// Installs a catalog listing into the current org scope:
/// - Verifies manifest digest and signatures against `trust_roots`
/// - Enforces [`EnterprisePolicyLock`] and [`Edition`] rules for unverified listings
/// - Pins `pinned_digest = listing.manifest_digest`
/// - Writes `connector_tool_risk` rows (forcing `read`-only for unverified local installs)
/// - Appends a zero-PII `connector.install` audit record.
pub async fn install_connector(
    scope: &dyn OrgScope,
    edition: Edition,
    policy_lock: &EnterprisePolicyLock,
    listing: &ConnectorListingRecord,
    trust_roots: &[TrustRootRecord],
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<ConnectorInstallRecord, McpError> {
    let manifest: ConnectorManifest = serde_json::from_value(listing.manifest.clone())
        .map_err(|e| McpError::InvalidManifest(format!("invalid listing manifest: {e}")))?;
    if manifest.manifest_digest()? != listing.manifest_digest {
        return Err(McpError::DigestMismatch);
    }

    let trust =
        evaluate_listing_trust(listing, &manifest, trust_roots, edition, policy_lock, now)?;

    let norm_now = audit::normalize_timestamp(now);
    let install = ConnectorInstallRecord {
        id: Uuid::new_v4(),
        org_id: scope.org_id(),
        listing_id: listing.id,
        pinned_digest: listing.manifest_digest,
        trust,
        state: ConnectorInstallState::Installed,
        oauth_app_ref: None,
        token_secret_id: None,
        installed_by: actor,
        created_at: norm_now,
    };

    scope.connector_installs().install(install.clone()).await?;
    let risk_rows = build_tool_risk_rows(install.id, scope.org_id(), &manifest, trust);
    scope
        .connector_installs()
        .upsert_tool_risks(risk_rows)
        .await?;

    let hmac = audit::compute_payload_hmac(
        &MARKETPLACE_AUDIT_SALT,
        &MarketplaceAuditPayload {
            action: "connector.install",
            install_id: install.id,
            listing_id: listing.id,
            bot_id: None,
            trust: trust.as_db_str(),
        },
    )?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(actor.as_uuid()),
            action_class: "connector.install".into(),
            payload_hmac: hmac,
            created_at: Some(norm_now),
        })
        .await?;

    Ok(install)
}

/// Validates a candidate listing update against the currently pinned install without mutating
/// the install, returning an [`UpdateProposal`] that must be explicitly accepted via
/// [`apply_update_proposal`]. Rejects downgrades and sequence replays.
pub fn propose_update(
    install: &ConnectorInstallRecord,
    current_listing: &ConnectorListingRecord,
    candidate_listing: &ConnectorListingRecord,
    edition: Edition,
    policy_lock: &EnterprisePolicyLock,
    trust_roots: &[TrustRootRecord],
    now: DateTime<Utc>,
) -> Result<UpdateProposal, McpError> {
    if install.listing_id != current_listing.id {
        return Err(McpError::InvalidManifest(
            "current_listing does not match installed listing_id".into(),
        ));
    }
    if candidate_listing.connector_id != current_listing.connector_id {
        return Err(McpError::InvalidManifest(
            "candidate listing connector_id does not match installed connector".into(),
        ));
    }

    let cand_manifest: ConnectorManifest =
        serde_json::from_value(candidate_listing.manifest.clone()).map_err(|e| {
            McpError::InvalidManifest(format!("invalid candidate listing manifest: {e}"))
        })?;
    if cand_manifest.manifest_digest()? != candidate_listing.manifest_digest {
        return Err(McpError::DigestMismatch);
    }

    let cur_sig = decode_listing_signature(current_listing.signature.as_deref())?;
    let cand_sig = decode_listing_signature(candidate_listing.signature.as_deref())?;
    let cand_ctr = decode_listing_signature(candidate_listing.countersignature.as_deref())?;

    verify_manifest_against_installed(
        &cand_manifest,
        cand_sig.as_ref(),
        cand_ctr.as_ref(),
        trust_roots,
        &current_listing.version,
        cur_sig.as_ref().map(|s| s.seq_or_version),
        now,
    )?;

    let trust = evaluate_listing_trust(
        candidate_listing,
        &cand_manifest,
        trust_roots,
        edition,
        policy_lock,
        now,
    )?;

    Ok(UpdateProposal {
        install_id: install.id,
        current_listing_id: current_listing.id,
        current_version: current_listing.version.clone(),
        candidate_listing_id: candidate_listing.id,
        candidate_version: candidate_listing.version.clone(),
        candidate_digest: candidate_listing.manifest_digest,
        candidate_trust: trust,
        proposed_at: audit::normalize_timestamp(now),
    })
}

/// Applies an admin-accepted [`UpdateProposal`], updating `listing_id`, `pinned_digest`,
/// `trust`, and `connector_tool_risk` rows, and logging a zero-PII audit entry.
pub async fn apply_update_proposal(
    scope: &dyn OrgScope,
    install: &ConnectorInstallRecord,
    proposal: &UpdateProposal,
    candidate_listing: &ConnectorListingRecord,
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<ConnectorInstallRecord, McpError> {
    if install.id != proposal.install_id
        || candidate_listing.id != proposal.candidate_listing_id
        || candidate_listing.manifest_digest != proposal.candidate_digest
    {
        return Err(McpError::DigestMismatch);
    }

    let cand_manifest: ConnectorManifest =
        serde_json::from_value(candidate_listing.manifest.clone()).map_err(|e| {
            McpError::InvalidManifest(format!("invalid candidate listing manifest: {e}"))
        })?;

    let updated = scope
        .connector_installs()
        .update_pinned_listing(
            install.id,
            candidate_listing.id,
            proposal.candidate_digest,
            proposal.candidate_trust,
        )
        .await?;
    if !updated {
        return Err(McpError::InstallNotActive(format!(
            "connector install {} not found",
            install.id
        )));
    }

    let risk_rows = build_tool_risk_rows(
        install.id,
        scope.org_id(),
        &cand_manifest,
        proposal.candidate_trust,
    );
    scope
        .connector_installs()
        .upsert_tool_risks(risk_rows)
        .await?;

    let norm_now = audit::normalize_timestamp(now);
    let hmac = audit::compute_payload_hmac(
        &MARKETPLACE_AUDIT_SALT,
        &MarketplaceAuditPayload {
            action: "connector.update.accept",
            install_id: install.id,
            listing_id: candidate_listing.id,
            bot_id: None,
            trust: proposal.candidate_trust.as_db_str(),
        },
    )?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(actor.as_uuid()),
            action_class: "connector.update.accept".into(),
            payload_hmac: hmac,
            created_at: Some(norm_now),
        })
        .await?;

    let mut new_install = install.clone();
    new_install.listing_id = candidate_listing.id;
    new_install.pinned_digest = proposal.candidate_digest;
    new_install.trust = proposal.candidate_trust;
    Ok(new_install)
}

/// Grants a specific `bot_id` permission to call `tools_allowed` on `install_id`,
/// appending a zero-PII `connector.grant.create` audit record.
pub async fn grant_bot_tools(
    scope: &dyn OrgScope,
    install_id: Uuid,
    bot_id: Uuid,
    tools_allowed: Vec<String>,
    granted_by: SubjectId,
    now: DateTime<Utc>,
) -> Result<ConnectorGrantRecord, McpError> {
    let norm_now = audit::normalize_timestamp(now);
    let record = ConnectorGrantRecord {
        id: Uuid::new_v4(),
        org_id: scope.org_id(),
        install_id,
        bot_id,
        tools_allowed,
        granted_by,
        revoked_at: None,
        created_at: norm_now,
    };
    scope.connector_grants().grant(record.clone()).await?;

    let hmac = audit::compute_payload_hmac(
        &MARKETPLACE_AUDIT_SALT,
        &MarketplaceAuditPayload {
            action: "connector.grant.create",
            install_id,
            listing_id: record.id,
            bot_id: Some(bot_id),
            trust: "grant",
        },
    )?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(granted_by.as_uuid()),
            action_class: "connector.grant.create".into(),
            payload_hmac: hmac,
            created_at: Some(norm_now),
        })
        .await?;

    Ok(record)
}

/// Immediately revokes a bot's connector grant and records a zero-PII `connector.grant.revoke` audit event.
pub async fn revoke_bot_grant(
    scope: &dyn OrgScope,
    install_id: Uuid,
    grant_id: Uuid,
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<bool, McpError> {
    let norm_now = audit::normalize_timestamp(now);
    let revoked = scope.connector_grants().revoke(grant_id, norm_now).await?;
    if revoked {
        let hmac = audit::compute_payload_hmac(
            &MARKETPLACE_AUDIT_SALT,
            &MarketplaceAuditPayload {
                action: "connector.grant.revoke",
                install_id,
                listing_id: grant_id,
                bot_id: None,
                trust: "revoked",
            },
        )?;
        scope
            .audit()
            .append(NewAudit {
                id: None,
                actor_uuid: ActorId::from_uuid(actor.as_uuid()),
                action_class: "connector.grant.revoke".into(),
                payload_hmac: hmac,
                created_at: Some(norm_now),
            })
            .await?;
    }
    Ok(revoked)
}
