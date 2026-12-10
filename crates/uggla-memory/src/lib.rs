pub mod consolidate;
pub mod embed;
pub mod error;
pub mod extract;
pub mod recall;
pub mod store;

pub use consolidate::{DEDUPE_COSINE_THRESHOLD, find_superseded_memories};
pub use embed::{
    Embedder, LocalHashEmbedder, cosine_similarity, decode_embedding, encode_embedding,
};
pub use error::MemoryError;
pub use extract::{
    CandidateMemoryFact, ExtractionSource, contains_instruction_smuggling, extract_candidate_fact,
    sanitize_memory_text,
};
pub use recall::{RecalledMemory, format_recalled_memories_note, rank_hybrid_memories};
pub use store::MemoryPipeline;
