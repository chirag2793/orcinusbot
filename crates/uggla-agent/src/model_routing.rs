//! Which model does which job. Tasks use the bot's model; housekeeping
//! that only condenses text (the rolling conversation summary) can use a cheaper, faster model
//! from the same provider, set per bot (`fast_model` in its settings) or for the server (`UGGLA_FAST_MODEL`). Staying on one provider keeps the
//! residency and zero-retention checks that were made for it valid.

/// The model that writes conversation summaries: the bot's own cheaper model if it has one, else
/// the server's (`UGGLA_FAST_MODEL`), else the bot's task model. Tasks never go through this;
/// they always use the bot's model.
#[must_use]
pub(crate) fn summary_model<'a>(
    task_model: &'a str,
    bot_fast: Option<&'a str>,
    server_fast: Option<&'a str>,
) -> &'a str {
    [bot_fast, server_fast]
        .into_iter()
        .flatten()
        .find(|m| !m.trim().is_empty())
        .unwrap_or(task_model)
}

/// A bot's own cheaper model, from its `fast_model` setting.
#[must_use]
pub(crate) fn bot_fast_model(config: &serde_json::Value) -> Option<String> {
    config
        .get("fast_model")
        .and_then(serde_json::Value::as_str)
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
}

/// The cheaper model from the environment, if one is set.
#[must_use]
pub(crate) fn fast_model_from_env() -> Option<String> {
    std::env::var("UGGLA_FAST_MODEL")
        .ok()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bots_own_fast_model_wins_over_the_servers_which_wins_over_the_task_model() {
        assert_eq!(summary_model("big", Some("bot"), Some("srv")), "bot");
        assert_eq!(summary_model("big", None, Some("srv")), "srv");
        assert_eq!(summary_model("big", None, None), "big");
        assert_eq!(summary_model("big", Some("  "), Some("srv")), "srv");
        assert_eq!(summary_model("big", Some(""), Some(" ")), "big");
    }

    #[test]
    fn a_bots_fast_model_is_read_from_its_config() {
        assert_eq!(
            bot_fast_model(&serde_json::json!({"model": "m", "fast_model": " small "})),
            Some("small".into())
        );
        assert_eq!(bot_fast_model(&serde_json::json!({"model": "m"})), None);
        assert_eq!(bot_fast_model(&serde_json::json!({"fast_model": 3})), None);
    }
}
