use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use orcinus_core::{OrgId, OrgResidency, SandboxId};
use orcinus_guest::{GuestConfig, serve_channel};
use orcinus_sandbox::container::ContainerDriver;
use orcinus_sandbox::derived_creds::{DerivedCredentialAuthority, DerivedCredentialClaims};
use orcinus_sandbox::driver::{SandboxQuota, SandboxSpec};
use orcinus_sandbox::egress::EgressPolicyConfig;
use orcinus_sandbox::protocol::{
    Frame, Message, PROTO_VERSION, read_frame, verify_hello_mac, write_frame,
};
use orcinus_store::Store;
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use secrecy::SecretString;
use uuid::Uuid;
use zeroize::Zeroizing;

#[tokio::test]
async fn sc007_no_provider_keys_in_sandbox_filesystem_env_or_derived_creds() {
    let canaries = [
        "sk-canary-openai-provider-key-719283",
        "sk-ant-canary-anthropic-provider-key-495812",
        "AIzaCanaryGeminiProviderKey883920",
    ];

    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("control_plane.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x61u8; 32])),
            audit_kek: Some([0x62u8; 32]),
            max_connections: 2,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let org_id = orcinus_core::LOCAL_ORG_ID;
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();

    // Seed provider API keys into control-plane encrypted provider_connections
    for (idx, canary) in canaries.iter().enumerate() {
        scope
            .provider_connections()
            .upsert_encrypted(
                Uuid::new_v4(),
                match idx {
                    0 => "openai",
                    1 => "anthropic",
                    _ => "gemini",
                },
                None,
                Some(&SecretString::from((*canary).to_string())),
                "interim-kek-v1",
                Some("prod-key"),
            )
            .await
            .unwrap();
    }

    // Boot sandbox workspace + container spec + derived credential + guest process
    let sandbox_ws = dir.path().join("sandbox_workspace");
    std::fs::create_dir_all(&sandbox_ws).unwrap();
    let sandbox_id = SandboxId::new();
    let start_token = [0x63u8; 32];

    let cred_auth = DerivedCredentialAuthority::new([0x64u8; 32]);
    let derived_tok = cred_auth
        .issue(&DerivedCredentialClaims {
            token_id: Uuid::new_v4(),
            org_id: OrgId::new(),
            bot_id: Uuid::new_v4(),
            sandbox_id,
            scopes: vec!["platform:artifacts:write".into()],
            issued_at_unix: 1000,
            expires_at_unix: 1600,
        })
        .unwrap();
    std::fs::write(sandbox_ws.join("platform.token"), &derived_tok).unwrap();

    let spec = SandboxSpec {
        sandbox_id,
        bot_id: Uuid::new_v4(),
        image: "orcinusbot/guest:s1".into(),
        workspace_dir: sandbox_ws.clone(),
        channel_dir: dir.path().join("chan"),
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 8888)),
        egress_policy: EgressPolicyConfig::default(),
        start_token,
        quotas: SandboxQuota::default(),
    };
    let container_cfg = ContainerDriver::build_container_config(&spec);
    let container_env_joined = container_cfg.env.unwrap_or_default().join("\n");

    let (mut host_io, guest_io) = tokio::io::duplex(64 * 1024);
    let ws_clone = sandbox_ws.clone();
    tokio::spawn(async move {
        let _ = serve_channel(
            guest_io,
            GuestConfig {
                sandbox_id,
                start_token,
                channel_socket: PathBuf::from("/unused"),
                workspace_root: ws_clone,
            },
        )
        .await;
    });
    let hello = read_frame(&mut host_io).await.unwrap();
    if let Message::Hello {
        sandbox_id: gid,
        nonce,
        mac,
        ..
    } = hello.message
    {
        assert!(verify_hello_mac(&start_token, gid, &nonce, &mac));
    }
    write_frame(
        &mut host_io,
        &Frame {
            id: 0,
            message: Message::HelloAck {
                proto_version: PROTO_VERSION,
            },
        },
    )
    .await
    .unwrap();
    write_frame(
        &mut host_io,
        &Frame {
            id: 1,
            message: Message::Exec {
                cmd: "env".into(),
                args: vec![],
                env: BTreeMap::new(),
                cwd: None,
                timeout_ms: 2000,
                stdin: None,
            },
        },
    )
    .await
    .unwrap();
    let guest_env = match read_frame(&mut host_io).await.unwrap().message {
        Message::Telemetry { .. } => read_frame(&mut host_io).await.unwrap().message,
        other => other,
    };
    let guest_env_text = match guest_env {
        Message::ExecResult(res) => String::from_utf8_lossy(&res.stdout).into_owned(),
        other => panic!("expected ExecResult, got {other:?}"),
    };

    // Walk every file inside sandbox filesystem + env strings and verify 0 canary leaks
    let mut fs_blobs = Vec::new();
    for entry in std::fs::read_dir(&sandbox_ws).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            fs_blobs.push(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned());
        }
    }

    for canary in canaries {
        assert!(!container_env_joined.contains(canary));
        assert!(!guest_env_text.contains(canary));
        assert!(!derived_tok.contains(canary));
        for content in &fs_blobs {
            assert!(
                !content.contains(canary),
                "sandbox file leaked provider canary!"
            );
        }
    }
}
