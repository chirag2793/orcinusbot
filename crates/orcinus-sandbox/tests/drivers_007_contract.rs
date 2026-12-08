#![cfg(feature = "driver")]
use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;

use ed25519_dalek::SigningKey;
use orcinus_core::SandboxId;
use orcinus_sandbox::driver::{IsolationKind, SandboxDriver, SandboxQuota, SandboxSpec};
use orcinus_sandbox::drivers::SimulatedBackend;
use orcinus_sandbox::drivers::detect_docker::{
    DockerRuntimeHint, DockerRuntimeKind, detect_docker,
};
use orcinus_sandbox::drivers::hyperv::HyperVDriver;
use orcinus_sandbox::drivers::vz::VzDriver;
use orcinus_sandbox::drivers::whpx_qemu::WhpxQemuDriver;
use orcinus_sandbox::drivers::wsl2::{
    WSL2_WEAKER_ISOLATION_LABEL, Wsl2Config, Wsl2Driver, validate_wsl_conf,
};
use orcinus_sandbox::egress::EgressPolicyConfig;
use orcinus_sandbox::guest_catalog::{
    GuestCatalog, GuestCatalogEntry, GuestCatalogError, GuestImageVerifier, sign_guest_catalog,
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use uuid::Uuid;

fn test_spec(workspace: PathBuf, chan: PathBuf) -> SandboxSpec {
    SandboxSpec {
        sandbox_id: SandboxId::new(),
        bot_id: Uuid::new_v4(),
        image: "orcinus/guest:0.7.0".into(),
        workspace_dir: workspace,
        channel_dir: chan,
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 9100)),
        egress_policy: EgressPolicyConfig::default(),
        start_token: [0x22u8; 32],
        quotas: SandboxQuota::default(),
    }
}

async fn run_driver_conformance<D: SandboxDriver>(driver: &D, workspace: PathBuf, chan: PathBuf) {
    let spec = test_spec(workspace, chan);
    let sbx = spec.sandbox_id;

    driver.create(spec).await.unwrap();
    driver.start(sbx).await.unwrap();

    // Put & read file roundtrip
    driver
        .put_file(sbx, "hello.txt", b"orcinus-007")
        .await
        .unwrap();
    let got = driver.get_file(sbx, "hello.txt").await.unwrap();
    assert_eq!(got, b"orcinus-007");

    // Path escape refused
    assert!(driver.get_file(sbx, "../etc/passwd").await.is_err());

    // Exec succeeds for clean env and rejects forbidden secret env keys
    let res = driver
        .exec(
            sbx,
            "echo",
            &["ok".into()],
            BTreeMap::new(),
            None,
            1000,
            None,
        )
        .await
        .unwrap();
    assert_eq!(res.exit_code, 0);

    let mut bad_env = BTreeMap::new();
    bad_env.insert("ANTHROPIC_API_KEY".into(), "sk-ant-test".into());
    assert!(
        driver
            .exec(sbx, "env", &[], bad_env, None, 1000, None)
            .await
            .is_err()
    );

    let health = driver.health(sbx).await.unwrap();
    assert!(health.disk_free_bytes > 0);
    let png = driver.screenshot(sbx).await.unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    driver.stop(sbx).await.unwrap();
    driver.destroy(sbx).await.unwrap();
    assert!(driver.health(sbx).await.is_err());
}

#[test]
fn guest_catalog_verifies_signatures_sha256_and_offline_sideload() {
    let dir = tempdir().unwrap();
    let cache = dir.path().join("cache");
    let signing = SigningKey::from_bytes(&[0x41u8; 32]);
    let verifier = GuestImageVerifier::new(signing.verifying_key(), &cache);

    let payload = b"guest-rootfs-tarball-bytes-007";
    let digest: [u8; 32] = Sha256::digest(payload).into();
    let other_payload = b"other-macos-image";
    let other_digest: [u8; 32] = Sha256::digest(other_payload).into();
    let catalog = sign_guest_catalog(
        GuestCatalog {
            version: 1,
            images: vec![
                GuestCatalogEntry {
                    os: "macos".into(),
                    version: "0.7.0".into(),
                    format: "kernel_disk".into(),
                    sha256: other_digest,
                    url: "https://releases.orcinus.io/guest/0.7.0/macos.img".into(),
                    capabilities: serde_json::json!({}),
                },
                GuestCatalogEntry {
                    os: "linux".into(),
                    version: "0.7.0".into(),
                    format: "oci".into(),
                    sha256: digest,
                    url: "https://releases.orcinus.io/guest/0.7.0/oci.tar.gz".into(),
                    capabilities: serde_json::json!({"non_root": true}),
                },
            ],
            signature: vec![],
        },
        &signing,
    );

    // Reject path traversal & invalid slugs before looking up catalog
    for (bad_os, bad_ver, bad_fmt) in [
        ("", "0.7.0", "oci"),
        ("../etc", "0.7.0", "oci"),
        ("linux", "a/b", "oci"),
        ("linux", "0.7.0", "bad$fmt"),
    ] {
        assert!(matches!(
            verifier.install_verified_bytes(&catalog, bad_os, bad_ver, bad_fmt, payload),
            Err(GuestCatalogError::InvalidCatalogEntry(_))
        ));
    }

    // Valid slug with '.' '-' '_' matches specific tuple
    assert!(matches!(
        verifier.install_verified_bytes(&catalog, "linux", "0.7.0_rc-1", "oci", payload),
        Err(GuestCatalogError::NotFound { .. })
    ));

    // Reject tampered catalog signature
    let mut tampered = catalog.clone();
    tampered.images[0].url = "https://attacker.example.com/root.tar.gz".into();
    assert!(matches!(
        verifier.verify_catalog(&tampered),
        Err(GuestCatalogError::InvalidSignature)
    ));

    // Reject tampered artifact bytes BEFORE writing anything to cache
    let bad_path =
        verifier.install_verified_bytes(&catalog, "linux", "0.7.0", "oci", b"corrupted-payload");
    assert!(matches!(bad_path, Err(GuestCatalogError::DigestMismatch)));
    assert!(!cache.join("linux-0.7.0-oci.img").exists());

    // Valid download/bytes write atomically
    let installed = verifier
        .install_verified_bytes(&catalog, "linux", "0.7.0", "oci", payload)
        .unwrap();
    assert!(installed.exists());

    // Offline side-load path verification works without network
    let sideload_src = dir.path().join("usb-guest.tar.gz");
    fs::write(&sideload_src, payload).unwrap();
    let sideloaded = verifier
        .sideload_from_file(&catalog, "linux", "0.7.0", "oci", &sideload_src)
        .unwrap();
    assert_eq!(fs::read(sideloaded).unwrap(), payload);
}

#[tokio::test]
async fn os_drivers_pass_shared_conformance_and_wsl2_reports_weaker_isolation() {
    let dir = tempdir().unwrap();

    // Hardened wsl.conf enforcement
    let valid_wsl = include_str!("../../../images/guest/wsl.conf");
    assert!(validate_wsl_conf(valid_wsl).is_ok());
    assert!(
        validate_wsl_conf("[automount]\nenabled = true\n[interop]\nenabled = false\n").is_err()
    );
    assert!(
        validate_wsl_conf("[automount]\nenabled = false\n[interop]\nenabled = true\n").is_err()
    );

    let vz = VzDriver::with_backend("orcinus-vz-helper".into(), SimulatedBackend::default());
    let wsl2 = Wsl2Driver::with_backend(
        Wsl2Config::hardened("orcinus-guest"),
        SimulatedBackend::default(),
    )
    .unwrap();
    let hyperv = HyperVDriver::with_backend("OrcinusGuestVM".into(), SimulatedBackend::default());
    let whpx =
        WhpxQemuDriver::with_backend("qemu-system-x86_64".into(), SimulatedBackend::default());

    run_driver_conformance(&vz, dir.path().join("ws_vz"), dir.path().join("ch_vz")).await;
    run_driver_conformance(&wsl2, dir.path().join("ws_wsl"), dir.path().join("ch_wsl")).await;
    run_driver_conformance(&hyperv, dir.path().join("ws_hv"), dir.path().join("ch_hv")).await;
    run_driver_conformance(&whpx, dir.path().join("ws_wh"), dir.path().join("ch_wh")).await;

    assert_eq!(vz.isolation_metadata().kind, IsolationKind::MicroVm);
    assert_eq!(hyperv.isolation_metadata().kind, IsolationKind::MicroVm);
    assert_eq!(whpx.isolation_metadata().kind, IsolationKind::MicroVm);

    let wsl_meta = wsl2.isolation_metadata();
    assert_eq!(wsl_meta.kind, IsolationKind::Container);
    assert!(
        wsl_meta
            .weaker_isolation_warning
            .as_deref()
            .unwrap()
            .contains(WSL2_WEAKER_ISOLATION_LABEL)
    );
}

#[test]
fn detect_docker_identifies_desktop_orbstack_and_colima_without_managing_them() {
    assert_eq!(
        detect_docker(&DockerRuntimeHint {
            socket_path: Some("/Users/dev/.orbstack/run/docker.sock".into()),
            context_name: Some("orbstack".into()),
            server_operating_system: Some("OrbStack Linux".into()),
        }),
        Some(DockerRuntimeKind::OrbStack)
    );
    assert_eq!(
        detect_docker(&DockerRuntimeHint {
            socket_path: Some("/Users/dev/.colima/default/docker.sock".into()),
            context_name: Some("colima".into()),
            server_operating_system: None,
        }),
        Some(DockerRuntimeKind::Colima)
    );
    assert_eq!(
        detect_docker(&DockerRuntimeHint {
            socket_path: Some("/Users/dev/.docker/run/docker.sock".into()),
            context_name: Some("desktop-linux".into()),
            server_operating_system: Some("Docker Desktop".into()),
        }),
        Some(DockerRuntimeKind::DockerDesktop)
    );
}
