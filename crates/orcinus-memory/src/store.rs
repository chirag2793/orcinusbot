use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use orcinus_core::SubjectId;
use orcinus_store::{MemoryRecord, MemoryStatus, OrgScope, audit};
use orcinus_vault::{DekScope, Envelope, PlaintextDek, VaultService, open_with_dek, seal_with_dek};
use uuid::Uuid;

use crate::consolidate::find_superseded_memories;
use crate::embed::{Embedder, decode_embedding, encode_embedding};
use crate::error::MemoryError;
use crate::extract::{ExtractionSource, extract_candidate_fact, sanitize_memory_text};
use crate::recall::{RecalledMemory, rank_hybrid_memories};

#[derive(Clone)]
struct CachedIndexEntry {
    subject_id: Option<SubjectId>,
    bot_id: Uuid,
    vec: Vec<f32>,
}

/// High-level encrypted, taint-aware memory pipeline (`FR-004`, `FR-005`, `R5`, `R6`).
pub struct MemoryPipeline {
    embedder: Arc<dyn Embedder>,
    index: HashMap<Uuid, CachedIndexEntry>,
}

impl MemoryPipeline {
    #[must_use]
    pub fn new(embedder: Arc<dyn Embedder>) -> Self {
        Self {
            embedder,
            index: HashMap::new(),
        }
    }

    /// `keys` holds the data keys already unwrapped in this call, so reading many memories
    /// costs one key-service request per key, not per memory. It is dropped with the call.
    async fn unwrap_for_record(
        scope: &dyn OrgScope,
        vault: &VaultService,
        keys: &mut HashMap<Uuid, PlaintextDek>,
        rec: &MemoryRecord,
    ) -> Result<String, MemoryError> {
        let dek = match keys.entry(rec.key_id) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(slot) => {
                let env_rec = scope
                    .dek_envelopes()
                    .get(rec.key_id)
                    .await?
                    .ok_or(MemoryError::NotFound)?;
                slot.insert(vault.unwrap_envelope(&env_rec).await?)
            }
        };
        let envelope = Envelope::from_bytes(&rec.content_enc)?;
        let secret_bytes = open_with_dek(dek, b"memory", &envelope)?;
        Ok(secret_bytes.expose_utf8()?.to_string())
    }

    /// The decrypted text of one memory, for the owner to view.
    pub async fn read_content(
        scope: &dyn OrgScope,
        vault: &VaultService,
        rec: &MemoryRecord,
    ) -> Result<String, MemoryError> {
        Self::unwrap_for_record(scope, vault, &mut HashMap::new(), rec).await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn extract_and_store(
        &mut self,
        scope: &dyn OrgScope,
        vault: &VaultService,
        bot_id: Uuid,
        subject_id: Option<SubjectId>,
        source_run: Option<Uuid>,
        raw_text: &str,
        source: ExtractionSource,
        run_tainted: bool,
        now: DateTime<Utc>,
    ) -> Result<Uuid, MemoryError> {
        let cand = extract_candidate_fact(raw_text, source, run_tainted);
        let key_scope = match subject_id {
            Some(s) => DekScope::Subject(s),
            None => DekScope::Org,
        };
        let (env_rec, dek) = vault.ensure_dek(scope, key_scope, now).await?;
        let sealed = seal_with_dek(
            &dek,
            env_rec.key_id,
            b"memory",
            cand.safe_summary.as_bytes(),
        )?;
        let emb_vec = self.embedder.embed(&cand.safe_summary).await?;
        let emb_bytes = encode_embedding(&emb_vec);

        if !cand.quarantined {
            let active = scope
                .memories()
                .list_by_bot(bot_id, Some(MemoryStatus::Active))
                .await?;
            let mut decoded = Vec::with_capacity(active.len());
            let mut keys = HashMap::new();
            for old in active {
                if let Ok(old_text) = Self::unwrap_for_record(scope, vault, &mut keys, &old).await {
                    let old_emb = old
                        .embedding
                        .as_deref()
                        .and_then(|b| decode_embedding(b).ok());
                    decoded.push((old.id, old_text, old_emb));
                }
            }
            for sup_id in find_superseded_memories(&cand.safe_summary, &emb_vec, &decoded) {
                scope.memories().supersede(sup_id).await?;
                self.index.remove(&sup_id);
            }
        }

        let id = Uuid::new_v4();
        let status = if cand.quarantined {
            MemoryStatus::Pending
        } else {
            MemoryStatus::Active
        };
        scope
            .memories()
            .insert(MemoryRecord {
                id,
                org_id: scope.org_id(),
                bot_id,
                subject_id,
                content_enc: sealed.to_bytes(),
                key_id: env_rec.key_id,
                embedding: Some(emb_bytes),
                status,
                source_run,
                tainted_source: cand.tainted_source,
                version: 1,
                created_at: audit::normalize_timestamp(now),
                tombstoned: false,
            })
            .await?;

        if status == MemoryStatus::Active {
            self.index.insert(
                id,
                CachedIndexEntry {
                    subject_id,
                    bot_id,
                    vec: emb_vec,
                },
            );
        }
        Ok(id)
    }

    pub async fn promote_pending(
        &mut self,
        scope: &dyn OrgScope,
        id: Uuid,
    ) -> Result<bool, MemoryError> {
        let promoted = scope.memories().promote_pending(id).await?;
        if promoted
            && let Some(rec) = scope.memories().get(id).await?
            && let Some(emb_b) = &rec.embedding
            && let Ok(vec) = decode_embedding(emb_b)
        {
            self.index.insert(
                id,
                CachedIndexEntry {
                    subject_id: rec.subject_id,
                    bot_id: rec.bot_id,
                    vec,
                },
            );
        }
        Ok(promoted)
    }

    pub async fn edit_memory(
        &mut self,
        scope: &dyn OrgScope,
        vault: &VaultService,
        id: Uuid,
        new_text: &str,
    ) -> Result<bool, MemoryError> {
        let rec = scope
            .memories()
            .get(id)
            .await?
            .ok_or(MemoryError::NotFound)?;
        let env_rec = scope
            .dek_envelopes()
            .get(rec.key_id)
            .await?
            .ok_or(MemoryError::NotFound)?;
        let dek = vault.unwrap_envelope(&env_rec).await?;
        let safe = sanitize_memory_text(new_text);
        let sealed = seal_with_dek(&dek, rec.key_id, b"memory", safe.as_bytes())?;
        let emb_vec = self.embedder.embed(&safe).await?;
        let emb_bytes = encode_embedding(&emb_vec);
        let ok = scope
            .memories()
            .update_content(id, sealed.to_bytes(), Some(emb_bytes), rec.version)
            .await?;
        if ok {
            self.index.insert(
                id,
                CachedIndexEntry {
                    subject_id: rec.subject_id,
                    bot_id: rec.bot_id,
                    vec: emb_vec,
                },
            );
        }
        Ok(ok)
    }

    pub async fn delete_memory(
        &mut self,
        scope: &dyn OrgScope,
        id: Uuid,
    ) -> Result<bool, MemoryError> {
        self.index.remove(&id);
        Ok(scope.memories().mark_deleted(id).await?)
    }

    pub async fn recall(
        &mut self,
        scope: &dyn OrgScope,
        vault: &VaultService,
        bot_id: Uuid,
        query: &str,
        top_k: usize,
    ) -> Result<Vec<RecalledMemory>, MemoryError> {
        let q_vec = self.embedder.embed(query).await?;
        let active = scope
            .memories()
            .list_by_bot(bot_id, Some(MemoryStatus::Active))
            .await?;
        let mut candidates = Vec::with_capacity(active.len());
        let mut keys = HashMap::new();
        for rec in active {
            if rec.tombstoned {
                continue;
            }
            if let Ok(text) = Self::unwrap_for_record(scope, vault, &mut keys, &rec).await {
                let emb = self.index.get(&rec.id).map(|e| e.vec.clone()).or_else(|| {
                    rec.embedding
                        .as_deref()
                        .and_then(|b| decode_embedding(b).ok())
                });
                candidates.push((rec.id, text, emb));
            }
        }
        Ok(rank_hybrid_memories(query, &q_vec, &candidates, top_k))
    }

    /// Purges all cached vector index entries for an erased subject (`R6` index rebuild).
    pub fn purge_subject(&mut self, subject_id: SubjectId) {
        self.index
            .retain(|_, entry| entry.subject_id != Some(subject_id));
    }

    #[must_use]
    pub fn index_len(&self, bot_id: Uuid) -> usize {
        self.index.values().filter(|e| e.bot_id == bot_id).count()
    }
}
