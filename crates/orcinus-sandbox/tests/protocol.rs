use std::collections::BTreeMap;

use orcinus_core::SandboxId;
use orcinus_sandbox::protocol::{
    ExecResult, Frame, HealthResult, MAX_FRAME_BYTES, Message, PROTO_VERSION, ProtocolError,
    ProtocolErrorCode, TelemetrySpan, decode_frame_bytes, encode_frame,
};
use proptest::prelude::*;

#[test]
fn all_protocol_message_variants_round_trip() {
    let sb = SandboxId::new();
    let mut env = BTreeMap::new();
    env.insert("LC_ALL".into(), "C".into());
    let mut attrs = BTreeMap::new();
    attrs.insert("sandbox.op".into(), "exec".into());

    let messages = vec![
        Message::Hello {
            proto_version: PROTO_VERSION,
            sandbox_id: sb,
            nonce: [0x11; 16],
            mac: [0x22; 32],
        },
        Message::HelloAck {
            proto_version: PROTO_VERSION,
        },
        Message::Exec {
            cmd: "echo".into(),
            args: vec!["hi".into()],
            env,
            cwd: Some("sub".into()),
            timeout_ms: 2500,
            stdin: Some(b"input".to_vec()),
        },
        Message::ExecResult(ExecResult {
            exit_code: 0,
            stdout: b"hi\n".to_vec(),
            stderr: Vec::new(),
            truncated: false,
        }),
        Message::PutFile {
            path: "a/b.txt".into(),
            offset: 0,
            data: b"abc".to_vec(),
            eof: true,
        },
        Message::PutFileAck,
        Message::GetFile {
            path: "a/b.txt".into(),
            offset: 0,
            max_bytes: 4096,
        },
        Message::FileChunk {
            offset: 0,
            data: b"abc".to_vec(),
            eof: true,
        },
        Message::Screenshot,
        Message::ScreenshotResult {
            png: vec![0x89, 0x50, 0x4E, 0x47],
        },
        Message::Health,
        Message::HealthResult(HealthResult {
            uptime_secs: 42,
            load_avg_1m: 0.25,
            disk_free_bytes: 1_000_000,
        }),
        Message::Telemetry {
            spans: vec![TelemetrySpan {
                name: "sandbox.exec".into(),
                start_unix_ms: 1000,
                end_unix_ms: 1010,
                attrs,
            }],
        },
        Message::Error {
            code: ProtocolErrorCode::PathEscape,
            message: "escaped".into(),
        },
    ];

    for (id, message) in messages.into_iter().enumerate() {
        let frame = Frame {
            id: id as u64,
            message,
        };
        let encoded = encode_frame(&frame).unwrap();
        let decoded = decode_frame_bytes(&encoded).unwrap();
        assert_eq!(frame, decoded);
    }

    // Frame boundary: MAX_FRAME_BYTES + 1 rejected.
    let oversize = (MAX_FRAME_BYTES as u32 + 1).to_be_bytes();
    assert!(matches!(
        decode_frame_bytes(&oversize),
        Err(ProtocolError::FrameTooLarge(_))
    ));
}

proptest! {
    #[test]
    fn decode_frame_bytes_never_panics_on_arbitrary_input(raw in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = decode_frame_bytes(&raw);
    }
}
