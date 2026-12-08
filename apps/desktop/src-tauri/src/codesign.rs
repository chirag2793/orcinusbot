use orcinus_store::UpdateChannel;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CodesignError {
    #[error("stable release channel refuses unsigned or test-cert mode")]
    FailClosedOnStable,
    #[error("missing required cloud signing credentials: {0}")]
    MissingCredentials(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodesignProvider {
    AzureTrustedSigning,
    AppleDeveloperIdNotary,
    LinuxDebGpgOrSigstore,
    DryRunTestCert,
}

#[derive(Debug, Clone, Default)]
pub struct SigningCredentials {
    pub azure_endpoint_configured: bool,
    pub apple_notary_configured: bool,
    pub sigstore_configured: bool,
}

pub fn validate_signing_gate(
    channel: UpdateChannel,
    provider: CodesignProvider,
    creds: &SigningCredentials,
) -> Result<(), CodesignError> {
    if matches!(channel, UpdateChannel::Stable)
        && matches!(provider, CodesignProvider::DryRunTestCert)
    {
        return Err(CodesignError::FailClosedOnStable);
    }

    match provider {
        CodesignProvider::AzureTrustedSigning if !creds.azure_endpoint_configured => Err(
            CodesignError::MissingCredentials("AZURE_CODE_SIGNING_ENDPOINT"),
        ),
        CodesignProvider::AppleDeveloperIdNotary if !creds.apple_notary_configured => {
            Err(CodesignError::MissingCredentials("APPLE_DEVELOPER_ID"))
        }
        CodesignProvider::LinuxDebGpgOrSigstore
            if matches!(channel, UpdateChannel::Stable) && !creds.sigstore_configured =>
        {
            Err(CodesignError::MissingCredentials("COSIGN_KEY / OIDC"))
        }
        _ => Ok(()),
    }
}
