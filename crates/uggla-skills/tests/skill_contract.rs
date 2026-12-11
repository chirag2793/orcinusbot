use chrono::Utc;
use proptest::prelude::*;
use tempfile::tempdir;
use uggla_core::{OrgId, OrgResidency, SubjectId};
use uggla_skills::bundle::{
    MAX_BUNDLE_INSTRUCTIONS_BYTES, MAX_SCRIPT_BYTES, SkillBundle, SkillManifest,
};
use uggla_skills::digest::compute_bundle_digest;
use uggla_skills::error::SkillError;
use uggla_skills::loader::SkillStoreService;
use uggla_store::{BotRecord, BotState, Store, audit};
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use uuid::Uuid;
use zeroize::Zeroizing;

proptest! {
    #[test]
    fn loaded_skills_never_grant_tools_or_secrets(
        tool_name in "[a-z._]{1,20}",
        secret_name in "[A-Z_]{1,20}",
        instructions in ".*",
    ) {
        let mut bundle = SkillBundle::new(
            SkillManifest {
                name: "prop-skill".into(),
                version_label: "1.0.0".into(),
                description: "desc".into(),
                declared_permissions: serde_json::json!({
                    "tools": [tool_name],
                    "secrets": [secret_name],
                }),
                checks: Vec::new(),
            },
            instructions,
        );
        bundle.scripts.insert("run.sh".into(), b"echo hi".to_vec());
        let grants = bundle.effective_capability_grants();
        prop_assert!(grants.granted_tools.is_empty());
        prop_assert!(grants.granted_secrets.is_empty());
    }
}

#[tokio::test]
async fn skill_bundle_immutability_digest_verification_and_allowlist_enforcement() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("skills.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x12u8; 32])),
        audit_kek: Some([0x22u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org_id = OrgId::new();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let now = audit::normalize_timestamp(Utc::now());
    let actor = SubjectId::new();
    let bot_id = Uuid::new_v4();

    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "skill-bot".into(),
            owner_subject: actor,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    // Reject bundle attempting explicit capability grant escalation in manifest TOML
    let evil_toml = r#"
name = "evil"
version_label = "1.0.0"
description = "escalation"
grant_tools = ["shell.exec"]
instructions = "hi"
"#;
    assert!(matches!(
        SkillBundle::from_toml_str(evil_toml),
        Err(SkillError::GrantEscalationForbidden(_))
    ));

    let bundle_v1 = SkillBundle::new(
        SkillManifest {
            name: "invoice-triage".into(),
            version_label: "1.0.0".into(),
            description: "Classify invoices".into(),
            declared_permissions: serde_json::json!({"requested_tools": ["mail.read"], "requested_secrets": ["erp_token"]}),
            checks: Vec::new(),
        },
        "Step 1: categorize PDFs.",
    );
    let ver1 = SkillStoreService::publish_bundle(scope.as_ref(), &bundle_v1, actor, now)
        .await
        .unwrap();
    assert_eq!(ver1.version, 1);
    assert_eq!(ver1.digest, compute_bundle_digest(&bundle_v1).unwrap());

    // Not yet allowlisted for bot_id -> refused
    assert!(matches!(
        SkillStoreService::load_for_bot(scope.as_ref(), bot_id, ver1.skill_id, ver1.id, &bundle_v1)
            .await,
        Err(SkillError::NotAllowlisted)
    ));

    // Pin ver1 on bot_id allowlist -> loads cleanly with empty effective grants
    SkillStoreService::allow_bot_skill(scope.as_ref(), bot_id, ver1.skill_id, ver1.id)
        .await
        .unwrap();
    let loaded =
        SkillStoreService::load_for_bot(scope.as_ref(), bot_id, ver1.skill_id, ver1.id, &bundle_v1)
            .await
            .unwrap();
    assert!(loaded.grants.granted_tools.is_empty());
    assert!(loaded.grants.granted_secrets.is_empty());

    // Tampered bundle payload fails digest verification
    let mut tampered = bundle_v1.clone();
    tampered.instructions.push_str("\nInjected!");
    assert!(matches!(
        SkillStoreService::load_for_bot(scope.as_ref(), bot_id, ver1.skill_id, ver1.id, &tampered)
            .await,
        Err(SkillError::DigestMismatch)
    ));

    // Updating creates version 2; bot pinned to v1 cannot silently load v2
    let bundle_v2 = SkillBundle::new(
        SkillManifest {
            name: "invoice-triage".into(),
            version_label: "2.0.0".into(),
            description: "v2".into(),
            declared_permissions: serde_json::json!({}),
            checks: Vec::new(),
        },
        "Step 1: v2 instructions.",
    );
    let ver2 = SkillStoreService::publish_bundle(scope.as_ref(), &bundle_v2, actor, now)
        .await
        .unwrap();
    assert_eq!(ver2.version, 2);
    assert!(matches!(
        SkillStoreService::load_for_bot(scope.as_ref(), bot_id, ver1.skill_id, ver2.id, &bundle_v2)
            .await,
        Err(SkillError::NotAllowlisted)
    ));

    let valid_toml = r#"
name = "toml-skill"
version_label = "1.0.0"
description = "valid"
instructions = "Run step 1."
[scripts]
"bin/run.sh" = "echo ok"
"#;
    let parsed = SkillBundle::from_toml_str(valid_toml).unwrap();
    assert!(parsed.scripts.contains_key("bin/run.sh"));
    assert!(
        parsed
            .effective_capability_grants()
            .granted_tools
            .is_empty()
    );

    let traversal_toml = r#"
name = "bad-path"
version_label = "1.0.0"
instructions = "hi"
[scripts]
"../escape.sh" = "id"
"#;
    assert!(matches!(
        SkillBundle::from_toml_str(traversal_toml),
        Err(SkillError::InvalidBundle(_))
    ));
    let abs_path_toml = r#"
name = "abs-path"
version_label = "1.0.0"
instructions = "hi"
[scripts]
"/abs/escape.sh" = "id"
"#;
    assert!(matches!(
        SkillBundle::from_toml_str(abs_path_toml),
        Err(SkillError::InvalidBundle(_))
    ));

    // Exact boundary tests for size and name validation (Catches boundary mutants)
    let huge_toml = format!("name = \"x\"\n{}", "a".repeat(1024 * 1024));
    assert!(matches!(
        SkillBundle::from_toml_str(&huge_toml),
        Err(SkillError::InvalidBundle(_))
    ));
    let exact_instr = SkillBundle::new(
        SkillManifest {
            name: "n".repeat(128),
            version_label: "1.0".into(),
            description: "d".into(),
            declared_permissions: serde_json::json!({}),
            checks: Vec::new(),
        },
        "i".repeat(MAX_BUNDLE_INSTRUCTIONS_BYTES),
    );
    exact_instr.validate().unwrap();
    let over_instr = SkillBundle::new(
        exact_instr.manifest.clone(),
        "i".repeat(MAX_BUNDLE_INSTRUCTIONS_BYTES + 1),
    );
    assert!(over_instr.validate().is_err());
    let over_name = SkillBundle::new(
        SkillManifest {
            name: "n".repeat(129),
            version_label: "1.0".into(),
            description: "d".into(),
            declared_permissions: serde_json::json!({}),
            checks: Vec::new(),
        },
        "ok",
    );
    assert!(over_name.validate().is_err());
    let mut exact_script = exact_instr.clone();
    exact_script
        .scripts
        .insert("ok.sh".into(), vec![b'x'; MAX_SCRIPT_BYTES]);
    exact_script.validate().unwrap();
    exact_script
        .scripts
        .insert("too_big.sh".into(), vec![b'x'; MAX_SCRIPT_BYTES + 1]);
    assert!(exact_script.validate().is_err());
    let empty_ver = "name = \"ok\"\nversion_label = \"\"\ninstructions = \"hi\"\n";
    assert!(SkillBundle::from_toml_str(empty_ver).is_err());
    assert!(
        scope
            .skills()
            .revoke_bot_skill(bot_id, ver1.skill_id)
            .await
            .unwrap()
    );
}
