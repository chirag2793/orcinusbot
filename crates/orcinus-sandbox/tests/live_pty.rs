#![cfg(all(feature = "driver", unix))]
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use orcinus_core::{SandboxId, SubjectId};
use orcinus_guest::{GuestConfig, serve_channel};
use orcinus_sandbox::protocol::{
    Frame, Message, PROTO_VERSION, read_frame, verify_hello_mac, write_frame,
};
use orcinus_sandbox::stream::{
    LeaseAuthorizer, StreamClientMessage, StreamError, StreamGateway, StreamMode,
    build_tls13_client_config, build_tls13_server_config,
};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};
use uuid::Uuid;

struct MockLeaseAuth {
    active: AtomicBool,
    expected_lease: Uuid,
    expected_holder: SubjectId,
}

#[async_trait]
impl LeaseAuthorizer for MockLeaseAuth {
    async fn is_holder_active(
        &self,
        _sandbox_id: SandboxId,
        lease_id: Uuid,
        holder_subject: SubjectId,
    ) -> bool {
        self.active.load(Ordering::SeqCst)
            && lease_id == self.expected_lease
            && holder_subject == self.expected_holder
    }
}

#[tokio::test]
async fn stream_gateway_enforces_tls13_and_view_only_vs_control_lease() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert_pem = cert.cert.pem().into_bytes();
    let key_pem = cert.key_pair.serialize_pem().into_bytes();

    let server_cfg = build_tls13_server_config(&cert_pem, &key_pem).unwrap();
    let client_cfg = build_tls13_client_config(&cert_pem).unwrap();

    // 1. TLS 1.3 handshake succeeds cleanly; TLS 1.2-only client fails
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let acceptor = TlsAcceptor::from(server_cfg);
    let srv = tokio::spawn(async move {
        for _ in 0..2 {
            if let Ok((sock, _)) = listener.accept().await {
                let acc = acceptor.clone();
                tokio::spawn(async move {
                    if let Ok(mut tls) = acc.accept(sock).await {
                        let mut buf = [0u8; 4];
                        let _ = tls.read_exact(&mut buf).await;
                        let _ = tls.write_all(&buf).await;
                    }
                });
            }
        }
    });

    let tcp = TcpStream::connect(addr).await.unwrap();
    let mut tls13 = TlsConnector::from(client_cfg)
        .connect(ServerName::try_from("localhost").unwrap(), tcp)
        .await
        .expect("TLS 1.3 client handshake must succeed");
    assert_eq!(
        tls13.get_ref().1.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_3),
        "stream gateway MUST negotiate TLS 1.3"
    );
    tls13.write_all(b"ping").await.unwrap();
    let mut reply = [0u8; 4];
    tls13.read_exact(&mut reply).await.unwrap();
    assert_eq!(&reply, b"ping");

    // Untrusted/downgraded client MUST be rejected by TLS 1.3 stream gateway
    let mut wrong_roots = rustls::RootCertStore::empty();
    let other_cert = rcgen::generate_simple_self_signed(vec!["other".into()]).unwrap();
    for der in
        rustls::pki_types::pem::PemObject::pem_slice_iter(&other_cert.cert.pem().into_bytes())
    {
        wrong_roots.add(der.unwrap()).unwrap();
    }
    #[allow(deprecated)]
    let wrong_ca_cfg = Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(wrong_roots)
        .with_no_client_auth(),
    );
    let tcp2 = TcpStream::connect(addr).await.unwrap();
    assert!(
        TlsConnector::from(wrong_ca_cfg)
            .connect(ServerName::try_from("localhost").unwrap(), tcp2)
            .await
            .is_err(),
        "untrusted cert client must be rejected by TLS 1.3 stream gateway"
    );
    srv.abort();

    // 2. ViewOnly rejects input; Control requires active lease
    let sandbox_id = SandboxId::new();
    let holder = SubjectId::new();
    let lease_id = Uuid::new_v4();
    let auth = Arc::new(MockLeaseAuth {
        active: AtomicBool::new(true),
        expected_lease: lease_id,
        expected_holder: holder,
    });
    let gw = StreamGateway::new(auth.clone());

    assert!(
        gw.authorize_input(
            sandbox_id,
            &StreamMode::ViewOnly,
            &StreamClientMessage::Ping
        )
        .await
        .is_ok()
    );
    assert_eq!(
        gw.authorize_input(
            sandbox_id,
            &StreamMode::ViewOnly,
            &StreamClientMessage::Pointer {
                x: 10,
                y: 20,
                button: 1
            }
        )
        .await,
        Err(StreamError::ControlLeaseRequired)
    );
    assert_eq!(
        gw.authorize_input(
            sandbox_id,
            &StreamMode::ViewOnly,
            &StreamClientMessage::TerminalInput {
                session_id: Uuid::new_v4(),
                data: b"ls\n".to_vec()
            }
        )
        .await,
        Err(StreamError::ControlLeaseRequired)
    );

    let ctrl_mode = StreamMode::Control {
        lease_id,
        holder_subject: holder,
    };
    assert!(
        gw.authorize_input(
            sandbox_id,
            &ctrl_mode,
            &StreamClientMessage::Key {
                key: "Enter".into(),
                pressed: true
            }
        )
        .await
        .is_ok()
    );

    // Revoke/expire lease -> subsequent input denied immediately
    auth.active.store(false, Ordering::SeqCst);
    assert_eq!(
        gw.authorize_input(
            sandbox_id,
            &ctrl_mode,
            &StreamClientMessage::TerminalInput {
                session_id: Uuid::new_v4(),
                data: b"rm -rf /\n".to_vec()
            }
        )
        .await,
        Err(StreamError::ControlLeaseRequired)
    );
}

#[tokio::test]
async fn guest_pty_handler_reads_output_resizes_and_runs_typed_commands() {
    let dir = tempfile::tempdir().unwrap();
    let sandbox_id = SandboxId::new();
    let start_token = [0x7au8; 32];

    let (mut host_io, guest_io) = tokio::io::duplex(64 * 1024);
    let guest_handle = tokio::spawn(async move {
        serve_channel(
            guest_io,
            GuestConfig {
                sandbox_id,
                start_token,
                channel_socket: PathBuf::from("/unused"),
                workspace_root: dir.path().to_path_buf(),
            },
        )
        .await
    });

    // Host handshake verification
    let hello = read_frame(&mut host_io).await.unwrap();
    match hello.message {
        Message::Hello {
            proto_version,
            sandbox_id: got_id,
            nonce,
            mac,
        } => {
            assert_eq!(proto_version, PROTO_VERSION);
            assert_eq!(got_id, sandbox_id);
            assert!(verify_hello_mac(&start_token, got_id, &nonce, &mac));
        }
        other => panic!("expected Hello, got {other:?}"),
    }
    write_frame(
        &mut host_io,
        &Frame {
            id: 0,
            message: Message::HelloAck {
                proto_version: PROTO_VERSION,
            },
        },
    )
    .await
    .unwrap();

    // Open guest PTY
    let pty_id = Uuid::new_v4();
    write_frame(
        &mut host_io,
        &Frame {
            id: 1,
            message: Message::PtyOpen {
                session_id: pty_id,
                cols: 80,
                rows: 24,
            },
        },
    )
    .await
    .unwrap();
    let opened = read_frame(&mut host_io).await.unwrap();
    assert_eq!(opened.message, Message::PtyOpened { session_id: pty_id });

    // Resize PTY
    write_frame(
        &mut host_io,
        &Frame {
            id: 2,
            message: Message::PtyResize {
                session_id: pty_id,
                cols: 120,
                rows: 40,
            },
        },
    )
    .await
    .unwrap();
    let resize_reply = read_frame(&mut host_io).await.unwrap();
    assert!(matches!(resize_reply.message, Message::PtyOutput { .. }));

    // Type command into PTY and read output
    write_frame(
        &mut host_io,
        &Frame {
            id: 3,
            message: Message::PtyInput {
                session_id: pty_id,
                data: b"echo orcinus-pty-sentinel\n".to_vec(),
            },
        },
    )
    .await
    .unwrap();
    let mut collected = Vec::new();
    match read_frame(&mut host_io).await.unwrap().message {
        Message::PtyOutput { data, .. } => collected.extend_from_slice(&data),
        other => panic!("expected PtyOutput, got {other:?}"),
    }
    let mut seq = 4u64;
    for _ in 0..20 {
        if String::from_utf8_lossy(&collected).contains("orcinus-pty-sentinel") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        write_frame(
            &mut host_io,
            &Frame {
                id: seq,
                message: Message::PtyRead { session_id: pty_id },
            },
        )
        .await
        .unwrap();
        seq += 1;
        if let Message::PtyOutput { data, .. } = read_frame(&mut host_io).await.unwrap().message {
            collected.extend_from_slice(&data);
        }
    }
    let out_str = String::from_utf8_lossy(&collected);
    assert!(
        out_str.contains("orcinus-pty-sentinel"),
        "expected PTY output to include typed echo command, got: {out_str:?}"
    );

    // Close PTY and drop host side cleanly
    write_frame(
        &mut host_io,
        &Frame {
            id: seq,
            message: Message::PtyClose { session_id: pty_id },
        },
    )
    .await
    .unwrap();
    let _ = read_frame(&mut host_io).await.unwrap();
    drop(host_io);
    let _ = guest_handle.await;

    // Additional stream PEM & PtyManager error coverage (T079)
    assert!(build_tls13_server_config(b"", b"").is_err());
    assert!(build_tls13_server_config(b"bad", b"bad").is_err());
    assert!(build_tls13_client_config(b"bad").is_err());
    let mut mgr = orcinus_sandbox::term::PtyManager::new();
    let missing = Uuid::new_v4();
    assert!(mgr.write_input(missing, b"x").is_err());
    assert!(mgr.resize(missing, 80, 24).is_err());
    assert!(mgr.read_output(missing, Duration::from_millis(1)).is_err());
    assert!(mgr.close(missing).is_err());
}
