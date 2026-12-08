#![cfg(feature = "driver")]
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use orcinus_sandbox::egress::{domain_allowed, is_denied_ip};
use proptest::prelude::*;

proptest! {
    #[test]
    fn ipv4_private_loopback_link_local_cgnat_always_denied(a in any::<u8>(), b in any::<u8>(), c in any::<u8>(), d in any::<u8>()) {
        let v4 = Ipv4Addr::new(a, b, c, d);
        let mapped_v6 = v4.to_ipv6_mapped();
        let ip4 = IpAddr::V4(v4);
        let ip6 = IpAddr::V6(mapped_v6);

        // IPv4-mapped IPv6 must match IPv4 decision identically.
        prop_assert_eq!(is_denied_ip(ip4, &[]), is_denied_ip(ip6, &[]));

        let must_deny = a == 127
            || a == 10
            || a == 0
            || (a == 172 && (16..=31).contains(&b))
            || (a == 192 && b == 168)
            || (a == 169 && b == 254)
            || (a == 100 && (64..=127).contains(&b))
            || a >= 224;
        if must_deny {
            prop_assert!(is_denied_ip(ip4, &[]));
            prop_assert!(is_denied_ip(ip6, &[]));
        }
    }

    #[test]
    fn host_interface_ips_always_denied(octets in any::<[u8; 4]>()) {
        let ip = IpAddr::V4(Ipv4Addr::from(octets));
        prop_assert!(is_denied_ip(ip, &[ip]));
    }

    #[test]
    fn ipv6_ula_link_local_loopback_always_denied(tail in any::<[u16; 7]>()) {
        let ula = Ipv6Addr::new(0xfd00, tail[0], tail[1], tail[2], tail[3], tail[4], tail[5], tail[6]);
        let ll = Ipv6Addr::new(0xfe80, tail[0], tail[1], tail[2], tail[3], tail[4], tail[5], tail[6]);
        prop_assert!(is_denied_ip(IpAddr::V6(ula), &[]));
        prop_assert!(is_denied_ip(IpAddr::V6(ll), &[]));
        prop_assert!(is_denied_ip(IpAddr::V6(Ipv6Addr::LOCALHOST), &[]));
    }

    #[test]
    fn domain_allowlist_requires_exact_or_subdomain_match(prefix in "[a-z0-9]{1,8}") {
        let allow = vec!["example.com".to_string()];
        let sub = format!("{prefix}.example.com");
        let glued = format!("{prefix}example.com");
        prop_assert!(domain_allowed("example.com", &allow));
        prop_assert!(domain_allowed(&sub, &allow));
        prop_assert!(!domain_allowed(&glued, &allow));
        prop_assert!(!domain_allowed("example.com.evil.org", &allow));
    }
}
