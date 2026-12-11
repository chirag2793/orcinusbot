use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::SkillError;

pub const MAX_BUNDLE_INSTRUCTIONS_BYTES: usize = 256 * 1024;
pub const MAX_SCRIPT_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EffectiveCapabilityGrants {
    pub granted_tools: Vec<String>,
    pub granted_secrets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillManifest {
    pub name: String,
    pub version_label: String,
    pub description: String,
    /// Advisory UI display metadata ONLY — skills never grant tools or secrets (`R7`).
    #[serde(default)]
    pub declared_permissions: serde_json::Value,
    /// Checks a run using this skill must pass before it finishes (spec 018). Skipped when
    /// empty so bundles published before checks existed keep their digest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<crate::verify::CheckSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillBundle {
    pub manifest: SkillManifest,
    pub instructions: String,
    #[serde(default)]
    pub scripts: BTreeMap<String, Vec<u8>>,
}

#[derive(Deserialize)]
struct RawTomlBundle {
    name: String,
    version_label: String,
    #[serde(default)]
    description: String,
    instructions: String,
    #[serde(default)]
    declared_permissions: serde_json::Value,
    #[serde(default)]
    grant_tools: Option<serde_json::Value>,
    #[serde(default)]
    grant_secrets: Option<serde_json::Value>,
    #[serde(default)]
    scripts: BTreeMap<String, String>,
    #[serde(default)]
    checks: Vec<crate::verify::CheckSpec>,
}

impl SkillBundle {
    #[must_use]
    pub fn new(manifest: SkillManifest, instructions: impl Into<String>) -> Self {
        Self {
            manifest,
            instructions: instructions.into(),
            scripts: BTreeMap::new(),
        }
    }

    pub fn from_toml_str(raw: &str) -> Result<Self, SkillError> {
        if raw.len() > 1024 * 1024 {
            return Err(SkillError::InvalidBundle(
                "bundle exceeds max TOML size".into(),
            ));
        }
        let parsed: RawTomlBundle =
            toml::from_str(raw).map_err(|e| SkillError::InvalidBundle(e.to_string()))?;
        if parsed.grant_tools.is_some() || parsed.grant_secrets.is_some() {
            return Err(SkillError::GrantEscalationForbidden(
                "grant_tools / grant_secrets directives are not permitted".into(),
            ));
        }
        if parsed.name.trim().is_empty() || parsed.version_label.trim().is_empty() {
            return Err(SkillError::InvalidBundle(
                "skill name and version_label are required".into(),
            ));
        }
        let bundle = Self {
            manifest: SkillManifest {
                name: parsed.name,
                version_label: parsed.version_label,
                description: parsed.description,
                declared_permissions: parsed.declared_permissions,
                checks: parsed.checks,
            },
            instructions: parsed.instructions,
            scripts: parsed
                .scripts
                .into_iter()
                .map(|(k, v)| (k, v.into_bytes()))
                .collect(),
        };
        bundle.validate()?;
        Ok(bundle)
    }

    pub fn validate(&self) -> Result<(), SkillError> {
        if self.manifest.name.trim().is_empty() || self.manifest.name.len() > 128 {
            return Err(SkillError::InvalidBundle("invalid skill name".into()));
        }
        if self.instructions.len() > MAX_BUNDLE_INSTRUCTIONS_BYTES {
            return Err(SkillError::InvalidBundle(
                "instructions exceed 256 KiB".into(),
            ));
        }
        crate::verify::validate_checks(&self.manifest.checks)?;
        for (path, bytes) in &self.scripts {
            if path.contains("..") || path.starts_with('/') || bytes.len() > MAX_SCRIPT_BYTES {
                return Err(SkillError::InvalidBundle(format!(
                    "invalid script entry `{path}`"
                )));
            }
        }
        Ok(())
    }

    /// Skills CANNOT grant tools or secrets (`R7` / Gate D); always returns empty grants.
    #[must_use]
    pub fn effective_capability_grants(&self) -> EffectiveCapabilityGrants {
        EffectiveCapabilityGrants::default()
    }
}
