use serde::{Deserialize, Serialize};

use crate::recorder::SanitizedTeachStep;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotNode {
    pub role: String,
    pub name: String,
    pub ax_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSnapshot {
    pub url: String,
    pub nodes: Vec<SnapshotNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayOutcome {
    Completed { executed_steps: usize },
    NeedsConfirmation { step_index: usize, reason: String },
}

pub struct ReplayEngine;

impl ReplayEngine {
    /// Re-validates every step's accessibility ref (`role`, `name`, `ax_path`) before executing
    /// against `snapshot`; stops and asks owner when the UI changed (`US8`, `SC-008`).
    #[must_use]
    pub fn replay(steps: &[SanitizedTeachStep], snapshot: &PageSnapshot) -> ReplayOutcome {
        for (idx, step) in steps.iter().enumerate() {
            let target = &step.accessibility_ref;
            let matched = snapshot.nodes.iter().any(|n| {
                n.role == target.role && n.name == target.name && n.ax_path == target.ax_path
            });
            if !matched {
                return ReplayOutcome::NeedsConfirmation {
                    step_index: idx,
                    reason: format!(
                        "accessibility target changed: role={} name=\"{}\" path={}",
                        target.role, target.name, target.ax_path
                    ),
                };
            }
        }
        ReplayOutcome::Completed {
            executed_steps: steps.len(),
        }
    }
}
