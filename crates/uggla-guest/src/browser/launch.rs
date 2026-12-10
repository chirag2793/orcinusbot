#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromiumLaunchConfig {
    pub proxy_url: String,
    pub profile_dir: String,
    pub devtools_port: u16,
}

/// Builds Chromium CLI flags with the Chromium process sandbox strictly ENABLED
/// (FR-001: `--no-sandbox` is forbidden).
#[must_use]
pub fn build_chromium_args(cfg: &ChromiumLaunchConfig) -> Vec<String> {
    vec![
        "--headless=new".into(),
        "--disable-gpu".into(),
        "--disable-dev-shm-usage".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        // DevTools is for this process only: loopback, no cross-origin websocket access.
        "--remote-debugging-address=127.0.0.1".into(),
        // Every destination, loopback included, goes through the egress proxy. Without this,
        // Chromium would reach its own DevTools port directly from page content.
        "--proxy-bypass-list=<-loopback>".into(),
        // One tab; popups would open targets nobody is watching.
        "--block-new-web-contents".into(),
        "--disable-extensions".into(),
        "--disable-background-networking".into(),
        "--disable-sync".into(),
        "--disable-breakpad".into(),
        // A crash dump holds page memory. Keep it on the volatile tmpfs, never in the
        // persistent workspace or the sealed profile.
        "--crash-dumps-dir=/tmp/crashpad".into(),
        "--mute-audio".into(),
        "--hide-scrollbars".into(),
        "--window-size=1280,800".into(),
        format!("--proxy-server={}", cfg.proxy_url),
        format!("--user-data-dir={}", cfg.profile_dir),
        format!("--remote-debugging-port={}", cfg.devtools_port),
        "about:blank".into(),
    ]
}

/// A browser the user can see, on their own machine: a dedicated profile, no proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalLaunchConfig {
    pub profile_dir: String,
    pub devtools_port: u16,
    /// Headless is for tests and machines without a display.
    pub headless: bool,
    /// Shown in the window's title bar and the task switcher, so the user can tell the bot's
    /// window from their own (spec 016, T009).
    pub window_name: Option<String>,
}

/// Flags for the local, visible browser. The process sandbox stays ON (`--no-sandbox` is never
/// passed) and DevTools listens on loopback only. There is no proxy: the user chose to give
/// this bot a real browser, so navigation limits are applied by the caller, not the network.
#[must_use]
pub fn build_local_chromium_args(cfg: &LocalLaunchConfig) -> Vec<String> {
    let mut args = vec![
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--remote-debugging-address=127.0.0.1".to_string(),
        // One tab: the driver follows a single page target.
        "--block-new-web-contents".to_string(),
        "--disable-sync".to_string(),
        "--disable-breakpad".to_string(),
        "--window-size=1280,900".to_string(),
        format!("--user-data-dir={}", cfg.profile_dir),
        format!("--remote-debugging-port={}", cfg.devtools_port),
    ];
    if let Some(name) = cfg
        .window_name
        .as_deref()
        .map(window_label)
        .filter(|n| !n.is_empty())
    {
        args.push(format!("--window-name={name}"));
    }
    if cfg.headless {
        args.push("--headless=new".to_string());
    }
    args.push("about:blank".to_string());
    args
}

/// A window name safe to pass as one argument: printable characters only, at most 80.
fn window_label(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod local_tests {
    use super::*;

    fn cfg(headless: bool) -> LocalLaunchConfig {
        LocalLaunchConfig {
            profile_dir: "/home/u/.local/share/uggla/browser/bot-1".into(),
            devtools_port: 9333,
            headless,
            window_name: None,
        }
    }

    #[test]
    fn the_window_is_named_after_the_bot_without_control_characters() {
        let mut c = cfg(false);
        c.window_name = Some("Uggla: Research\nOwl is using this window".into());
        let args = build_local_chromium_args(&c);
        let named: Vec<_> = args
            .iter()
            .filter(|a| a.starts_with("--window-name="))
            .collect();
        assert_eq!(named.len(), 1);
        assert!(!named[0].contains('\n'), "{named:?}");
        assert!(named[0].contains("ResearchOwl is using this window"));
        assert!(
            !build_local_chromium_args(&cfg(false))
                .iter()
                .any(|a| a.starts_with("--window-name"))
        );
    }

    #[test]
    fn local_flags_use_a_dedicated_profile_and_loopback_devtools() {
        let args = build_local_chromium_args(&cfg(false));
        assert!(
            args.contains(&"--user-data-dir=/home/u/.local/share/uggla/browser/bot-1".to_string())
        );
        assert!(args.contains(&"--remote-debugging-port=9333".to_string()));
        assert!(args.contains(&"--remote-debugging-address=127.0.0.1".to_string()));
    }

    #[test]
    fn local_flags_never_disable_the_process_sandbox_or_add_a_proxy() {
        for headless in [false, true] {
            let joined = build_local_chromium_args(&cfg(headless)).join(" ");
            assert!(!joined.contains("no-sandbox"), "{joined}");
            assert!(!joined.contains("proxy-server"), "{joined}");
        }
    }

    #[test]
    fn headless_only_when_asked() {
        assert!(
            !build_local_chromium_args(&cfg(false))
                .iter()
                .any(|a| a.starts_with("--headless"))
        );
        assert!(
            build_local_chromium_args(&cfg(true))
                .iter()
                .any(|a| a.starts_with("--headless"))
        );
    }
}
