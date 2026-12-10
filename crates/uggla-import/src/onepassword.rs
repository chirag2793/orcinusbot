use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::reference_mode::{ImportError, ImportedReferenceItem, run_clean_subprocess};

#[derive(Debug, Deserialize)]
struct OpVault {
    id: String,
}

#[derive(Debug, Deserialize)]
struct OpUrl {
    href: String,
}

#[derive(Debug, Deserialize)]
struct OpItemJson {
    id: String,
    title: Option<String>,
    vault: Option<OpVault>,
    urls: Option<Vec<OpUrl>>,
}

pub struct OnePasswordCli {
    binary: PathBuf,
}

impl OnePasswordCli {
    #[must_use]
    pub fn system() -> Self {
        Self {
            binary: PathBuf::from("op"),
        }
    }

    #[must_use]
    pub fn with_binary(path: impl AsRef<Path>) -> Self {
        Self {
            binary: path.as_ref().to_path_buf(),
        }
    }

    /// Invokes `op item list --format=json` and emits reference-only `op://` handles.
    pub fn list_reference_items(&self) -> Result<Vec<ImportedReferenceItem>, ImportError> {
        let stdout = run_clean_subprocess(&self.binary, &["item", "list", "--format=json"])?;
        let parsed: Vec<OpItemJson> =
            serde_json::from_str(&stdout).map_err(|e| ImportError::InvalidJson(e.to_string()))?;
        Ok(parsed
            .into_iter()
            .map(|item| {
                let vault = item
                    .vault
                    .map(|v| v.id)
                    .unwrap_or_else(|| "Private".to_string());
                let origin = item
                    .urls
                    .and_then(|mut u| u.pop())
                    .map(|u| u.href)
                    .unwrap_or_default();
                let external_ref = format!("op://{vault}/{}/credential", item.id);
                ImportedReferenceItem {
                    id: item.id,
                    label: item.title.unwrap_or_default(),
                    external_ref,
                    origin_hint: origin,
                }
            })
            .collect())
    }
}
