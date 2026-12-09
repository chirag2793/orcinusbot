#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_sandbox::egress::{domain_permitted, parse_host_port, parse_http_proxy_url};

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = parse_host_port(&text, 443);
    let _ = parse_http_proxy_url(&text);
    let _ = domain_permitted(&text, &["example.org".into()], &["bad.example.org".into()]);
});
