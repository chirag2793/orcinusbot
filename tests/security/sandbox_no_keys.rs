use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use orcinus_core::SandboxId;
use orcinus_sandbox::container::ContainerDriver;
use orcinus_sandbox::driver::{DriverError, SandboxQuota, SandboxSpec};
use orcinus_sandbox::egress::EgressPolicyConfig;
use uuid::Uuid;

#[test]
fn container_spec_and_exec_reject_all_llm_and_connector_secret_env_vars() {
    for secret_name in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "AWS_SECRET_ACCESS_KEY",
        "SLACK_BOT_TOKEN",
        "GITHUB_TOKEN",
        "DB_PASSWORD",
        "VAULT_PRIVATE_KEY",
        "OAUTH_CREDENTIAL",
    ] {
        let mut env = BTreeMap::new();
        env.insert(secret_name.to_string(), "canary-secret-value".to_string());
        let err = ContainerDriver::validate_no_secret_env(&env)
            .expect_err("secret env key must be rejected");
        assert!(matches!(err, DriverError::SecretEnvRejected(_)));
    }

    let spec = SandboxSpec {
        sandbox_id: SandboxId::new(),
        bot_id: Uuid::new_v4(),
        image: "orcinusbot/guest:s1".into(),
        workspace_dir: PathBuf::from("/tmp/ws"),
        channel_dir: PathBuf::from("/tmp/chan"),
        egress_proxy_addr: SocketAddr::from(([127, 0, 0, 1], 8888)),
        egress_policy: EgressPolicyConfig::default(),
        start_token: [0xABu8; 32],
        quotas: SandboxQuota::default(),
    };
    let cfg = ContainerDriver::build_container_config(&spec);
    let env_list = cfg.env.unwrap_or_default();
    for entry in &env_list {
        let key = entry.split('=').next().unwrap_or_default();
        assert!(
            !key.contains("OPENAI")
                && !key.contains("ANTHROPIC")
                && !key.contains("AWS_")
                && !key.contains("CONNECTOR"),
            "unexpected secret-like env key in container config: {key}"
        );
    }
}
