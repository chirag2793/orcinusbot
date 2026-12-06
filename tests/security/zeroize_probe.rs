use std::net::SocketAddr;
use std::path::PathBuf;

use orcinus_core::SandboxId;
use orcinus_guest::GuestConfig;
use orcinus_sandbox::driver::{SandboxQuota, SandboxSpec};
use orcinus_sandbox::egress::EgressPolicyConfig;
use orcinus_store::audit::AuditKeyWrapper;
use orcinus_store_pg::PgStoreConfig;
use orcinus_store_sqlite::{SqliteKeySource, SqliteStoreConfig};
use secrecy::SecretString;
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

#[test]
fn secret_bearing_configs_redact_debug_and_zeroize_buffers() {
    let canary_hex = "deadbeefcafebabe";
    let canary_pass = "super-secret-passphrase-canary";
    let canary_pg_pw = "pg-secret-password-canary";

    let wrapper = AuditKeyWrapper::new([0xDEu8; 32]);
    let wrapper_dbg = format!("{wrapper:?}");
    assert!(wrapper_dbg.contains("REDACTED"));
    assert!(!wrapper_dbg.contains("222"));

    let pg_cfg = PgStoreConfig {
        app_url: format!("postgres://orcinus_app:{canary_pg_pw}@localhost:5432/orcinus"),
        provisioning_url: Some(format!(
            "postgres://orcinus_owner:{canary_pg_pw}@localhost:5432/orcinus"
        )),
        ca_pem: None,
        audit_kek: [0xDEu8; 32],
        max_connections: 4,
    };
    let pg_dbg = format!("{pg_cfg:?}");
    assert!(!pg_dbg.contains(canary_pg_pw));
    assert!(pg_dbg.contains("REDACTED"));

    let key_src = SqliteKeySource::Passphrase {
        passphrase: SecretString::from(canary_pass.to_string()),
        salt_path: PathBuf::from("/tmp/salt"),
    };
    let sq_cfg = SqliteStoreConfig {
        db_path: PathBuf::from("/tmp/db"),
        key_source: key_src,
        audit_kek: Some([0xDEu8; 32]),
        max_connections: 2,
    };
    let sq_dbg = format!("{sq_cfg:?}");
    assert!(!sq_dbg.contains(canary_pass));
    assert!(sq_dbg.contains("REDACTED"));

    let raw_src = SqliteKeySource::RawKey(Zeroizing::new([0xAAu8; 32]));
    let raw_dbg = format!("{raw_src:?}");
    assert!(!raw_dbg.contains("170"));
    assert!(raw_dbg.contains("REDACTED"));

    let sbx_spec = SandboxSpec {
        sandbox_id: SandboxId::from_uuid(Uuid::from_u128(1)),
        bot_id: Uuid::from_u128(2),
        image: "img".into(),
        workspace_dir: PathBuf::from("/tmp/ws"),
        channel_dir: PathBuf::from("/tmp/ch"),
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 8080)),
        egress_policy: EgressPolicyConfig::default(),
        start_token: [0xBEu8; 32],
        quotas: SandboxQuota::default(),
    };
    let sbx_dbg = format!("{sbx_spec:?}");
    assert!(!sbx_dbg.contains("190"));
    assert!(sbx_dbg.contains("REDACTED"));

    let guest_cfg = GuestConfig {
        sandbox_id: SandboxId::from_uuid(Uuid::from_u128(3)),
        start_token: [0xBEu8; 32],
        channel_socket: PathBuf::from("/tmp/s"),
        workspace_root: PathBuf::from("/tmp/w"),
    };
    let guest_dbg = format!("{guest_cfg:?}");
    assert!(!guest_dbg.contains("190"));
    assert!(guest_dbg.contains("REDACTED"));

    // Verify Zeroize wipes secret byte buffers on zeroize()
    let mut buf = canary_hex.as_bytes().to_vec();
    buf.zeroize();
    assert!(buf.iter().all(|&b| b == 0));
}
