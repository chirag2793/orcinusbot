use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

#[derive(Debug, Error)]
pub enum RedactorSwitchError {
    #[error("invalid model endpoint URL: {0}")]
    InvalidUrl(String),
    #[error("local-only mode refuses non-loopback endpoint: {0}")]
    NonLocalEndpoint(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalModelEndpoint {
    pub base_url: String,
    pub model_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelRoutingDecision {
    LocalOpenAiCompatible { base_url: String, model_id: String },
}

pub fn switch_to_local_model(
    endpoint: &LocalModelEndpoint,
    require_local_only: bool,
) -> Result<ModelRoutingDecision, RedactorSwitchError> {
    let parsed = Url::parse(&endpoint.base_url)
        .map_err(|e| RedactorSwitchError::InvalidUrl(e.to_string()))?;
    if require_local_only {
        let is_loopback = matches!(
            parsed.host_str(),
            Some("127.0.0.1" | "::1" | "[::1]" | "localhost")
        );
        if !is_loopback {
            return Err(RedactorSwitchError::NonLocalEndpoint(
                endpoint.base_url.clone(),
            ));
        }
    }
    Ok(ModelRoutingDecision::LocalOpenAiCompatible {
        base_url: endpoint.base_url.clone(),
        model_id: endpoint.model_id.clone(),
    })
}
