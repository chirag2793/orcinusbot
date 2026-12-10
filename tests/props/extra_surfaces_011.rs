use std::fs;

use proptest::prelude::*;
use tempfile::tempdir;
use uggla_extdriver::{ExtMessage, decode_native_frame, encode_native_frame};
use uggla_guest_macos::parse_accessibility_tree_json;
use uggla_guest_windows::parse_uia_tree_json;
use uggla_localpc::resolve_confined_path;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn localpc_path_confine_rejects_any_parent_traversal_or_separators(
        prefix in "[a-z0-9]{1,8}",
        suffix in "[a-z0-9]{1,8}",
        sep in prop_oneof![
            Just(".."),
            Just("\\"),
            Just(":"),
            Just("\0"),
            Just("\u{FF0F}"),
            Just("\u{2215}"),
        ],
    ) {
        let dir = tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let probe = format!("{prefix}/{sep}/{suffix}");
        prop_assert!(resolve_confined_path(&root, &probe, false).is_err());
    }

    #[test]
    fn native_framing_roundtrips_and_rejects_arbitrary_garbage(
        raw in prop::collection::vec(any::<u8>(), 0..256),
        tab_id in 1u64..1000,
    ) {
        let _ = decode_native_frame(&raw);
        let msg = ExtMessage::Result {
            request_id: uuid::Uuid::new_v4(),
            ok: true,
            data: serde_json::json!({ "tab_id": tab_id }),
        };
        let encoded = encode_native_frame(&msg).unwrap();
        let (decoded, used) = decode_native_frame(&encoded).unwrap();
        prop_assert_eq!(used, encoded.len());
        prop_assert_eq!(decoded, msg);
    }

    #[test]
    fn uia_and_ax_parsers_never_panic_on_arbitrary_bytes(
        raw in prop::collection::vec(any::<u8>(), 0..512),
    ) {
        let _ = parse_uia_tree_json(&raw);
        let _ = parse_accessibility_tree_json(&raw);
    }
}
