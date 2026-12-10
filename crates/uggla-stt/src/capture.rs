use zeroize::{Zeroize, ZeroizeOnDrop};

/// In-memory PCM f32 audio buffer wiped on drop.
/// Never writes temporary WAV/PCM files to disk.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct PcmCaptureBuffer {
    sample_rate_hz: u32,
    samples: Vec<f32>,
}

impl PcmCaptureBuffer {
    #[must_use]
    pub fn new(sample_rate_hz: u32) -> Self {
        Self {
            sample_rate_hz,
            samples: Vec::new(),
        }
    }

    #[must_use]
    pub const fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    pub fn push_samples(&mut self, pcm: &[f32]) {
        self.samples.extend_from_slice(pcm);
    }

    #[must_use]
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }
}
