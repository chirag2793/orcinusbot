use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use chrono::Utc;
use ed25519_dalek::{Signer, SigningKey};
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings};
use uggla_extdriver::{
    ExtActionKind, ExtApprovalGate, ExtDecision, ExtMessage, NativeMessagingHost, PairingRegistry,
    audit_manifest_permissions, decode_native_frame, encode_native_frame,
    is_valid_chrome_extension_id,
};
use uuid::Uuid;

struct StaticExtApprover(ExtDecision);

#[async_trait]
impl ExtApprovalGate for StaticExtApprover {
    async fn approve_action(
        &self,
        _bot_id: Uuid,
        _tab_id: u64,
        _origin: &str,
        _action: ExtActionKind,
    ) -> Result<ExtDecision, String> {
        Ok(self.0)
    }
}

const PINNED_EXT_ID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[tokio::test]
async fn pairing_wrong_ext_id_handshake_revoke_and_no_cookie_access() {
    let ext_key = SigningKey::from_bytes(&[0x31u8; 32]);
    let registry = PairingRegistry::new([PINNED_EXT_ID.to_string()]);
    let host = NativeMessagingHost::new(
        Arc::clone(&registry),
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            chrome_ext_enabled: true,
            ..Default::default()
        },
        Arc::new(StaticExtApprover(ExtDecision::AllowOnce)),
    );

    let bot_id = Uuid::new_v4();
    let now = Utc::now();
    registry
        .create_challenge(bot_id, "PAIR-1234".into(), 300, now)
        .await;

    // 1. Wrong extension ID rejected before consuming challenge or pairing
    let bad_pair = host
        .handle_message(ExtMessage::Pair {
            pairing_code: "PAIR-1234".into(),
            extension_id: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            browser: "chrome".into(),
            public_key_hex: hex::encode(ext_key.verifying_key().to_bytes()),
        })
        .await;
    assert!(matches!(
        bad_pair,
        ExtMessage::Error { ref code, .. } if code == "unauthorized_extension_id"
    ));

    // 2. Valid pinned extension ID pairs successfully
    let pair_ack = host
        .handle_message(ExtMessage::Pair {
            pairing_code: "PAIR-1234".into(),
            extension_id: PINNED_EXT_ID.into(),
            browser: "chrome".into(),
            public_key_hex: hex::encode(ext_key.verifying_key().to_bytes()),
        })
        .await;
    let pairing_id = match pair_ack {
        ExtMessage::PairAck {
            pairing_id,
            bot_id: ack_bot,
        } => {
            assert_eq!(ack_bot, bot_id);
            pairing_id
        }
        other => panic!("expected PairAck, got {other:?}"),
    };

    // 3. Handshake succeeds with valid signature, blocked when policy lock enabled
    let nonce = hex::encode([0x77u8; 16]);
    let sig = ext_key.sign(format!("{pairing_id}:{PINNED_EXT_ID}:{nonce}").as_bytes());
    let hello_ack = host
        .handle_message(ExtMessage::Hello {
            protocol_version: 1,
            pairing_id,
            extension_id: PINNED_EXT_ID.into(),
            nonce_hex: nonce.clone(),
            signature_hex: hex::encode(sig.to_bytes()),
        })
        .await;
    assert!(matches!(hello_ack, ExtMessage::HelloAck { .. }));

    // 4. Cookie / profile access attempts are rejected even when paired and approved
    for (origin, payload) in [
        ("chrome://settings", serde_json::json!({})),
        (
            "file:///home/user/.config/google-chrome/Default/Cookies",
            serde_json::json!({}),
        ),
        (
            "https://example.com",
            serde_json::json!({ "script": "return document.cookie" }),
        ),
        (
            "https://example.com",
            serde_json::json!({ "api": "chrome.cookies.getAll" }),
        ),
    ] {
        let resp = host
            .handle_message(ExtMessage::Act {
                request_id: Uuid::new_v4(),
                pairing_id,
                tab_id: 1,
                origin: origin.into(),
                action: ExtActionKind::ReadSelection,
                payload,
            })
            .await;
        assert!(
            matches!(resp, ExtMessage::Error { ref code, .. } if code == "forbidden_cookie_or_profile"),
            "cookie/profile probe unexpectedly succeeded: {resp:?}"
        );
    }

    // 5. Valid action succeeds
    let ok_resp = host
        .handle_message(ExtMessage::Act {
            request_id: Uuid::new_v4(),
            pairing_id,
            tab_id: 42,
            origin: "https://docs.example.com".into(),
            action: ExtActionKind::SnapshotTab,
            payload: serde_json::json!({}),
        })
        .await;
    assert!(matches!(ok_resp, ExtMessage::Result { ok: true, .. }));

    // 6. Native framing roundtrip
    let framed = encode_native_frame(&ok_resp).unwrap();
    let (decoded, consumed) = decode_native_frame(&framed).unwrap();
    assert_eq!(consumed, framed.len());
    assert_eq!(decoded, ok_resp);

    // 7. Instant revoke stops actions <= 1 s
    let t0 = Instant::now();
    let rev = host
        .handle_message(ExtMessage::Revoke {
            pairing_id,
            reason: "user_revoked".into(),
        })
        .await;
    assert!(matches!(rev, ExtMessage::Revoke { .. }));
    assert!(t0.elapsed().as_secs_f64() < 1.0);

    let after_revoke = host
        .handle_message(ExtMessage::Act {
            request_id: Uuid::new_v4(),
            pairing_id,
            tab_id: 42,
            origin: "https://docs.example.com".into(),
            action: ExtActionKind::Click,
            payload: serde_json::json!({"selector": "#ok"}),
        })
        .await;
    assert!(matches!(
        after_revoke,
        ExtMessage::Error { ref code, .. } if code == "revoked"
    ));

    // 8. EnterprisePolicyLock blocks handshake even if locally enabled
    let host_locked = NativeMessagingHost::new(
        Arc::clone(&registry),
        EnterprisePolicyLock {
            disable_chrome_ext: true,
            ..Default::default()
        },
        LocalSurfaceSettings {
            chrome_ext_enabled: true,
            ..Default::default()
        },
        Arc::new(StaticExtApprover(ExtDecision::AllowOnce)),
    );
    let locked_resp = host_locked
        .handle_message(ExtMessage::Hello {
            protocol_version: 1,
            pairing_id,
            extension_id: PINNED_EXT_ID.into(),
            nonce_hex: nonce,
            signature_hex: hex::encode(sig.to_bytes()),
        })
        .await;
    assert!(matches!(
        locked_resp,
        ExtMessage::Error { ref code, .. } if code == "policy_locked"
    ));
}

#[test]
fn checked_in_mv3_manifest_passes_permission_audit_and_rejects_creep() {
    assert!(is_valid_chrome_extension_id(PINNED_EXT_ID));
    assert!(!is_valid_chrome_extension_id("not-valid-ext-id"));

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let manifest_raw = fs::read_to_string(root.join("apps/chrome-extension/manifest.json"))
        .expect("read manifest.json");
    let manifest: serde_json::Value = serde_json::from_str(&manifest_raw).unwrap();
    audit_manifest_permissions(&manifest).expect("checked-in MV3 manifest must pass audit");

    // Permission creep (cookies / webRequest / blanket host_permissions) must fail lint
    let mut bad_cookies = manifest.clone();
    bad_cookies["permissions"] = serde_json::json!(["activeTab", "cookies"]);
    assert!(audit_manifest_permissions(&bad_cookies).is_err());

    let mut bad_hosts = manifest.clone();
    bad_hosts["host_permissions"] = serde_json::json!(["<all_urls>"]);
    assert!(audit_manifest_permissions(&bad_hosts).is_err());
}
