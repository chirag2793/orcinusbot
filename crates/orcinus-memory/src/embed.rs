use async_trait::async_trait;
use sha2::{Digest, Sha256};

use crate::error::MemoryError;

#[async_trait]
pub trait Embedder: Send + Sync {
    fn model_id(&self) -> &str;
    fn dim(&self) -> usize;
    async fn embed(&self, text: &str) -> Result<Vec<f32>, MemoryError>;
}

/// Deterministic offline L2-normalized token/trigram hash embedder (`R6` local default).
#[derive(Debug, Clone)]
pub struct LocalHashEmbedder {
    dim: usize,
    model_id: String,
}

impl LocalHashEmbedder {
    #[must_use]
    pub fn new(dim: usize) -> Self {
        Self {
            dim: dim.max(16),
            model_id: "local-hash-trigram-v1".into(),
        }
    }
}

#[async_trait]
impl Embedder for LocalHashEmbedder {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn dim(&self) -> usize {
        self.dim
    }

    async fn embed(&self, text: &str) -> Result<Vec<f32>, MemoryError> {
        let mut vec = vec![0.0f32; self.dim];
        let lower = text.to_ascii_lowercase();
        for token in lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
        {
            let digest = Sha256::digest(token.as_bytes());
            let idx =
                u32::from_le_bytes(digest[0..4].try_into().unwrap_or([0; 4])) as usize % self.dim;
            let sign = if digest[4] & 1 == 0 { 1.0 } else { -1.0 };
            vec[idx] += sign;
            for w in token.as_bytes().windows(3) {
                let trigram_d = Sha256::digest(w);
                let tidx = u32::from_le_bytes(trigram_d[0..4].try_into().unwrap_or([0; 4]))
                    as usize
                    % self.dim;
                vec[tidx] += 0.5;
            }
        }
        let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 {
            for v in &mut vec {
                *v /= norm;
            }
        }
        Ok(vec)
    }
}

#[must_use]
pub fn encode_embedding(vec: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vec.len() * 4);
    for f in vec {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out
}

pub fn decode_embedding(bytes: &[u8]) -> Result<Vec<f32>, MemoryError> {
    if !bytes.len().is_multiple_of(4) {
        return Err(MemoryError::InvalidEmbedding(
            "embedding byte length must be a multiple of 4".into(),
        ));
    }
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| f32::from_le_bytes(c))
        .collect())
}

#[must_use]
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for i in 0..n {
        dot += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}
