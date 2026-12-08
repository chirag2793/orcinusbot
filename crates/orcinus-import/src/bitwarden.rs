use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::reference_mode::{ImportError, ImportedReferenceItem, run_clean_subprocess};

#[derive(Debug, Deserialize)]
struct BwUri {
    uri: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BwLogin {
    uris: Option<Vec<BwUri>>,
}

#[derive(Debug, Deserialize)]
struct BwItemJson {
    id: String,
    name: Option<String>,
    login: Option<BwLogin>,
}

pub struct BitwardenCli {
    binary: PathBuf,
}

impl BitwardenCli {
    #[must_use]
    pub fn system() -> Self {
        Self {
            binary: PathBuf::from("bw"),
        }
    }

    #[must_use]
    pub fn with_binary(path: impl AsRef<Path>) -> Self {
        Self {
            binary: path.as_ref().to_path_buf(),
        }
    }

    /// Invokes `bw list items` via external subprocess and returns reference-only handles.
    /// Explicitly discards any password fields present in Bitwarden JSON.
    pub fn list_reference_items(&self) -> Result<Vec<ImportedReferenceItem>, ImportError> {
        let stdout = run_clean_subprocess(&self.binary, &["list", "items"])?;
        let parsed: Vec<BwItemJson> =
            serde_json::from_str(&stdout).map_err(|e| ImportError::InvalidJson(e.to_string()))?;
        Ok(parsed
            .into_iter()
            .map(|item| {
                let origin = item
                    .login
                    .and_then(|l| l.uris)
                    .and_then(|mut u| u.pop())
                    .and_then(|u| u.uri)
                    .unwrap_or_default();
                let external_ref = format!("bw://item/{}", item.id);
                ImportedReferenceItem {
                    id: item.id,
                    label: item.name.unwrap_or_default(),
                    external_ref,
                    origin_hint: origin,
                }
            })
            .collect())
    }
}
