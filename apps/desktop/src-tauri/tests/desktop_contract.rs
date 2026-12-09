use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use chrono::{Duration, Utc};
use ed25519_dalek::{SigningKey, VerifyingKey};
use orcinus_core::policy::{EnterprisePolicyLock, Surface};
use orcinus_core::{OrgId, OrgResidency};
use orcinus_desktop::codesign::{
    CodesignError, CodesignProvider, SigningCredentials, validate_signing_gate,
};
use orcinus_desktop::hotkeys::{
    HotkeyBinding, HotkeyPlatform, HotkeyResult, register_global_hotkey,
};
use orcinus_desktop::ipc::{
    IpcAuthGuard, IpcError, IpcRequest, IpcTransportConfig, bind_ipc_listener,
    is_secret_bearing_command, verify_windows_pipe_sddl,
};
use orcinus_desktop::policy_lock::{PolicyLockClient, PolicyLockError, sign_policy_document};
use orcinus_desktop::tray::{TrayController, TrayStatus};
use orcinus_desktop::updater::{
    BootOutcome, UpdateManifest, UpdaterEngine, UpdaterError, sign_update_manifest,
};
use orcinus_store::{PolicyLockStateRecord, Store, UpdateChannel};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

async fn open_test_store() -> (tempfile::TempDir, SqliteStore, OrgId) {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("desktop.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x33u8; 32])),
        audit_kek: Some([0x44u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org = OrgId::new();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    (dir, store, org)
}

#[test]
fn ipc_auth_rejects_bad_token_origin_host_and_secret_commands() {
    let guard = IpcAuthGuard::new([0x5Au8; 32]);
    let valid_token = hex::encode([0x5Au8; 32]);

    let ok_req = IpcRequest {
        command: "get_health".into(),
        origin: Some("tauri://localhost".into()),
        host: Some("tauri.localhost".into()),
        bearer_token: valid_token.clone(),
        payload: serde_json::json!({}),
    };
    assert!(guard.authorize(&ok_req).is_ok());

    // Wrong token rejected
    let bad_tok = IpcRequest {
        bearer_token: hex::encode([0x00u8; 32]),
        ..ok_req.clone()
    };
    assert!(matches!(
        guard.authorize(&bad_tok),
        Err(IpcError::Unauthorized)
    ));

    // Untrusted Origin rejected
    let bad_origin = IpcRequest {
        origin: Some("https://evil.example.com".into()),
        ..ok_req.clone()
    };
    assert!(matches!(
        guard.authorize(&bad_origin),
        Err(IpcError::ForbiddenOrigin(_))
    ));

    // Untrusted Host (DNS rebinding) rejected
    let bad_host = IpcRequest {
        host: Some("rebind.attacker.local".into()),
        ..ok_req.clone()
    };
    assert!(matches!(
        guard.authorize(&bad_host),
        Err(IpcError::ForbiddenHost(_))
    ));

    // Secret-bearing commands explicitly denied over IPC
    for forbidden in [
        "get_secret",
        "read_secret_value",
        "export_vault_dek",
        "dump_credentials",
    ] {
        assert!(is_secret_bearing_command(forbidden));
        let sec_req = IpcRequest {
            command: forbidden.into(),
            ..ok_req.clone()
        };
        assert!(matches!(
            guard.authorize(&sec_req),
            Err(IpcError::ForbiddenCommand(_))
        ));
    }

    // Named Pipe SDDL rejects world/everyone ACE and accepts owner-only SDDL
    assert!(verify_windows_pipe_sddl("D:P(A;;GA;;;OW)").is_ok());
    assert!(verify_windows_pipe_sddl("D:(A;;GA;;;WD)").is_err());
    assert!(verify_windows_pipe_sddl("P(A;;GA;;;OW)").is_err());
    assert!(verify_windows_pipe_sddl("D:P(A;;GA;;;LC)").is_err());
    assert!(!is_secret_bearing_command("get_health"));
    assert!(matches!(
        guard.authorize(&IpcRequest {
            command: "unknown_cmd".into(),
            ..ok_req
        }),
        Err(IpcError::UnknownCommand(_))
    ));
}

#[tokio::test]
async fn codesign_and_loopback_ipc_enforce_fail_closed_gates() {
    assert!(matches!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::DryRunTestCert,
            &SigningCredentials::default(),
        ),
        Err(CodesignError::FailClosedOnStable)
    ));
    assert!(matches!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::AppleDeveloperIdNotary,
            &SigningCredentials::default(),
        ),
        Err(CodesignError::MissingCredentials(_))
    ));
    assert!(matches!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::LinuxDebGpgOrSigstore,
            &SigningCredentials::default(),
        ),
        Err(CodesignError::MissingCredentials(_))
    ));
    assert!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::AzureTrustedSigning,
            &SigningCredentials {
                azure_endpoint_configured: true,
                apple_notary_configured: true,
                sigstore_configured: true,
            },
        )
        .is_ok()
    );
    assert!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::AppleDeveloperIdNotary,
            &SigningCredentials {
                azure_endpoint_configured: false,
                apple_notary_configured: true,
                sigstore_configured: false,
            },
        )
        .is_ok()
    );
    assert!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::LinuxDebGpgOrSigstore,
            &SigningCredentials {
                azure_endpoint_configured: false,
                apple_notary_configured: false,
                sigstore_configured: true,
            },
        )
        .is_ok()
    );
    assert!(
        validate_signing_gate(
            UpdateChannel::Beta,
            CodesignProvider::LinuxDebGpgOrSigstore,
            &SigningCredentials::default(),
        )
        .is_ok()
    );

    let handle = bind_ipc_listener(
        &IpcTransportConfig::LoopbackTokenized {
            addr: ([127, 0, 0, 1], 0).into(),
        },
        [0x11u8; 32],
    )
    .await
    .unwrap();
    handle.abort();

    assert!(matches!(
        validate_signing_gate(
            UpdateChannel::Stable,
            CodesignProvider::AzureTrustedSigning,
            &SigningCredentials::default(),
        ),
        Err(CodesignError::MissingCredentials(_))
    ));
}

async fn exchange(addr: std::net::SocketAddr, line: &[u8]) -> String {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    // The server may close early on an oversized request.
    let _ = stream.write_all(line).await;
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply).await;
    reply
}

#[tokio::test]
async fn ipc_never_leaves_loopback_and_refuses_what_it_cannot_serve() {
    for addr in [([0, 0, 0, 0], 0), ([192, 0, 2, 1], 0)] {
        let refused = bind_ipc_listener(
            &IpcTransportConfig::LoopbackTokenized { addr: addr.into() },
            [0x11u8; 32],
        )
        .await;
        assert!(matches!(refused, Err(IpcError::NotLoopback(_))));
    }

    // A valid pipe ACL must not look like a working listener.
    let pipe = bind_ipc_listener(
        &IpcTransportConfig::WindowsNamedPipe {
            name: r"\\.\pipe\orcinus".into(),
            sddl: "D:P(A;;GA;;;OW)".into(),
        },
        [0x11u8; 32],
    )
    .await;
    assert!(matches!(pipe, Err(IpcError::Io(_))));

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let handle = bind_ipc_listener(
        &IpcTransportConfig::LoopbackTokenized { addr },
        [0x11u8; 32],
    )
    .await
    .unwrap();

    let request = serde_json::to_string(&IpcRequest {
        command: "list_drafts".into(),
        origin: Some("tauri://localhost".into()),
        host: Some("localhost".into()),
        bearer_token: hex::encode([0x11u8; 32]),
        payload: serde_json::json!({}),
    })
    .unwrap()
        + "\n";
    let reply = exchange(addr, request.as_bytes()).await;
    assert!(reply.contains(r#""handled":"list_drafts""#), "{reply}");
    assert!(
        exchange(addr, b"not json\n")
            .await
            .contains(r#""status":"error""#)
    );
    // An endless request is cut off instead of being buffered.
    let flood = vec![b'a'; 256 * 1024];
    assert!(!exchange(addr, &flood).await.contains(r#""status":"ok""#));
    handle.abort();
}

#[cfg(unix)]
#[tokio::test]
async fn unix_domain_socket_sets_0600_and_serves_safe_commands() {
    let dir = tempdir().unwrap();
    let sock_path = dir.path().join("orcinus-desktop.sock");
    // A socket file left over from a previous launch is replaced.
    fs::write(&sock_path, b"stale").unwrap();
    let cfg = IpcTransportConfig::UnixSocket {
        path: sock_path.clone(),
    };
    let handle = orcinus_desktop::ipc::bind_ipc_listener(&cfg, [0x7Bu8; 32])
        .await
        .unwrap();

    let mode = fs::metadata(&sock_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    // Valid command roundtrip
    let resp = orcinus_desktop::ipc::send_uds_request(
        &sock_path,
        &IpcRequest {
            command: "get_health".into(),
            origin: Some("http://tauri.localhost".into()),
            host: Some("tauri.localhost".into()),
            bearer_token: hex::encode([0x7Bu8; 32]),
            payload: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    assert_eq!(resp.status, "ok");

    // Unauthenticated UDS call denied even though socket is local
    let denied = orcinus_desktop::ipc::send_uds_request(
        &sock_path,
        &IpcRequest {
            command: "get_health".into(),
            origin: Some("http://tauri.localhost".into()),
            host: Some("tauri.localhost".into()),
            bearer_token: "wrong".into(),
            payload: serde_json::json!({}),
        },
    )
    .await
    .unwrap();
    assert_eq!(denied.status, "error");
    handle.abort();
}

#[tokio::test]
async fn policy_lock_verifies_signature_persists_last_good_and_fails_closed_on_expiry() {
    let (_dir, store, org) = open_test_store().await;
    let scope = store.scope(org).await.unwrap();

    let signing = SigningKey::from_bytes(&[0x19u8; 32]);
    let verifying: VerifyingKey = signing.verifying_key();
    let client = PolicyLockClient::new(verifying);

    let now = orcinus_store::audit::normalize_timestamp(Utc::now());
    let lock = EnterprisePolicyLock {
        disable_local_pc: false,
        disable_chrome_ext: true,
        require_verified_marketplace: true,
        disable_cloud_stt: true,
    };
    let doc = sign_policy_document(
        org,
        lock,
        now,
        now + Duration::hours(24),
        "org-k1".into(),
        &signing,
    );

    // Valid doc verified & persisted to SQLite policy_lock_state
    client
        .refresh_and_persist(scope.desktop(), &doc, now)
        .await
        .unwrap();

    // Cloud STT & ChromeExt blocked
    assert!(matches!(
        client
            .check_surface(scope.desktop(), Surface::CloudStt, now)
            .await,
        Err(PolicyLockError::Locked(_))
    ));
    assert!(
        client
            .check_surface(scope.desktop(), Surface::LocalPc, now)
            .await
            .is_ok()
    );

    // Tampered signature rejected without overwriting valid persisted state
    let mut bad_doc = doc.clone();
    bad_doc.lock.disable_cloud_stt = false;
    assert!(matches!(
        client
            .refresh_and_persist(scope.desktop(), &bad_doc, now)
            .await,
        Err(PolicyLockError::InvalidSignature)
    ));

    // Exact boundary at valid_until still succeeds; 1 second after fails closed
    let exact_expiry = now + Duration::hours(24);
    client.verify_document(&doc, exact_expiry).unwrap();
    assert!(
        client
            .check_surface(scope.desktop(), Surface::LocalPc, exact_expiry)
            .await
            .is_ok()
    );
    let expired_at = now + Duration::hours(25);
    assert!(matches!(
        client
            .check_surface(scope.desktop(), Surface::LocalPc, expired_at)
            .await,
        Err(PolicyLockError::GraceExpired)
    ));
}

#[tokio::test]
async fn updater_verifies_ed25519_prevents_downgrade_and_rolls_back_on_health_failure() {
    let (dir, store, org) = open_test_store().await;
    let scope = store.scope(org).await.unwrap();

    let signing = SigningKey::from_bytes(&[0x28u8; 32]);
    let engine = UpdaterEngine::new(signing.verifying_key(), "0.7.0", UpdateChannel::Stable);

    let payload = b"orcinus-bundle-0.7.1-bytes";
    let digest: [u8; 32] = Sha256::digest(payload).into();
    let t1 = Utc::now();

    let m_v71 = sign_update_manifest(
        UpdateManifest {
            version: "0.7.1".into(),
            channel: UpdateChannel::Stable,
            pub_date: t1,
            url: "https://releases.orcinus.io/stable/0.7.1.tar.gz".into(),
            sha256: digest,
            signature: vec![],
        },
        &signing,
    );

    // Reject beta manifest on stable channel
    let beta_manifest = sign_update_manifest(
        UpdateManifest {
            version: "0.7.2-beta.1".into(),
            channel: UpdateChannel::Beta,
            pub_date: t1 + Duration::seconds(10),
            url: "https://releases.orcinus.io/beta/0.7.2-beta.1.tar.gz".into(),
            sha256: digest,
            signature: vec![],
        },
        &signing,
    );
    assert!(matches!(
        engine
            .verify_manifest(scope.desktop(), &beta_manifest)
            .await,
        Err(UpdaterError::ChannelMismatch)
    ));

    // Tampered manifest signature rejected
    let mut tampered = m_v71.clone();
    tampered.url = "https://attacker.example.com/evil.tar.gz".into();
    assert!(matches!(
        engine.verify_manifest(scope.desktop(), &tampered).await,
        Err(UpdaterError::InvalidSignature)
    ));

    // Apply v0.7.1 safely and verify SHA-256 mismatch is refused
    assert!(matches!(
        engine.verify_payload_digest(&m_v71, b"corrupted"),
        Err(UpdaterError::DigestMismatch)
    ));
    engine.verify_payload_digest(&m_v71, payload).unwrap();

    let prev_dir = dir.path().join("bundles/0.7.0");
    let next_dir = dir.path().join("bundles/0.7.1");
    let active_marker = dir.path().join("bundles/ACTIVE");
    fs::create_dir_all(&prev_dir).unwrap();
    fs::create_dir_all(&next_dir).unwrap();
    fs::write(&active_marker, prev_dir.to_string_lossy().as_bytes()).unwrap();

    engine
        .stage_and_record(
            scope.desktop(),
            &m_v71,
            &prev_dir,
            &next_dir,
            &active_marker,
        )
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(&active_marker).unwrap(),
        next_dir.to_string_lossy()
    );

    // Simulate replay of older version or older pub_date -> rejected!
    let downgrade = sign_update_manifest(
        UpdateManifest {
            version: "0.7.1".into(),
            channel: UpdateChannel::Stable,
            pub_date: t1 - Duration::minutes(5),
            url: "https://releases.orcinus.io/stable/0.7.1.tar.gz".into(),
            sha256: digest,
            signature: vec![],
        },
        &signing,
    );
    assert!(matches!(
        engine.verify_manifest(scope.desktop(), &downgrade).await,
        Err(UpdaterError::DowngradeOrReplay(_))
    ));

    // Failed health probe on first launch triggers automatic rollback to previous_bundle_path
    let outcome = engine
        .verify_boot_health_or_rollback(scope.desktop(), &active_marker, false)
        .await
        .unwrap();
    assert_eq!(outcome, BootOutcome::RolledBack);
    assert_eq!(
        fs::read_to_string(&active_marker).unwrap(),
        prev_dir.to_string_lossy()
    );

    // Regression below persisted last_manifest_version ("0.7.2" > current "0.7.0", but < last "0.7.3") fails
    scope
        .desktop()
        .upsert_update_state(orcinus_store::UpdateStateRecord {
            channel: UpdateChannel::Stable,
            last_manifest_version: "0.7.3".into(),
            last_manifest_pub_date: t1,
            previous_bundle_path: None,
        })
        .await
        .unwrap();
    assert!(matches!(
        engine
            .verify_manifest(
                scope.desktop(),
                &sign_update_manifest(
                    UpdateManifest {
                        version: "0.7.2".into(),
                        channel: UpdateChannel::Stable,
                        pub_date: t1 + Duration::minutes(2),
                        url: "https://releases.orcinus.io/x".into(),
                        sha256: digest,
                        signature: vec![],
                    },
                    &signing,
                )
            )
            .await,
        Err(UpdaterError::DowngradeOrReplay(_))
    ));

    // Invalid version & prerelease ordering + healthy boot outcome
    assert!(matches!(
        engine
            .verify_manifest(
                scope.desktop(),
                &sign_update_manifest(
                    UpdateManifest {
                        version: "invalid".into(),
                        channel: UpdateChannel::Stable,
                        pub_date: t1 + Duration::minutes(1),
                        url: "https://releases.orcinus.io/x".into(),
                        sha256: digest,
                        signature: vec![],
                    },
                    &signing,
                )
            )
            .await,
        Err(UpdaterError::InvalidVersion(_))
    ));
    assert_eq!(
        engine
            .verify_boot_health_or_rollback(scope.desktop(), &active_marker, true)
            .await
            .unwrap(),
        BootOutcome::Healthy
    );
}

#[test]
fn hotkeys_handle_wayland_without_portal_and_tray_tracks_state() {
    let binding = HotkeyBinding {
        modifiers: vec!["Alt".into()],
        key: "Space".into(),
    };
    match register_global_hotkey(
        HotkeyPlatform::LinuxWayland {
            desktop_portal_available: false,
        },
        &binding,
    ) {
        HotkeyResult::ManualFallback { instructions, .. } => {
            assert!(instructions.contains("Alt+Space"));
        }
        other => panic!("unexpected: {other:?}"),
    }
    let single_key = HotkeyBinding {
        modifiers: vec![],
        key: "F12".into(),
    };
    match register_global_hotkey(
        HotkeyPlatform::LinuxWayland {
            desktop_portal_available: false,
        },
        &single_key,
    ) {
        HotkeyResult::ManualFallback { instructions, .. } => {
            assert!(instructions.contains("F12"));
        }
        other => panic!("unexpected: {other:?}"),
    }
    assert!(matches!(
        register_global_hotkey(HotkeyPlatform::LinuxX11, &binding),
        HotkeyResult::Registered(_)
    ));
    assert!(matches!(
        register_global_hotkey(HotkeyPlatform::MacOs, &binding),
        HotkeyResult::Registered(_)
    ));
    assert!(matches!(
        register_global_hotkey(HotkeyPlatform::Windows, &binding),
        HotkeyResult::Registered(_)
    ));

    let mut tray = TrayController::default();
    assert_eq!(tray.status(), TrayStatus::Idle);
    assert_eq!(tray.tooltip(), "Orcinus: Idle");
    tray.set_status(TrayStatus::Running);
    assert_eq!(tray.tooltip(), "Orcinus: Local server running");
    tray.set_status(TrayStatus::Listening);
    assert_eq!(tray.status(), TrayStatus::Listening);
    assert_eq!(tray.tooltip(), "Orcinus: Dictation active");
    tray.set_status(TrayStatus::PausedByPolicy);
    assert_eq!(
        tray.tooltip(),
        "Orcinus: Restricted by Enterprise Policy Lock"
    );
    tray.set_status(TrayStatus::UpdatePending);
    assert_eq!(tray.tooltip(), "Orcinus: Verified update ready to restart");
}

#[tokio::test]
async fn policy_lock_refuses_other_orgs_expired_and_damaged_state() {
    let (_dir, store, org) = open_test_store().await;
    let scope = store.scope(org).await.unwrap();
    let signing = SigningKey::from_bytes(&[0x19u8; 32]);
    let client = PolicyLockClient::new(signing.verifying_key());
    let now = orcinus_store::audit::normalize_timestamp(Utc::now());
    let sign = |org, until| {
        sign_policy_document(
            org,
            EnterprisePolicyLock::default(),
            now,
            until,
            "org-k1".into(),
            &signing,
        )
    };

    let other_org = sign(OrgId::new(), now + Duration::hours(1));
    assert!(matches!(
        client
            .refresh_and_persist(scope.desktop(), &other_org, now)
            .await,
        Err(PolicyLockError::Store(_))
    ));

    let expired = sign(org, now - Duration::seconds(1));
    assert!(matches!(
        client.verify_document(&expired, now),
        Err(PolicyLockError::GraceExpired)
    ));

    let good = sign(org, now + Duration::hours(1));
    let mut short = good.clone();
    short.signature.truncate(10);
    assert!(matches!(
        client.verify_document(&short, now),
        Err(PolicyLockError::InvalidSignature)
    ));

    // Whatever is on disk is re-verified on every check.
    let record = PolicyLockStateRecord {
        org_id: org,
        lock: serde_json::to_value(good.lock).unwrap(),
        signature: good.signature.clone(),
        fetched_at: good.issued_at,
        valid_until: good.valid_until,
    };
    let mut not_a_lock = record.clone();
    not_a_lock.lock = serde_json::json!("nonsense");
    let mut cut = record.clone();
    cut.signature.truncate(10);
    let mut extended = record.clone();
    extended.valid_until += Duration::days(365);
    for (stored, malformed) in [(not_a_lock, true), (cut, false), (extended, false)] {
        scope.desktop().upsert_policy_lock(stored).await.unwrap();
        let err = client
            .check_surface(scope.desktop(), Surface::LocalPc, now)
            .await
            .unwrap_err();
        match err {
            PolicyLockError::Malformed(_) => assert!(malformed),
            PolicyLockError::InvalidSignature => assert!(!malformed),
            other => panic!("unexpected: {other}"),
        }
    }
}

#[tokio::test]
async fn updater_orders_prereleases_and_rejects_bad_versions_and_replays() {
    let (dir, store, org) = open_test_store().await;
    let scope = store.scope(org).await.unwrap();
    let signing = SigningKey::from_bytes(&[0x28u8; 32]);
    let now = orcinus_store::audit::normalize_timestamp(Utc::now());
    let manifest = |version: &str, at| {
        sign_update_manifest(
            UpdateManifest {
                version: version.into(),
                channel: UpdateChannel::Stable,
                pub_date: at,
                url: "https://example.invalid/bundle".into(),
                sha256: [0u8; 32],
                signature: vec![],
            },
            &signing,
        )
    };
    let engine =
        |current: &str| UpdaterEngine::new(signing.verifying_key(), current, UpdateChannel::Stable);

    // Nothing staged yet, so there is nothing to roll back.
    let marker = dir.path().join("active");
    assert_eq!(
        engine("1.0.0")
            .verify_boot_health_or_rollback(scope.desktop(), &marker, false)
            .await
            .unwrap(),
        BootOutcome::NoPendingRollback
    );

    let mut unsigned = manifest("1.1.0", now);
    unsigned.signature.truncate(10);
    assert!(matches!(
        engine("1.0.0")
            .verify_manifest(scope.desktop(), &unsigned)
            .await,
        Err(UpdaterError::InvalidSignature)
    ));

    for bad in ["x.1.0", "1", "1.2", "1.2.3.4"] {
        assert!(
            matches!(
                engine("1.0.0")
                    .verify_manifest(scope.desktop(), &manifest(bad, now))
                    .await,
                Err(UpdaterError::InvalidVersion(_))
            ),
            "{bad}"
        );
    }

    // Release > its prereleases; prereleases compare among themselves.
    for (current, candidate, accepted) in [
        ("1.2.0-rc.1", "v1.2.0", true),
        ("1.2.0", "1.2.0-rc.1", false),
        ("1.2.0-rc.1", "1.2.0-rc.2", true),
        ("1.2.0", "1.2.0", false),
    ] {
        let result = engine(current)
            .verify_manifest(scope.desktop(), &manifest(candidate, now))
            .await;
        assert_eq!(result.is_ok(), accepted, "{current} -> {candidate}");
    }

    engine("1.0.0")
        .stage_and_record(
            scope.desktop(),
            &manifest("1.2.0", now),
            &dir.path().join("old"),
            &dir.path().join("new"),
            &marker,
        )
        .await
        .unwrap();
    // The same version may be offered again after a rollback, but only newer.
    let later = now + Duration::seconds(1);
    assert!(
        engine("1.0.0")
            .verify_manifest(scope.desktop(), &manifest("1.2.0", later))
            .await
            .is_ok()
    );
    for replay in [manifest("1.2.0", now), manifest("1.1.0", later)] {
        assert!(matches!(
            engine("1.0.0")
                .verify_manifest(scope.desktop(), &replay)
                .await,
            Err(UpdaterError::DowngradeOrReplay(_))
        ));
    }
}
