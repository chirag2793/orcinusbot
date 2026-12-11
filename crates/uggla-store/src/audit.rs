use std::collections::BTreeMap;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::Serialize;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use uggla_core::{ActorId, OrgId};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::StoreError;
use crate::models::{AuditRow, ChainReport, ChainStatus};

type HmacSha256 = Hmac<Sha256>;

/// Prev-hash used for sequence 1 in every org's audit chain.
pub const GENESIS_PREV_HASH: [u8; 32] = [0u8; 32];

/// Normalizes a timestamp to microsecond UTC precision so Postgres `TIMESTAMPTZ`
/// and SQLite RFC 3339 `TEXT` produce identical hash inputs after round-trip.
#[must_use]
pub fn normalize_timestamp(dt: DateTime<Utc>) -> DateTime<Utc> {
    let micros = dt.timestamp_micros();
    Utc.timestamp_micros(micros)
        .single()
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH)
}

#[must_use]
pub fn format_timestamp_rfc3339(dt: DateTime<Utc>) -> String {
    normalize_timestamp(dt).to_rfc3339_opts(SecondsFormat::Micros, true)
}

fn canonicalize_value(val: ciborium::Value) -> Result<ciborium::Value, StoreError> {
    use ciborium::Value;
    match val {
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(canonicalize_value(item)?);
            }
            Ok(Value::Array(out))
        }
        Value::Map(entries) => {
            let mut encoded_entries = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                let ck = canonicalize_value(k)?;
                let cv = canonicalize_value(v)?;
                let mut key_bytes = Vec::new();
                ciborium::ser::into_writer(&ck, &mut key_bytes)
                    .map_err(|e| StoreError::Backend(format!("cbor key encode: {e}")))?;
                encoded_entries.push((key_bytes, ck, cv));
            }
            // RFC 8949 Section 4.2.1 deterministic sorting: shorter encoded key first, then bytewise.
            encoded_entries.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
            let sorted = encoded_entries
                .into_iter()
                .map(|(_, k, v)| (k, v))
                .collect();
            Ok(Value::Map(sorted))
        }
        Value::Tag(tag, inner) => Ok(Value::Tag(tag, Box::new(canonicalize_value(*inner)?))),
        other => Ok(other),
    }
}

/// Encodes `value` into deterministic canonical CBOR bytes.
pub fn canonical_cbor<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, StoreError> {
    let raw = ciborium::Value::serialized(value)
        .map_err(|e| StoreError::Backend(format!("cbor serialize: {e}")))?;
    let canon = canonicalize_value(raw)?;
    let mut out = Vec::new();
    ciborium::ser::into_writer(&canon, &mut out)
        .map_err(|e| StoreError::Backend(format!("cbor encode: {e}")))?;
    Ok(out)
}

/// Computes `HMAC-SHA256(salt, canonical_cbor(payload))`.
pub fn compute_payload_hmac<T: Serialize + ?Sized>(
    salt: &[u8; 32],
    payload: &T,
) -> Result<[u8; 32], StoreError> {
    let bytes = canonical_cbor(payload)?;
    let mut mac = <HmacSha256 as Mac>::new_from_slice(salt)
        .map_err(|e| StoreError::Backend(format!("hmac init: {e}")))?;
    mac.update(&bytes);
    Ok(mac.finalize().into_bytes().into())
}

/// Domain label for deriving an org's `payload_hmac` salt from its audit chain key.
const PAYLOAD_SALT_LABEL: &[u8] = b"uggla-audit-payload-salt-v1";

/// Derives the per-org `payload_hmac` salt from the org's version-1 audit chain key (`R1`).
///
/// The salt is secret (it is keyed by the KEK-wrapped chain key) and differs per org and per
/// install, so payload hashes cannot be recomputed by anyone holding only the audit table.
#[must_use]
pub fn derive_payload_salt(chain_key: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(chain_key).expect("32-byte key is valid for HMAC");
    mac.update(PAYLOAD_SALT_LABEL);
    Zeroizing::new(mac.finalize().into_bytes().into())
}

/// Computes `payload_hmac` for `payload` keyed with the org's secret audit salt.
///
/// Use this, not [`compute_payload_hmac`] with a constant, for every audit row an org writes.
pub async fn scoped_payload_hmac<T: Serialize + ?Sized>(
    audit: &dyn crate::AuditRepo,
    payload: &T,
) -> Result<[u8; 32], StoreError> {
    let salt = audit.payload_salt().await?;
    compute_payload_hmac(&salt, payload)
}

/// Computes the per-row keyed hash linking `seq` to `prev_hash`.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn compute_row_hash(
    chain_key: &[u8; 32],
    seq: u64,
    id: Uuid,
    actor_uuid: ActorId,
    action_class: &str,
    payload_hmac: &[u8; 32],
    prev_hash: &[u8; 32],
    created_at: DateTime<Utc>,
) -> [u8; 32] {
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(chain_key).expect("32-byte key is valid for HMAC");
    mac.update(&seq.to_be_bytes());
    mac.update(id.as_bytes());
    mac.update(actor_uuid.as_uuid().as_bytes());
    mac.update(&(action_class.len() as u32).to_be_bytes());
    mac.update(action_class.as_bytes());
    mac.update(payload_hmac);
    mac.update(prev_hash);
    mac.update(format_timestamp_rfc3339(created_at).as_bytes());
    mac.finalize().into_bytes().into()
}

/// Verifies contiguous sequence numbers, prev-hash linkage, and row HMACs using a single key.
#[must_use]
pub fn verify_chain(
    chain_key: &[u8; 32],
    org_id: OrgId,
    from_seq: u64,
    rows: &[AuditRow],
    prior_row: Option<&AuditRow>,
) -> ChainReport {
    let mut keys = BTreeMap::new();
    keys.insert(1u32, Zeroizing::new(*chain_key));
    verify_chain_multi_epoch(&keys, org_id, from_seq, rows, prior_row)
}

/// Verifies contiguous sequence numbers, prev-hash linkage, and row HMACs across
/// rotated `chain_key_version` epochs (`R3` / `FR-015`).
#[must_use]
pub fn verify_chain_multi_epoch(
    keys_by_version: &BTreeMap<u32, Zeroizing<[u8; 32]>>,
    org_id: OrgId,
    from_seq: u64,
    rows: &[AuditRow],
    prior_row: Option<&AuditRow>,
) -> ChainReport {
    let start_seq = from_seq.max(1);
    let mut expected_prev = if start_seq == 1 {
        GENESIS_PREV_HASH
    } else {
        match prior_row {
            Some(prev) if prev.seq == start_seq - 1 => prev.row_hash,
            _ => {
                return ChainReport {
                    checked_rows: 0,
                    last_seq: None,
                    status: ChainStatus::Broken {
                        seq: start_seq,
                        reason: format!("missing prior anchor row at seq {}", start_seq - 1),
                    },
                };
            }
        }
    };

    let mut checked = 0u64;
    let mut last_seq = None;

    for (expected_seq, row) in (start_seq..).zip(rows.iter()) {
        if row.org_id != org_id {
            return ChainReport {
                checked_rows: checked,
                last_seq,
                status: ChainStatus::Broken {
                    seq: row.seq,
                    reason: "org_id mismatch".into(),
                },
            };
        }
        if row.seq != expected_seq {
            return ChainReport {
                checked_rows: checked,
                last_seq,
                status: ChainStatus::Broken {
                    seq: expected_seq,
                    reason: format!("expected seq {expected_seq}, found {}", row.seq),
                },
            };
        }
        if !bool::from(row.prev_hash.ct_eq(&expected_prev)) {
            return ChainReport {
                checked_rows: checked,
                last_seq,
                status: ChainStatus::Broken {
                    seq: row.seq,
                    reason: "prev_hash mismatch".into(),
                },
            };
        }
        let Some(chain_key) = keys_by_version.get(&row.chain_key_version) else {
            return ChainReport {
                checked_rows: checked,
                last_seq,
                status: ChainStatus::Broken {
                    seq: row.seq,
                    reason: format!("missing chain_key_version {}", row.chain_key_version),
                },
            };
        };
        let recomputed = compute_row_hash(
            chain_key,
            row.seq,
            row.id,
            row.actor_uuid,
            &row.action_class,
            &row.payload_hmac,
            &row.prev_hash,
            row.created_at,
        );
        if !bool::from(row.row_hash.ct_eq(&recomputed)) {
            return ChainReport {
                checked_rows: checked,
                last_seq,
                status: ChainStatus::Broken {
                    seq: row.seq,
                    reason: "row_hash mismatch".into(),
                },
            };
        }
        expected_prev = row.row_hash;
        checked += 1;
        last_seq = Some(row.seq);
    }

    ChainReport {
        checked_rows: checked,
        last_seq,
        status: ChainStatus::Valid,
    }
}

/// Wraps and unwraps 32-byte per-org audit chain keys using XChaCha20-Poly1305.
#[derive(Clone)]
pub struct AuditKeyWrapper {
    kek: Zeroizing<[u8; 32]>,
}

impl std::fmt::Debug for AuditKeyWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuditKeyWrapper")
            .field("kek", &"[REDACTED]")
            .finish()
    }
}

impl AuditKeyWrapper {
    #[must_use]
    pub fn new(kek: [u8; 32]) -> Self {
        Self {
            kek: Zeroizing::new(kek),
        }
    }

    /// Generates a fresh random 32-byte org chain key and returns `(plaintext, wrapped)`.
    pub fn generate_wrapped_key(&self) -> Result<(Zeroizing<[u8; 32]>, Vec<u8>), StoreError> {
        let mut chain_key = Zeroizing::new([0u8; 32]);
        rand::thread_rng().fill_bytes(&mut *chain_key);
        let wrapped = self.wrap(&chain_key)?;
        Ok((chain_key, wrapped))
    }

    pub fn wrap(&self, chain_key: &[u8; 32]) -> Result<Vec<u8>, StoreError> {
        self.encrypt_blob(chain_key.as_slice())
    }

    pub fn unwrap(&self, wrapped: &[u8]) -> Result<Zeroizing<[u8; 32]>, StoreError> {
        let plaintext = self.decrypt_blob(wrapped)?;
        if plaintext.len() != 32 {
            return Err(StoreError::WrongKey);
        }
        let mut out = Zeroizing::new([0u8; 32]);
        out.copy_from_slice(&plaintext);
        Ok(out)
    }

    /// Encrypts arbitrary variable-length secret or message payload bytes with XChaCha20-Poly1305
    /// under this org/install key wrapper (`nonce(24) || ciphertext`).
    pub fn encrypt_blob(&self, plaintext: &[u8]) -> Result<Vec<u8>, StoreError> {
        let cipher = XChaCha20Poly1305::new_from_slice(&*self.kek)
            .map_err(|e| StoreError::Backend(format!("kek init: {e}")))?;
        let nonce_bytes: [u8; 24] = rand::random();
        let nonce = XNonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| StoreError::Backend(format!("encrypt blob: {e}")))?;
        let mut out = Vec::with_capacity(24 + ciphertext.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Decrypts variable-length bytes encrypted via [`Self::encrypt_blob`], failing closed on wrong key.
    pub fn decrypt_blob(&self, wrapped: &[u8]) -> Result<Zeroizing<Vec<u8>>, StoreError> {
        if wrapped.len() < 24 {
            return Err(StoreError::WrongKey);
        }
        let (nonce_bytes, ciphertext) = wrapped.split_at(24);
        let cipher = XChaCha20Poly1305::new_from_slice(&*self.kek)
            .map_err(|e| StoreError::Backend(format!("kek init: {e}")))?;
        let nonce = XNonce::from_slice(nonce_bytes);
        let plaintext = cipher
            .decrypt(nonce, ciphertext)
            .map_err(|_| StoreError::WrongKey)?;
        Ok(Zeroizing::new(plaintext))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::time::Instant;

    #[test]
    fn canonical_cbor_is_key_order_independent() {
        let mut a = BTreeMap::new();
        a.insert("z", 1);
        a.insert("a", 2);
        a.insert("long_key", 3);

        #[derive(Serialize)]
        struct S {
            long_key: i32,
            z: i32,
            a: i32,
        }
        let b = S {
            long_key: 3,
            z: 1,
            a: 2,
        };
        assert_eq!(canonical_cbor(&a).unwrap(), canonical_cbor(&b).unwrap());
        let c1 = canonical_cbor(&1u32).unwrap();
        let c2 = canonical_cbor(&2u32).unwrap();
        assert!(!c1.is_empty() && c1 != c2);

        let salt = [0x99u8; 32];
        assert_ne!(
            compute_payload_hmac(&salt, &1).unwrap(),
            compute_payload_hmac(&salt, &2).unwrap()
        );
        let t1 = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let t2 = DateTime::from_timestamp(1_700_000_001, 0).unwrap();
        assert_ne!(format_timestamp_rfc3339(t1), format_timestamp_rfc3339(t2));
        assert!(format_timestamp_rfc3339(t1).ends_with('Z'));
    }

    #[test]
    fn ten_thousand_row_chain_verifies_fast_and_detects_mutations() {
        let org_id = OrgId::new();
        let actor = ActorId::new();
        let chain_key = [0x42u8; 32];
        let salt = [0x99u8; 32];
        let base_time = normalize_timestamp(Utc::now());

        let mut rows = Vec::with_capacity(10_000);
        let mut prev_hash = GENESIS_PREV_HASH;
        for seq in 1..=10_000u64 {
            let id = Uuid::new_v4();
            let payload_hmac = compute_payload_hmac(&salt, &("step", seq)).unwrap();
            let row_hash = compute_row_hash(
                &chain_key,
                seq,
                id,
                actor,
                "tool.exec",
                &payload_hmac,
                &prev_hash,
                base_time,
            );
            rows.push(AuditRow {
                id,
                org_id,
                seq,
                actor_uuid: actor,
                action_class: "tool.exec".into(),
                payload_hmac,
                prev_hash,
                row_hash,
                chain_key_version: 1,
                created_at: base_time,
            });
            prev_hash = row_hash;
        }

        let started = Instant::now();
        let report = verify_chain(&chain_key, org_id, 1, &rows, None);
        let elapsed = started.elapsed();
        assert!(report.is_valid(), "expected valid chain: {report:?}");
        assert_eq!(report.checked_rows, 10_000);
        assert_eq!(report.last_seq, Some(10_000));
        assert!(
            elapsed.as_secs_f64() < 5.0,
            "10k verify took {elapsed:?} (>= 5s)"
        );

        // Mutation 1: modify a field on row 5000
        let mut modified = rows.clone();
        modified[4999].action_class = "tampered".into();
        let rep_mod = verify_chain(&chain_key, org_id, 1, &modified, None);
        assert_eq!(
            rep_mod.status,
            ChainStatus::Broken {
                seq: 5000,
                reason: "row_hash mismatch".into()
            }
        );

        // Mutation 2: delete row 4000
        let mut deleted = rows.clone();
        deleted.remove(3999);
        let rep_del = verify_chain(&chain_key, org_id, 1, &deleted, None);
        assert!(matches!(
            rep_del.status,
            ChainStatus::Broken { seq: 4000, .. }
        ));

        // Mutation 3: reorder rows 7000 and 7001
        let mut reordered = rows;
        reordered.swap(6999, 7000);
        let rep_reord = verify_chain(&chain_key, org_id, 1, &reordered, None);
        assert!(matches!(
            rep_reord.status,
            ChainStatus::Broken { seq: 7000, .. }
        ));
    }

    #[test]
    fn audit_key_wrapper_roundtrip_and_wrong_kek() {
        let wrapper = AuditKeyWrapper::new([0x11u8; 32]);
        let (plain, wrapped) = wrapper.generate_wrapped_key().unwrap();
        let unwrapped = wrapper.unwrap(&wrapped).unwrap();
        assert_eq!(&*plain, &*unwrapped);

        let wrong = AuditKeyWrapper::new([0x22u8; 32]);
        assert_eq!(wrong.unwrap(&wrapped), Err(StoreError::WrongKey));
        assert!(format!("{wrapper:?}").contains("[REDACTED]"));
        assert_eq!(wrapper.unwrap(&[1, 2, 3]), Err(StoreError::WrongKey));

        // Plaintext of wrong length encrypted with the valid KEK must also fail closed.
        let cipher = XChaCha20Poly1305::new_from_slice(&[0x11u8; 32]).unwrap();
        let mut short = vec![0u8; 24];
        let ct = cipher
            .encrypt(XNonce::from_slice(&[0u8; 24]), b"short".as_slice())
            .unwrap();
        short.extend_from_slice(&ct);
        assert_eq!(wrapper.unwrap(&short), Err(StoreError::WrongKey));
    }

    #[test]
    fn verify_chain_handles_anchors_and_mismatches() {
        let org_id = OrgId::new();
        let actor = ActorId::new();
        let chain_key = [0x42u8; 32];
        let salt = [0x99u8; 32];
        let base_time = normalize_timestamp(Utc::now());

        let mut rows = Vec::new();
        let mut prev_hash = GENESIS_PREV_HASH;
        for seq in 1..=3u64 {
            let id = Uuid::new_v4();
            let payload_hmac = compute_payload_hmac(&salt, &seq).unwrap();
            let row_hash = compute_row_hash(
                &chain_key,
                seq,
                id,
                actor,
                "op",
                &payload_hmac,
                &prev_hash,
                base_time,
            );
            rows.push(AuditRow {
                id,
                org_id,
                seq,
                actor_uuid: actor,
                action_class: "op".into(),
                payload_hmac,
                prev_hash,
                row_hash,
                chain_key_version: 1,
                created_at: base_time,
            });
            prev_hash = row_hash;
        }

        // Start from seq 2 with valid anchor row 1 -> Valid
        let ok = verify_chain(&chain_key, org_id, 2, &rows[1..], Some(&rows[0]));
        assert!(ok.is_valid());
        assert_eq!(ok.checked_rows, 2);

        // Missing or wrong-seq prior anchor -> Broken at seq 2 with missing-anchor reason
        let missing = verify_chain(&chain_key, org_id, 2, &rows[1..], None);
        assert!(matches!(
            missing.status,
            ChainStatus::Broken { seq: 2, ref reason } if reason.contains("missing prior anchor")
        ));
        let wrong_seq_anchor = verify_chain(&chain_key, org_id, 2, &rows[1..], Some(&rows[1]));
        assert!(matches!(
            wrong_seq_anchor.status,
            ChainStatus::Broken { seq: 2, ref reason } if reason.contains("missing prior anchor")
        ));

        // OrgId mismatch -> Broken
        let wrong_org = verify_chain(&chain_key, OrgId::new(), 1, &rows, None);
        assert!(matches!(
            wrong_org.status,
            ChainStatus::Broken { seq: 1, .. }
        ));

        // Prev hash mismatch -> Broken
        let mut bad_prev = rows.clone();
        bad_prev[1].prev_hash = [0xAAu8; 32];
        let prev_rep = verify_chain(&chain_key, org_id, 1, &bad_prev, None);
        assert!(matches!(
            prev_rep.status,
            ChainStatus::Broken { seq: 2, .. }
        ));
    }
}
