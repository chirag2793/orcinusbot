//! Test double for [`SttEngine`]. It does **not** recognise speech: it returns
//! the text it was built with when the captured audio contains voiced frames.
//! No Whisper engine exists yet, so word error rate and real-time factor are
//! unmeasured.

use crate::capture::PcmCaptureBuffer;
use crate::engine::{SttEngine, SttError};
use crate::vad::{VadConfig, VadDetector};

pub struct ScriptedSttEngine {
    started: bool,
    capture: PcmCaptureBuffer,
    vad: VadDetector,
    transcript: String,
}

impl ScriptedSttEngine {
    #[must_use]
    pub fn new(transcript: impl Into<String>) -> Self {
        Self {
            started: false,
            capture: PcmCaptureBuffer::new(16_000),
            vad: VadDetector::new(VadConfig::default()),
            transcript: transcript.into(),
        }
    }
}

impl SttEngine for ScriptedSttEngine {
    fn start(&mut self) -> Result<(), SttError> {
        self.capture = PcmCaptureBuffer::new(16_000);
        self.started = true;
        Ok(())
    }

    fn push(&mut self, pcm: &[f32]) -> Result<(), SttError> {
        if !self.started {
            return Err(SttError::NotStarted);
        }
        self.capture.push_samples(pcm);
        Ok(())
    }

    fn finish(&mut self) -> Result<String, SttError> {
        if !self.started {
            return Err(SttError::NotStarted);
        }
        self.started = false;
        if self.vad.detect_speech_frames(self.capture.samples()) == 0 {
            return Ok(String::new());
        }
        Ok(self.transcript.clone())
    }
}
