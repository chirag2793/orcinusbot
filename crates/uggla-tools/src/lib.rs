//! Structural taint tracking, PII tokenization/redaction, and policy-gated rehydration.

pub mod error;
pub mod redact;
pub mod rehydrate;
pub mod taint;
pub mod tokenize;

pub use error::ToolsError;
pub use taint::{TaintLabel, TaintSource, TaintedToolOutput, propagate_taint};
