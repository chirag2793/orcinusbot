#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_mcp::ConnectorManifest;

fuzz_target!(|data: &[u8]| {
    if let Ok(raw) = std::str::from_utf8(data) {
        if let Ok(manifest) = ConnectorManifest::from_toml_str(raw) {
            let _ = manifest.canonical_bytes();
            let _ = manifest.manifest_digest();
        }
    }
});
