mod bot_computer_013;
mod connectors;
mod desktop_007;
mod extra_surfaces_011;
mod routines_006;
mod scheduler_006;
mod web_ui;

use chrono::{Duration, Utc};
use proptest::prelude::*;
use uggla_agent::{IdleAction, LayeredIdleController};
use uggla_approvals::policy::{InitiatorKind, PolicyEffect, PolicyInput, RiskClass, evaluate};
use uggla_core::{OrgId, SubjectId};
use uggla_llm::{Delta, DeltaNormalizer, FinishReason};
use uggla_sandbox::cdp::{AxNode, AxSnapshot, ElementRef, validate_element_ref};
use uggla_store::PolicyRuleRecord;
use uggla_tools::tokenize::SessionTokenMap;
use uggla_vault::origin::{normalize_origin, origin_matches};
use uuid::Uuid;

fn idle_rank(action: IdleAction) -> u8 {
    match action {
        IdleAction::Active => 0,
        IdleAction::DimUi => 1,
        IdleAction::SuspendTabs => 2,
        IdleAction::PauseSandbox => 3,
        IdleAction::Hibernate => 4,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn delta_normalizer_emits_single_terminal_done_and_no_empty_chunks(
        texts in prop::collection::vec(".*", 0..24),
        terminate_early in any::<bool>(),
    ) {
        let mut norm = DeltaNormalizer::new();
        let mut emitted = Vec::new();
        for t in texts {
            emitted.extend(norm.push(Delta::Text(t)));
            if terminate_early {
                emitted.extend(norm.push(Delta::Done(FinishReason::Stop)));
            }
        }
        if let Some(d) = norm.finish() {
            emitted.push(d);
        }

        let done_count = emitted.iter().filter(|d| matches!(d, Delta::Done(_))).count();
        prop_assert_eq!(done_count, 1);
        prop_assert!(matches!(emitted.last(), Some(Delta::Done(_))));
        for d in &emitted {
            if let Delta::Text(s) = d {
                prop_assert!(!s.is_empty());
            }
        }
    }

    #[test]
    fn element_ref_validation_always_rejects_mismatched_tuple(
        page_id in "[a-z]{3,8}",
        frame_id in "[a-z]{3,8}",
        version in 1u64..100,
        node_id in 1i64..1000,
        other_page in "[a-z]{3,8}",
        other_frame in "[a-z]{3,8}",
        other_version in 1u64..100,
        other_node in 1i64..1000,
        interactive in any::<bool>(),
    ) {
        let valid_ref = ElementRef {
            page_id: page_id.clone(),
            frame_id: frame_id.clone(),
            backend_node_id: node_id,
            snapshot_version: version,
            role: "button".into(),
            name: "ok".into(),
        };
        let snap = AxSnapshot {
            page_id: page_id.clone(),
            active_frame_ids: vec![frame_id.clone()],
            version,
            nodes: vec![AxNode {
                element_ref: valid_ref.clone(),
                bounds: None,
                interactive,
            }],
        };

        prop_assert_eq!(validate_element_ref(&snap, &valid_ref).is_ok(), interactive);

        let probe = ElementRef {
            page_id: other_page.clone(),
            frame_id: other_frame.clone(),
            backend_node_id: other_node,
            snapshot_version: other_version,
            role: "button".into(),
            name: "ok".into(),
        };
        let tuple_matches = other_page == page_id
            && other_frame == frame_id
            && other_version == version
            && other_node == node_id;
        prop_assert_eq!(validate_element_ref(&snap, &probe).is_ok(), tuple_matches && interactive);
    }

    #[test]
    fn idle_severity_is_monotonic_non_decreasing_with_elapsed_time(
        t_a in 0i64..5000,
        delta in 0i64..5000,
    ) {
        let base = Utc::now();
        let ctrl = LayeredIdleController::new(base, 60, 300, 900, 3600);
        let a1 = ctrl.poll(base + Duration::seconds(t_a));
        let a2 = ctrl.poll(base + Duration::seconds(t_a + delta));
        prop_assert!(idle_rank(a2) >= idle_rank(a1));
    }

    #[test]
    fn origin_normalization_is_idempotent_and_rejects_subdomains_and_scheme_downgrade(
        label in "[a-z][a-z0-9]{1,8}",
        sub in "[a-z][a-z0-9]{1,6}",
        port in 1024u16..9000,
    ) {
        let raw = format!("https://{label}.example.com:{port}");
        let norm1 = normalize_origin(&raw).unwrap();
        let norm2 = normalize_origin(norm1.as_str()).unwrap();
        let http_downgrade = format!("http://{label}.example.com:{port}");
        let sub_injected = format!("https://{sub}.{label}.example.com:{port}");
        let wrong_port = format!("https://{label}.example.com:{}", port + 1);
        prop_assert_eq!(norm1.as_str(), norm2.as_str());
        prop_assert!(origin_matches(&raw, norm1.as_str()));
        prop_assert!(!origin_matches(&raw, &http_downgrade));
        prop_assert!(!origin_matches(&raw, &sub_injected));
        prop_assert!(!origin_matches(&raw, &wrong_port));
    }

    #[test]
    fn policy_deny_rule_always_overrides_allow_and_unknown_tool_denies(
        tool in "[a-z]{3,10}_[a-z]{3,8}",
        tainted in any::<bool>(),
    ) {
        let now = Utc::now();
        let org_id = OrgId::new();
        let bot_id = Uuid::new_v4();
        let created_by = SubjectId::new();
        let allow_rule = PolicyRuleRecord {
            id: Uuid::new_v4(),
            org_id,
            bot_id: Some(bot_id),
            tool_glob: "*".into(),
            risk_class: "send".into(),
            origin_matcher: None,
            taint_condition: "any".into(),
            effect: "allow".into(),
            taint_safe: true,
            scope: "always".into(),
            expires_at: None,
            created_by,
            version: 1,
        };
        let deny_rule = PolicyRuleRecord {
            id: Uuid::new_v4(),
            org_id,
            bot_id: Some(bot_id),
            tool_glob: tool.clone(),
            risk_class: "send".into(),
            origin_matcher: None,
            taint_condition: "any".into(),
            effect: "deny".into(),
            taint_safe: true,
            scope: "always".into(),
            expires_at: None,
            created_by,
            version: 1,
        };
        let dec = evaluate(
            &[allow_rule, deny_rule],
            &PolicyInput {
                org_id,
                bot_id,
                tool_name: tool,
                risk_class: Some(RiskClass::Send),
                origin: None,
                tainted,
                initiator: InitiatorKind::Human,
                now,
            },
        );
        prop_assert_eq!(dec.effect, PolicyEffect::Deny);

        let unknown_dec = evaluate(
            &[],
            &PolicyInput {
                org_id,
                bot_id,
                tool_name: "completely_unrecognized_prop_tool".into(),
                risk_class: None,
                origin: None,
                tainted,
                initiator: InitiatorKind::Human,
                now,
            },
        );
        prop_assert_eq!(unknown_dec.effect, PolicyEffect::Deny);
    }

    #[test]
    fn tokenizer_roundtrip_preserves_original_email_without_leaking_in_tokenized_form(
        local in "[a-z][a-z0-9]{2,8}",
        dom in "[a-z]{3,8}",
    ) {
        let email = format!("{local}@{dom}.example.org");
        let text = format!("Notify {email} promptly.");
        let mut tok = SessionTokenMap::new();
        let tokenized = tok.tokenize(&text);
        prop_assert!(!tokenized.contains(&email));
        prop_assert_eq!(tok.rehydrate(&tokenized), text);
    }
}
