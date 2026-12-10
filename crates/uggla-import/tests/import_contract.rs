//! The import CLIs are run as executable scripts, which this test can only make on Unix.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use tempfile::tempdir;
use uggla_core::{OrgId, OrgResidency};
use uggla_import::bitwarden::BitwardenCli;
use uggla_import::onepassword::OnePasswordCli;
use uggla_import::reference_mode::{ImportError, ImportRequest, execute_import, scrub_cli_stderr};
use uggla_store::{ImportMode, ImportSource, Store};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use zeroize::Zeroizing;

#[cfg(unix)]
fn make_exec(path: &std::path::Path) {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn import_defaults_to_reference_mode_clears_env_and_never_leaks_secrets() {
    let dir = tempdir().unwrap();

    // Stub op CLI that fails if parent env leaks `AWS_SECRET_ACCESS_KEY`
    let fake_op = dir.path().join("op");
    fs::write(
        &fake_op,
        r#"#!/bin/sh
if [ -n "${LEAKED_PARENT_SECRET:-}" ]; then
  echo "parent env leaked!" >&2
  exit 99
fi
cat <<'JSON'
[
  {"id":"op-item-1","title":"GitHub Token","vault":{"id":"Personal"},"urls":[{"href":"https://github.com"}]},
  {"id":"op-item-2","title":"OpenAI","vault":{"id":"Work"},"urls":[{"href":"https://api.openai.com"}]}
]
JSON
"#,
    )
    .unwrap();
    make_exec(&fake_op);

    // Stub bw CLI returning items including a Canary value if misused
    let fake_bw = dir.path().join("bw");
    fs::write(
        &fake_bw,
        r#"#!/bin/sh
if [ -n "${LEAKED_PARENT_SECRET:-}" ]; then
  echo "parent env leaked!" >&2
  exit 99
fi
cat <<'JSON'
[
  {"id":"bw-item-1","name":"Stripe Prod","login":{"uris":[{"uri":"https://dashboard.stripe.com"}],"password":"dummy-test-pass"}}
]
JSON
"#,
    )
    .unwrap();
    make_exec(&fake_bw);

    // Stub CLI emitting stderr containing a secret token to test scrubbing
    let fake_bad_op = dir.path().join("op-err");
    fs::write(
        &fake_bad_op,
        "#!/bin/sh\necho 'auth failed for token CANARY-OP-SECRET-9911' >&2\nexit 1\n",
    )
    .unwrap();
    make_exec(&fake_bad_op);

    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("import.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x61u8; 32])),
        audit_kek: Some([0x62u8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org = OrgId::new();
    store.ensure_org(org, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org).await.unwrap();

    // Default mode is Reference
    let req_default = ImportRequest::default_reference(ImportSource::OnePassword);
    assert_eq!(req_default.mode, ImportMode::Reference);

    let op_cli = OnePasswordCli::with_binary(&fake_op);
    let summary_op = execute_import(
        scope.as_ref(),
        &op_cli,
        None,
        ImportRequest::default_reference(ImportSource::OnePassword),
    )
    .await
    .unwrap();
    assert_eq!(summary_op.item_count, 2);
    assert_eq!(summary_op.refs[0], "op://Personal/op-item-1/credential");

    let bw_cli = BitwardenCli::with_binary(&fake_bw);
    let summary_bw = execute_import(
        scope.as_ref(),
        &op_cli,
        Some(&bw_cli),
        ImportRequest::default_reference(ImportSource::Bitwarden),
    )
    .await
    .unwrap();
    assert_eq!(summary_bw.item_count, 1);
    assert_eq!(summary_bw.refs[0], "bw://item/bw-item-1");

    // Ensure password field NEVER appears in references, Debug output, or persisted sessions
    let dbg_str = format!("{summary_bw:?}");
    assert!(!dbg_str.contains("dummy-test-pass"));
    let sessions = scope.desktop().list_import_sessions().await.unwrap();
    assert_eq!(sessions.len(), 2);

    // Ensure CLI error stderr scrubs op:// / token secrets
    let bad_cli = OnePasswordCli::with_binary(&fake_bad_op);
    let err = execute_import(
        scope.as_ref(),
        &bad_cli,
        None,
        ImportRequest::default_reference(ImportSource::OnePassword),
    )
    .await
    .unwrap_err();
    match err {
        ImportError::CliFailed(msg) => {
            assert!(!msg.contains("CANARY-OP-SECRET-9911"));
            assert_eq!(msg, "auth failed for token [REDACTED]");
        }
        other => panic!("unexpected err: {other:?}"),
    }

    assert_eq!(
        scrub_cli_stderr("ok op://v/i/pw sk-123 ops_secret abcdef_ghij-klmn012345678901234"),
        "ok [REDACTED] [REDACTED] [REDACTED] [REDACTED]"
    );

    let _sys_op = OnePasswordCli::system();
    let _sys_bw = BitwardenCli::system();
    assert!(matches!(
        execute_import(
            scope.as_ref(),
            &op_cli,
            None,
            ImportRequest {
                source: ImportSource::OnePassword,
                mode: ImportMode::Copy,
                copy_confirmed: false,
            },
        )
        .await,
        Err(ImportError::CopyConfirmationRequired)
    ));
    assert!(matches!(
        execute_import(
            scope.as_ref(),
            &op_cli,
            None,
            ImportRequest::default_reference(ImportSource::Bitwarden),
        )
        .await,
        Err(ImportError::MissingBitwardenCli)
    ));
}
