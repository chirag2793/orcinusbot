use std::collections::BTreeSet;

use orcinus_redactor::classes::SensitiveClass;
use orcinus_redactor::local_switch::{
    LocalModelEndpoint, ModelRoutingDecision, RedactorSwitchError, switch_to_local_model,
};
use orcinus_redactor::redact::{PrivacyRedactor, RedactError};

#[test]
fn redactor_removes_all_configured_classes_before_hosted_llm_egress() {
    let classes: BTreeSet<SensitiveClass> = [
        SensitiveClass::Names,
        SensitiveClass::Emails,
        SensitiveClass::Phones,
        SensitiveClass::Ids,
        SensitiveClass::Secrets,
        SensitiveClass::Paths,
    ]
    .into_iter()
    .collect();

    let redactor = PrivacyRedactor::new(classes, vec!["Alice Johnson".into()]);
    let raw = concat!(
        "prefix Alice Johnson middle Alice Johnson called from +1 (415) 555-0192 / alice@acme.example, ",
        "SSN 123-45-6789, API key sk-ant-secret998877665544, ",
        "adjacent bob@acme.example/home/alice/secrets/key.pem and C:\\Users\\alice\\tax.pdf"
    );

    let out = redactor.redact_for_hosted_llm(raw);
    for needle in [
        "Alice Johnson",
        "alice@acme.example",
        "bob@acme.example",
        "555-0192",
        "123-45-6789",
        "sk-ant-secret998877665544",
        "/home/alice/secrets/key.pem",
        "C:\\Users\\alice\\tax.pdf",
    ] {
        assert!(
            !out.redacted_text.contains(needle),
            "canary leaked into hosted LLM payload: {needle} -> {}",
            out.redacted_text
        );
    }
    for ph in [
        "[REDACTED:NAME]",
        "[REDACTED:EMAIL]",
        "[REDACTED:PHONE]",
        "[REDACTED:ID]",
        "[REDACTED:SECRET]",
        "[REDACTED:PATH]",
    ] {
        assert!(
            out.redacted_text.contains(ph),
            "missing expected placeholder {ph} in {}",
            out.redacted_text
        );
    }
    assert!(matches!(
        redactor.assert_clean_for_hosted(raw),
        Err(RedactError::ResidualSensitiveData(_))
    ));
    assert!(redactor.assert_clean_for_hosted(&out.redacted_text).is_ok());
    assert!(out.redaction_count >= 8);
}

#[test]
fn local_model_switch_routes_only_to_loopback_when_local_only() {
    let ok = switch_to_local_model(
        &LocalModelEndpoint {
            base_url: "http://127.0.0.1:11434/v1".into(),
            model_id: "qwen2.5:14b".into(),
        },
        true,
    )
    .unwrap();
    assert_eq!(
        ok,
        ModelRoutingDecision::LocalOpenAiCompatible {
            base_url: "http://127.0.0.1:11434/v1".into(),
            model_id: "qwen2.5:14b".into(),
        }
    );

    let err = switch_to_local_model(
        &LocalModelEndpoint {
            base_url: "https://api.openai.com/v1".into(),
            model_id: "gpt-4o".into(),
        },
        true,
    )
    .unwrap_err();
    assert!(matches!(err, RedactorSwitchError::NonLocalEndpoint(_)));
    assert!(matches!(
        switch_to_local_model(
            &LocalModelEndpoint {
                base_url: "not a url".into(),
                model_id: "m".into(),
            },
            true,
        ),
        Err(RedactorSwitchError::InvalidUrl(_))
    ));
    assert!(
        switch_to_local_model(
            &LocalModelEndpoint {
                base_url: "https://api.openai.com/v1".into(),
                model_id: "gpt-4o".into(),
            },
            false,
        )
        .is_ok()
    );
}
