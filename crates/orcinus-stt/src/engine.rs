use orcinus_core::policy::{EnterprisePolicyLock, Surface, may_use_surface};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SttError {
    #[error("cloud STT disabled by enterprise policy lock")]
    CloudSttLockedByPolicy,
    #[error("cloud STT requires explicit opt-in")]
    CloudOptInRequired,
    #[error("STT session was not started")]
    NotStarted,
    #[error("STT engine failure: {0}")]
    Engine(String),
}

pub trait SttEngine {
    fn start(&mut self) -> Result<(), SttError>;
    fn push(&mut self, pcm: &[f32]) -> Result<(), SttError>;
    fn finish(&mut self) -> Result<String, SttError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DictationMode {
    #[default]
    LocalOnly,
    CloudOptIn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftTranscriptEvent {
    pub draft_text: String,
    /// Invariant: dictation ALWAYS inserts into composer draft only (`auto_send == false`).
    pub auto_send: bool,
}

pub struct DictationController {
    mode: DictationMode,
    policy_lock: EnterprisePolicyLock,
}

impl DictationController {
    #[must_use]
    pub const fn new(mode: DictationMode, policy_lock: EnterprisePolicyLock) -> Self {
        Self { mode, policy_lock }
    }

    #[must_use]
    pub const fn cloud_stt_allowed(&self) -> bool {
        matches!(self.mode, DictationMode::CloudOptIn) && !self.policy_lock.disable_cloud_stt
    }

    pub fn ensure_mode_permitted(&self) -> Result<(), SttError> {
        match self.mode {
            DictationMode::LocalOnly => Ok(()),
            DictationMode::CloudOptIn => {
                match may_use_surface(&self.policy_lock, Surface::CloudStt, true) {
                    Ok(true) => Ok(()),
                    Ok(false) => Err(SttError::CloudOptInRequired),
                    Err(_) => Err(SttError::CloudSttLockedByPolicy),
                }
            }
        }
    }

    #[must_use]
    pub fn to_draft_event(&self, transcript: String) -> DraftTranscriptEvent {
        DraftTranscriptEvent {
            draft_text: transcript,
            auto_send: false,
        }
    }
}
