use std::sync::Arc;

use async_trait::async_trait;
use orcinus_core::{SandboxId, SubjectId};
use rustls::RootCertStore;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum StreamError {
    #[error("authentication failed")]
    Unauthorized,
    #[error("control lease required for input")]
    ControlLeaseRequired,
    #[error("tls configuration error: {0}")]
    TlsConfig(String),
    #[error("protocol error: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamMode {
    ViewOnly,
    Control {
        lease_id: Uuid,
        holder_subject: SubjectId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamClientMessage {
    Ping,
    Pointer { x: u32, y: u32, button: u8 },
    Key { key: String, pressed: bool },
    TerminalInput { session_id: Uuid, data: Vec<u8> },
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamServerMessage {
    Pong,
    ScreenPng { png: Vec<u8> },
    TerminalOutput { session_id: Uuid, data: Vec<u8> },
    Error { message: String },
}

#[async_trait]
pub trait LeaseAuthorizer: Send + Sync {
    async fn is_holder_active(
        &self,
        sandbox_id: SandboxId,
        lease_id: Uuid,
        holder_subject: SubjectId,
    ) -> bool;
}

/// Builds a TLS 1.3-only server configuration for stream gateway endpoints (FR-009).
pub fn build_tls13_server_config(
    cert_pem: &[u8],
    key_pem: &[u8],
) -> Result<Arc<rustls::ServerConfig>, StreamError> {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(cert_pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| StreamError::TlsConfig(format!("invalid server certificate PEM: {e}")))?;
    if certs.is_empty() {
        return Err(StreamError::TlsConfig("no server certificate found".into()));
    }
    let key = PrivateKeyDer::from_pem_slice(key_pem)
        .map_err(|e| StreamError::TlsConfig(format!("invalid private key PEM: {e}")))?;

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| StreamError::TlsConfig(format!("tls 1.3 setup failed: {e}")))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| StreamError::TlsConfig(format!("certificate load failed: {e}")))?;
    Ok(Arc::new(cfg))
}

/// Builds a TLS 1.3-only client configuration trusting `ca_pem`.
pub fn build_tls13_client_config(ca_pem: &[u8]) -> Result<Arc<rustls::ClientConfig>, StreamError> {
    let mut roots = RootCertStore::empty();
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(ca_pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| StreamError::TlsConfig(format!("invalid CA PEM: {e}")))?;
    if certs.is_empty() {
        return Err(StreamError::TlsConfig("no CA certificate found".into()));
    }
    for c in certs {
        roots
            .add(c)
            .map_err(|e| StreamError::TlsConfig(format!("add root cert failed: {e}")))?;
    }
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| StreamError::TlsConfig(format!("tls 1.3 client setup failed: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

/// Enforces View-Only vs active `ControlLease` input authorization across browser & terminal streams.
pub struct StreamGateway {
    authorizer: Arc<dyn LeaseAuthorizer>,
}

impl StreamGateway {
    #[must_use]
    pub fn new(authorizer: Arc<dyn LeaseAuthorizer>) -> Self {
        Self { authorizer }
    }

    pub async fn authorize_input(
        &self,
        sandbox_id: SandboxId,
        mode: &StreamMode,
        msg: &StreamClientMessage,
    ) -> Result<(), StreamError> {
        let is_input = matches!(
            msg,
            StreamClientMessage::Pointer { .. }
                | StreamClientMessage::Key { .. }
                | StreamClientMessage::TerminalInput { .. }
        );
        if !is_input {
            return Ok(());
        }
        match mode {
            StreamMode::ViewOnly => Err(StreamError::ControlLeaseRequired),
            StreamMode::Control {
                lease_id,
                holder_subject,
            } => {
                if self
                    .authorizer
                    .is_holder_active(sandbox_id, *lease_id, *holder_subject)
                    .await
                {
                    Ok(())
                } else {
                    Err(StreamError::ControlLeaseRequired)
                }
            }
        }
    }
}
