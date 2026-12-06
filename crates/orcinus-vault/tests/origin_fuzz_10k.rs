use orcinus_core::origin::{NormalizedOrigin, normalize_origin, origin_matches};
use proptest::prelude::*;

#[test]
fn origin_matcher_rejects_10000_non_bound_variants_sc005() {
    let bound = "https://login.example.com";
    assert!(origin_matches(bound, "https://login.example.com"));
    assert!(origin_matches(
        bound,
        "https://LOGIN.EXAMPLE.COM:443/signin?next=https://evil.com"
    ));

    let mut tested = 0usize;

    // 1. Homograph / confusable Unicode & Punycode variants (Cyrillic/Greek/fullwidth/accented)
    let confusables = [
        "https://l\u{043e}gin.example.com", // Cyrillic 'о'
        "https://login.ex\u{0430}mple.com", // Cyrillic 'а'
        "https://login.exampl\u{0435}.com", // Cyrillic 'е'
        "https://l\u{03bf}gin.example.com", // Greek 'ο'
        "https://login.examp1e.com",
        "https://login.xn--exmple-e1a.com",
        "https://\u{ff4c}ogin.example.com", // fullwidth 'l'
        "https://login.example.\u{0441}om", // Cyrillic 'с'
    ];
    for c in confusables {
        assert!(!origin_matches(bound, c), "homograph accepted: {c}");
        tested += 1;
    }

    // 2. 10,000+ deterministic fuzzed variants (subdomains, ports, schemes, redirects, userinfo, paths)
    let prefixes = ["", "evil.", "login.", "api.", "a.b.", "login-example-com."];
    let suffixes = ["", ".evil.com", ".example.org", ".co.uk", "-evil.com", "."];
    let schemes = ["https", "http", "ftp", "javascript", "data", "ws"];
    let ports = ["", ":80", ":443", ":8443", ":8080", ":0", ":65535"];
    let paths = [
        "",
        "/",
        "/login",
        "/redirect?to=https://login.example.com",
        "@evil.com",
        "\\@evil.com",
    ];

    'outer: for p in prefixes {
        for s in suffixes {
            for sch in schemes {
                for port in ports {
                    for path in paths {
                        let candidate = format!("{sch}://{p}login.example.com{s}{port}{path}");
                        let is_exact_canonical = sch == "https"
                            && p.is_empty()
                            && s.is_empty()
                            && (port.is_empty() || port == ":443")
                            && !path.starts_with('@')
                            && !path.starts_with('\\');
                        if !is_exact_canonical {
                            assert!(
                                !origin_matches(bound, &candidate),
                                "non-bound origin accepted: {candidate}"
                            );
                            tested += 1;
                            if tested >= 10_050 {
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
    }

    // Pad up to >= 10,000 if needed with randomized subdomain/port/homograph mutations
    let mut i = 0u32;
    while tested < 10_050 {
        let candidate = match i % 5 {
            0 => format!("https://sub{i}.login.example.com"),
            1 => format!("https://login.example.com:{}", 1024 + (i % 60_000)),
            2 => format!("http://login.example.com/r/{i}"),
            3 => format!("https://login.example.com@evil{i}.com"),
            _ => format!("https://xn--login-{i}.example.com"),
        };
        assert!(!origin_matches(bound, &candidate), "accepted {candidate}");
        tested += 1;
        i += 1;
    }

    assert!(tested >= 10_000);
    assert!(normalize_origin("https://user:pass@login.example.com").is_err());
    assert!(normalize_origin("not a url").is_err());
    let norm: NormalizedOrigin = normalize_origin("https://EXAMPLE.COM").unwrap();
    assert_eq!(norm.as_str(), "https://example.com:443");
}

proptest! {
    #[test]
    fn random_subdomains_and_userinfo_never_match_bound_origin(
        sub in "[a-z0-9]{1,12}",
        port in 1024u16..65000u16,
    ) {
        let bound = "https://vault.example.com";
        let sub_url = format!("https://{sub}.vault.example.com");
        let port_url = format!("https://vault.example.com:{port}");
        let userinfo_url = format!("https://vault.example.com@{sub}.evil.com");
        prop_assert!(!origin_matches(bound, &sub_url));
        prop_assert!(!origin_matches(bound, &port_url));
        prop_assert!(!origin_matches(bound, &userinfo_url));
    }
}
