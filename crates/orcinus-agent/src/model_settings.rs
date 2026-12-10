//! The model provider and key, set from the web app instead of the environment, so an installed
//! copy needs no shell. The key is sealed on disk with a key derived from the install's own key
//! and is never sent back to the browser.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use orcinus_core::{ProviderZdrMetadata, Region, ZdrStatus};
use orcinus_llm::{
    CompletionRequest, DeltaStream, LabelledFigure, LlmError, LlmProvider, PriceTable,
    ProviderCapabilities, ProviderKind, UsageSummary,
};
use orcinus_vault::{Envelope, PlaintextDek, open_with_dek, seal_with_dek};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::runtime::{PROVIDER_NAMES, provider_from_env, provider_from_parts};

const AAD: &[u8] = b"orcinus.model-key.v1";
const MAX_KEY_CHARS: usize = 512;

/// The provider the runtime calls. Saving new settings swaps what is behind it, so runs started
/// afterwards use the new key without a restart.
pub struct SwitchableProvider {
    inner: RwLock<(Arc<dyn LlmProvider>, ProviderKind)>,
    meta: ProviderZdrMetadata,
}

impl SwitchableProvider {
    #[must_use]
    pub fn new(inner: Arc<dyn LlmProvider>, kind: ProviderKind) -> Arc<Self> {
        Arc::new(Self {
            inner: RwLock::new((inner, kind)),
            // Keys the person supplies have unverified data retention, wherever they come from.
            meta: ProviderZdrMetadata {
                region: std::env::var("ORCINUS_LLM_REGION")
                    .ok()
                    .map_or(Region::Unknown, |r| Region::parse(&r)),
                zdr_status: ZdrStatus::ByoKeyUnverified,
            },
        })
    }

    fn current(&self) -> Arc<dyn LlmProvider> {
        match self.inner.read() {
            Ok(guard) => Arc::clone(&guard.0),
            Err(poisoned) => Arc::clone(&poisoned.into_inner().0),
        }
    }

    fn swap(&self, provider: Arc<dyn LlmProvider>, kind: ProviderKind) {
        match self.inner.write() {
            Ok(mut guard) => *guard = (provider, kind),
            Err(poisoned) => *poisoned.into_inner() = (provider, kind),
        }
    }
}

#[async_trait]
impl LlmProvider for SwitchableProvider {
    fn kind(&self) -> ProviderKind {
        self.current().kind()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.current().capabilities()
    }

    fn metadata(&self) -> Option<&ProviderZdrMetadata> {
        Some(&self.meta)
    }

    async fn stream(
        &self,
        req: CompletionRequest,
        cancel: CancellationToken,
    ) -> Result<DeltaStream, LlmError> {
        self.current().stream(req, cancel).await
    }

    fn usage_of(
        &self,
        response: &serde_json::Value,
        model: &str,
        table: &PriceTable,
    ) -> UsageSummary {
        self.current().usage_of(response, model, table)
    }

    fn limits_of(&self, headers: &http::HeaderMap) -> Vec<LabelledFigure> {
        self.current().limits_of(headers)
    }

    async fn list_models(&self) -> Result<Vec<orcinus_llm::ModelInfo>, LlmError> {
        self.current().list_models().await
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Saved {
    provider: String,
    base_url: Option<String>,
    /// `Envelope` bytes, base64.
    sealed_key: Option<String>,
}

/// What the settings page shows. The key itself never leaves the server.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ModelSettingsView {
    /// `saved`, `environment` or `none`.
    pub source: &'static str,
    pub provider: Option<String>,
    pub base_url: Option<String>,
    pub has_key: bool,
    /// The last four characters, enough to tell keys apart.
    pub key_hint: Option<String>,
    pub providers: Vec<&'static str>,
}

#[derive(Debug, Deserialize)]
pub struct SaveModelReq {
    pub provider: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SaveModelResult {
    pub settings: ModelSettingsView,
    /// Whether the provider accepted the key: `None` when it cannot list models to check.
    pub verified: Option<bool>,
    pub detail: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SettingsError {
    Invalid(String),
    Storage,
}

pub struct ModelSettings {
    file: Option<PathBuf>,
    dek: PlaintextDek,
    switch: Arc<SwitchableProvider>,
    saved: Mutex<Option<Saved>>,
    /// The key behind `saved`, kept so a change of model alone keeps it.
    key: Mutex<Option<String>>,
}

impl ModelSettings {
    /// Reads the saved settings, falling back to the environment. Returns the provider to put
    /// in the runtime state.
    pub fn load(
        file: Option<PathBuf>,
        seed: &[u8; 32],
        fallback: Arc<dyn LlmProvider>,
        fallback_kind: ProviderKind,
    ) -> (Arc<Self>, Arc<SwitchableProvider>) {
        let dek = PlaintextDek::from_bytes(
            Sha256::digest([b"orcinus.model-key".as_slice(), seed].concat()).into(),
        );
        let switch = SwitchableProvider::new(fallback, fallback_kind);
        let mut saved = None;
        let mut key = None;
        let probe = Self {
            file,
            dek,
            switch: Arc::clone(&switch),
            saved: Mutex::new(None),
            key: Mutex::new(None),
        };
        if let Some(found) = probe.read_file() {
            let unsealed = probe.unseal(&found);
            match provider_from_parts(
                &found.provider,
                found.base_url.clone(),
                unsealed.clone(),
                None,
            ) {
                Ok((provider, kind)) => {
                    switch.swap(provider, kind);
                    saved = Some(found);
                    key = unsealed;
                }
                Err(err) => tracing::warn!(%err, "saved model settings are not usable"),
            }
        }
        let settings = Arc::new(Self {
            saved: Mutex::new(saved),
            key: Mutex::new(key),
            ..probe
        });
        (settings, switch)
    }

    fn read_file(&self) -> Option<Saved> {
        let text = std::fs::read_to_string(self.file.as_deref()?).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn unseal(&self, saved: &Saved) -> Option<String> {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(saved.sealed_key.as_deref()?)
            .ok()?;
        let envelope = Envelope::from_bytes(&raw).ok()?;
        let plain = open_with_dek(&self.dek, AAD, &envelope).ok()?;
        plain.expose_utf8().ok().map(str::to_string)
    }

    pub async fn view(&self) -> ModelSettingsView {
        let providers = PROVIDER_NAMES.to_vec();
        if let Some(saved) = self.saved.lock().await.as_ref() {
            let key = self.key.lock().await;
            return ModelSettingsView {
                source: "saved",
                provider: Some(saved.provider.clone()),
                base_url: saved.base_url.clone(),
                has_key: key.is_some(),
                key_hint: key.as_deref().map(hint),
                providers,
            };
        }
        if let Ok(Some(_)) = provider_from_env() {
            return ModelSettingsView {
                source: "environment",
                provider: std::env::var("ORCINUS_LLM_PROVIDER").ok(),
                base_url: std::env::var("ORCINUS_LLM_BASE_URL").ok(),
                has_key: crate::runtime::secret_env("ORCINUS_LLM_API_KEY").is_some(),
                key_hint: None,
                providers,
            };
        }
        ModelSettingsView {
            source: "none",
            provider: None,
            base_url: None,
            has_key: false,
            key_hint: None,
            providers,
        }
    }

    pub async fn save(&self, req: SaveModelReq) -> Result<SaveModelResult, SettingsError> {
        let provider = req.provider.trim().to_ascii_lowercase();
        if !PROVIDER_NAMES.contains(&provider.as_str()) {
            return Err(SettingsError::Invalid(
                "Choose one of the listed providers.".into(),
            ));
        }
        let base_url = req
            .base_url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        if let Some(url) = &base_url
            && !(url.starts_with("https://") || url.starts_with("http://"))
        {
            return Err(SettingsError::Invalid(
                "The address must start with https:// or http://.".into(),
            ));
        }
        let mut stored_key = self.key.lock().await;
        let typed = req
            .api_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        if typed
            .as_ref()
            .is_some_and(|k| k.chars().count() > MAX_KEY_CHARS)
        {
            return Err(SettingsError::Invalid("That key is too long.".into()));
        }
        // Leaving the key box empty keeps the one already saved.
        let key = typed.or_else(|| stored_key.clone());
        if key.is_none() && provider != "openai-compat" {
            return Err(SettingsError::Invalid("Paste your API key.".into()));
        }
        let (built, kind) = provider_from_parts(&provider, base_url.clone(), key.clone(), None)
            .map_err(SettingsError::Invalid)?;
        let sealed_key = match &key {
            Some(k) => {
                let envelope = seal_with_dek(&self.dek, Uuid::new_v4(), AAD, k.as_bytes())
                    .map_err(|_| SettingsError::Storage)?;
                Some(base64::engine::general_purpose::STANDARD.encode(envelope.to_bytes()))
            }
            None => None,
        };
        let saved = Saved {
            provider,
            base_url,
            sealed_key,
        };
        if let Some(file) = &self.file {
            let text = serde_json::to_string_pretty(&saved).map_err(|_| SettingsError::Storage)?;
            crate::credentials::write_private(file, &text).map_err(|_| SettingsError::Storage)?;
        }
        self.switch.swap(Arc::clone(&built), kind);
        *stored_key = key;
        drop(stored_key);
        *self.saved.lock().await = Some(saved);

        // Ask the provider for its models: a wrong key fails here, not in the middle of a chat.
        let (verified, detail) =
            match tokio::time::timeout(Duration::from_secs(8), built.list_models()).await {
                Ok(Ok(models)) if models.is_empty() => (None, None),
                Ok(Ok(_)) => (Some(true), None),
                Ok(Err(err)) => (Some(false), Some(err.to_string())),
                Err(_) => (
                    Some(false),
                    Some("The provider did not answer in time.".into()),
                ),
            };
        Ok(SaveModelResult {
            settings: self.view().await,
            verified,
            detail,
        })
    }

    /// Forgets the saved key and goes back to the environment, if it names a provider.
    pub async fn clear(
        &self,
        fallback: Arc<dyn LlmProvider>,
        fallback_kind: ProviderKind,
    ) -> Result<ModelSettingsView, SettingsError> {
        if let Some(file) = &self.file {
            match std::fs::remove_file(file) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(SettingsError::Storage),
            }
        }
        *self.saved.lock().await = None;
        *self.key.lock().await = None;
        match provider_from_env() {
            Ok(Some((p, k))) => self.switch.swap(p, k),
            _ => self.switch.swap(fallback, fallback_kind),
        }
        Ok(self.view().await)
    }
}

fn hint(key: &str) -> String {
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::HeaderMap;

use crate::api::{
    ApiError, ApiState, FailClosedProvider, GovernanceHandles, append_audit, authenticate,
};

fn settings_of(gov: &GovernanceHandles) -> Result<&Arc<ModelSettings>, ApiError> {
    gov.model_settings
        .as_ref()
        .ok_or_else(|| ApiError::not_found("model settings are set through the environment here"))
}

pub(crate) async fn get_model_settings(
    State(state): State<ApiState>,
    Extension(gov): Extension<Arc<GovernanceHandles>>,
    headers: HeaderMap,
) -> Result<Json<ModelSettingsView>, ApiError> {
    authenticate(&state, &headers).await?;
    Ok(Json(settings_of(&gov)?.view().await))
}

pub(crate) async fn put_model_settings(
    State(state): State<ApiState>,
    Extension(gov): Extension<Arc<GovernanceHandles>>,
    headers: HeaderMap,
    Json(req): Json<SaveModelReq>,
) -> Result<Json<SaveModelResult>, ApiError> {
    let (principal, scope) = authenticate(&state, &headers).await?;
    let result = settings_of(&gov)?.save(req).await.map_err(|e| match e {
        SettingsError::Invalid(why) => ApiError::bad_request(why),
        SettingsError::Storage => ApiError::internal("could not save the model settings"),
    })?;
    // The key is never written to the audit log, only that it changed.
    append_audit(&*scope, &principal, "settings.model.saved", "model").await?;
    Ok(Json(result))
}

pub(crate) async fn delete_model_settings(
    State(state): State<ApiState>,
    Extension(gov): Extension<Arc<GovernanceHandles>>,
    headers: HeaderMap,
) -> Result<Json<ModelSettingsView>, ApiError> {
    let (principal, scope) = authenticate(&state, &headers).await?;
    let view = settings_of(&gov)?
        .clear(Arc::new(FailClosedProvider), ProviderKind::OpenAiCompat)
        .await
        .map_err(|_| ApiError::internal("could not remove the saved key"))?;
    append_audit(&*scope, &principal, "settings.model.cleared", "model").await?;
    Ok(Json(view))
}
