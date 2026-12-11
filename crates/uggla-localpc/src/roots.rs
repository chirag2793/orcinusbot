use std::fs::{self, File, OpenOptions};
use std::path::{Component, Path, PathBuf};

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

#[cfg(windows)]
use std::os::windows::fs::MetadataExt as WinMetadataExt;

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantMode {
    Read,
    ReadWrite,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LocalPcError {
    #[error("local-PC surface is locked by enterprise policy")]
    PolicyLocked,
    #[error("local-PC surface is not enabled")]
    NotEnabled,
    #[error("local-PC access has been revoked")]
    Revoked,
    #[error("root grant {0} not found or revoked")]
    GrantNotFound(Uuid),
    #[error("write/delete denied on read-only root grant")]
    ReadOnlyGrant,
    #[error("approval required or denied: {0}")]
    ApprovalDenied(String),
    #[error("path escape rejected: {0}")]
    PathEscape(String),
    #[error("symlink escape rejected: {0}")]
    SymlinkEscape(String),
    #[error("junction/reparse-point escape rejected: {0}")]
    JunctionEscape(String),
    #[error("TOCTOU race detected during confined operation")]
    ToctouDetected,
    #[error("invalid root directory: {0}")]
    InvalidRoot(String),
    #[error("I/O error: {0}")]
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootGrant {
    pub id: Uuid,
    pub bot_id: Uuid,
    pub canonical_root: PathBuf,
    pub mode: GrantMode,
}

impl RootGrant {
    /// Registers an existing directory as a confined root, verifying no symlink/junction components.
    pub fn new(
        id: Uuid,
        bot_id: Uuid,
        root: impl AsRef<Path>,
        mode: GrantMode,
    ) -> Result<Self, LocalPcError> {
        let raw = root.as_ref();
        if raw.as_os_str().is_empty() {
            return Err(LocalPcError::InvalidRoot("empty root path".into()));
        }
        let meta = fs::symlink_metadata(raw)
            .map_err(|e| LocalPcError::InvalidRoot(format!("stat {}: {e}", raw.display())))?;
        if meta.file_type().is_symlink() {
            return Err(LocalPcError::SymlinkEscape(
                "root path itself must not be a symlink".into(),
            ));
        }
        #[cfg(windows)]
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(LocalPcError::JunctionEscape(
                "root path itself must not be a reparse point".into(),
            ));
        }
        if !meta.is_dir() {
            return Err(LocalPcError::InvalidRoot("root must be a directory".into()));
        }
        let canonical = fs::canonicalize(raw)
            .map_err(|e| LocalPcError::InvalidRoot(format!("canonicalize: {e}")))?;
        Ok(Self {
            id,
            bot_id,
            canonical_root: canonical,
            mode,
        })
    }
}

/// Computes HMAC-SHA256 of a path using `audit_key`, keeping raw host paths out of audit logs.
#[must_use]
pub fn hmac_path(audit_key: &[u8; 32], path_or_rel: &str) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(audit_key).expect("HMAC accepts any key size");
    mac.update(path_or_rel.as_bytes());
    mac.finalize().into_bytes().into()
}

fn check_no_reparse_or_symlink(path: &Path) -> Result<Option<fs::Metadata>, LocalPcError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(LocalPcError::SymlinkEscape(
                    "symlink component rejected".into(),
                ));
            }
            #[cfg(windows)]
            if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                return Err(LocalPcError::JunctionEscape(
                    "reparse point / junction rejected".into(),
                ));
            }
            Ok(Some(meta))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(LocalPcError::Io(e.to_string())),
    }
}

/// Validates a single relative path segment against traversal, ADS, Unicode homoglyph,
/// and OS reserved names.
fn validate_segment(raw_seg: &str) -> Result<String, LocalPcError> {
    if raw_seg.is_empty() || raw_seg == "." || raw_seg == ".." {
        return Err(LocalPcError::PathEscape("traversal segment".into()));
    }
    if raw_seg.contains('\0') || raw_seg.chars().any(char::is_control) {
        return Err(LocalPcError::PathEscape("control character in path".into()));
    }
    // Reject backslashes, colons (Windows drive letters & NTFS ADS), and homoglyph slashes.
    if raw_seg.contains('/')
        || raw_seg.contains('\\')
        || raw_seg.contains(':')
        || raw_seg.contains('\u{2215}') // DIVISION SLASH
        || raw_seg.contains('\u{2044}') // FRACTION SLASH
        || raw_seg.contains('\u{FF0F}') // FULLWIDTH SOLIDUS
        || raw_seg.contains('\u{FF3C}')
    // FULLWIDTH REVERSE SOLIDUS
    {
        return Err(LocalPcError::PathEscape(
            "forbidden separator or drive/stream token".into(),
        ));
    }

    // Check Unicode normalization (NFC and NFD) for hidden dots/separators/control characters.
    let nfc: String = raw_seg.nfc().collect();
    let nfd: String = raw_seg.nfd().collect();
    for norm in [&nfc, &nfd] {
        if norm == "."
            || norm == ".."
            || norm.contains('/')
            || norm.contains('\\')
            || norm.contains('\0')
            || norm.contains(':')
        {
            return Err(LocalPcError::PathEscape(
                "Unicode-normalized traversal/separator rejected".into(),
            ));
        }
    }

    // Reject Windows trailing dots/spaces which silently alias shorter names.
    if raw_seg.ends_with('.') || raw_seg.ends_with(' ') {
        return Err(LocalPcError::PathEscape(
            "trailing dot or space rejected".into(),
        ));
    }

    // Reject Windows reserved device names (CON, PRN, AUX, NUL, COM1-9, LPT1-9).
    let upper_stem = raw_seg.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(
        upper_stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        return Err(LocalPcError::PathEscape(
            "reserved device name rejected".into(),
        ));
    }

    Ok(raw_seg.to_string())
}

/// Validates and resolves `rel_path` strictly inside `canonical_root`, rejecting
/// symlinks, junctions, `..`, UNC/drive prefixes, Unicode/case escapes, and TOCTOU swaps.
pub fn resolve_confined_path(
    canonical_root: &Path,
    rel_path: &str,
    allow_empty_root: bool,
) -> Result<PathBuf, LocalPcError> {
    if rel_path.contains('\0') || rel_path.chars().any(char::is_control) {
        return Err(LocalPcError::PathEscape("control or NUL byte".into()));
    }
    if rel_path.starts_with('/')
        || rel_path.starts_with('\\')
        || rel_path.starts_with("~")
        || rel_path.contains('\\')
        || rel_path.contains(':')
    {
        return Err(LocalPcError::PathEscape(
            "absolute, backslash, UNC, tilde, or drive path rejected".into(),
        ));
    }

    // Verify canonical_root itself hasn't been swapped for a symlink/junction.
    let root_meta = check_no_reparse_or_symlink(canonical_root)?
        .ok_or_else(|| LocalPcError::InvalidRoot("canonical root disappeared".into()))?;
    if !root_meta.is_dir() {
        return Err(LocalPcError::InvalidRoot(
            "canonical root is no longer a directory".into(),
        ));
    }
    let live_root = fs::canonicalize(canonical_root)
        .map_err(|e| LocalPcError::InvalidRoot(format!("re-canonicalize root: {e}")))?;
    if live_root != canonical_root {
        return Err(LocalPcError::ToctouDetected);
    }

    let trimmed = rel_path.trim_matches('/');
    if trimmed.is_empty() {
        if allow_empty_root && rel_path.is_empty() {
            return Ok(canonical_root.to_path_buf());
        }
        return Err(LocalPcError::PathEscape("empty relative path".into()));
    }

    // Split on '/' directly BEFORE Path::components so double slashes or weird segments
    // are explicitly inspected.
    let mut current = canonical_root.to_path_buf();
    let segments: Vec<&str> = rel_path.split('/').collect();
    for (idx, raw_seg) in segments.iter().enumerate() {
        let seg = validate_segment(raw_seg)?;
        let candidate = current.join(&seg);

        // Verify Path::components didn't parse anything unexpected.
        let mut comps = Path::new(&seg).components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(_)), None) => {}
            _ => return Err(LocalPcError::PathEscape("non-normal component".into())),
        }

        let is_last = idx + 1 == segments.len();
        if let Some(meta) = check_no_reparse_or_symlink(&candidate)? {
            // Also check canonicalization stays strictly within canonical_root.
            let canon =
                fs::canonicalize(&candidate).map_err(|e| LocalPcError::Io(e.to_string()))?;
            if !canon.starts_with(canonical_root) {
                return Err(LocalPcError::SymlinkEscape(
                    "resolved path escaped granted root".into(),
                ));
            }
            if !is_last && !meta.is_dir() {
                return Err(LocalPcError::PathEscape(
                    "intermediate component is not a directory".into(),
                ));
            }
        }
        current = candidate;
    }

    if !current.starts_with(canonical_root) {
        return Err(LocalPcError::PathEscape(
            "resolved path outside granted root".into(),
        ));
    }
    Ok(current)
}

/// Opens an existing confined file for reading using `O_NOFOLLOW` on Unix and verifying
/// post-open file identity (`dev`/`ino`) matches pre-open `symlink_metadata`.
pub(crate) fn open_confined_read(
    canonical_root: &Path,
    rel_path: &str,
) -> Result<File, LocalPcError> {
    let target = resolve_confined_path(canonical_root, rel_path, false)?;
    let pre_meta = check_no_reparse_or_symlink(&target)?
        .ok_or_else(|| LocalPcError::Io("target file does not exist".into()))?;
    if !pre_meta.is_file() {
        return Err(LocalPcError::PathEscape(
            "target is not a regular file".into(),
        ));
    }

    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    opts.custom_flags(libc::O_NOFOLLOW);

    let file = opts.open(&target).map_err(|e| {
        if is_symlink_refusal(&e) {
            LocalPcError::SymlinkEscape("O_NOFOLLOW rejected symlink".into())
        } else {
            LocalPcError::Io(e.to_string())
        }
    })?;

    verify_opened_file_identity(canonical_root, &target, &pre_meta, &file)?;
    Ok(file)
}

/// Opens a confined file for write/create (`O_NOFOLLOW` on Unix), creating missing
/// confined parent directories safely without following symlinks.
pub(crate) fn open_confined_write(
    canonical_root: &Path,
    rel_path: &str,
) -> Result<(File, PathBuf), LocalPcError> {
    let target = resolve_confined_path(canonical_root, rel_path, false)?;

    // Safely ensure intermediate directories exist without following symlinks.
    if let Some(parent) = target.parent() {
        let rel_parent = parent
            .strip_prefix(canonical_root)
            .map_err(|_| LocalPcError::PathEscape("parent outside root".into()))?;
        let mut walk = canonical_root.to_path_buf();
        for comp in rel_parent.components() {
            walk.push(comp);
            match check_no_reparse_or_symlink(&walk)? {
                Some(m) if m.is_dir() => {}
                Some(_) => {
                    return Err(LocalPcError::PathEscape(
                        "non-directory intermediate component".into(),
                    ));
                }
                None => {
                    fs::create_dir(&walk).map_err(|e| LocalPcError::Io(e.to_string()))?;
                    let _ = check_no_reparse_or_symlink(&walk)?;
                }
            }
        }
    }

    let pre_meta = check_no_reparse_or_symlink(&target)?;
    if let Some(ref m) = pre_meta
        && !m.is_file()
    {
        return Err(LocalPcError::PathEscape(
            "cannot overwrite non-regular file".into(),
        ));
    }

    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    opts.custom_flags(libc::O_NOFOLLOW);

    let file = opts.open(&target).map_err(|e| {
        if is_symlink_refusal(&e) {
            LocalPcError::SymlinkEscape("O_NOFOLLOW rejected symlink".into())
        } else {
            LocalPcError::Io(e.to_string())
        }
    })?;

    if let Some(ref pre) = pre_meta {
        verify_opened_file_identity(canonical_root, &target, pre, &file)?;
    } else {
        // Re-verify parent and opened file stayed inside canonical_root.
        let post_canon = fs::canonicalize(&target).map_err(|e| LocalPcError::Io(e.to_string()))?;
        if !post_canon.starts_with(canonical_root) {
            return Err(LocalPcError::ToctouDetected);
        }
    }
    Ok((file, target))
}

/// Deletes an existing regular file strictly inside `canonical_root` after re-checking
/// all path components and canonical parent confinement.
pub(crate) fn delete_confined_file(
    canonical_root: &Path,
    rel_path: &str,
) -> Result<(), LocalPcError> {
    let target = resolve_confined_path(canonical_root, rel_path, false)?;
    let pre_meta = check_no_reparse_or_symlink(&target)?
        .ok_or_else(|| LocalPcError::Io("target file does not exist".into()))?;
    if !pre_meta.is_file() {
        return Err(LocalPcError::PathEscape(
            "only regular files may be deleted".into(),
        ));
    }
    // Re-check canonical path right before unlink.
    let canon = fs::canonicalize(&target).map_err(|e| LocalPcError::Io(e.to_string()))?;
    if !canon.starts_with(canonical_root) {
        return Err(LocalPcError::ToctouDetected);
    }
    fs::remove_file(&target).map_err(|e| LocalPcError::Io(e.to_string()))
}

fn verify_opened_file_identity(
    canonical_root: &Path,
    target: &Path,
    pre_meta: &fs::Metadata,
    file: &File,
) -> Result<(), LocalPcError> {
    let post_meta = file
        .metadata()
        .map_err(|e| LocalPcError::Io(e.to_string()))?;
    if !post_meta.is_file() {
        return Err(LocalPcError::ToctouDetected);
    }
    #[cfg(unix)]
    if pre_meta.dev() != post_meta.dev() || pre_meta.ino() != post_meta.ino() {
        return Err(LocalPcError::ToctouDetected);
    }
    #[cfg(not(unix))]
    let _ = pre_meta;

    let live_canon = fs::canonicalize(target).map_err(|e| LocalPcError::Io(e.to_string()))?;
    if !live_canon.starts_with(canonical_root) {
        return Err(LocalPcError::ToctouDetected);
    }
    Ok(())
}

/// `open` refused because the last component is a symlink and `O_NOFOLLOW` was set. Only Unix has
/// that flag, so elsewhere nothing is refused this way.
fn is_symlink_refusal(e: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        e.raw_os_error() == Some(libc::ELOOP)
    }
    #[cfg(not(unix))]
    {
        let _ = e;
        false
    }
}
