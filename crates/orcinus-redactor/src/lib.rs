//! Privacy redactor (`orcinus-redactor`): detects & removes Names, Emails, Phones, IDs,
//! Secrets, and Paths before hosted-LLM egress, and supports one-click local model switching.

pub mod classes;
pub mod local_switch;
pub mod redact;

pub const CRATE_NAME: &str = "orcinus-redactor";
