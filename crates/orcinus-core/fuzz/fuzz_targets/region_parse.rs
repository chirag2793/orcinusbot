#![no_main]

use chrono::Utc;
use libfuzzer_sys::fuzz_target;
use orcinus_core::{OrgResidency, ProviderZdrMetadata, Region, ZdrStatus, decide_provider};

fuzz_target!(|data: &[u8]| {
    if let Ok(raw) = std::str::from_utf8(data) {
        let region = Region::parse(raw);
        let meta = ProviderZdrMetadata {
            region,
            zdr_status: ZdrStatus::PlatformManagedZdr,
        };
        let _ = decide_provider(OrgResidency::Eu, Some(&meta), None, Utc::now());
    }
});
