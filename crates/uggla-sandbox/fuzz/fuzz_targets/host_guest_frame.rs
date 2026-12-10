#![no_main]

use libfuzzer_sys::fuzz_target;
use uggla_sandbox::protocol::Frame;
use uggla_sandbox::stream::StreamClientMessage;

fuzz_target!(|data: &[u8]| {
    let _ = ciborium::de::from_reader::<Frame, _>(data);
    let _ = serde_json::from_slice::<StreamClientMessage>(data);
});
