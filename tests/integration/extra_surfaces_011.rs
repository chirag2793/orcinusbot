use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use chrono::Utc;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::json;
use tempfile::tempdir;
use tokio::net::TcpListener;
use uggla_agent::{
    AgentError, ApiState, AuthPrincipal, GovernanceHandles, PolicyLockState, StaticTokenVerifier,
    ToolExecutor, ToolOutput, WsHub, build_governed_api_router,
};
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings, Surface, may_enable};
use uggla_core::{Edition, OrgId, OrgResidency, SandboxId, SubjectId};
use uggla_extdriver::{
    ExtActionKind, ExtApprovalGate, ExtDecision, ExtMessage, NativeMessagingHost, PairingRegistry,
};
use uggla_guest_macos::{
    APPLE_EULA_MAX_VMS, HostArchProbe, MacosGuestBackend, MacosHardwareError,
    parse_accessibility_tree_json, verify_apple_silicon_host,
};
use uggla_guest_windows::{WindowsGuestBackend, parse_uia_tree_json};
use uggla_llm::{PriceTable, ProviderKind, ToolCall, ToolDefinition};
use uggla_sandbox::driver::{DriverError, SandboxDriver, SandboxQuota, SandboxSpec};
use uggla_sandbox::drivers::hyperv_windows::WindowsGuestDriver;
use uggla_sandbox::drivers::vz_macos::MacosGuestDriver;
use uggla_sandbox::egress::EgressPolicyConfig;
use uggla_store::{BotRecord, BotState, Store};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use uggla_stt::engine::{HostGpuAccelMode, HostGpuSttConfig};
use uuid::Uuid;
use zeroize::Zeroizing;

struct NoopTestTools;

#[async_trait]
impl ToolExecutor for NoopTestTools {
    fn definitions(&self) -> Vec<ToolDefinition> {
        Vec::new()
    }

    fn is_idempotent(&self, _tool_name: &str) -> bool {
        false
    }

    async fn execute(&self, call: &ToolCall, _k: &str) -> Result<ToolOutput, AgentError> {
        Err(AgentError::ToolFailed(format!(
            "unexpected tool {}",
            call.name
        )))
    }
}

struct AllowOnceExtGate;

#[async_trait]
impl ExtApprovalGate for AllowOnceExtGate {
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

fn guest_test_spec(workspace: PathBuf, chan: PathBuf) -> SandboxSpec {
    SandboxSpec {
        sandbox_id: SandboxId::new(),
        bot_id: Uuid::new_v4(),
        image: "uggla/native-guest:0.11.0".into(),
        workspace_dir: workspace,
        channel_dir: chan,
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 9200)),
        egress_policy: EgressPolicyConfig::default(),
        start_token: [0x44u8; 32],
        quotas: SandboxQuota::default(),
    }
}

async fn run_native_guest_conformance<D: SandboxDriver>(
    driver: &D,
    workspace: PathBuf,
    chan: PathBuf,
    expected_prefix: &str,
) {
    let spec = guest_test_spec(workspace, chan);
    let sbx = spec.sandbox_id;

    driver.create(spec).await.unwrap();
    driver.start(sbx).await.unwrap();

    driver
        .put_file(sbx, "hello.txt", b"uggla-011")
        .await
        .unwrap();
    assert_eq!(
        driver.get_file(sbx, "hello.txt").await.unwrap(),
        b"uggla-011"
    );
    assert!(driver.get_file(sbx, "../etc/passwd").await.is_err());

    let out = driver
        .exec(sbx, "whoami", &[], BTreeMap::new(), None, 1000, None)
        .await
        .unwrap();
    assert_eq!(out.exit_code, 0);
    assert!(String::from_utf8_lossy(&out.stdout).starts_with(expected_prefix));

    let mut bad_env = BTreeMap::new();
    bad_env.insert("OPENAI_API_KEY".into(), "sk-test".into());
    assert!(matches!(
        driver
            .exec(sbx, "env", &[], bad_env, None, 1000, None)
            .await,
        Err(DriverError::SecretEnvRejected(_))
    ));

    assert!(driver.health(sbx).await.unwrap().disk_free_bytes > 0);
    assert!(
        driver
            .screenshot(sbx)
            .await
            .unwrap()
            .starts_with(b"\x89PNG")
    );

    driver.stop(sbx).await.unwrap();
    driver.destroy(sbx).await.unwrap();
    assert!(driver.health(sbx).await.is_err());
}

#[tokio::test]
async fn t001_api_driver_and_extension_enforce_policy_lock_and_default_off() {
    let dir = tempdir().unwrap();
    let grant_dir = dir.path().join("granted");
    std::fs::create_dir_all(&grant_dir).unwrap();

    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("api011.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x11u8; 32])),
            audit_kek: Some([0x12u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();

    let org = OrgId::new();
    let subject = SubjectId::new();
    let bot_id = Uuid::new_v4();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org).await.unwrap();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id: org,
            name: "surfaces-bot".into(),
            owner_subject: subject,
            config: json!({}),
            state: BotState::Active,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        })
        .await
        .unwrap();

    let lock = EnterprisePolicyLock {
        disable_local_pc: true,
        disable_chrome_ext: true,
        require_verified_marketplace: false,
        disable_cloud_stt: false,
        disable_windows_guest: true,
        disable_macos_guest: true,
        disable_guest_gpu: true,
    };

    let mut verifier = StaticTokenVerifier::new();
    verifier.insert(
        "tok-011",
        AuthPrincipal {
            subject_id: subject,
            org_id: org,
            residency: OrgResidency::Eu,
        },
    );
    let state = ApiState {
        store: Arc::clone(&store) as Arc<dyn Store>,
        edition: Edition::Local,
        provider: Arc::new(uggla_llm::FakeProvider::new(None)),
        tools: Arc::new(NoopTestTools),
        default_provider_kind: ProviderKind::Fake,
        price_table: PriceTable::embedded_v1(),
        auth: Arc::new(verifier),
        allowed_origins: vec!["http://127.0.0.1".into()],
        ws_hub: Arc::new(WsHub::default()),
        run_cancels: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
    };
    let gov = Arc::new(GovernanceHandles::new(false).with_policy_lock(lock));
    let router = build_governed_api_router(state, gov);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::new();
    let base = format!("http://{addr}");

    // Default-off verified via /v1/policy/lock
    let lock_state: PolicyLockState = client
        .get(format!("{base}/v1/policy/lock"))
        .bearer_auth("tok-011")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!lock_state.settings.local_pc_enabled);
    assert!(!lock_state.settings.chrome_ext_enabled);
    assert!(!lock_state.settings.windows_guest_enabled);
    assert!(!lock_state.settings.macos_guest_enabled);
    assert!(!lock_state.settings.guest_gpu_enabled);

    // Every locked surface enable attempt returns 403 Forbidden
    for surface in [
        "local_pc",
        "chrome_ext",
        "windows_guest",
        "macos_guest",
        "guest_gpu",
    ] {
        let resp = client
            .post(format!("{base}/v1/surfaces/enable"))
            .bearer_auth("tok-011")
            .json(&json!({ "bot_id": bot_id, "surface": surface, "enabled": true }))
            .send()
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "surface {surface} not blocked"
        );
    }

    // Granting local-pc root & pairing extension fail closed when locked
    let root_resp = client
        .post(format!("{base}/v1/bots/{bot_id}/local-pc/roots"))
        .bearer_auth("tok-011")
        .json(&json!({ "root_path": grant_dir.to_string_lossy(), "mode": "read" }))
        .send()
        .await
        .unwrap();
    assert_eq!(root_resp.status(), StatusCode::FORBIDDEN);

    let ext_resp = client
        .post(format!("{base}/v1/bots/{bot_id}/extension/pairings"))
        .bearer_auth("tok-011")
        .json(&json!({
            "extension_id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "browser": "chrome",
            "public_key_hex": hex::encode([0x11u8; 32])
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(ext_resp.status(), StatusCode::FORBIDDEN);

    // Central may_enable agrees across all surfaces
    for s in [
        Surface::LocalPc,
        Surface::ChromeExt,
        Surface::WindowsGuest,
        Surface::MacosGuest,
        Surface::GuestGpu,
    ] {
        assert!(may_enable(&lock, s).is_err());
    }

    // Native guest drivers fail closed when locked
    let win_drv = WindowsGuestDriver::new(
        "WinTest".into(),
        lock,
        true,
        true,
        WindowsGuestBackend::new(),
    );
    assert!(
        win_drv
            .create(guest_test_spec(dir.path().join("w"), dir.path().join("wc")))
            .await
            .is_err()
    );

    let mac_drv = MacosGuestDriver::new(
        "uggla-vz-helper".into(),
        lock,
        true,
        true,
        MacosGuestBackend::new(),
    );
    assert!(
        mac_drv
            .create(guest_test_spec(dir.path().join("m"), dir.path().join("mc")))
            .await
            .is_err()
    );

    // Extension handshake fails closed when locked
    let ext_key = SigningKey::from_bytes(&[0x22u8; 32]);
    let registry = PairingRegistry::new(["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string()]);
    let host = NativeMessagingHost::new(
        Arc::clone(&registry),
        lock,
        LocalSurfaceSettings {
            chrome_ext_enabled: true,
            ..Default::default()
        },
        Arc::new(AllowOnceExtGate),
    );
    let pid = Uuid::new_v4();
    let nonce = hex::encode([0x10u8; 8]);
    let sig = ext_key.sign(format!("{pid}:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:{nonce}").as_bytes());
    let hello = host
        .handle_message(ExtMessage::Hello {
            protocol_version: 1,
            pairing_id: pid,
            extension_id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            nonce_hex: nonce,
            signature_hex: hex::encode(sig.to_bytes()),
        })
        .await;
    assert!(matches!(hello, ExtMessage::Error { ref code, .. } if code == "policy_locked"));
}

#[tokio::test]
async fn t014_host_stt_gpu_stays_outside_guests_even_when_guest_gpu_locked() {
    let cfg = HostGpuSttConfig::host_accelerated(0);
    assert_eq!(cfg.mode, HostGpuAccelMode::HostGpuStt);
    assert!(!cfg.enters_guest_sandbox);
    cfg.validate().unwrap();

    let mut invalid = cfg.clone();
    invalid.enters_guest_sandbox = true;
    assert!(invalid.validate().is_err());
}

#[tokio::test]
async fn t015_t016_t017_native_windows_and_macos_guests_pass_conformance_and_gates() {
    let dir = tempdir().unwrap();
    let unlocked = EnterprisePolicyLock::default();

    // 1. Windows guest requires explicit opt-in & user-supplied licence
    let win_no_lic = WindowsGuestDriver::new(
        "UgglaWin".into(),
        unlocked,
        true,
        false,
        WindowsGuestBackend::new(),
    );
    assert!(
        win_no_lic
            .create(guest_test_spec(
                dir.path().join("w0"),
                dir.path().join("wc0")
            ))
            .await
            .is_err()
    );

    let win_drv = WindowsGuestDriver::new(
        "UgglaWin".into(),
        unlocked,
        true,
        true,
        WindowsGuestBackend::new(),
    );
    run_native_guest_conformance(
        &win_drv,
        dir.path().join("win_ws"),
        dir.path().join("win_ch"),
        "windows:",
    )
    .await;

    // UIA tree snapshot parsing
    let uia_snap = parse_uia_tree_json(
        br#"{"window_id":"notepad.exe","snapshot_version":1,"root":{"automation_id":1,"control_type":"Window","name":"Notepad","interactive":false,"children":[{"automation_id":2,"control_type":"Button","name":"Save","interactive":true}]}}"#,
    )
    .unwrap();
    assert_eq!(uia_snap.nodes.len(), 2);

    // 2. macOS guest refuses non-Apple hardware, enforces EULA <= 2 VMs, and passes conformance
    assert!(matches!(
        verify_apple_silicon_host(&HostArchProbe {
            os: "linux".into(),
            arch: "x86_64".into(),
            is_apple_hardware: false,
        }),
        Err(MacosHardwareError::NonAppleSiliconHost { .. })
    ));
    assert!(
        verify_apple_silicon_host(&HostArchProbe {
            os: "macos".into(),
            arch: "aarch64".into(),
            is_apple_hardware: true,
        })
        .is_ok()
    );

    let mac_non_apple = MacosGuestDriver::new(
        "uggla-vz-helper".into(),
        unlocked,
        true,
        false,
        MacosGuestBackend::new(),
    );
    assert!(
        mac_non_apple
            .create(guest_test_spec(
                dir.path().join("m0"),
                dir.path().join("mc0")
            ))
            .await
            .is_err()
    );

    let mac_drv = MacosGuestDriver::new(
        "uggla-vz-helper".into(),
        unlocked,
        true,
        true,
        MacosGuestBackend::new(),
    );
    run_native_guest_conformance(
        &mac_drv,
        dir.path().join("mac_ws"),
        dir.path().join("mac_ch"),
        "macos:",
    )
    .await;

    // Apple EULA <= 2 concurrent VMs check
    let mac_eula_drv = MacosGuestDriver::new(
        "uggla-vz-helper".into(),
        unlocked,
        true,
        true,
        MacosGuestBackend::new(),
    );
    for idx in 0..APPLE_EULA_MAX_VMS {
        mac_eula_drv
            .create(guest_test_spec(
                dir.path().join(format!("eula_ws_{idx}")),
                dir.path().join(format!("eula_ch_{idx}")),
            ))
            .await
            .unwrap();
    }
    assert!(
        mac_eula_drv
            .create(guest_test_spec(
                dir.path().join("eula_ws_over"),
                dir.path().join("eula_ch_over")
            ))
            .await
            .is_err(),
        "3rd concurrent macOS VM must be refused per Apple EULA"
    );

    // Accessibility tree snapshot parsing
    let ax_snap = parse_accessibility_tree_json(
        br#"{"app_bundle_id":"com.apple.TextEdit","snapshot_version":1,"root":{"element_id":1,"ax_role":"AXWindow","ax_title":"Untitled","interactive":false,"children":[{"element_id":2,"ax_role":"AXButton","ax_title":"Close","interactive":true}]}}"#,
    )
    .unwrap();
    assert_eq!(ax_snap.nodes.len(), 2);
}
