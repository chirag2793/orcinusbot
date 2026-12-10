use serde::{Deserialize, Serialize};
use thiserror::Error;
use uggla_sandbox::cdp::{AxNode, AxSnapshot, ElementRef};

pub const MAX_UIA_NODES: usize = 4096;
pub const MAX_UIA_DEPTH: usize = 64;
pub const MAX_UIA_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum UiaError {
    #[error("UIA payload exceeds {MAX_UIA_PAYLOAD_BYTES} bytes")]
    PayloadTooLarge,
    #[error("invalid UIA JSON: {0}")]
    InvalidJson(String),
    #[error("UIA tree depth exceeds {MAX_UIA_DEPTH}")]
    DepthExceeded,
    #[error("UIA tree node count exceeds {MAX_UIA_NODES}")]
    NodeLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiaNodeInput {
    pub automation_id: i64,
    pub control_type: String,
    pub name: String,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub bounds: Option<(i32, i32, i32, i32)>,
    #[serde(default)]
    pub children: Vec<UiaNodeInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiaTreePayload {
    pub window_id: String,
    pub snapshot_version: u64,
    pub root: UiaNodeInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Win32InputAction {
    Click { x: i32, y: i32, button: String },
    TypeText { text: String },
    KeyPress { vk_code: u16 },
}

fn flatten_uia(
    window_id: &str,
    snapshot_version: u64,
    node: &UiaNodeInput,
    depth: usize,
    out: &mut Vec<AxNode>,
) -> Result<(), UiaError> {
    if depth > MAX_UIA_DEPTH {
        return Err(UiaError::DepthExceeded);
    }
    if out.len() >= MAX_UIA_NODES {
        return Err(UiaError::NodeLimitExceeded);
    }
    out.push(AxNode {
        element_ref: ElementRef {
            page_id: window_id.to_string(),
            frame_id: "uia-root".to_string(),
            backend_node_id: node.automation_id,
            snapshot_version,
            role: node.control_type.clone(),
            name: node.name.chars().take(160).collect(),
        },
        bounds: node.bounds,
        interactive: node.interactive,
    });
    for child in &node.children {
        flatten_uia(window_id, snapshot_version, child, depth + 1, out)?;
    }
    Ok(())
}

/// Parses untrusted Windows UI Automation tree JSON into a bounded `AxSnapshot` (fuzz target).
pub fn parse_uia_tree_json(raw: &[u8]) -> Result<AxSnapshot, UiaError> {
    if raw.len() > MAX_UIA_PAYLOAD_BYTES {
        return Err(UiaError::PayloadTooLarge);
    }
    let tree: UiaTreePayload =
        serde_json::from_slice(raw).map_err(|e| UiaError::InvalidJson(e.to_string()))?;
    if tree.window_id.trim().is_empty() || tree.window_id.len() > 128 {
        return Err(UiaError::InvalidJson("invalid window_id".into()));
    }
    let mut nodes = Vec::new();
    flatten_uia(
        &tree.window_id,
        tree.snapshot_version,
        &tree.root,
        0,
        &mut nodes,
    )?;
    Ok(AxSnapshot {
        page_id: tree.window_id,
        active_frame_ids: vec!["uia-root".to_string()],
        version: tree.snapshot_version,
        nodes,
    })
}
