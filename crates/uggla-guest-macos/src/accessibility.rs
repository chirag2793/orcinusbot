use serde::{Deserialize, Serialize};
use thiserror::Error;
use uggla_sandbox::cdp::{AxNode, AxSnapshot, ElementRef};

pub const AX_MAX_NODES: usize = 4096;
pub const AX_MAX_DEPTH: usize = 64;
pub const AX_MAX_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AccessibilityError {
    #[error("Accessibility payload exceeds {AX_MAX_PAYLOAD_BYTES} bytes")]
    PayloadTooLarge,
    #[error("invalid Accessibility JSON: {0}")]
    InvalidJson(String),
    #[error("Accessibility tree depth exceeds {AX_MAX_DEPTH}")]
    DepthExceeded,
    #[error("Accessibility node count exceeds {AX_MAX_NODES}")]
    NodeLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxElementInput {
    pub element_id: i64,
    pub ax_role: String,
    pub ax_title: String,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub frame: Option<(i32, i32, i32, i32)>,
    #[serde(default)]
    pub children: Vec<AxElementInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxTreePayload {
    pub app_bundle_id: String,
    pub snapshot_version: u64,
    pub root: AxElementInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CgEventAction {
    MouseClick { x: i32, y: i32, button: String },
    KeyStroke { key_code: u16, text: Option<String> },
}

fn flatten_ax(
    bundle_id: &str,
    snapshot_version: u64,
    node: &AxElementInput,
    depth: usize,
    out: &mut Vec<AxNode>,
) -> Result<(), AccessibilityError> {
    if depth > AX_MAX_DEPTH {
        return Err(AccessibilityError::DepthExceeded);
    }
    if out.len() >= AX_MAX_NODES {
        return Err(AccessibilityError::NodeLimitExceeded);
    }
    out.push(AxNode {
        element_ref: ElementRef {
            page_id: bundle_id.to_string(),
            frame_id: "ax-root".to_string(),
            backend_node_id: node.element_id,
            snapshot_version,
            role: node.ax_role.clone(),
            name: node.ax_title.chars().take(160).collect(),
        },
        bounds: node.frame,
        interactive: node.interactive,
    });
    for child in &node.children {
        flatten_ax(bundle_id, snapshot_version, child, depth + 1, out)?;
    }
    Ok(())
}

/// Parses untrusted macOS Accessibility tree JSON into a bounded `AxSnapshot` (fuzz target).
pub fn parse_accessibility_tree_json(raw: &[u8]) -> Result<AxSnapshot, AccessibilityError> {
    if raw.len() > AX_MAX_PAYLOAD_BYTES {
        return Err(AccessibilityError::PayloadTooLarge);
    }
    let tree: AxTreePayload =
        serde_json::from_slice(raw).map_err(|e| AccessibilityError::InvalidJson(e.to_string()))?;
    if tree.app_bundle_id.trim().is_empty() || tree.app_bundle_id.len() > 128 {
        return Err(AccessibilityError::InvalidJson(
            "invalid app_bundle_id".into(),
        ));
    }
    let mut nodes = Vec::new();
    flatten_ax(
        &tree.app_bundle_id,
        tree.snapshot_version,
        &tree.root,
        0,
        &mut nodes,
    )?;
    Ok(AxSnapshot {
        page_id: tree.app_bundle_id,
        active_frame_ids: vec!["ax-root".to_string()],
        version: tree.snapshot_version,
        nodes,
    })
}
