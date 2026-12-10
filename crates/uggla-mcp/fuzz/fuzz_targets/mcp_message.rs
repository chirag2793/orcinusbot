#![no_main]

use libfuzzer_sys::fuzz_target;
use rmcp::model::ServerJsonRpcMessage;

fuzz_target!(|data: &[u8]| {
    let _ = serde_json::from_slice::<ServerJsonRpcMessage>(data);
});
