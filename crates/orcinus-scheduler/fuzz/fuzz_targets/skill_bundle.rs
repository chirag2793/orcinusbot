#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_skills::bundle::SkillBundle;
use orcinus_skills::digest::compute_bundle_digest;

fuzz_target!(|data: &[u8]| {
    if let Ok(raw) = std::str::from_utf8(data) {
        if let Ok(bundle) = SkillBundle::from_toml_str(raw) {
            let grants = bundle.effective_capability_grants();
            assert!(grants.granted_tools.is_empty());
            assert!(grants.granted_secrets.is_empty());
            let _ = compute_bundle_digest(&bundle);
        }
    }
});
