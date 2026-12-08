use uuid::Uuid;

use crate::embed::cosine_similarity;

pub const DEDUPE_COSINE_THRESHOLD: f32 = 0.92;

/// Returns IDs of active existing memories superseded by `new_text` / `new_embedding`.
#[must_use]
pub fn find_superseded_memories(
    new_text: &str,
    new_embedding: &[f32],
    existing: &[(Uuid, String, Option<Vec<f32>>)],
) -> Vec<Uuid> {
    let norm_new = new_text.trim().to_ascii_lowercase();
    let mut superseded = Vec::new();
    for (id, old_text, old_emb) in existing {
        if old_text.trim().to_ascii_lowercase() == norm_new {
            superseded.push(*id);
            continue;
        }
        if let Some(ev) = old_emb
            && cosine_similarity(new_embedding, ev) >= DEDUPE_COSINE_THRESHOLD
        {
            superseded.push(*id);
        }
    }
    superseded
}
