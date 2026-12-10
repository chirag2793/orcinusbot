use std::fmt;
use std::fs;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use ed25519_dalek::SigningKey;
use tempfile::tempdir;
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt};
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings};
use uggla_extdriver::{
    ExtActionKind, ExtApprovalGate, ExtDecision, ExtMessage, NativeMessagingHost, PairingRegistry,
};
use uggla_localpc::{
    ApprovalDecision, ConsentAction, ConsentVerifier, GrantMode, LocalPcEngine, LocalPcOpRequest,
    RootGrant,
};
use uuid::Uuid;

#[derive(Clone, Default)]
struct LogCapture(Arc<Mutex<String>>);

impl<S: Subscriber> Layer<S> for LogCapture {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        struct V<'a>(&'a mut String);
        impl tracing::field::Visit for V<'_> {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
                use std::fmt::Write;
                let _ = write!(self.0, "{}={:?} ", field.name(), value);
            }
        }
        let mut buf = self.0.lock().unwrap();
        event.record(&mut V(&mut buf));
        buf.push('\n');
    }
}

struct AllowOnce;

#[async_trait]
impl ConsentVerifier for AllowOnce {
    async fn request_approval(&self, _action: &ConsentAction) -> Result<ApprovalDecision, String> {
        Ok(ApprovalDecision::ApprovedOnce)
    }
}

#[async_trait]
impl ExtApprovalGate for AllowOnce {
    async fn approve_action(
        &self,
        _bot_id: Uuid,
        _tab_id: u64,
        _origin: &str,
        _action: ExtActionKind,
    ) -> Result<ExtDecision, String> {
        Ok(ExtDecision::AllowOnce)
    }
}

#[tokio::test]
async fn leak_canaries_011_outside_paths_and_cookies_absent_from_logs_errors_and_audit() {
    let outside_canary = "CANARY_011_OUTSIDE_SECRET_FILE";
    let cookie_canary = "CANARY_011_SESSION_COOKIE_VALUE";
    let profile_canary = "CANARY_011_CHROME_LOGIN_DATA";

    let captured = Arc::new(Mutex::new(String::new()));
    let layer = LogCapture(Arc::clone(&captured));
    let sub = tracing_subscriber::registry().with(layer);
    let _guard = tracing::subscriber::set_default(sub);

    let dir = tempdir().unwrap();
    let outside_dir = tempdir().unwrap();
    let outside_file = outside_dir.path().join(format!("{outside_canary}.txt"));
    fs::write(&outside_file, b"FORBIDDEN_BYTES").unwrap();

    let granted_root = dir.path().join("granted");
    fs::create_dir_all(&granted_root).unwrap();
    fs::write(granted_root.join("safe.txt"), b"ok").unwrap();

    // 1. Local-PC escape + audit path hashing never leaks raw relative or outside paths
    let engine = LocalPcEngine::new(
        [0x91u8; 32],
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            local_pc_enabled: true,
            ..Default::default()
        },
        Arc::new(AllowOnce),
    );
    let gid = Uuid::new_v4();
    engine
        .grant_root(RootGrant::new(gid, Uuid::new_v4(), &granted_root, GrantMode::Read).unwrap())
        .await
        .unwrap();

    let escape_err = engine
        .execute(
            gid,
            LocalPcOpRequest::ReadFile {
                rel_path: format!("../{outside_canary}.txt"),
                max_bytes: 256,
            },
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(!escape_err.contains(outside_canary));
    assert!(!escape_err.contains("FORBIDDEN_BYTES"));

    engine
        .execute(
            gid,
            LocalPcOpRequest::ReadFile {
                rel_path: "safe.txt".into(),
                max_bytes: 256,
            },
        )
        .await
        .unwrap();
    let audit_json = serde_json::to_string(&engine.audit_log().await).unwrap();
    assert!(!audit_json.contains("safe.txt"));
    assert!(!audit_json.contains(outside_canary));

    // 2. Extension bridge blocks cookie/profile payloads and never echoes canary secrets
    let ext_key = SigningKey::from_bytes(&[0x92u8; 32]);
    let registry = PairingRegistry::new(["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string()]);
    registry
        .create_challenge(Uuid::new_v4(), "PAIR99".into(), 300, Utc::now())
        .await;
    let paired = registry
        .complete_pairing(
            "PAIR99",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "chrome",
            ext_key.verifying_key().as_bytes(),
            Utc::now(),
        )
        .await
        .unwrap();
    let host = NativeMessagingHost::new(
        Arc::clone(&registry),
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            chrome_ext_enabled: true,
            ..Default::default()
        },
        Arc::new(AllowOnce),
    );
    let resp = host
        .handle_message(ExtMessage::Act {
            request_id: Uuid::new_v4(),
            pairing_id: paired.id,
            tab_id: 7,
            origin: "https://app.example.com".into(),
            action: ExtActionKind::ReadSelection,
            payload: serde_json::json!({
                "query": format!("document.cookie={cookie_canary}; path={profile_canary}")
            }),
        })
        .await;
    let resp_json = serde_json::to_string(&resp).unwrap();
    assert!(!resp_json.contains(cookie_canary));
    assert!(!resp_json.contains(profile_canary));
    assert!(!format!("{paired:?}").contains(cookie_canary));

    let logs = captured.lock().unwrap();
    for canary in [outside_canary, cookie_canary, profile_canary] {
        assert!(!logs.contains(canary), "canary {canary} leaked in logs");
    }
}
