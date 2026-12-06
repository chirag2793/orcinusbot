use chrono::Utc;
use orcinus_core::{ActorId, OrgId};
use orcinus_store::audit::{
    GENESIS_PREV_HASH, canonical_cbor, compute_payload_hmac, compute_row_hash, normalize_timestamp,
    verify_chain, verify_chain_multi_epoch,
};
use orcinus_store::{AuditRow, ChainStatus};
use proptest::prelude::*;
use std::collections::BTreeMap;
use uuid::Uuid;
use zeroize::Zeroizing;

proptest! {
    #[test]
    fn canonical_cbor_and_payload_hmac_are_deterministic(
        salt in any::<[u8; 32]>(),
        k1 in "[a-z]{1,8}",
        k2 in "[a-z]{1,8}",
        v1 in any::<i64>(),
        v2 in "[A-Za-z0-9]{0,16}",
    ) {
        prop_assume!(k1 != k2);
        let mut map_a = std::collections::BTreeMap::new();
        map_a.insert(k1.clone(), v1.to_string());
        map_a.insert(k2.clone(), v2.clone());

        let mut map_b = std::collections::BTreeMap::new();
        map_b.insert(k2, v2);
        map_b.insert(k1, v1.to_string());

        prop_assert_eq!(canonical_cbor(&map_a).unwrap(), canonical_cbor(&map_b).unwrap());
        prop_assert_eq!(
            compute_payload_hmac(&salt, &map_a).unwrap(),
            compute_payload_hmac(&salt, &map_b).unwrap()
        );
    }

    #[test]
    fn chain_verify_catches_any_single_row_tamper_or_deletion(
        chain_key in any::<[u8; 32]>(),
        salt in any::<[u8; 32]>(),
        len in 2usize..25usize,
        target_idx_raw in any::<usize>(),
    ) {
        let org_id = OrgId::new();
        let actor = ActorId::new();
        let now = normalize_timestamp(Utc::now());
        let mut rows = Vec::with_capacity(len);
        let mut prev_hash = GENESIS_PREV_HASH;

        for seq in 1..=(len as u64) {
            let id = Uuid::new_v4();
            let payload_hmac = compute_payload_hmac(&salt, &("op", seq)).unwrap();
            let row_hash = compute_row_hash(
                &chain_key,
                seq,
                id,
                actor,
                "audit.op",
                &payload_hmac,
                &prev_hash,
                now,
            );
            rows.push(AuditRow {
                id,
                org_id,
                seq,
                actor_uuid: actor,
                action_class: "audit.op".into(),
                payload_hmac,
                prev_hash,
                row_hash,
                chain_key_version: 1,
                created_at: now,
            });
            prev_hash = row_hash;
        }

        let valid = verify_chain(&chain_key, org_id, 1, &rows, None);
        prop_assert!(valid.is_valid());

        let idx = target_idx_raw % len;
        let expected_seq = (idx as u64) + 1;

        // Tamper payload_hmac at idx -> Broken at expected_seq
        let mut tampered = rows.clone();
        tampered[idx].payload_hmac[0] ^= 0xFF;
        let rep = verify_chain(&chain_key, org_id, 1, &tampered, None);
        prop_assert!(
            matches!(rep.status, ChainStatus::Broken { seq, .. } if seq == expected_seq),
            "tamper mismatch at seq {}",
            expected_seq
        );

        // Delete row at idx (for non-tail rows) -> Broken at expected_seq
        if idx + 1 < len {
            let mut deleted = rows;
            deleted.remove(idx);
            let rep_del = verify_chain(&chain_key, org_id, 1, &deleted, None);
            prop_assert!(
                matches!(rep_del.status, ChainStatus::Broken { seq, .. } if seq == expected_seq),
                "delete mismatch at seq {}",
                expected_seq
            );
        }
    }

    #[test]
    fn multi_epoch_chain_verifies_across_key_rotations_and_catches_epoch_tamper(
        k1 in any::<[u8; 32]>(),
        k2 in any::<[u8; 32]>(),
        k3 in any::<[u8; 32]>(),
        salt in any::<[u8; 32]>(),
        split1 in 1usize..6usize,
        split2 in 6usize..12usize,
        total in 12usize..20usize,
        tamper_idx_raw in any::<usize>(),
    ) {
        prop_assume!(k1 != k2 && k2 != k3 && k1 != k3);
        let org_id = OrgId::new();
        let actor = ActorId::new();
        let now = normalize_timestamp(Utc::now());

        let mut keys: BTreeMap<u32, Zeroizing<[u8; 32]>> = BTreeMap::new();
        keys.insert(1, Zeroizing::new(k1));
        keys.insert(2, Zeroizing::new(k2));
        keys.insert(3, Zeroizing::new(k3));

        let mut rows = Vec::with_capacity(total);
        let mut prev_hash = GENESIS_PREV_HASH;
        for idx in 0..total {
            let seq = (idx as u64) + 1;
            let version = if idx < split1 {
                1u32
            } else if idx < split2 {
                2u32
            } else {
                3u32
            };
            let key = keys.get(&version).unwrap();
            let id = Uuid::new_v4();
            let payload_hmac = compute_payload_hmac(&salt, &("rot", seq, version)).unwrap();
            let row_hash = compute_row_hash(
                key,
                seq,
                id,
                actor,
                "audit.op",
                &payload_hmac,
                &prev_hash,
                now,
            );
            rows.push(AuditRow {
                id,
                org_id,
                seq,
                actor_uuid: actor,
                action_class: "audit.op".into(),
                payload_hmac,
                prev_hash,
                row_hash,
                chain_key_version: version,
                created_at: now,
            });
            prev_hash = row_hash;
        }

        let report = verify_chain_multi_epoch(&keys, org_id, 1, &rows, None);
        prop_assert!(report.is_valid(), "multi-epoch chain failed: {:?}", report);
        prop_assert_eq!(report.checked_rows, total as u64);

        // Tampering chain_key_version on any row must fail at that row's seq
        let tamper_idx = tamper_idx_raw % total;
        let mut bad_ver = rows.clone();
        bad_ver[tamper_idx].chain_key_version = if bad_ver[tamper_idx].chain_key_version == 1 { 2 } else { 1 };
        let bad_rep = verify_chain_multi_epoch(&keys, org_id, 1, &bad_ver, None);
        let bad_ok = matches!(
            bad_rep.status,
            ChainStatus::Broken { seq, .. } if seq == (tamper_idx as u64) + 1
        );
        prop_assert!(bad_ok);

        // Missing key version 2 fails closed
        let mut missing_keys = keys;
        missing_keys.remove(&2);
        let miss_rep = verify_chain_multi_epoch(&missing_keys, org_id, 1, &rows, None);
        let miss_ok = matches!(
            miss_rep.status,
            ChainStatus::Broken { seq, .. } if seq == (split1 as u64) + 1
        );
        prop_assert!(miss_ok);
    }
}
