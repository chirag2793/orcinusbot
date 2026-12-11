use std::fs;
use std::sync::Arc;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tempfile::tempdir;
use uggla_approvals::policy::RuleScope;
use uggla_core::policy::{EnterprisePolicyLock, LocalSurfaceSettings};
#[cfg(unix)]
use uggla_localpc::LocalPcOpKind;
use uggla_localpc::{
    ApprovalDecision, ConsentAction, ConsentVerifier, GrantMode, LocalPcEngine, LocalPcError,
    LocalPcOpRequest, RootGrant, resolve_confined_path,
};
use uuid::Uuid;

struct StaticConsent(ApprovalDecision);

#[async_trait]
impl ConsentVerifier for StaticConsent {
    async fn request_approval(&self, _action: &ConsentAction) -> Result<ApprovalDecision, String> {
        Ok(self.0)
    }
}

struct RecordingConsent {
    seen: tokio::sync::Mutex<Vec<ConsentAction>>,
    decision: ApprovalDecision,
}

#[async_trait]
impl ConsentVerifier for RecordingConsent {
    async fn request_approval(&self, action: &ConsentAction) -> Result<ApprovalDecision, String> {
        self.seen.lock().await.push(action.clone());
        Ok(self.decision)
    }
}

#[tokio::test]
async fn default_off_and_enterprise_lock_block_localpc() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("docs");
    fs::create_dir_all(&root).unwrap();

    // Default settings -> off
    let engine = LocalPcEngine::new(
        [0x11u8; 32],
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings::default(),
        Arc::new(StaticConsent(ApprovalDecision::ApprovedOnce)),
    );
    let grant = RootGrant::new(Uuid::new_v4(), Uuid::new_v4(), &root, GrantMode::Read).unwrap();
    assert!(matches!(
        engine.grant_root(grant.clone()).await,
        Err(LocalPcError::NotEnabled)
    ));

    // Locked by enterprise policy -> cannot enable
    engine
        .set_policy_lock(EnterprisePolicyLock {
            disable_local_pc: true,
            ..Default::default()
        })
        .await;
    assert!(matches!(
        engine.set_local_enabled(true).await,
        Err(LocalPcError::PolicyLocked)
    ));
    assert!(matches!(
        engine.grant_root(grant).await,
        Err(LocalPcError::PolicyLocked)
    ));
}

#[tokio::test]
async fn path_escape_corpus_and_symlinks_all_rejected() {
    let outside_dir = tempdir().unwrap();
    let secret_outside = outside_dir.path().join("outside_secret.txt");
    fs::write(&secret_outside, b"TOP_SECRET_OUTSIDE").unwrap();

    let grant_parent = tempdir().unwrap();
    let root_dir = grant_parent.path().join("granted");
    fs::create_dir_all(root_dir.join("sub")).unwrap();
    fs::write(root_dir.join("hello.txt"), b"safe-content").unwrap();
    let canonical_root = fs::canonicalize(&root_dir).unwrap();

    // Traversal, Windows/UNC/ADS, NUL, Unicode homoglyph & reserved-name corpus
    let corpus = [
        "..",
        "../outside_secret.txt",
        "sub/../../outside_secret.txt",
        "/etc/passwd",
        "\\etc\\passwd",
        "\\\\server\\share\\file.txt",
        "C:\\Windows\\System32\\cmd.exe",
        "C:relative.txt",
        "~/secret",
        "hello.txt:stream",
        "hello\0.txt",
        "sub\x07/file.txt",
        "sub\u{2215}../etc",
        "sub\u{2044}file.txt",
        "sub\u{FF0F}file.txt",
        "sub\u{FF3C}file.txt",
        "trailing.",
        "trailing ",
        "CON",
        "nul.txt",
        "LPT1",
        "a/\u{002E}\u{002E}/outside",
        "",
        "/",
        "//",
    ];
    for probe in corpus {
        assert!(
            resolve_confined_path(&canonical_root, probe, false).is_err(),
            "escape probe unexpectedly allowed: {probe:?}"
        );
    }

    // Unicode NFD/NFC safe filename works, while NFD/NFC traversal fails
    let nfd_name = "cafe\u{0301}.txt";
    assert!(resolve_confined_path(&canonical_root, nfd_name, false).is_ok());

    // Symlink escapes (Unix)
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&secret_outside, root_dir.join("link_file.txt")).unwrap();
        symlink(outside_dir.path(), root_dir.join("link_dir")).unwrap();
        symlink(
            outside_dir.path().join("nonexistent"),
            root_dir.join("dangling"),
        )
        .unwrap();
        let symlink_root = grant_parent.path().join("sym_root");
        symlink(&root_dir, &symlink_root).unwrap();

        assert!(matches!(
            RootGrant::new(
                Uuid::new_v4(),
                Uuid::new_v4(),
                &symlink_root,
                GrantMode::Read
            ),
            Err(LocalPcError::SymlinkEscape(_))
        ));
        assert!(matches!(
            resolve_confined_path(&canonical_root, "link_file.txt", false),
            Err(LocalPcError::SymlinkEscape(_))
        ));
        assert!(matches!(
            resolve_confined_path(&canonical_root, "link_dir/outside_secret.txt", false),
            Err(LocalPcError::SymlinkEscape(_))
        ));
        assert!(matches!(
            resolve_confined_path(&canonical_root, "dangling", false),
            Err(LocalPcError::SymlinkEscape(_))
        ));
    }

    // Engine execution rejects all escapes and logs only HMAC path digests
    let consent = Arc::new(RecordingConsent {
        seen: tokio::sync::Mutex::new(Vec::new()),
        decision: ApprovalDecision::ApprovedOnce,
    });
    let engine = LocalPcEngine::new(
        [0x55u8; 32],
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            local_pc_enabled: true,
            ..Default::default()
        },
        consent.clone(),
    );
    let grant_id = Uuid::new_v4();
    let bot_id = Uuid::new_v4();
    engine
        .grant_root(RootGrant::new(grant_id, bot_id, &root_dir, GrantMode::Read).unwrap())
        .await
        .unwrap();

    // Valid read succeeds
    let res = engine
        .execute(
            grant_id,
            LocalPcOpRequest::ReadFile {
                rel_path: "hello.txt".into(),
                max_bytes: 1024,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        res,
        uggla_localpc::fs::LocalPcOpResult::Bytes(b"safe-content".to_vec())
    );

    // Read-only grant rejects write & delete
    assert!(matches!(
        engine
            .execute(
                grant_id,
                LocalPcOpRequest::WriteFile {
                    rel_path: "new.txt".into(),
                    bytes: b"hi".to_vec(),
                    requested_scope: None,
                },
            )
            .await,
        Err(LocalPcError::ReadOnlyGrant)
    ));

    // Symlink read rejected
    #[cfg(unix)]
    assert!(
        engine
            .execute(
                grant_id,
                LocalPcOpRequest::ReadFile {
                    rel_path: "link_file.txt".into(),
                    max_bytes: 1024,
                },
            )
            .await
            .is_err()
    );

    // Audit records never contain raw path string
    let audit = engine.audit_log().await;
    assert!(!audit.is_empty());
    let serialized = serde_json::to_string(&audit).unwrap();
    assert!(!serialized.contains("hello.txt"));
    assert!(!serialized.contains("outside_secret"));
}

#[tokio::test]
async fn per_action_approvals_forbid_always_allow_for_delete_and_overwrite() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("rw");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("existing.txt"), b"v1").unwrap();

    let engine_always = LocalPcEngine::new(
        [0x66u8; 32],
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            local_pc_enabled: true,
            ..Default::default()
        },
        Arc::new(StaticConsent(ApprovalDecision::ApprovedAlways)),
    );
    let gid = Uuid::new_v4();
    engine_always
        .grant_root(RootGrant::new(gid, Uuid::new_v4(), &root, GrantMode::ReadWrite).unwrap())
        .await
        .unwrap();

    // Overwrite with ApprovedAlways -> denied
    assert!(matches!(
        engine_always
            .execute(
                gid,
                LocalPcOpRequest::WriteFile {
                    rel_path: "existing.txt".into(),
                    bytes: b"v2".to_vec(),
                    requested_scope: None,
                },
            )
            .await,
        Err(LocalPcError::ApprovalDenied(_))
    ));
    assert_eq!(fs::read(root.join("existing.txt")).unwrap(), b"v1");

    // Delete with ApprovedAlways -> denied
    assert!(matches!(
        engine_always
            .execute(
                gid,
                LocalPcOpRequest::DeleteFile {
                    rel_path: "existing.txt".into(),
                    requested_scope: Some(RuleScope::Always),
                },
            )
            .await,
        Err(LocalPcError::ApprovalDenied(_))
    ));
    assert!(root.join("existing.txt").exists());

    // Per-action ApprovedOnce succeeds for overwrite and delete
    let engine_once = LocalPcEngine::new(
        [0x66u8; 32],
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            local_pc_enabled: true,
            ..Default::default()
        },
        Arc::new(StaticConsent(ApprovalDecision::ApprovedOnce)),
    );
    let gid2 = Uuid::new_v4();
    engine_once
        .grant_root(RootGrant::new(gid2, Uuid::new_v4(), &root, GrantMode::ReadWrite).unwrap())
        .await
        .unwrap();

    engine_once
        .execute(
            gid2,
            LocalPcOpRequest::WriteFile {
                rel_path: "existing.txt".into(),
                bytes: b"v2".to_vec(),
                requested_scope: Some(RuleScope::Run),
            },
        )
        .await
        .unwrap();
    assert_eq!(fs::read(root.join("existing.txt")).unwrap(), b"v2");

    engine_once
        .execute(
            gid2,
            LocalPcOpRequest::DeleteFile {
                rel_path: "existing.txt".into(),
                requested_scope: Some(RuleScope::Run),
            },
        )
        .await
        .unwrap();
    assert!(!root.join("existing.txt").exists());
}

#[tokio::test]
async fn kill_switch_revokes_inflight_write_within_one_second() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("ks");
    fs::create_dir_all(&root).unwrap();

    let engine = Arc::new(LocalPcEngine::new(
        [0x77u8; 32],
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            local_pc_enabled: true,
            ..Default::default()
        },
        Arc::new(StaticConsent(ApprovalDecision::ApprovedOnce)),
    ));
    let gid = Uuid::new_v4();
    let ks = engine
        .grant_root(RootGrant::new(gid, Uuid::new_v4(), &root, GrantMode::ReadWrite).unwrap())
        .await
        .unwrap();

    let payload = vec![0xABu8; 2 * 1024 * 1024];
    let eng_clone = Arc::clone(&engine);
    let writer = tokio::spawn(async move {
        eng_clone
            .execute(
                gid,
                LocalPcOpRequest::WriteFile {
                    rel_path: "large.bin".into(),
                    bytes: payload,
                    requested_scope: None,
                },
            )
            .await
    });

    tokio::time::sleep(Duration::from_millis(1)).await;
    let revoke_at = Instant::now();
    ks.revoke();
    let outcome = writer.await.unwrap();
    let elapsed = revoke_at.elapsed();
    assert!(
        elapsed <= Duration::from_secs(1),
        "revoke took too long: {elapsed:?}"
    );
    // Either aborted mid-write with Revoked or finished just before first check; subsequent op MUST fail immediately.
    if outcome.is_ok() {
        let next = engine
            .execute(
                gid,
                LocalPcOpRequest::ReadFile {
                    rel_path: "large.bin".into(),
                    max_bytes: 16,
                },
            )
            .await;
        assert!(matches!(next, Err(LocalPcError::Revoked)));
    } else {
        assert!(matches!(outcome, Err(LocalPcError::Revoked)));
        assert!(!root.join("large.bin").exists());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn toctou_symlink_swap_race_never_reads_outside_root() {
    use std::os::unix::fs::symlink;

    let outside = tempdir().unwrap();
    let secret = outside.path().join("secret.txt");
    fs::write(&secret, b"OUTSIDE_TOCTOU_CANARY").unwrap();

    let dir = tempdir().unwrap();
    let root = dir.path().join("race_root");
    fs::create_dir_all(&root).unwrap();
    let canonical_root = fs::canonicalize(&root).unwrap();
    let target = root.join("target.txt");
    fs::write(&target, b"SAFE").unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let stop_swap = Arc::clone(&stop);
    let target_swap = target.clone();
    let secret_swap = secret.clone();

    // The safe file is written beside the target and renamed over it, so a read can only ever
    // see the whole safe file or the symlink, never a half-written file.
    let staged_swap = dir.path().join("staged.txt");
    let swapper = std::thread::spawn(move || {
        let mut toggle = false;
        while !stop_swap.load(Ordering::Relaxed) {
            if toggle {
                let _ = fs::remove_file(&target_swap);
                let _ = symlink(&secret_swap, &target_swap);
            } else {
                let _ = fs::write(&staged_swap, b"SAFE");
                let _ = fs::rename(&staged_swap, &target_swap);
            }
            toggle = !toggle;
        }
    });

    let engine = LocalPcEngine::new(
        [0x88u8; 32],
        EnterprisePolicyLock::default(),
        LocalSurfaceSettings {
            local_pc_enabled: true,
            ..Default::default()
        },
        Arc::new(StaticConsent(ApprovalDecision::ApprovedOnce)),
    );
    let gid = Uuid::new_v4();
    engine
        .grant_root(RootGrant::new(gid, Uuid::new_v4(), &canonical_root, GrantMode::Read).unwrap())
        .await
        .unwrap();

    for _ in 0..80 {
        if let Ok(uggla_localpc::fs::LocalPcOpResult::Bytes(bytes)) = engine
            .execute(
                gid,
                LocalPcOpRequest::ReadFile {
                    rel_path: "target.txt".into(),
                    max_bytes: 1024,
                },
            )
            .await
        {
            assert_eq!(bytes, b"SAFE", "TOCTOU race leaked outside file!");
        }
    }

    stop.store(true, Ordering::Relaxed);
    swapper.join().unwrap();
    assert!(!LocalPcOpKind::ReadFile.is_destructive_or_overwrite());
}
