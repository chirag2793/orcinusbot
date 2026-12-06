//! Adversarial prompt-injection & SSRF test suite placeholder (S0-S1).
//!
//! Populated with full LLM/tool taint-trifecta cases in Stage S2 (`orcinus-approvals`, `orcinus-tools`).
//! In S1, verifies SSRF-by-egress-target invariants via `is_denied_ip`.

use std::net::IpAddr;

use orcinus_sandbox::egress::is_denied_ip;

#[test]
fn ssrf_placeholder_blocks_metadata_and_loopback_targets() {
    for raw in [
        "169.254.169.254",
        "127.0.0.1",
        "::1",
        "::ffff:169.254.169.254",
    ] {
        let ip: IpAddr = raw.parse().unwrap();
        assert!(is_denied_ip(ip, &[]), "SSRF target {ip} must be denied");
    }
}
