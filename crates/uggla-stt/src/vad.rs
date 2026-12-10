use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VadConfig {
    pub energy_threshold: f32,
    pub frame_size: usize,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            energy_threshold: 0.02,
            frame_size: 400, // 25ms @ 16kHz
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechSegment {
    pub start_sample: usize,
    pub end_sample: usize,
}

pub struct VadDetector {
    config: VadConfig,
}

impl VadDetector {
    #[must_use]
    pub const fn new(config: VadConfig) -> Self {
        Self { config }
    }

    #[must_use]
    pub fn detect_speech_frames(&self, pcm: &[f32]) -> usize {
        if self.config.frame_size == 0 {
            return 0;
        }
        pcm.chunks(self.config.frame_size)
            .filter(|chunk| rms_energy(chunk) >= self.config.energy_threshold)
            .count()
    }
}

fn rms_energy(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}
