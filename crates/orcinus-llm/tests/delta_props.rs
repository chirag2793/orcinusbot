use orcinus_llm::{Delta, DeltaNormalizer, FinishReason, TokenUsage};
use proptest::prelude::*;

fn arb_delta() -> impl Strategy<Value = Delta> {
    prop_oneof![
        ".{0,12}".prop_map(Delta::Text),
        (0usize..4, "[a-z0-9]{1,8}", "[a-z_]{1,8}")
            .prop_map(|(index, id, name)| { Delta::ToolCallStart { index, id, name } }),
        (0usize..4, ".{0,16}").prop_map(|(index, json_fragment)| {
            Delta::ToolCallArgsDelta {
                index,
                json_fragment,
            }
        }),
        (0u64..1000, 0u64..1000).prop_map(|(input_tokens, output_tokens)| {
            Delta::Usage(TokenUsage {
                input_tokens,
                output_tokens,
                cached_tokens: None,
            })
        }),
        prop_oneof![
            Just(FinishReason::Stop),
            Just(FinishReason::ToolUse),
            Just(FinishReason::Length),
        ]
        .prop_map(Delta::Done),
    ]
}

proptest! {
    #[test]
    fn normalizer_emits_no_empty_fragments_and_at_most_one_done(raw in proptest::collection::vec(arb_delta(), 0..64)) {
        let mut norm = DeltaNormalizer::new();
        let mut out = Vec::new();
        for d in raw {
            out.extend(norm.push(d));
        }
        if let Some(tail) = norm.finish() {
            out.push(tail);
        }

        // Invariant 1: No empty text or empty tool-arg fragments
        for d in &out {
            match d {
                Delta::Text(s) => prop_assert!(!s.is_empty()),
                Delta::ToolCallArgsDelta { json_fragment, .. } => prop_assert!(!json_fragment.is_empty()),
                _ => {}
            }
        }

        // Invariant 2: Exactly one Done event at the end
        let done_count = out.iter().filter(|d| matches!(d, Delta::Done(_))).count();
        prop_assert_eq!(done_count, 1);
        prop_assert!(matches!(out.last(), Some(Delta::Done(_))));
    }
}
