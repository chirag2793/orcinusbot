use chrono::{Duration, Utc};
use orcinus_agent::{IdleAction, LayeredIdleController};
use orcinus_llm::{Delta, DeltaNormalizer, FinishReason};
use orcinus_sandbox::cdp::{AxNode, AxSnapshot, ElementRef, validate_element_ref};
use proptest::prelude::*;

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
}
