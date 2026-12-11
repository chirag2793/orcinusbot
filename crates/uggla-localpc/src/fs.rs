use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};
use uggla_approvals::policy::RuleScope;
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings, Surface, may_use_surface};
use uuid::Uuid;

use crate::consent::{
    ConsentAction, ConsentVerifier, LocalPcOpKind, classify_localpc_risk,
    validate_approval_decision,
};
use crate::revoke::KillSwitch;
use crate::roots::{
    GrantMode, LocalPcError, RootGrant, delete_confined_file, hmac_path, open_confined_read,
    open_confined_write, resolve_confined_path,
};

const WRITE_CHUNK_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfinedDirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalPcAuditEvent {
    pub grant_id: Uuid,
    pub bot_id: Uuid,
    pub op: LocalPcOpKind,
    /// HMAC-SHA256 digest of the target relative path (raw paths are never logged).
    pub path_hmac_hex: String,
    pub outcome: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub enum LocalPcOpRequest {
    ListDir {
        rel_path: String,
    },
    ReadFile {
        rel_path: String,
        max_bytes: usize,
    },
    WriteFile {
        rel_path: String,
        bytes: Vec<u8>,
        requested_scope: Option<RuleScope>,
    },
    DeleteFile {
        rel_path: String,
        requested_scope: Option<RuleScope>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalPcOpResult {
    DirEntries(Vec<ConfinedDirEntry>),
    Bytes(Vec<u8>),
    Written(usize),
    Deleted,
}

pub struct LocalPcEngine {
    audit_hmac_key: [u8; 32],
    policy_lock: RwLock<EnterprisePolicyLock>,
    settings: RwLock<LocalSurfaceSettings>,
    grants: Mutex<HashMap<Uuid, RootGrant>>,
    kill_switches: Mutex<HashMap<Uuid, KillSwitch>>,
    audit_events: Mutex<Vec<LocalPcAuditEvent>>,
    consent: Arc<dyn ConsentVerifier>,
}

impl LocalPcEngine {
    #[must_use]
    pub fn new(
        audit_hmac_key: [u8; 32],
        policy_lock: EnterprisePolicyLock,
        settings: LocalSurfaceSettings,
        consent: Arc<dyn ConsentVerifier>,
    ) -> Self {
        Self {
            audit_hmac_key,
            policy_lock: RwLock::new(policy_lock),
            settings: RwLock::new(settings),
            grants: Mutex::new(HashMap::new()),
            kill_switches: Mutex::new(HashMap::new()),
            audit_events: Mutex::new(Vec::new()),
            consent,
        }
    }

    pub async fn set_policy_lock(&self, lock: EnterprisePolicyLock) {
        *self.policy_lock.write().await = lock;
        if lock.disable_local_pc {
            self.revoke_all().await;
        }
    }

    pub async fn set_local_enabled(&self, enabled: bool) -> Result<(), LocalPcError> {
        if enabled {
            let lock = *self.policy_lock.read().await;
            if may_use_surface(&lock, Surface::LocalPc, true).is_err() {
                return Err(LocalPcError::PolicyLocked);
            }
        } else {
            self.revoke_all().await;
        }
        self.settings.write().await.local_pc_enabled = enabled;
        Ok(())
    }

    async fn check_surface_active(&self) -> Result<(), LocalPcError> {
        let lock = *self.policy_lock.read().await;
        let settings = *self.settings.read().await;
        match may_use_surface(&lock, Surface::LocalPc, settings.local_pc_enabled) {
            Err(_) => Err(LocalPcError::PolicyLocked),
            Ok(false) => Err(LocalPcError::NotEnabled),
            Ok(true) => Ok(()),
        }
    }

    pub async fn grant_root(&self, grant: RootGrant) -> Result<KillSwitch, LocalPcError> {
        self.check_surface_active().await?;
        let ks = KillSwitch::new();
        let id = grant.id;
        self.grants.lock().await.insert(id, grant);
        self.kill_switches.lock().await.insert(id, ks.clone());
        Ok(ks)
    }

    /// Registers `grant` unless it is already known. Unlike [`Self::grant_root`], a known grant
    /// keeps its kill switch, so an operation in flight still sees a later revoke.
    pub async fn ensure_grant(&self, grant: RootGrant) -> Result<(), LocalPcError> {
        self.check_surface_active().await?;
        let id = grant.id;
        let mut grants = self.grants.lock().await;
        if grants.contains_key(&id) {
            return Ok(());
        }
        let mut switches = self.kill_switches.lock().await;
        if switches.get(&id).is_some_and(KillSwitch::is_revoked) {
            return Err(LocalPcError::Revoked);
        }
        grants.insert(id, grant);
        switches.entry(id).or_default();
        Ok(())
    }

    /// Whether the surface is on in this engine; mirrors the stored setting and the policy lock.
    pub async fn sync(&self, lock: EnterprisePolicyLock, enabled: bool) {
        self.set_policy_lock(lock).await;
        let enabled = enabled && !lock.disable_local_pc;
        let on = self.settings.read().await.local_pc_enabled;
        if on == enabled {
            return;
        }
        if enabled {
            // Switching back on: the switches tripped by switching off belong to calls that have
            // ended. Grants revoked one by one stay refused by the stored record.
            self.kill_switches.lock().await.clear();
        }
        // Cannot fail: the lock was checked above.
        let _ = self.set_local_enabled(enabled).await;
    }

    pub async fn revoke_grant(&self, grant_id: Uuid) -> bool {
        let removed = self.grants.lock().await.remove(&grant_id).is_some();
        // Kept even for a grant not registered yet, so a call that read it as active a moment
        // ago cannot register it after the revoke.
        self.kill_switches
            .lock()
            .await
            .entry(grant_id)
            .or_default()
            .revoke();
        removed
    }

    pub async fn revoke_all(&self) {
        self.grants.lock().await.clear();
        let switches = self.kill_switches.lock().await;
        for ks in switches.values() {
            ks.revoke();
        }
    }

    pub async fn audit_log(&self) -> Vec<LocalPcAuditEvent> {
        self.audit_events.lock().await.clone()
    }

    async fn record_audit(
        &self,
        grant_id: Uuid,
        bot_id: Uuid,
        op: LocalPcOpKind,
        rel: &str,
        outcome: &str,
    ) {
        let digest = hmac_path(&self.audit_hmac_key, rel);
        self.audit_events.lock().await.push(LocalPcAuditEvent {
            grant_id,
            bot_id,
            op,
            path_hmac_hex: hex::encode(digest),
            outcome: outcome.to_string(),
            recorded_at: Utc::now(),
        });
    }

    pub async fn execute(
        &self,
        grant_id: Uuid,
        req: LocalPcOpRequest,
    ) -> Result<LocalPcOpResult, LocalPcError> {
        self.check_surface_active().await?;

        let grant = self
            .grants
            .lock()
            .await
            .get(&grant_id)
            .cloned()
            .ok_or(LocalPcError::GrantNotFound(grant_id))?;
        let ks = self
            .kill_switches
            .lock()
            .await
            .get(&grant_id)
            .cloned()
            .unwrap_or_default();
        if ks.is_revoked() {
            return Err(LocalPcError::Revoked);
        }

        let (op_kind, rel_path, requested_scope) = match &req {
            LocalPcOpRequest::ListDir { rel_path } => {
                (LocalPcOpKind::ListDir, rel_path.as_str(), None)
            }
            LocalPcOpRequest::ReadFile { rel_path, .. } => {
                (LocalPcOpKind::ReadFile, rel_path.as_str(), None)
            }
            LocalPcOpRequest::WriteFile {
                rel_path,
                requested_scope,
                ..
            } => {
                if grant.mode != GrantMode::ReadWrite {
                    return Err(LocalPcError::ReadOnlyGrant);
                }
                let exists = resolve_confined_path(&grant.canonical_root, rel_path, false)
                    .map(|p| fs::symlink_metadata(p).is_ok())
                    .unwrap_or(false);
                let kind = if exists {
                    LocalPcOpKind::OverwriteFile
                } else {
                    LocalPcOpKind::CreateFile
                };
                (kind, rel_path.as_str(), *requested_scope)
            }
            LocalPcOpRequest::DeleteFile {
                rel_path,
                requested_scope,
            } => {
                if grant.mode != GrantMode::ReadWrite {
                    return Err(LocalPcError::ReadOnlyGrant);
                }
                (
                    LocalPcOpKind::DeleteFile,
                    rel_path.as_str(),
                    *requested_scope,
                )
            }
        };

        let path_hmac_hex = hex::encode(hmac_path(&self.audit_hmac_key, rel_path));
        let action = ConsentAction {
            bot_id: grant.bot_id,
            grant_id: grant.id,
            op: op_kind,
            path_hmac_hex,
            risk_class: classify_localpc_risk(op_kind),
        };
        let decision = self
            .consent
            .request_approval(&action)
            .await
            .map_err(LocalPcError::ApprovalDenied)?;
        if let Err(err) = validate_approval_decision(op_kind, decision, requested_scope) {
            self.record_audit(grant.id, grant.bot_id, op_kind, rel_path, "denied")
                .await;
            return Err(LocalPcError::ApprovalDenied(err.to_string()));
        }

        // Re-check surface lock + kill switch right before touching host filesystem.
        self.check_surface_active().await?;
        if ks.is_revoked() {
            return Err(LocalPcError::Revoked);
        }

        let res = match req {
            LocalPcOpRequest::ListDir { ref rel_path } => {
                let target = resolve_confined_path(&grant.canonical_root, rel_path, true)?;
                let mut entries = Vec::new();
                let rd = fs::read_dir(&target).map_err(|e| LocalPcError::Io(e.to_string()))?;
                for item in rd {
                    if ks.is_revoked() {
                        return Err(LocalPcError::Revoked);
                    }
                    let item = item.map_err(|e| LocalPcError::Io(e.to_string()))?;
                    let meta = fs::symlink_metadata(item.path())
                        .map_err(|e| LocalPcError::Io(e.to_string()))?;
                    // Never surface symlink entries as traversable directories.
                    if meta.file_type().is_symlink() {
                        continue;
                    }
                    entries.push(ConfinedDirEntry {
                        name: item.file_name().to_string_lossy().into_owned(),
                        is_dir: meta.is_dir(),
                        size_bytes: meta.len(),
                    });
                }
                entries.sort_by(|a, b| a.name.cmp(&b.name));
                Ok(LocalPcOpResult::DirEntries(entries))
            }
            LocalPcOpRequest::ReadFile {
                ref rel_path,
                max_bytes,
            } => {
                let mut file = open_confined_read(&grant.canonical_root, rel_path)?;
                let mut buf = Vec::new();
                let mut limited = (&mut file).take(max_bytes as u64);
                limited
                    .read_to_end(&mut buf)
                    .map_err(|e| LocalPcError::Io(e.to_string()))?;
                if ks.is_revoked() {
                    return Err(LocalPcError::Revoked);
                }
                Ok(LocalPcOpResult::Bytes(buf))
            }
            LocalPcOpRequest::WriteFile {
                ref rel_path,
                ref bytes,
                ..
            } => {
                let (mut file, target) = open_confined_write(&grant.canonical_root, rel_path)?;
                let mut written = 0usize;
                for chunk in bytes.chunks(WRITE_CHUNK_BYTES) {
                    if ks.is_revoked() {
                        drop(file);
                        let _ = fs::remove_file(&target);
                        return Err(LocalPcError::Revoked);
                    }
                    file.write_all(chunk)
                        .map_err(|e| LocalPcError::Io(e.to_string()))?;
                    written += chunk.len();
                    tokio::task::yield_now().await;
                }
                file.flush().map_err(|e| LocalPcError::Io(e.to_string()))?;
                Ok(LocalPcOpResult::Written(written))
            }
            LocalPcOpRequest::DeleteFile { ref rel_path, .. } => {
                delete_confined_file(&grant.canonical_root, rel_path)?;
                Ok(LocalPcOpResult::Deleted)
            }
        };

        let outcome = if res.is_ok() { "ok" } else { "error" };
        self.record_audit(grant.id, grant.bot_id, op_kind, rel_path, outcome)
            .await;
        res
    }
}
