use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use chrono::Utc;
use orcinus_core::OrgId;
use orcinus_store::{ImportMode, ImportSessionRecord, ImportSource, OrgScope, StoreError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("CLI invocation failed: {0}")]
    CliFailed(String),
    #[error("malformed CLI JSON output: {0}")]
    InvalidJson(String),
    #[error("bitwarden CLI handler not provided")]
    MissingBitwardenCli,
    #[error("copy mode requires explicit user confirmation")]
    CopyConfirmationRequired,
    #[error("store error: {0}")]
    Store(#[from] StoreError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedReferenceItem {
    pub id: String,
    pub label: String,
    pub external_ref: String,
    pub origin_hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportRequest {
    pub source: ImportSource,
    pub mode: ImportMode,
    pub copy_confirmed: bool,
}

impl ImportRequest {
    #[must_use]
    pub const fn default_reference(source: ImportSource) -> Self {
        Self {
            source,
            mode: ImportMode::Reference,
            copy_confirmed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub session_id: Uuid,
    pub org_id: OrgId,
    pub source: ImportSource,
    pub mode: ImportMode,
    pub item_count: usize,
    pub refs: Vec<String>,
}

/// Scrubs bearer/session/secret tokens from stderr error messages before surfacing or logging.
#[must_use]
pub fn scrub_cli_stderr(stderr: &str) -> String {
    let mut cleaned = String::with_capacity(stderr.len());
    for word in stderr.split_whitespace() {
        if !cleaned.is_empty() {
            cleaned.push(' ');
        }
        let lower = word.to_ascii_lowercase();
        let looks_secret = lower.starts_with("canary-")
            || lower.starts_with("op://")
            || lower.starts_with("sk-")
            || lower.starts_with("ops_")
            || word.len() >= 28
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if looks_secret {
            cleaned.push_str("[REDACTED]");
        } else {
            cleaned.push_str(word);
        }
    }
    cleaned
}

/// Runs an external CLI subprocess with `env_clear()`, preserving only safe `PATH`/`HOME`/`LANG`.
pub fn run_clean_subprocess<S: AsRef<OsStr>>(
    bin: &Path,
    args: &[S],
) -> Result<String, ImportError> {
    let mut cmd = Command::new(bin);
    cmd.env_clear();
    for allow in [
        "PATH",
        "HOME",
        "USERPROFILE",
        "SYSTEMROOT",
        "LANG",
        "LC_ALL",
    ] {
        if let Ok(val) = std::env::var(allow) {
            cmd.env(allow, val);
        }
    }
    cmd.args(args);

    let output = cmd
        .output()
        .map_err(|e| ImportError::CliFailed(format!("spawn {}: {e}", bin.display())))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ImportError::CliFailed(scrub_cli_stderr(&stderr)));
    }
    String::from_utf8(output.stdout)
        .map_err(|e| ImportError::InvalidJson(format!("non-UTF8 stdout: {e}")))
}

pub async fn execute_import(
    scope: &dyn OrgScope,
    op_cli: &crate::onepassword::OnePasswordCli,
    bw_cli: Option<&crate::bitwarden::BitwardenCli>,
    req: ImportRequest,
) -> Result<ImportSummary, ImportError> {
    if matches!(req.mode, ImportMode::Copy) && !req.copy_confirmed {
        return Err(ImportError::CopyConfirmationRequired);
    }

    let items = match req.source {
        ImportSource::OnePassword => op_cli.list_reference_items()?,
        ImportSource::Bitwarden => bw_cli
            .ok_or(ImportError::MissingBitwardenCli)?
            .list_reference_items()?,
    };

    let session_id = Uuid::new_v4();
    scope
        .desktop()
        .record_import_session(ImportSessionRecord {
            id: session_id,
            org_id: scope.org_id(),
            source: req.source,
            mode: req.mode,
            item_count: items.len() as i32,
            created_at: Utc::now(),
        })
        .await?;

    Ok(ImportSummary {
        session_id,
        org_id: scope.org_id(),
        source: req.source,
        mode: req.mode,
        item_count: items.len(),
        refs: items.into_iter().map(|i| i.external_ref).collect(),
    })
}
