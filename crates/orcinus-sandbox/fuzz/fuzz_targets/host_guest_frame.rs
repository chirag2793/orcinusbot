#![no_main]

use libfuzzer_sys::fuzz_target;
use orcinus_sandbox::protocol::Frame;
use orcinus_sandbox::stream::StreamClientMessage;

fuzz_target!(|data: &[u8]| {
    let _ = ciborium::de::from_reader::<Frame, _>(data);
    let _ = serde_json::from_slice::<StreamClientMessage>(data);
});
