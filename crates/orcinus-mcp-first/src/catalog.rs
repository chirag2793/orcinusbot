//! Embedded built-in catalog manifests (`connectors/*.toml`) for Wave 1, Batch 2,
//! First-Party, and Search connectors.

use orcinus_mcp::{ConnectorManifest, McpError};

/// Catalog wave/category for a built-in connector manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatalogCategory {
    Wave1,
    Batch2,
    FirstParty,
    Search,
}

impl CatalogCategory {
    /// Returns the category identifier matching the `connector.category` TOML field.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wave1 => "wave1",
            Self::Batch2 => "batch2",
            Self::FirstParty => "first_party",
            Self::Search => "search",
        }
    }
}

/// Static descriptor for a built-in connector manifest embedded at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogManifestEntry {
    pub id: &'static str,
    pub category: CatalogCategory,
    pub raw_toml: &'static str,
}

impl CatalogManifestEntry {
    /// Parses and validates the embedded TOML manifest into a [`ConnectorManifest`].
    pub fn parse(&self) -> Result<ConnectorManifest, McpError> {
        ConnectorManifest::from_toml_str(self.raw_toml)
    }
}

const BUILTIN_ENTRIES: &[CatalogManifestEntry] = &[
    // Wave 1 (remote MCP & OAuth)
    CatalogManifestEntry {
        id: "github",
        category: CatalogCategory::Wave1,
        raw_toml: include_str!("../../../connectors/github.toml"),
    },
    CatalogManifestEntry {
        id: "slack",
        category: CatalogCategory::Wave1,
        raw_toml: include_str!("../../../connectors/slack.toml"),
    },
    CatalogManifestEntry {
        id: "notion",
        category: CatalogCategory::Wave1,
        raw_toml: include_str!("../../../connectors/notion.toml"),
    },
    CatalogManifestEntry {
        id: "linear",
        category: CatalogCategory::Wave1,
        raw_toml: include_str!("../../../connectors/linear.toml"),
    },
    CatalogManifestEntry {
        id: "gmail",
        category: CatalogCategory::Wave1,
        raw_toml: include_str!("../../../connectors/gmail.toml"),
    },
    CatalogManifestEntry {
        id: "google-calendar",
        category: CatalogCategory::Wave1,
        raw_toml: include_str!("../../../connectors/google-calendar.toml"),
    },
    // Batch 2
    CatalogManifestEntry {
        id: "outlook",
        category: CatalogCategory::Batch2,
        raw_toml: include_str!("../../../connectors/outlook.toml"),
    },
    CatalogManifestEntry {
        id: "calendly",
        category: CatalogCategory::Batch2,
        raw_toml: include_str!("../../../connectors/calendly.toml"),
    },
    CatalogManifestEntry {
        id: "granola",
        category: CatalogCategory::Batch2,
        raw_toml: include_str!("../../../connectors/granola.toml"),
    },
    CatalogManifestEntry {
        id: "figma",
        category: CatalogCategory::Batch2,
        raw_toml: include_str!("../../../connectors/figma.toml"),
    },
    CatalogManifestEntry {
        id: "canva",
        category: CatalogCategory::Batch2,
        raw_toml: include_str!("../../../connectors/canva.toml"),
    },
    // First-party
    CatalogManifestEntry {
        id: "discord",
        category: CatalogCategory::FirstParty,
        raw_toml: include_str!("../../../connectors/discord.toml"),
    },
    CatalogManifestEntry {
        id: "meet",
        category: CatalogCategory::FirstParty,
        raw_toml: include_str!("../../../connectors/meet.toml"),
    },
    CatalogManifestEntry {
        id: "mediagen",
        category: CatalogCategory::FirstParty,
        raw_toml: include_str!("../../../connectors/mediagen.toml"),
    },
    // Search
    CatalogManifestEntry {
        id: "duckduckgo",
        category: CatalogCategory::Search,
        raw_toml: include_str!("../../../connectors/duckduckgo.toml"),
    },
];

/// Returns all built-in manifest catalog entries.
#[must_use]
pub const fn builtin_entries() -> &'static [CatalogManifestEntry] {
    BUILTIN_ENTRIES
}

/// Looks up a built-in catalog entry by `connector.id`.
#[must_use]
pub fn manifest_entry_by_id(id: &str) -> Option<&'static CatalogManifestEntry> {
    BUILTIN_ENTRIES.iter().find(|entry| entry.id == id)
}

/// Parses and returns all built-in [`ConnectorManifest`] definitions.
#[must_use]
pub fn all_builtin_manifests() -> Vec<ConnectorManifest> {
    BUILTIN_ENTRIES
        .iter()
        .map(|entry| {
            entry
                .parse()
                .unwrap_or_else(|e| panic!("built-in manifest `{}` invalid: {e}", entry.id))
        })
        .collect()
}

/// Parses and returns all built-in manifests belonging to `category`.
#[must_use]
pub fn manifests_by_category(category: CatalogCategory) -> Vec<ConnectorManifest> {
    BUILTIN_ENTRIES
        .iter()
        .filter(|entry| entry.category == category)
        .map(|entry| {
            entry
                .parse()
                .unwrap_or_else(|e| panic!("built-in manifest `{}` invalid: {e}", entry.id))
        })
        .collect()
}

/// Parses and returns all Wave 1 manifests (`github`, `slack`, `notion`, `linear`, `gmail`, `google-calendar`).
#[must_use]
pub fn wave1_manifests() -> Vec<ConnectorManifest> {
    manifests_by_category(CatalogCategory::Wave1)
}

/// Parses and returns all Batch 2 manifests (`outlook`, `calendly`, `granola`, `figma`, `canva`).
#[must_use]
pub fn batch2_manifests() -> Vec<ConnectorManifest> {
    manifests_by_category(CatalogCategory::Batch2)
}

/// Parses and returns all First-Party manifests (`discord`, `meet`, `mediagen`).
#[must_use]
pub fn first_party_manifests() -> Vec<ConnectorManifest> {
    manifests_by_category(CatalogCategory::FirstParty)
}

/// Parses and returns the built-in manifest for `id`, if present.
#[must_use]
pub fn manifest_by_id(id: &str) -> Option<ConnectorManifest> {
    manifest_entry_by_id(id).map(|entry| {
        entry
            .parse()
            .unwrap_or_else(|e| panic!("built-in manifest `{}` invalid: {e}", entry.id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_15_builtin_manifests_parse_and_match_categories() {
        let all = all_builtin_manifests();
        assert_eq!(all.len(), 15);
        assert_eq!(wave1_manifests().len(), 6);
        assert_eq!(batch2_manifests().len(), 5);
        assert_eq!(first_party_manifests().len(), 3);
        assert!(manifest_by_id("google-calendar").is_some());
        assert!(manifest_by_id("mediagen").is_some());
        assert!(manifest_by_id("nonexistent").is_none());

        for entry in builtin_entries() {
            let parsed = entry.parse().expect("valid builtin manifest");
            assert_eq!(parsed.connector.id, entry.id);
            assert_eq!(parsed.connector.category, entry.category.as_str());
        }
    }
}
