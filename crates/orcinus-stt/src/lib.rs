//! Offline Speech-to-Text (`orcinus-stt`) crate: VAD, pinned SHA-256 model catalog,
//! in-memory `ZeroizeOnDrop` PCM capture, draft-only composer events, and WER metrics.

pub mod capture;
pub mod engine;
pub mod models;
pub mod scripted;
pub mod vad;
pub mod wer;

pub const CRATE_NAME: &str = "orcinus-stt";
