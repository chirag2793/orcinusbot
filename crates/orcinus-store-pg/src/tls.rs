use std::sync::Arc;

use orcinus_store::StoreError;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ProtocolVersion, RootCertStore};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

const PG_SSL_REQUEST: [u8; 8] = [0x00, 0x00, 0x00, 0x08, 0x04, 0xd2, 0x16, 0x2f];

/// Verifies that the PostgreSQL server supports and negotiates TLS 1.3 (and only TLS 1.3)
/// with valid certificate verification (`verify-full`) before opening the `sqlx` pool.
pub async fn verify_tls13_endpoint(
    host: &str,
    port: u16,
    ca_pem: Option<&[u8]>,
) -> Result<(), StoreError> {
    let mut tcp = TcpStream::connect((host, port))
        .await
        .map_err(|e| StoreError::Backend(format!("tls13 preflight tcp connect: {e}")))?;

    tcp.write_all(&PG_SSL_REQUEST)
        .await
        .map_err(|e| StoreError::Backend(format!("tls13 preflight SSLRequest: {e}")))?;

    let mut resp = [0u8; 1];
    tcp.read_exact(&mut resp)
        .await
        .map_err(|e| StoreError::Backend(format!("tls13 preflight response: {e}")))?;
    if resp[0] != b'S' {
        return Err(StoreError::Backend(
            "postgres server rejected SSLRequest; TLS 1.3 is required".into(),
        ));
    }

    let mut roots = RootCertStore::empty();
    if let Some(pem) = ca_pem {
        let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(pem)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| StoreError::Backend(format!("parse CA PEM: {e}")))?;
        for cert in certs {
            roots
                .add(cert)
                .map_err(|e| StoreError::Backend(format!("add CA cert: {e}")))?;
        }
    }

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| StoreError::Backend(format!("rustls tls13 config: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();

    let server_name = ServerName::try_from(host.to_string())
        .map_err(|e| StoreError::Backend(format!("invalid server name {host}: {e}")))?;

    let connector = TlsConnector::from(Arc::new(config));
    let tls = connector
        .connect(server_name, tcp)
        .await
        .map_err(|e| StoreError::Backend(format!("TLS 1.3 handshake failed: {e}")))?;

    let negotiated = tls.get_ref().1.protocol_version();
    if negotiated != Some(ProtocolVersion::TLSv1_3) {
        return Err(StoreError::Backend(format!(
            "refused non-TLS 1.3 connection: {negotiated:?}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn verify_tls13_endpoint_rejects_ssl_refusal_and_bad_ca_or_host() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 8];
            s.read_exact(&mut req).await.unwrap();
            assert_eq!(req, PG_SSL_REQUEST);
            s.write_all(b"N").await.unwrap();
        });
        let err = verify_tls13_endpoint("127.0.0.1", addr.port(), None)
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::Backend(_)));
        srv.await.unwrap();

        // Server accepts 'S', invalid CA PEM fails closed
        let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let srv2 = tokio::spawn(async move {
            let (mut s, _) = listener2.accept().await.unwrap();
            let mut req = [0u8; 8];
            s.read_exact(&mut req).await.unwrap();
            s.write_all(b"S").await.unwrap();
        });
        let err2 = verify_tls13_endpoint("127.0.0.1", addr2.port(), Some(b"not-valid-pem\n---"))
            .await
            .unwrap_err();
        assert!(matches!(err2, StoreError::Backend(_)));
        srv2.await.unwrap();
    }
}
