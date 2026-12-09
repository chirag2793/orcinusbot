#![no_main]
use libfuzzer_sys::fuzz_target;
use orcinus_desktop::ipc::{IpcAuthGuard, IpcRequest};

fuzz_target!(|data: &[u8]| {
    let guard = IpcAuthGuard::new([0x22u8; 32]);
    if let Ok(req) = serde_json::from_slice::<IpcRequest>(data) {
        let _ = guard.dispatch(&req);
    }
});
