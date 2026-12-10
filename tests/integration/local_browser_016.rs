//! The local browser, end to end (016): a real Chromium on this machine, driven through the
//! same tool path a bot uses, with the grant, the navigation limits and the kill switch.
//!
//! Needs a Chromium/Chrome binary and outbound internet, so it is `#[ignore]`d by default:
//!
//! ```text
//! UGGLA_LOCAL_BROWSER_BIN=/path/to/chrome \
//!   cargo test -p uggla-tests --test integration local_browser_016 -- --ignored --nocapture
//! ```

use serde_json::json;
use uggla_agent::local_browser::LocalBrowserManager;
use uggla_sandbox::cdp::ElementRef;
use uggla_sandbox::egress::EgressPolicyConfig;
use uuid::Uuid;

fn first_ref(snapshot: &str, role: &str, name_contains: &str) -> ElementRef {
    snapshot
        .lines()
        .skip_while(|l| !l.starts_with("Interactive elements"))
        .filter(|l| l.starts_with('{'))
        .filter_map(|l| serde_json::from_str::<ElementRef>(l).ok())
        .find(|r| r.role == role && r.name.contains(name_contains))
        .unwrap_or_else(|| panic!("no {role} `{name_contains}` in:\n{snapshot}"))
}

#[tokio::test]
#[ignore = "needs a local Chromium and the internet"]
async fn a_bot_drives_the_local_browser_within_its_limits_016() {
    let bin = std::env::var("UGGLA_LOCAL_BROWSER_BIN")
        .expect("set UGGLA_LOCAL_BROWSER_BIN to a Chrome/Chromium binary");
    let dir = tempfile::tempdir().unwrap();
    let manager = LocalBrowserManager::new(dir.path().to_path_buf(), Some(bin.into()), true);
    let bot = Uuid::new_v4();
    let policy = EgressPolicyConfig::default();
    let run = |tool: &'static str, args: serde_json::Value| {
        let manager = manager.clone();
        let policy = policy.clone();
        async move { manager.run(bot, tool, &args, &policy).await }
    };

    // Off until granted.
    assert!(
        run("browser_open", json!({"url": "https://example.com/"}))
            .await
            .is_err()
    );

    let on = manager
        .enable(bot, Some("Live test"), Some(10))
        .await
        .unwrap();
    assert!(on.active);

    // A real page, read as text, with the link that can be clicked.
    let opened = run("browser_open", json!({"url": "https://example.com/"}))
        .await
        .unwrap();
    assert!(opened.contains("Example Domain"), "{opened}");
    let snap = run("browser_snapshot", json!({})).await.unwrap();
    assert!(
        snap.contains("Page text:") && snap.contains("Example Domain"),
        "{snap}"
    );
    let link = first_ref(&snap, "link", "");
    let clicked = run("browser_click", json!({ "element_ref": link })).await;
    assert!(clicked.is_ok(), "{clicked:?}");

    // Private destinations are refused, and so is a scheme that reads local files.
    for url in [
        "http://127.0.0.1:8081/",
        "http://localhost/",
        "file:///etc/passwd",
    ] {
        let err = run("browser_open", json!({ "url": url }))
            .await
            .unwrap_err();
        assert!(!err.is_empty(), "{url}");
    }

    // The kill switch ends it at once.
    assert!(manager.revoke(bot).await);
    assert!(run("browser_snapshot", json!({})).await.is_err());
}
