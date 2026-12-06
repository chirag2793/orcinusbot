#![no_main]

use chrono::Utc;
use libfuzzer_sys::fuzz_target;
use orcinus_approvals::policy::{InitiatorKind, PolicyInput, RiskClass, evaluate};
use orcinus_core::{OrgId, SubjectId};
use uuid::Uuid;

// Note: use store::PolicyRuleRecord cleanly
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let now = Utc::now();
        let org_id = OrgId::new();
        let bot_id = Uuid::new_v4();
        let mut lines = s.lines();
        let tool_glob = lines.next().unwrap_or("*").to_string();
        let risk_class = lines.next().unwrap_or("send").to_string();
        let effect = lines.next().unwrap_or("ask").to_string();
        let tool_name = lines.next().unwrap_or("browser.click").to_string();
        let rule = orcinus_store::PolicyRuleRecord {
            id: Uuid::new_v4(),
            org_id,
            bot_id: Some(bot_id),
            tool_glob,
            risk_class,
            origin_matcher: lines.next().map(str::to_string),
            taint_condition: "any".into(),
            effect,
            taint_safe: false,
            scope: "always".into(),
            expires_at: None,
            created_by: SubjectId::new(),
            version: 1,
        };
        let _ = evaluate(
            &[rule],
            &PolicyInput {
                org_id,
                bot_id,
                tool_name,
                risk_class: Some(RiskClass::Send),
                origin: Some("https://example.com".into()),
                tainted: true,
                initiator: InitiatorKind::Bot,
                now,
            },
        );
    }
});
