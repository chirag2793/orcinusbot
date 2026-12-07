#![no_main]

use chrono::Utc;
use libfuzzer_sys::fuzz_target;
use orcinus_mcp::oauth::validate_redirect_uri;
use orcinus_mcp::{OAuthCallback, OAuthPendingAuth, verify_oauth_callback};

fuzz_target!(|data: &[u8]| {
    if let Ok(raw) = std::str::from_utf8(data) {
        let _ = validate_redirect_uri(raw);
        if let Ok(pending) = OAuthPendingAuth::new(
            "https://app.orcinus.dev/oauth/callback",
            vec!["read".into()],
            Utc::now(),
        ) {
            let mut parts = raw.splitn(3, '\n');
            let redirect_uri = parts.next().unwrap_or("");
            let state = parts.next().unwrap_or("");
            let code = parts.next().unwrap_or("code");
            let cb = OAuthCallback {
                code: code.to_string().into(),
                state: state.to_string(),
                redirect_uri: redirect_uri.to_string(),
            };
            let _ = verify_oauth_callback(&pending, &cb);
        }
    }
});
