#![no_main]

use libfuzzer_sys::fuzz_target;
use uggla_extdriver::{ExtMessage, decode_native_frame, validate_no_cookie_or_profile_access};

fuzz_target!(|data: &[u8]| {
    let _ = decode_native_frame(data);
    if let Ok(ExtMessage::Act {
        origin, payload, ..
    }) = serde_json::from_slice::<ExtMessage>(data)
    {
        let _ = validate_no_cookie_or_profile_access(&origin, &payload);
    }
});
