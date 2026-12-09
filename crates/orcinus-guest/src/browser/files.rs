use std::path::Path;

use orcinus_sandbox::protocol::ProtocolErrorCode;

pub const MAX_BOT_FILE_BYTES: usize = 10 * 1024 * 1024;

pub fn sanitize_file_name(raw: &str) -> Result<String, (ProtocolErrorCode, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains("..")
        || trimmed.chars().any(char::is_control)
    {
        return Err((
            ProtocolErrorCode::PathEscape,
            format!("unsafe file name `{raw}`"),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_file_size(bytes: &[u8]) -> Result<(), (ProtocolErrorCode, String)> {
    if bytes.len() > MAX_BOT_FILE_BYTES {
        return Err((
            ProtocolErrorCode::TooLarge,
            format!("file exceeds {MAX_BOT_FILE_BYTES} byte limit"),
        ));
    }
    Ok(())
}

pub fn ensure_confined_workspace(
    workspace_root: &Path,
    file_name: &str,
) -> Result<std::path::PathBuf, (ProtocolErrorCode, String)> {
    let safe = sanitize_file_name(file_name)?;
    Ok(workspace_root.join(safe))
}
