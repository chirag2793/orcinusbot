//! Search provider selection from settings: the free DuckDuckGo endpoint is the fallback,
//! a configured API key promotes a full web search provider.

use orcinus_search::SwappableSearchRegistry;
use std::collections::HashMap;

fn registry(pairs: &[(&str, &str)]) -> SwappableSearchRegistry {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    SwappableSearchRegistry::from_settings(|k| map.get(k).cloned())
}

#[test]
fn no_keys_keeps_duckduckgo_only() {
    let r = registry(&[]);
    assert_eq!(r.active_id(), "duckduckgo");
    assert_eq!(r.list_providers(), vec!["duckduckgo"]);
}

#[test]
fn a_key_registers_the_provider_and_makes_it_active() {
    let r = registry(&[("ORCINUS_TAVILY_API_KEY", "tvly-test")]);
    assert_eq!(r.active_id(), "tavily");
    assert_eq!(r.list_providers(), vec!["duckduckgo", "tavily"]);
}

#[test]
fn blank_key_is_ignored() {
    let r = registry(&[("ORCINUS_BRAVE_API_KEY", "   ")]);
    assert_eq!(r.active_id(), "duckduckgo");
}

#[test]
fn explicit_choice_wins_when_configured_and_is_ignored_when_not() {
    let both = registry(&[
        ("ORCINUS_TAVILY_API_KEY", "a"),
        ("ORCINUS_BRAVE_API_KEY", "b"),
        ("ORCINUS_SEARCH_PROVIDER", "brave"),
    ]);
    assert_eq!(both.active_id(), "brave");

    let unknown = registry(&[
        ("ORCINUS_TAVILY_API_KEY", "a"),
        ("ORCINUS_SEARCH_PROVIDER", "google"),
    ]);
    assert_eq!(unknown.active_id(), "tavily");
}
