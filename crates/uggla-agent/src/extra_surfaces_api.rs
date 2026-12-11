use std::sync::Arc;

use axum::extract::{Extension, Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uggla_core::policy::{
    EnterprisePolicyLock, LocalSurfaceSettings, Surface, may_enable, may_use_surface,
};
use uggla_extdriver::is_valid_chrome_extension_id;
use uggla_localpc::{GrantMode, RootGrant};
use uggla_store::{
    ExtensionPairingRecord, LocalPcGrantMode, LocalPcGrantRecord, SurfaceEnablementRecord,
};
use uuid::Uuid;

use crate::api::{ApiError, ApiState, GovernanceHandles, append_audit, authenticate};

#[derive(Debug, Deserialize)]
pub(crate) struct ToggleSurfaceReq {
    #[serde(default)]
    pub bot_id: Option<Uuid>,
    pub surface: String,
    pub enabled: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct ToggleSurfaceResp {
    pub surface: String,
    pub enabled: bool,
    pub locked_by_policy: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GrantLocalPcRootReq {
    pub root_path: String,
    pub mode: LocalPcGrantMode,
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateExtensionPairingReq {
    pub extension_id: String,
    pub browser: String,
    pub public_key_hex: String,
}

fn parse_extra_surface(raw: &str) -> Result<Surface, ApiError> {
    Surface::from_db_str(raw)
        .ok_or_else(|| ApiError::bad_request(format!("unknown surface: {raw}")))
}

pub(crate) fn apply_setting(settings: &mut LocalSurfaceSettings, surface: Surface, enabled: bool) {
    match surface {
        Surface::LocalPc => settings.local_pc_enabled = enabled,
        Surface::ChromeExt => settings.chrome_ext_enabled = enabled,
        Surface::WindowsGuest => settings.windows_guest_enabled = enabled,
        Surface::MacosGuest => settings.macos_guest_enabled = enabled,
        Surface::GuestGpu => settings.guest_gpu_enabled = enabled,
        Surface::CloudStt => settings.cloud_stt_enabled = enabled,
        Surface::UnverifiedMarketplace => {}
    }
}

fn is_surface_locked(lock: &EnterprisePolicyLock, surface: Surface) -> bool {
    may_enable(lock, surface).is_err()
}

pub(crate) async fn toggle_surface(
    State(state): State<ApiState>,
    Extension(gov): Extension<Arc<GovernanceHandles>>,
    headers: HeaderMap,
    Json(req): Json<ToggleSurfaceReq>,
) -> Result<Json<ToggleSurfaceResp>, ApiError> {
    let (principal, scope) = authenticate(&state, &headers).await?;
    let surface = parse_extra_surface(&req.surface)?;
    let lock = *gov.policy_lock.lock().await;
    let locked = is_surface_locked(&lock, surface);

    if req.enabled && locked {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            format!(
                "surface `{}` is locked by EnterprisePolicyLock",
                req.surface
            ),
        ));
    }

    let now = Utc::now();
    let bot_id = req.bot_id.unwrap_or_else(Uuid::nil);
    scope
        .extra_surfaces()
        .upsert_surface_enablement(SurfaceEnablementRecord {
            org_id: scope.org_id(),
            bot_id,
            surface: req.surface.clone(),
            enabled: req.enabled,
            enabled_by: req.enabled.then_some(principal.subject_id),
            enabled_at: req.enabled.then_some(now),
            locked_by_policy: locked,
        })
        .await?;

    {
        let mut settings = gov.surface_settings.lock().await;
        apply_setting(&mut settings, surface, req.enabled);
    }
    if surface == Surface::LocalPc && bot_id.is_nil() {
        // Switching off stops every folder call in flight.
        gov.local_files.sync(lock, req.enabled).await;
    }

    append_audit(
        &*scope,
        &principal,
        if req.enabled {
            "surface.enabled"
        } else {
            "surface.disabled"
        },
        &format!("{}:{bot_id}", req.surface),
    )
    .await?;

    Ok(Json(ToggleSurfaceResp {
        surface: req.surface,
        enabled: req.enabled,
        locked_by_policy: locked,
    }))
}

pub(crate) async fn list_local_pc_roots(
    State(state): State<ApiState>,
    headers: HeaderMap,
    AxumPath(bot_id): AxumPath<Uuid>,
) -> Result<Json<Vec<LocalPcGrantRecord>>, ApiError> {
    let (_principal, scope) = authenticate(&state, &headers).await?;
    if scope.bots().get(bot_id).await?.is_none() {
        return Err(ApiError::not_found("bot not found"));
    }
    let grants = scope.extra_surfaces().list_local_pc_grants(bot_id).await?;
    Ok(Json(grants))
}

pub(crate) async fn grant_local_pc_root(
    State(state): State<ApiState>,
    Extension(gov): Extension<Arc<GovernanceHandles>>,
    headers: HeaderMap,
    AxumPath(bot_id): AxumPath<Uuid>,
    Json(req): Json<GrantLocalPcRootReq>,
) -> Result<(StatusCode, Json<LocalPcGrantRecord>), ApiError> {
    let (principal, scope) = authenticate(&state, &headers).await?;
    if scope.bots().get(bot_id).await?.is_none() {
        return Err(ApiError::not_found("bot not found"));
    }

    let lock = *gov.policy_lock.lock().await;
    if lock.disable_local_pc {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "local_pc is locked by EnterprisePolicyLock",
        ));
    }
    // The stored setting counts, so a restart does not lose it.
    if !crate::local_files::surface_enabled(&*scope, &lock).await? {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "local_pc is disabled by default; enable explicitly first",
        ));
    }

    let grant_id = Uuid::new_v4();
    let mode = match req.mode {
        LocalPcGrantMode::Read => GrantMode::Read,
        LocalPcGrantMode::ReadWrite => GrantMode::ReadWrite,
    };
    let root = RootGrant::new(grant_id, bot_id, &req.root_path, mode)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    if crate::local_files::too_broad(&root.canonical_root) {
        return Err(ApiError::bad_request(
            "Choose a specific folder, not the whole disk or your whole home folder.",
        ));
    }
    let canonical_root = root.canonical_root.to_string_lossy().into_owned();
    if crate::local_files::active_grants(&*scope, bot_id)
        .await?
        .iter()
        .any(|g| g.canonical_root == canonical_root)
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "This folder is already shared with this bot.",
        ));
    }
    let rec = LocalPcGrantRecord {
        id: grant_id,
        org_id: scope.org_id(),
        bot_id,
        root_path: canonical_root.clone(),
        canonical_root: canonical_root.clone(),
        mode: req.mode,
        granted_by: principal.subject_id,
        revoked_at: None,
        created_at: Utc::now(),
    };
    scope
        .extra_surfaces()
        .insert_local_pc_grant(rec.clone())
        .await?;

    // Audit carries HMAC-hashed path only (never raw host path).
    let path_hmac = gov.local_files.audit_digest(&canonical_root);
    append_audit(
        &*scope,
        &principal,
        "local_pc.root.granted",
        &format!("{grant_id}:{path_hmac}"),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(rec)))
}

pub(crate) async fn revoke_local_pc_root(
    State(state): State<ApiState>,
    Extension(gov): Extension<Arc<GovernanceHandles>>,
    headers: HeaderMap,
    AxumPath((bot_id, grant_id)): AxumPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let (principal, scope) = authenticate(&state, &headers).await?;
    if scope.bots().get(bot_id).await?.is_none() {
        return Err(ApiError::not_found("bot not found"));
    }
    // Only this bot's own grants.
    if !scope
        .extra_surfaces()
        .list_local_pc_grants(bot_id)
        .await?
        .iter()
        .any(|g| g.id == grant_id)
    {
        return Err(ApiError::not_found("grant not found or already revoked"));
    }
    // Stops a read or write under way at once, before the record is even written.
    gov.local_files.revoke(grant_id).await;
    if !scope
        .extra_surfaces()
        .revoke_local_pc_grant(grant_id, Utc::now())
        .await?
    {
        return Err(ApiError::not_found("grant not found or already revoked"));
    }
    append_audit(
        &*scope,
        &principal,
        "local_pc.root.revoked",
        &grant_id.to_string(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn list_extension_pairings(
    State(state): State<ApiState>,
    headers: HeaderMap,
    AxumPath(bot_id): AxumPath<Uuid>,
) -> Result<Json<Vec<ExtensionPairingRecord>>, ApiError> {
    let (_principal, scope) = authenticate(&state, &headers).await?;
    if scope.bots().get(bot_id).await?.is_none() {
        return Err(ApiError::not_found("bot not found"));
    }
    let list = scope
        .extra_surfaces()
        .list_extension_pairings(bot_id)
        .await?;
    Ok(Json(list))
}

pub(crate) async fn create_extension_pairing(
    State(state): State<ApiState>,
    Extension(gov): Extension<Arc<GovernanceHandles>>,
    headers: HeaderMap,
    AxumPath(bot_id): AxumPath<Uuid>,
    Json(req): Json<CreateExtensionPairingReq>,
) -> Result<(StatusCode, Json<ExtensionPairingRecord>), ApiError> {
    let (principal, scope) = authenticate(&state, &headers).await?;
    if scope.bots().get(bot_id).await?.is_none() {
        return Err(ApiError::not_found("bot not found"));
    }

    let lock = *gov.policy_lock.lock().await;
    let settings = *gov.surface_settings.lock().await;
    match may_use_surface(&lock, Surface::ChromeExt, settings.chrome_ext_enabled) {
        Err(_) => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "chrome_ext is locked by EnterprisePolicyLock",
            ));
        }
        Ok(false) => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "chrome_ext is disabled by default; enable explicitly first",
            ));
        }
        Ok(true) => {}
    }

    if !is_valid_chrome_extension_id(&req.extension_id) {
        return Err(ApiError::bad_request("invalid Chrome extension_id"));
    }
    let key_bytes = hex::decode(req.public_key_hex.trim())
        .map_err(|_| ApiError::bad_request("invalid public_key_hex"))?;
    if key_bytes.len() != 32 {
        return Err(ApiError::bad_request("pairing public key must be 32 bytes"));
    }

    let id = Uuid::new_v4();
    let rec = ExtensionPairingRecord {
        id,
        org_id: scope.org_id(),
        bot_id,
        extension_id: req.extension_id,
        browser: req.browser,
        pairing_public_key: key_bytes,
        paired_by: principal.subject_id,
        paired_at: Utc::now(),
        last_seen: None,
        revoked_at: None,
    };
    scope
        .extra_surfaces()
        .insert_extension_pairing(rec.clone())
        .await?;
    append_audit(
        &*scope,
        &principal,
        "chrome_ext.paired",
        &format!("{id}:{bot_id}"),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(rec)))
}

pub(crate) async fn revoke_extension_pairing(
    State(state): State<ApiState>,
    headers: HeaderMap,
    AxumPath((bot_id, pairing_id)): AxumPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let (principal, scope) = authenticate(&state, &headers).await?;
    if scope.bots().get(bot_id).await?.is_none() {
        return Err(ApiError::not_found("bot not found"));
    }
    if !scope
        .extra_surfaces()
        .revoke_extension_pairing(pairing_id, Utc::now())
        .await?
    {
        return Err(ApiError::not_found("pairing not found or already revoked"));
    }
    append_audit(
        &*scope,
        &principal,
        "chrome_ext.revoked",
        &pairing_id.to_string(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/v1/surfaces/enable", post(toggle_surface))
        .route(
            "/v1/bots/{id}/local-pc/roots",
            get(list_local_pc_roots).post(grant_local_pc_root),
        )
        .route(
            "/v1/bots/{id}/local-pc/roots/{grant_id}",
            delete(revoke_local_pc_root),
        )
        .route(
            "/v1/bots/{id}/extension/pairings",
            get(list_extension_pairings).post(create_extension_pairing),
        )
        .route(
            "/v1/bots/{id}/extension/pairings/{pairing_id}",
            delete(revoke_extension_pairing),
        )
}
