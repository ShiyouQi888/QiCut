//! User-configured QiCut HTTP services with OS-protected credentials.

use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use http::{HeaderName, Method};
use serde::{Deserialize, Serialize};
use tempfile::Builder;
use thiserror::Error;
use url::Url;
use zeroize::{Zeroize, Zeroizing};

#[path = "QiCutPexelsVideoFetch.rs"]
mod qicut_pexels_video_fetch;
pub use qicut_pexels_video_fetch::{QiCutPexelsVideoFile, qicut_fetch_pexels_video_file};
#[path = "QiCutFalAudioFetch.rs"]
mod qicut_fal_audio_fetch;
pub use qicut_fal_audio_fetch::{QiCutFalAudioFile, qicut_fetch_fal_audio_file};
#[path = "QiCutFalImageFetch.rs"]
mod qicut_fal_image_fetch;
pub use qicut_fal_image_fetch::{QiCutFalImageFile, qicut_fetch_fal_image_file};
#[path = "QiCutFalVideoFetch.rs"]
mod qicut_fal_video_fetch;
pub use qicut_fal_video_fetch::{QiCutFalVideoFile, qicut_fetch_fal_video_file};
#[path = "QiCutVolcengineVideoFetch.rs"]
mod qicut_volcengine_video_fetch;
pub use qicut_volcengine_video_fetch::{
    QiCutVolcengineVideoFile, qicut_fetch_volcengine_video_file,
};
#[path = "QiCutPexelsImageFetch.rs"]
mod qicut_pexels_image_fetch;
pub use qicut_pexels_image_fetch::{QiCutPexelsImageFile, qicut_fetch_pexels_image_file};
#[path = "QiCutPixabayMediaFetch.rs"]
mod qicut_pixabay_media_fetch;
pub use qicut_pixabay_media_fetch::{
    QiCutPixabayImageFile, QiCutPixabayVideoFile, qicut_fetch_pixabay_image_file,
    qicut_fetch_pixabay_video_file,
};
#[path = "QiCutPinnedVisionModelFetch.rs"]
mod qicut_pinned_vision_model_fetch;
pub use qicut_pinned_vision_model_fetch::qicut_fetch_openfilm_vitmatte_model;
#[path = "QiCutFaceParserModelFetch.rs"]
mod qicut_face_parser_model_fetch;
pub use qicut_face_parser_model_fetch::qicut_fetch_openfilm_face_parser_model;
#[path = "QiCutServiceModels.rs"]
mod qicut_service_models;
pub use qicut_service_models::{QiCutServiceModel, QiCutServiceModelCatalog};
#[path = "QiCutOpenFilmModels.rs"]
mod qicut_openfilm_models;
pub use qicut_openfilm_models::{QiCutOpenFilmModel, QiCutOpenFilmModelCatalog};
#[path = "QiCutMcpStdioStore.rs"]
mod qicut_mcp_stdio_store;
pub use qicut_mcp_stdio_store::{
    QiCutMcpStdioError, QiCutMcpStdioServer, QiCutMcpStdioServerInput, QiCutMcpStdioServerSummary,
    QiCutMcpStdioStore,
};

const QICUT_SERVICE_SCHEMA_VERSION: u32 = 1;
const QICUT_SERVICE_FILE_NAME: &str = "QiCut-Services.json";
const QICUT_SERVICE_TIMEOUT: Duration = Duration::from_secs(600);
const QICUT_SERVICE_RESPONSE_LIMIT: u64 = 200 << 20;
const QICUT_SERVICE_NOTE_LIMIT: usize = 2000;
const QICUT_SERVICE_KEY_LIMIT: usize = 4096;
const QICUT_DPAPI_ENTROPY: &[u8] = b"QiCut user service credentials v1";
const QICUT_DEFAULT_AUTH: &str = "Authorization: Bearer {key}";

#[derive(Debug, Error)]
pub enum QiCutServiceError {
    #[error("QiCut service settings are unavailable: {0}")]
    SettingsUnavailable(String),
    #[error("cannot read or write QiCut service settings: {0}")]
    Io(#[from] std::io::Error),
    #[error("QiCut service settings are invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid QiCut service configuration: {0}")]
    InvalidConfiguration(String),
    #[error("QiCut service was not found: {0}")]
    ServiceNotFound(String),
    #[error("QiCut service credential protection failed: {0}")]
    Credential(String),
    #[error("QiCut service request failed: {0}")]
    Request(String),
    #[error("invalid QiCut service model catalog: {0}")]
    InvalidModelCatalog(String),
    #[error("invalid OpenFilm account model catalog: {0}")]
    InvalidOpenFilmModelCatalog(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct QiCutServiceRegistryFile {
    schema_version: u32,
    services: Vec<QiCutSavedService>,
}

impl Default for QiCutServiceRegistryFile {
    fn default() -> Self {
        Self {
            schema_version: QICUT_SERVICE_SCHEMA_VERSION,
            services: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutSavedService {
    id: String,
    name: String,
    base_url: String,
    auth_header: String,
    note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    protected_key: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutServiceSummary {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub auth_header: String,
    pub note: String,
    pub has_key: bool,
}

#[derive(Clone)]
pub struct QiCutServiceCallResponse {
    pub service_id: String,
    pub status: u16,
    pub content_type: Option<String>,
    pub session_id: Option<String>,
    /// Captured only for QiCut's Google Gemini resumable media upload workflow; never included in MCP output.
    pub google_upload_url: Option<Zeroizing<String>>,
    pub body: Vec<u8>,
}

pub struct QiCutServiceRequest<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub headers: &'a [(String, String)],
    pub content_type: Option<&'a str>,
    pub body: Option<&'a [u8]>,
    pub response_completion: Option<QiCutServiceResponseCompletion>,
}

#[derive(Clone, Copy, Debug)]
pub enum QiCutServiceResponseCompletion {
    McpJsonRpcResponseId(u64),
}

struct QiCutHttpResponse {
    status: u16,
    content_type: Option<String>,
    location: Option<String>,
    session_id: Option<String>,
    google_upload_url: Option<Zeroizing<String>>,
    body: Vec<u8>,
}

struct QiCutServiceResponseStream<'a> {
    on_chunk: &'a mut dyn FnMut(&[u8]) -> Result<(), String>,
    should_cancel: &'a mut dyn FnMut() -> bool,
}

struct QiCutServiceRequestControl<'borrow, 'callbacks> {
    response_completion: Option<QiCutServiceResponseCompletion>,
    timeout: Duration,
    stream: Option<&'borrow mut QiCutServiceResponseStream<'callbacks>>,
}

struct QiCutServiceRequestOptions<'borrow, 'callbacks> {
    timeout: Duration,
    stream: Option<&'borrow mut QiCutServiceResponseStream<'callbacks>>,
    credential_mode: QiCutServiceCredentialMode,
}

#[derive(Clone, Copy)]
enum QiCutServiceCredentialMode {
    Saved,
    Anonymous,
    RequiredPrefix(&'static str),
}

pub struct QiCutServiceConfigInput {
    pub id: Option<String>,
    pub name: String,
    pub base_url: String,
    pub auth_header: Option<String>,
    pub note: String,
    pub key: Option<Zeroizing<String>>,
    pub clear_key: bool,
}

pub struct QiCutOpenFilmLibraryFile {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

pub struct QiCutOpenFilmTransferResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// Download one catalog-addressed OpenFilm audio, cover, Fluent Emoji image, or pinned local vision
/// model with fixed-origin HTTPS, no redirects, and an explicit response limit.
pub fn qicut_fetch_openfilm_library_file(
    relative_path: &str,
    response_limit: u64,
) -> Result<QiCutOpenFilmLibraryFile, QiCutServiceError> {
    const MAX_LIBRARY_FILE_BYTES: u64 = 128 << 20;
    if relative_path.is_empty()
        || relative_path.len() > 512
        || relative_path.chars().any(char::is_control)
        || relative_path.contains('\\')
        || relative_path.contains('%')
        || relative_path.starts_with('/')
        || relative_path.split('/').any(|segment| {
            segment.is_empty()
                || segment == "."
                || segment == ".."
                || !segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
        || !(1..=MAX_LIBRARY_FILE_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm library file path or response limit is invalid".to_owned(),
        ));
    }
    let extension = relative_path.rsplit('.').next().unwrap_or_default();
    let extension = extension.to_ascii_lowercase();
    let expected_content_types: &[&str] = if (relative_path.starts_with("audio/music/")
        || relative_path.starts_with("audio/sfx/"))
        && matches!(extension.as_str(), "mp3" | "m4a")
    {
        match extension.as_str() {
            "mp3" => &["audio/mpeg"],
            "m4a" => &["audio/mp4"],
            _ => unreachable!("extension was checked above"),
        }
    } else if relative_path.starts_with("audio/covers/")
        && matches!(extension.as_str(), "jpg" | "jpeg")
    {
        &["image/jpeg"]
    } else if relative_path.starts_with("stickers/emoji/") && extension == "png" {
        &["image/png"]
    } else if relative_path == "models/birefnet-lite/model.onnx" {
        &["application/octet-stream", "application/onnx"]
    } else {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm library file type is not supported for this catalog path".to_owned(),
        ));
    };
    let mut target = Url::parse("https://openfilm.dev/library/").map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("fixed library URL is invalid: {error}"))
    })?;
    {
        let mut path_segments = target.path_segments_mut().map_err(|_| {
            QiCutServiceError::InvalidConfiguration(
                "fixed library URL cannot accept a path".to_owned(),
            )
        })?;
        for segment in relative_path.split('/') {
            path_segments.push(segment);
        }
    }
    if target.scheme() != "https" || target.host_str() != Some("openfilm.dev") {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm library downloads require the fixed HTTPS origin".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "OpenFilm library returned HTTP {}",
            response.status
        )));
    }
    let content_type = response
        .content_type
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !expected_content_types.contains(&content_type.as_str()) {
        return Err(QiCutServiceError::Request(format!(
            "OpenFilm library file declared unexpected content type {content_type}"
        )));
    }
    if response.body.is_empty() {
        return Err(QiCutServiceError::Request(
            "OpenFilm library returned an empty file".to_owned(),
        ));
    }
    Ok(QiCutOpenFilmLibraryFile {
        content_type,
        bytes: response.body,
    })
}

/// Read OpenFilm's fixed community-library manifest over HTTPS without redirects or credentials.
pub fn qicut_fetch_openfilm_community_catalog()
-> Result<QiCutOpenFilmLibraryFile, QiCutServiceError> {
    const MAX_CATALOG_BYTES: u64 = 2 << 20;
    let target =
        Url::parse("https://openfilm.dev/library/community/v1/catalog.json").map_err(|error| {
            QiCutServiceError::InvalidConfiguration(format!(
                "fixed OpenFilm community catalog URL is invalid: {error}"
            ))
        })?;
    if target.scheme() != "https" || target.host_str() != Some("openfilm.dev") {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm community catalog requires its fixed HTTPS origin".to_owned(),
        ));
    }
    let response = qicut_send_community_request(target, MAX_CATALOG_BYTES, Duration::from_secs(8))?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "OpenFilm community catalog returned HTTP {}",
            response.status
        )));
    }
    let content_type = response
        .content_type
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if content_type != "application/json" {
        return Err(QiCutServiceError::Request(format!(
            "OpenFilm community catalog declared unexpected content type {content_type}"
        )));
    }
    if response.body.is_empty() {
        return Err(QiCutServiceError::Request(
            "OpenFilm community catalog returned an empty manifest".to_owned(),
        ));
    }
    Ok(QiCutOpenFilmLibraryFile {
        content_type,
        bytes: response.body,
    })
}

/// Download one SHA-256-addressed OpenFilm community blob from its fixed HTTPS origin.
/// The caller must compare the returned bytes with the catalog's exact size and digest.
pub fn qicut_fetch_openfilm_community_blob(
    sha256: &str,
    response_limit: u64,
) -> Result<QiCutOpenFilmLibraryFile, QiCutServiceError> {
    const MAX_BLOB_BYTES: u64 = 50 << 20;
    if sha256.len() != 64
        || !sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        || !(1..=MAX_BLOB_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm community blob digest or response limit is invalid".to_owned(),
        ));
    }
    let target = Url::parse(&format!(
        "https://openfilm.dev/library/community/v1/blobs/{sha256}"
    ))
    .map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!(
            "fixed OpenFilm community blob URL is invalid: {error}"
        ))
    })?;
    if target.scheme() != "https" || target.host_str() != Some("openfilm.dev") {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm community blobs require the fixed HTTPS origin".to_owned(),
        ));
    }
    let response = qicut_send_community_request(target, response_limit, Duration::from_secs(30))?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "OpenFilm community blob returned HTTP {}",
            response.status
        )));
    }
    if response.body.is_empty() {
        return Err(QiCutServiceError::Request(
            "OpenFilm community blob returned an empty file".to_owned(),
        ));
    }
    Ok(QiCutOpenFilmLibraryFile {
        content_type: response.content_type.unwrap_or_default(),
        bytes: response.body,
    })
}

/// A byte file fetched from the fixed `raw.githubusercontent.com` origin without redirects or credentials.
pub struct QiCutGithubRawFile {
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

/// Fetch one GitHub raw file using validated owner, repository, revision, and path segments.
/// This deliberately has no caller-selectable host, headers, or redirect behavior.
pub fn qicut_fetch_github_raw_file(
    owner: &str,
    repository: &str,
    revision: &str,
    relative_path: &str,
    response_limit: u64,
) -> Result<QiCutGithubRawFile, QiCutServiceError> {
    const MAX_GITHUB_FILE_BYTES: u64 = 2 << 20;
    let valid_segment = |segment: &str| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    };
    if !valid_segment(owner)
        || !valid_segment(repository)
        || !(revision == "main"
            || (revision.len() == 40
                && revision
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))))
        || relative_path.is_empty()
        || relative_path.len() > 512
        || relative_path.contains('\\')
        || relative_path.contains('%')
        || relative_path.chars().any(char::is_control)
        || relative_path
            .split('/')
            .any(|segment| !valid_segment(segment))
        || !(1..=MAX_GITHUB_FILE_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "GitHub raw file path, revision, or response limit is invalid".to_owned(),
        ));
    }

    let mut target = Url::parse("https://raw.githubusercontent.com/").map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("fixed GitHub raw URL is invalid: {error}"))
    })?;
    {
        let mut path_segments = target.path_segments_mut().map_err(|_| {
            QiCutServiceError::InvalidConfiguration(
                "fixed GitHub raw URL cannot accept path segments".to_owned(),
            )
        })?;
        path_segments
            .clear()
            .push(owner)
            .push(repository)
            .push(revision);
        for segment in relative_path.split('/') {
            path_segments.push(segment);
        }
    }
    let cache_buster = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| QiCutServiceError::Request(error.to_string()))?
        .as_nanos()
        .to_string();
    target.query_pairs_mut().append_pair("read", &cache_buster);
    if target.scheme() != "https" || target.host_str() != Some("raw.githubusercontent.com") {
        return Err(QiCutServiceError::InvalidConfiguration(
            "GitHub raw file downloads require the fixed HTTPS origin".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "GitHub raw returned HTTP {}",
            response.status
        )));
    }
    if response.body.is_empty() {
        return Err(QiCutServiceError::Request(
            "GitHub raw returned an empty file".to_owned(),
        ));
    }
    Ok(QiCutGithubRawFile {
        content_type: response.content_type,
        bytes: response.body,
    })
}

#[derive(Clone, Debug)]
pub struct QiCutServiceStore {
    settings_path: PathBuf,
}

impl QiCutServiceStore {
    pub fn for_current_user() -> Result<Self, QiCutServiceError> {
        let config_directory = if let Some(app_data) = env::var_os("APPDATA") {
            PathBuf::from(app_data).join("QiCut")
        } else if let Some(config_home) = env::var_os("XDG_CONFIG_HOME") {
            PathBuf::from(config_home).join("qicut")
        } else if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
            PathBuf::from(home).join(".config").join("qicut")
        } else {
            return Err(QiCutServiceError::SettingsUnavailable(
                "neither APPDATA nor a user home directory is available".to_owned(),
            ));
        };
        Ok(Self {
            settings_path: config_directory.join(QICUT_SERVICE_FILE_NAME),
        })
    }

    pub fn list(&self) -> Result<Vec<QiCutServiceSummary>, QiCutServiceError> {
        Ok(self
            .load_registry()?
            .services
            .iter()
            .map(QiCutSavedService::summary)
            .collect())
    }

    /// Add a service or update one by its stable ID. `key` is protected before it reaches disk.
    pub fn put(
        &self,
        input: QiCutServiceConfigInput,
    ) -> Result<QiCutServiceSummary, QiCutServiceError> {
        let QiCutServiceConfigInput {
            id,
            name,
            base_url,
            auth_header,
            note,
            key,
            clear_key,
        } = input;
        let name = qicut_clean_name(&name)?;
        let note = qicut_clean_note(&note)?;
        let auth_header = qicut_clean_auth(auth_header.as_deref().unwrap_or(QICUT_DEFAULT_AUTH))?;
        let base_url = qicut_clean_base_url(&base_url)?;
        if clear_key && key.is_some() {
            return Err(QiCutServiceError::InvalidConfiguration(
                "provide a key or clear it, not both".to_owned(),
            ));
        }
        let replacement_key = key
            .as_deref()
            .map(|key| qicut_protect_key(key.as_str()))
            .transpose()?;
        let mut registry = self.load_registry()?;
        let existing_index = id.as_deref().map(|id| {
            registry
                .services
                .iter()
                .position(|service| service.id == id)
        });
        let existing_index = match existing_index {
            Some(Some(index)) => Some(index),
            Some(None) => {
                return Err(QiCutServiceError::ServiceNotFound(
                    id.expect("an update request includes a service ID")
                        .to_owned(),
                ));
            }
            None => None,
        };
        if registry
            .services
            .iter()
            .enumerate()
            .any(|(index, service)| {
                Some(index) != existing_index && service.name.eq_ignore_ascii_case(&name)
            })
        {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "a service named {name} already exists"
            )));
        }

        let id = existing_index
            .map(|index| registry.services[index].id.clone())
            .unwrap_or_else(|| qicut_unique_service_id(&name, &registry.services));
        let protected_key = if key.is_some() || clear_key {
            replacement_key
        } else {
            existing_index.and_then(|index| registry.services[index].protected_key.clone())
        };
        let service = QiCutSavedService {
            id,
            name,
            base_url,
            auth_header,
            note,
            protected_key,
        };
        if let Some(index) = existing_index {
            registry.services[index] = service.clone();
        } else {
            registry.services.push(service.clone());
        }
        self.save_registry(&registry)?;
        Ok(service.summary())
    }

    pub fn remove(&self, id: &str) -> Result<(), QiCutServiceError> {
        let mut registry = self.load_registry()?;
        let Some(index) = registry
            .services
            .iter()
            .position(|service| service.id == id)
        else {
            return Err(QiCutServiceError::ServiceNotFound(id.to_owned()));
        };
        registry.services.remove(index);
        self.save_registry(&registry)
    }

    pub fn remove_key(&self, id: &str) -> Result<QiCutServiceSummary, QiCutServiceError> {
        let mut registry = self.load_registry()?;
        let Some(service) = registry
            .services
            .iter_mut()
            .find(|service| service.id == id)
        else {
            return Err(QiCutServiceError::ServiceNotFound(id.to_owned()));
        };
        service.protected_key = None;
        let summary = service.summary();
        self.save_registry(&registry)?;
        Ok(summary)
    }

    /// Query and validate one configured OpenAI-compatible service's bounded model catalog.
    /// Credentials stay inside the service store and are never included in the returned catalog.
    pub fn models(&self, id: &str) -> Result<QiCutServiceModelCatalog, QiCutServiceError> {
        const RESPONSE_LIMIT: u64 = 2 << 20;
        let response = self.call_bounded(
            id,
            QiCutServiceRequest {
                method: "GET",
                path: "models",
                headers: &[],
                content_type: None,
                body: None,
                response_completion: None,
            },
            RESPONSE_LIMIT,
        )?;
        if !(200..300).contains(&response.status) {
            return Err(QiCutServiceError::Request(format!(
                "configured service returned HTTP {} for its models endpoint",
                response.status
            )));
        }
        qicut_service_models::qicut_parse_service_model_catalog(&response.body)
    }

    /// Discover OpenFilm's public dynamic model catalog without decrypting or sending a saved account key.
    pub fn openfilm_models(
        &self,
        id: &str,
    ) -> Result<QiCutOpenFilmModelCatalog, QiCutServiceError> {
        const RESPONSE_LIMIT: u64 = 2 << 20;
        let response = self.call_openfilm_catalog_bounded(
            id,
            QiCutServiceRequest {
                method: "GET",
                path: "/v1/media/models",
                headers: &[],
                content_type: None,
                body: None,
                response_completion: None,
            },
            RESPONSE_LIMIT,
            Duration::from_secs(5),
        )?;
        if response.status != 200 {
            return Err(QiCutServiceError::Request(format!(
                "OpenFilm account service returned HTTP {} for its model catalog",
                response.status
            )));
        }
        let content_type = response
            .content_type
            .as_deref()
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim();
        if !content_type.eq_ignore_ascii_case("application/json")
            && !content_type.to_ascii_lowercase().ends_with("+json")
        {
            return Err(QiCutServiceError::InvalidOpenFilmModelCatalog(format!(
                "the service declared unexpected content type {content_type}"
            )));
        }
        qicut_openfilm_models::qicut_parse_openfilm_model_catalog(&response.body)
    }

    /// Send one bounded request through the fixed OpenFilm account API using a validated `ofk_` key.
    pub fn call_openfilm_bounded(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        response_limit: u64,
        timeout: Duration,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        const OPENFILM_ORIGIN: &str = "https://openfilm.dev";
        if !request.path.starts_with("/v1/media/")
            || request.path.len() > 8192
            || request.path.chars().any(char::is_control)
            || request
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("authorization"))
        {
            return Err(QiCutServiceError::InvalidConfiguration(
                "OpenFilm account requests must use a media API route and QiCut-managed authorization"
                    .to_owned(),
            ));
        }
        self.call_bounded_with_origin_stream(
            id,
            request,
            Some(OPENFILM_ORIGIN),
            response_limit,
            QiCutServiceRequestOptions {
                timeout,
                stream: None,
                credential_mode: QiCutServiceCredentialMode::RequiredPrefix("ofk_"),
            },
        )
    }

    /// Fetch OpenFilm's public model catalog without decrypting or transmitting any configured service key.
    pub fn call_openfilm_catalog_bounded(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        response_limit: u64,
        timeout: Duration,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        const OPENFILM_ORIGIN: &str = "https://openfilm.dev";
        if request.method != "GET"
            || request.path != "/v1/media/models"
            || !request.headers.is_empty()
            || request.content_type.is_some()
            || request.body.is_some()
        {
            return Err(QiCutServiceError::InvalidConfiguration(
                "anonymous OpenFilm requests are limited to GET /v1/media/models".to_owned(),
            ));
        }
        self.call_bounded_with_origin_stream(
            id,
            request,
            Some(OPENFILM_ORIGIN),
            response_limit,
            QiCutServiceRequestOptions {
                timeout,
                stream: None,
                credential_mode: QiCutServiceCredentialMode::Anonymous,
            },
        )
    }

    /// Upload registered project media to a short-lived URL returned by OpenFilm.
    /// The URL is never caller-selected through MCP, credentials are never attached, and redirects are disabled.
    pub fn openfilm_upload_signed_file(
        &self,
        id: &str,
        target_url: &str,
        headers: &[(String, String)],
        body: Vec<u8>,
        timeout: Duration,
    ) -> Result<u16, QiCutServiceError> {
        const MAX_UPLOAD_BYTES: usize = 200 << 20;
        const MAX_RESPONSE_BYTES: u64 = 1 << 20;
        qicut_openfilm_require_saved_service(self, id)?;
        if body.is_empty() || body.len() > MAX_UPLOAD_BYTES {
            return Err(QiCutServiceError::InvalidConfiguration(
                "OpenFilm signed uploads must contain 1 to 200 MiB".to_owned(),
            ));
        }
        let target = qicut_openfilm_signed_target(target_url)?;
        let request_headers = qicut_openfilm_signed_headers(headers)?;
        if timeout < Duration::from_millis(1) || timeout > QICUT_SERVICE_TIMEOUT {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "request timeout must be between 1 ms and {} seconds",
                QICUT_SERVICE_TIMEOUT.as_secs()
            )));
        }
        let response = qicut_send_service_request_with_timeout(
            "PUT",
            target,
            request_headers.as_slice(),
            body,
            MAX_RESPONSE_BYTES,
            QiCutServiceRequestControl {
                response_completion: None,
                timeout,
                stream: None,
            },
        )?;
        Ok(response.status)
    }

    /// Download one provider-created result from the HTTPS link returned by an OpenFilm run.
    /// No account key is sent and redirects are disabled to prevent credential or URL forwarding.
    pub fn openfilm_download_signed_file(
        &self,
        id: &str,
        target_url: &str,
        response_limit: u64,
        timeout: Duration,
    ) -> Result<QiCutOpenFilmTransferResponse, QiCutServiceError> {
        qicut_openfilm_require_saved_service(self, id)?;
        if response_limit == 0 || response_limit > QICUT_SERVICE_RESPONSE_LIMIT {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "OpenFilm result limit must be between 1 byte and {} MiB",
                QICUT_SERVICE_RESPONSE_LIMIT >> 20
            )));
        }
        if timeout < Duration::from_millis(1) || timeout > QICUT_SERVICE_TIMEOUT {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "request timeout must be between 1 ms and {} seconds",
                QICUT_SERVICE_TIMEOUT.as_secs()
            )));
        }
        let target = qicut_openfilm_signed_target(target_url)?;
        let response = qicut_send_service_request_with_timeout(
            "GET",
            target,
            &[],
            Vec::new(),
            response_limit,
            QiCutServiceRequestControl {
                response_completion: None,
                timeout,
                stream: None,
            },
        )?;
        Ok(QiCutOpenFilmTransferResponse {
            status: response.status,
            content_type: response.content_type,
            body: response.body,
        })
    }

    pub fn call(
        &self,
        id: &str,
        method: &str,
        path: &str,
        headers: &[(String, String)],
        content_type: Option<&str>,
        body: Option<&[u8]>,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        self.call_bounded(
            id,
            QiCutServiceRequest {
                method,
                path,
                headers,
                content_type,
                body,
                response_completion: None,
            },
            QICUT_SERVICE_RESPONSE_LIMIT,
        )
    }

    /// Send one default-sized request only when the saved service uses the exact required HTTPS origin.
    pub fn call_fixed_origin(
        &self,
        id: &str,
        expected_origin: &str,
        request: QiCutServiceRequest<'_>,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        self.call_fixed_origin_bounded(id, expected_origin, request, QICUT_SERVICE_RESPONSE_LIMIT)
    }

    /// Send a configured service request while enforcing a caller-selected response cap.
    pub fn call_bounded(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        response_limit: u64,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        self.call_bounded_with_timeout(id, request, response_limit, QICUT_SERVICE_TIMEOUT)
    }

    /// Send a bounded service request with a caller-selected transport deadline.
    pub fn call_bounded_with_timeout(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        response_limit: u64,
        timeout: Duration,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        self.call_bounded_with_origin_timeout(id, request, None, response_limit, timeout)
    }

    /// Send a bounded service request while delivering response chunks and polling cancellation.
    pub fn call_streaming_bounded<F, C>(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        response_limit: u64,
        mut on_chunk: F,
        mut should_cancel: C,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError>
    where
        F: FnMut(&[u8]) -> Result<(), String>,
        C: FnMut() -> bool,
    {
        let mut stream = QiCutServiceResponseStream {
            on_chunk: &mut on_chunk,
            should_cancel: &mut should_cancel,
        };
        self.call_bounded_with_origin_stream(
            id,
            request,
            None,
            response_limit,
            QiCutServiceRequestOptions {
                timeout: QICUT_SERVICE_TIMEOUT,
                stream: Some(&mut stream),
                credential_mode: QiCutServiceCredentialMode::Saved,
            },
        )
    }

    /// Send a configured service request only when its saved base URL has the exact required HTTPS origin.
    /// The origin check and the request use one loaded service record, so updating credentials/settings cannot
    /// redirect a provider-specific call between validation and dispatch.
    pub fn call_fixed_origin_bounded(
        &self,
        id: &str,
        expected_origin: &str,
        request: QiCutServiceRequest<'_>,
        response_limit: u64,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        self.call_bounded_with_origin(id, request, Some(expected_origin), response_limit)
    }

    /// Send an anonymous GET request through a configured service that uses the exact HTTPS origin.
    /// Saved credentials are neither decrypted nor attached to this request.
    pub fn call_anonymous_fixed_origin_bounded(
        &self,
        id: &str,
        expected_origin: &str,
        request: QiCutServiceRequest<'_>,
        response_limit: u64,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        if request.method != "GET"
            || !request.headers.is_empty()
            || request.content_type.is_some()
            || request.body.is_some()
        {
            return Err(QiCutServiceError::InvalidConfiguration(
                "anonymous fixed-origin requests are limited to GET without caller headers or a body"
                    .to_owned(),
            ));
        }
        self.call_bounded_with_origin_stream(
            id,
            request,
            Some(expected_origin),
            response_limit,
            QiCutServiceRequestOptions {
                timeout: QICUT_SERVICE_TIMEOUT,
                stream: None,
                credential_mode: QiCutServiceCredentialMode::Anonymous,
            },
        )
    }

    fn call_bounded_with_origin(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        expected_origin: Option<&str>,
        response_limit: u64,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        self.call_bounded_with_origin_timeout(
            id,
            request,
            expected_origin,
            response_limit,
            QICUT_SERVICE_TIMEOUT,
        )
    }

    fn call_bounded_with_origin_timeout(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        expected_origin: Option<&str>,
        response_limit: u64,
        timeout: Duration,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        self.call_bounded_with_origin_stream(
            id,
            request,
            expected_origin,
            response_limit,
            QiCutServiceRequestOptions {
                timeout,
                stream: None,
                credential_mode: QiCutServiceCredentialMode::Saved,
            },
        )
    }

    fn call_bounded_with_origin_stream(
        &self,
        id: &str,
        request: QiCutServiceRequest<'_>,
        expected_origin: Option<&str>,
        response_limit: u64,
        options: QiCutServiceRequestOptions<'_, '_>,
    ) -> Result<QiCutServiceCallResponse, QiCutServiceError> {
        let QiCutServiceRequestOptions {
            timeout,
            stream,
            credential_mode,
        } = options;
        let QiCutServiceRequest {
            method,
            path,
            headers,
            content_type,
            body,
            response_completion,
        } = request;
        if response_limit == 0 || response_limit > QICUT_SERVICE_RESPONSE_LIMIT {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "response limit must be between 1 and {} MiB",
                QICUT_SERVICE_RESPONSE_LIMIT >> 20
            )));
        }
        if timeout < Duration::from_millis(1) || timeout > QICUT_SERVICE_TIMEOUT {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "request timeout must be between 1 ms and {} seconds",
                QICUT_SERVICE_TIMEOUT.as_secs()
            )));
        }
        if body.is_some_and(|body| body.len() as u64 > QICUT_SERVICE_RESPONSE_LIMIT) {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "request body exceeds {} MiB",
                QICUT_SERVICE_RESPONSE_LIMIT >> 20
            )));
        }
        let registry = self.load_registry()?;
        let service = registry
            .services
            .iter()
            .find(|service| service.id == id)
            .ok_or_else(|| QiCutServiceError::ServiceNotFound(id.to_owned()))?;
        if matches!(
            credential_mode,
            QiCutServiceCredentialMode::RequiredPrefix(_)
        ) && !service.auth_header.eq_ignore_ascii_case(QICUT_DEFAULT_AUTH)
        {
            return Err(QiCutServiceError::InvalidConfiguration(
                "OpenFilm account credentials must use Authorization: Bearer {key}".to_owned(),
            ));
        }
        if let Some(expected_origin) = expected_origin {
            let expected = Url::parse(expected_origin).map_err(|error| {
                QiCutServiceError::InvalidConfiguration(format!(
                    "required provider origin is invalid: {error}"
                ))
            })?;
            let configured = Url::parse(&service.base_url).map_err(|error| {
                QiCutServiceError::InvalidConfiguration(format!(
                    "saved service URL is invalid: {error}"
                ))
            })?;
            if expected.scheme() != "https"
                || expected.path() != "/"
                || expected.query().is_some()
                || expected.fragment().is_some()
                || configured.origin() != expected.origin()
                || configured.path() != "/"
                || configured.query().is_some()
                || configured.fragment().is_some()
            {
                return Err(QiCutServiceError::InvalidConfiguration(format!(
                    "{} must use the exact HTTPS origin {} with no base path",
                    service.name, expected_origin
                )));
            }
        }
        let key = if !matches!(credential_mode, QiCutServiceCredentialMode::Anonymous) {
            service
                .protected_key
                .as_deref()
                .map(qicut_unprotect_key)
                .transpose()?
        } else {
            None
        };
        let key = key.map(Zeroizing::new);
        let key_ref = key.as_deref().map(String::as_str);
        if let QiCutServiceCredentialMode::RequiredPrefix(required_key_prefix) = credential_mode
            && !key_ref.is_some_and(|key| key.starts_with(required_key_prefix))
        {
            return Err(QiCutServiceError::InvalidConfiguration(
                "OpenFilm account keys must start with ofk_".to_owned(),
            ));
        }
        let has_placeholder =
            path.contains("{key}") || headers.iter().any(|(_, value)| value.contains("{key}"));
        if has_placeholder && key_ref.is_none() {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "{} has no saved key for the requested {{key}} placeholder",
                service.name
            )));
        }

        let target = qicut_service_target(&service.base_url, path, key_ref)?;
        let method = qicut_service_method(method)?;
        if body.is_some() && matches!(method, Method::GET | Method::HEAD) {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "{} requests cannot contain a body",
                method.as_str()
            )));
        }
        let mut request_headers = Zeroizing::new(Vec::with_capacity(headers.len() + 2));
        let mut auth_placed = has_placeholder;
        for (name, value) in headers {
            let name = qicut_clean_header_name(name)?;
            if matches!(
                name.as_str(),
                "host"
                    | "content-length"
                    | "connection"
                    | "transfer-encoding"
                    | "proxy-authorization"
            ) {
                return Err(QiCutServiceError::InvalidConfiguration(format!(
                    "the {name} request header is controlled by QiCut"
                )));
            }
            let value = qicut_fill_key(value, key_ref, false)?;
            if name.eq_ignore_ascii_case("authorization") {
                auth_placed = true;
            }
            let name = HeaderName::try_from(name.as_str())
                .map_err(|error| QiCutServiceError::InvalidConfiguration(error.to_string()))?;
            qicut_validate_header_value(&value)?;
            request_headers.push((name.to_string(), value.to_string()));
        }
        if let Some(key) = key_ref.filter(|_| !auth_placed) {
            let (name, value) = service.auth_header.split_once(':').ok_or_else(|| {
                QiCutServiceError::InvalidConfiguration("saved auth_header is malformed".to_owned())
            })?;
            let value = Zeroizing::new(value.trim().replace("{key}", key));
            let name = HeaderName::try_from(name.trim())
                .map_err(|error| QiCutServiceError::InvalidConfiguration(error.to_string()))?;
            qicut_validate_header_value(&value)?;
            request_headers.push((name.to_string(), value.to_string()));
        }
        if let Some(content_type) = content_type {
            qicut_validate_header_value(content_type)?;
            request_headers.push((
                http::header::CONTENT_TYPE.to_string(),
                content_type.to_owned(),
            ));
        }
        let mut response = qicut_send_service_request_with_timeout(
            method.as_str(),
            target,
            request_headers.as_slice(),
            body.unwrap_or_default().to_vec(),
            response_limit,
            QiCutServiceRequestControl {
                response_completion,
                timeout,
                stream,
            },
        )?;
        if let Some(secret) = key_ref
            && let Ok(text) = std::str::from_utf8(&response.body)
            && text.contains(secret)
        {
            let redacted = Zeroizing::new(text.replace(secret, "••••"));
            response.body.zeroize();
            response.body = redacted.as_bytes().to_vec();
        }
        Ok(QiCutServiceCallResponse {
            service_id: service.id.clone(),
            status: response.status,
            content_type: response.content_type,
            session_id: response.session_id,
            google_upload_url: response.google_upload_url,
            body: response.body,
        })
    }

    fn load_registry(&self) -> Result<QiCutServiceRegistryFile, QiCutServiceError> {
        let raw = match fs::read(&self.settings_path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutServiceRegistryFile::default());
            }
            Err(error) => return Err(error.into()),
        };
        let registry: QiCutServiceRegistryFile = serde_json::from_slice(&raw)?;
        if registry.schema_version != QICUT_SERVICE_SCHEMA_VERSION {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "unsupported service registry schema version {}",
                registry.schema_version
            )));
        }
        Ok(registry)
    }

    fn save_registry(&self, registry: &QiCutServiceRegistryFile) -> Result<(), QiCutServiceError> {
        let parent = self.settings_path.parent().ok_or_else(|| {
            QiCutServiceError::SettingsUnavailable("settings path has no parent".to_owned())
        })?;
        fs::create_dir_all(parent)?;
        let mut temporary = Builder::new()
            .prefix("QiCut-Services-")
            .tempfile_in(parent)?;
        temporary.write_all(&serde_json::to_vec_pretty(registry)?)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.settings_path)
            .map_err(|error| QiCutServiceError::Io(error.error))?;
        Ok(())
    }
}

impl QiCutSavedService {
    fn summary(&self) -> QiCutServiceSummary {
        QiCutServiceSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            base_url: self.base_url.clone(),
            auth_header: self.auth_header.clone(),
            note: self.note.clone(),
            has_key: self.protected_key.is_some(),
        }
    }
}

fn qicut_clean_name(name: &str) -> Result<String, QiCutServiceError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(QiCutServiceError::InvalidConfiguration(
            "service name must be 1 to 40 characters without control characters".to_owned(),
        ));
    }
    Ok(name.to_owned())
}

fn qicut_clean_note(note: &str) -> Result<String, QiCutServiceError> {
    let note = note.trim();
    if note.chars().count() > QICUT_SERVICE_NOTE_LIMIT || note.contains('\0') {
        return Err(QiCutServiceError::InvalidConfiguration(format!(
            "service note must be at most {QICUT_SERVICE_NOTE_LIMIT} characters"
        )));
    }
    Ok(note.to_owned())
}

fn qicut_clean_auth(auth: &str) -> Result<String, QiCutServiceError> {
    let auth = auth.trim();
    if auth.is_empty() {
        return Ok(QICUT_DEFAULT_AUTH.to_owned());
    }
    let Some((name, value)) = auth.split_once(':') else {
        return Err(QiCutServiceError::InvalidConfiguration(
            "auth_header must be written `Header-Name: value {key}`".to_owned(),
        ));
    };
    qicut_clean_header_name(name.trim())?;
    if !value.contains("{key}") || value.chars().any(char::is_control) {
        return Err(QiCutServiceError::InvalidConfiguration(
            "auth_header must contain the {key} placeholder on one line".to_owned(),
        ));
    }
    Ok(format!("{}: {}", name.trim(), value.trim()))
}

fn qicut_clean_header_name(name: &str) -> Result<String, QiCutServiceError> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "header names may contain only ASCII letters, digits, and hyphens".to_owned(),
        ));
    }
    Ok(name.to_owned())
}

fn qicut_validate_header_value(value: &str) -> Result<(), QiCutServiceError> {
    if !value
        .bytes()
        .all(|byte| byte == b'\t' || (b' '..=b'~').contains(&byte))
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "header values must use visible ASCII and cannot contain line breaks".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_clean_base_url(base_url: &str) -> Result<String, QiCutServiceError> {
    let mut base = Url::parse(base_url.trim()).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("base_url is not a valid URL: {error}"))
    })?;
    if !matches!(base.scheme(), "http" | "https")
        || base.username() != ""
        || base.password().is_some()
        || base.query().is_some()
        || base.fragment().is_some()
        || base.path().to_ascii_lowercase().contains("%2e")
        || base
            .path()
            .split('/')
            .any(|part| part == "." || part == "..")
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "base_url must be an http(s) service URL without user info, query, fragment, or dot segments".to_owned(),
        ));
    }
    if base.scheme() == "http" && !qicut_is_loopback_host(base.host_str()) {
        return Err(QiCutServiceError::InvalidConfiguration(
            "remote services must use HTTPS; unencrypted HTTP is allowed only for loopback hosts"
                .to_owned(),
        ));
    }
    let path = base.path().trim_end_matches('/').to_owned();
    base.set_path(&path);
    Ok(base.to_string().trim_end_matches('/').to_owned())
}

fn qicut_is_loopback_host(host: Option<&str>) -> bool {
    host.is_some_and(|host| {
        host.eq_ignore_ascii_case("localhost")
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
    })
}

fn qicut_unique_service_id(name: &str, existing: &[QiCutSavedService]) -> String {
    let base = name
        .chars()
        .flat_map(char::to_lowercase)
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if base.is_empty() {
        "service".to_owned()
    } else {
        base.chars().take(40).collect()
    };
    if existing.iter().all(|service| service.id != base) {
        return base;
    }
    for index in 2_u32.. {
        let candidate = format!("{base}-{index}");
        if existing.iter().all(|service| service.id != candidate) {
            return candidate;
        }
    }
    unreachable!("u32 service suffix space is exhausted")
}

fn qicut_service_method(method: &str) -> Result<Method, QiCutServiceError> {
    let method =
        Method::from_bytes(method.trim().to_ascii_uppercase().as_bytes()).map_err(|_| {
            QiCutServiceError::InvalidConfiguration("method is not a valid HTTP method".to_owned())
        })?;
    if !matches!(
        method,
        Method::GET
            | Method::HEAD
            | Method::POST
            | Method::PUT
            | Method::PATCH
            | Method::DELETE
            | Method::OPTIONS
    ) {
        return Err(QiCutServiceError::InvalidConfiguration(format!(
            "{} is not an allowed service request method",
            method.as_str()
        )));
    }
    Ok(method)
}

fn qicut_service_target(
    base_url: &str,
    requested_path: &str,
    key: Option<&str>,
) -> Result<Url, QiCutServiceError> {
    let base = Url::parse(base_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("saved service URL is invalid: {error}"))
    })?;
    let path = qicut_fill_key(requested_path, key, true)?;
    if path.starts_with("//")
        || path.starts_with('\\')
        || path.contains('\\')
        || path.contains('#')
        || path.chars().any(char::is_control)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "path must stay under the configured service and cannot contain fragments or backslashes".to_owned(),
        ));
    }
    let (route, query) = path
        .split_once('?')
        .map_or((path.as_str(), None), |(route, query)| (route, Some(query)));
    if route.to_ascii_lowercase().contains("%2e")
        || route
            .split('/')
            .any(|segment| segment == "." || segment == "..")
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "path cannot contain dot segments".to_owned(),
        ));
    }
    let base_path = base.path().trim_end_matches('/');
    let route = route.trim_start_matches('/');
    let target_path = Zeroizing::new(if route.is_empty() {
        base_path.to_owned()
    } else if base_path.is_empty() {
        format!("/{route}")
    } else {
        format!("{base_path}/{route}")
    });
    let origin = base.origin().ascii_serialization();
    let query_suffix = Zeroizing::new(query.map_or_else(String::new, |query| format!("?{query}")));
    use std::fmt::Write as _;
    let mut target_text = Zeroizing::new(String::new());
    let _ = write!(
        &mut *target_text,
        "{origin}{}{}",
        target_path.as_str(),
        query_suffix.as_str()
    );
    let target = Url::parse(&target_text).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("service path is invalid: {error}"))
    })?;
    let base_path = base.path().trim_end_matches('/');
    if target.origin() != base.origin()
        || !(target.path() == base_path
            || base_path.is_empty()
            || target.path().starts_with(&format!("{base_path}/")))
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "request path must stay under the configured service origin and base path".to_owned(),
        ));
    }
    if target.scheme() == "http" && !qicut_is_loopback_host(target.host_str()) {
        return Err(QiCutServiceError::InvalidConfiguration(
            "QiCut allows HTTP service calls only to loopback addresses; use HTTPS for remote services".to_owned(),
        ));
    }
    Ok(target)
}

fn qicut_fill_key(
    text: &str,
    key: Option<&str>,
    percent_encode: bool,
) -> Result<Zeroizing<String>, QiCutServiceError> {
    if !text.contains("{key}") {
        return Ok(Zeroizing::new(text.to_owned()));
    }
    let Some(key) = key else {
        return Err(QiCutServiceError::InvalidConfiguration(
            "request uses {key} but this service has no saved key".to_owned(),
        ));
    };
    let key = if percent_encode {
        qicut_percent_encode(key.as_bytes())
    } else {
        Zeroizing::new(key.to_owned())
    };
    Ok(Zeroizing::new(text.replace("{key}", &key)))
}

fn qicut_percent_encode(bytes: &[u8]) -> Zeroizing<String> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = Zeroizing::new(String::with_capacity(bytes.len()));
    for byte in bytes {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(*byte));
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    encoded
}

fn qicut_send_service_request(
    method: &str,
    target: Url,
    headers: &[(String, String)],
    body: Vec<u8>,
    response_limit: u64,
    response_completion: Option<QiCutServiceResponseCompletion>,
    stream: Option<&mut QiCutServiceResponseStream<'_>>,
) -> Result<QiCutHttpResponse, QiCutServiceError> {
    qicut_send_service_request_with_timeout(
        method,
        target,
        headers,
        body,
        response_limit,
        QiCutServiceRequestControl {
            response_completion,
            timeout: QICUT_SERVICE_TIMEOUT,
            stream,
        },
    )
}

fn qicut_send_service_request_with_timeout(
    method: &str,
    target: Url,
    headers: &[(String, String)],
    body: Vec<u8>,
    response_limit: u64,
    control: QiCutServiceRequestControl<'_, '_>,
) -> Result<QiCutHttpResponse, QiCutServiceError> {
    let QiCutServiceRequestControl {
        response_completion,
        timeout,
        stream,
    } = control;
    #[cfg(windows)]
    {
        let mut target = target;
        let result = qicut_winhttp_request(
            method,
            &target,
            headers,
            body,
            response_limit,
            QiCutWinHttpRequestControl {
                response_completion,
                stream,
                timeout,
            },
        );
        target.set_query(None);
        target.set_path("");
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (
            method,
            target,
            headers,
            body,
            response_limit,
            response_completion,
            timeout,
            stream,
        );
        Err(QiCutServiceError::Request(
            "native QiCut service requests are currently supported on Windows only".to_owned(),
        ))
    }
}

fn qicut_send_community_request(
    target: Url,
    response_limit: u64,
    timeout: Duration,
) -> Result<QiCutHttpResponse, QiCutServiceError> {
    #[cfg(windows)]
    {
        let mut target = target;
        let result = qicut_winhttp_request(
            "GET",
            &target,
            &[],
            Vec::new(),
            response_limit,
            QiCutWinHttpRequestControl {
                response_completion: None,
                stream: None,
                timeout,
            },
        );
        target.set_query(None);
        target.set_path("");
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (target, response_limit, timeout);
        Err(QiCutServiceError::Request(
            "native QiCut service requests are currently supported on Windows only".to_owned(),
        ))
    }
}

fn qicut_openfilm_require_saved_service(
    services: &QiCutServiceStore,
    id: &str,
) -> Result<(), QiCutServiceError> {
    let registry = services.load_registry()?;
    let service = registry
        .services
        .iter()
        .find(|service| service.id == id)
        .ok_or_else(|| QiCutServiceError::ServiceNotFound(id.to_owned()))?;
    let configured = Url::parse(&service.base_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!(
            "saved OpenFilm service URL is invalid: {error}"
        ))
    })?;
    if configured.scheme() != "https"
        || configured.host_str() != Some("openfilm.dev")
        || configured.port().is_some()
        || configured.path() != "/"
        || configured.query().is_some()
        || configured.fragment().is_some()
        || !service.auth_header.eq_ignore_ascii_case(QICUT_DEFAULT_AUTH)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm media transfers require the exact https://openfilm.dev service with QiCut-managed bearer credentials"
                .to_owned(),
        ));
    }
    Ok(())
}

fn qicut_openfilm_signed_target(target: &str) -> Result<Url, QiCutServiceError> {
    if target.is_empty() || target.len() > 16_384 || target.chars().any(char::is_control) {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm signed transfer URL is empty or exceeds 16 KiB".to_owned(),
        ));
    }
    let target = Url::parse(target).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!(
            "OpenFilm signed transfer URL is invalid: {error}"
        ))
    })?;
    let Some(host) = target.host_str() else {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm signed transfer URL must have a public HTTPS host".to_owned(),
        ));
    };
    let host_is_ip = host.parse::<std::net::IpAddr>().is_ok();
    let host_is_local = !host.contains('.')
        || host.ends_with('.')
        || host.eq_ignore_ascii_case("localhost")
        || host.to_ascii_lowercase().ends_with(".localhost")
        || host.to_ascii_lowercase().ends_with(".local");
    if target.scheme() != "https"
        || target.username() != ""
        || target.password().is_some()
        || target.fragment().is_some()
        || target.port().is_some_and(|port| port != 443)
        || host_is_ip
        || host_is_local
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm signed transfers require a public HTTPS URL without user info, a non-standard port, or a fragment"
                .to_owned(),
        ));
    }
    Ok(target)
}

fn qicut_openfilm_signed_headers(
    headers: &[(String, String)],
) -> Result<Vec<(String, String)>, QiCutServiceError> {
    if headers.len() > 32 {
        return Err(QiCutServiceError::InvalidConfiguration(
            "OpenFilm signed upload returned more than 32 request headers".to_owned(),
        ));
    }
    let mut clean_headers = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        let name = qicut_clean_header_name(name)?.to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "authorization"
                | "cookie"
                | "host"
                | "content-length"
                | "connection"
                | "transfer-encoding"
                | "proxy-authorization"
        ) || value.len() > 8192
        {
            return Err(QiCutServiceError::InvalidConfiguration(format!(
                "OpenFilm signed upload returned a forbidden or oversized {name} header"
            )));
        }
        qicut_validate_header_value(value)?;
        HeaderName::try_from(name.as_str())
            .map_err(|error| QiCutServiceError::InvalidConfiguration(error.to_string()))?;
        clean_headers.push((name, value.clone()));
    }
    Ok(clean_headers)
}

#[cfg(windows)]
struct QiCutWinHttpHandle(*mut std::ffi::c_void);

#[cfg(windows)]
struct QiCutWinHttpRequestControl<'borrow, 'callbacks> {
    response_completion: Option<QiCutServiceResponseCompletion>,
    stream: Option<&'borrow mut QiCutServiceResponseStream<'callbacks>>,
    timeout: Duration,
}

#[cfg(windows)]
impl Drop for QiCutWinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this wrapper owns each successful WinHTTP handle and closes it once.
            unsafe { windows_sys::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0) };
        }
    }
}

#[cfg(windows)]
fn qicut_winhttp_request(
    method: &str,
    target: &Url,
    headers: &[(String, String)],
    body: Vec<u8>,
    response_limit: u64,
    control: QiCutWinHttpRequestControl<'_, '_>,
) -> Result<QiCutHttpResponse, QiCutServiceError> {
    let QiCutWinHttpRequestControl {
        response_completion,
        mut stream,
        timeout,
    } = control;
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_CONTENT_TYPE, WINHTTP_QUERY_CUSTOM,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };

    let body = Zeroizing::new(body);

    fn failed(action: &str) -> QiCutServiceError {
        QiCutServiceError::Request(format!(
            "WinHTTP could not {action}: {}",
            std::io::Error::last_os_error()
        ))
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let agent = wide("QiCut/0.1");
    // SAFETY: `agent` is a live NUL-terminated UTF-16 string; the remaining arguments are null
    // pointers selecting automatic system proxy discovery and an asynchronous-free session.
    let session = unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        )
    };
    if session.is_null() {
        return Err(failed("open a network session"));
    }
    let session = QiCutWinHttpHandle(session);
    let timeout_ms: i32 = timeout.as_millis().max(1).try_into().unwrap_or(i32::MAX);
    let stream_timeout_ms = if stream.is_some() { 1000 } else { timeout_ms };
    // SAFETY: the session is valid and the timeout values are bounded positive millisecond values.
    if unsafe {
        WinHttpSetTimeouts(
            session.0,
            timeout_ms,
            timeout_ms,
            timeout_ms,
            stream_timeout_ms,
        )
    } == 0
    {
        return Err(failed("set service request timeouts"));
    }
    let stream_deadline = Instant::now() + timeout;

    let host = wide(target.host_str().ok_or_else(|| {
        QiCutServiceError::InvalidConfiguration("service URL has no host".to_owned())
    })?);
    let port = target.port_or_known_default().ok_or_else(|| {
        QiCutServiceError::InvalidConfiguration("service URL has no port".to_owned())
    })?;
    // SAFETY: the session handle and UTF-16 host are valid for the duration of the call.
    let connection = unsafe { WinHttpConnect(session.0, host.as_ptr(), port, 0) };
    if connection.is_null() {
        return Err(failed("connect to the configured service"));
    }
    let connection = QiCutWinHttpHandle(connection);

    let verb = wide(method);
    use std::fmt::Write as _;
    let mut object_path = Zeroizing::new(String::new());
    let mut query_suffix = Zeroizing::new(String::new());
    if let Some(query) = target.query() {
        let _ = write!(&mut *query_suffix, "?{query}");
    }
    let _ = write!(
        &mut *object_path,
        "{}{}",
        target.path(),
        query_suffix.as_str()
    );
    let object_name = Zeroizing::new(wide(&object_path));
    let flags = if target.scheme() == "https" {
        WINHTTP_FLAG_SECURE
    } else {
        0
    };
    // SAFETY: connection is valid; all string pointers are NUL-terminated and remain live here.
    let request = unsafe {
        WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            object_name.as_ptr(),
            null(),
            null(),
            null(),
            flags,
        )
    };
    if request.is_null() {
        return Err(failed("create the service request"));
    }
    let request = QiCutWinHttpHandle(request);
    let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
    // SAFETY: request is valid and the redirect policy pointer references a live u32 value.
    if unsafe {
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&redirect_policy as *const u32).cast::<c_void>(),
            std::mem::size_of_val(&redirect_policy) as u32,
        )
    } == 0
    {
        return Err(failed("disable service redirects"));
    }

    let mut header_text = Zeroizing::new(String::new());
    for (name, value) in headers {
        let _ = write!(&mut *header_text, "{name}: {value}\r\n");
    }
    let mut wide_headers = Zeroizing::new(wide(&header_text));
    let header_length: u32 = (wide_headers.len() - 1).try_into().map_err(|_| {
        QiCutServiceError::InvalidConfiguration("request headers exceed WinHTTP limits".to_owned())
    })?;
    let body_length: u32 = body.len().try_into().map_err(|_| {
        QiCutServiceError::InvalidConfiguration("request body exceeds WinHTTP limits".to_owned())
    })?;
    let body_pointer = if body.is_empty() {
        null()
    } else {
        body.as_ptr().cast::<c_void>()
    };
    // SAFETY: request is valid; headers and body point to initialized buffers sized by the
    // accompanying lengths. Their backing storage stays alive until SendRequest returns.
    if unsafe {
        WinHttpSendRequest(
            request.0,
            wide_headers.as_mut_ptr(),
            header_length,
            body_pointer,
            body_length,
            body_length,
            0,
        )
    } == 0
    {
        return Err(failed("send the service request"));
    }
    loop {
        qicut_winhttp_check_stream_cancelled(&mut stream)?;
        // SAFETY: request is a live handle after a successful send and is not used concurrently.
        if unsafe { WinHttpReceiveResponse(request.0, null_mut()) } != 0 {
            break;
        }
        let timed_out = qicut_winhttp_is_timeout();
        if stream.is_some() && timed_out && Instant::now() < stream_deadline {
            continue;
        }
        return Err(failed("receive the service response"));
    }

    let mut status: u32 = 0;
    let mut status_bytes = std::mem::size_of_val(&status) as u32;
    // SAFETY: the status output and its byte length are valid writable pointers.
    if unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast::<c_void>(),
            &mut status_bytes,
            null_mut(),
        )
    } == 0
    {
        return Err(failed("read the service response status"));
    }

    let mut content_type_bytes = 0_u32;
    // SAFETY: this query intentionally asks WinHTTP for the required content-type buffer size.
    let _ = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_TYPE,
            null(),
            null_mut(),
            &mut content_type_bytes,
            null_mut(),
        )
    };
    let content_type = if content_type_bytes >= 2 {
        let count = usize::try_from(content_type_bytes).unwrap_or(0) / std::mem::size_of::<u16>();
        let mut buffer = vec![0_u16; count];
        // SAFETY: `buffer` has the size returned by WinHTTP and is writable for the requested query.
        let success = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_CONTENT_TYPE,
                null(),
                buffer.as_mut_ptr().cast::<c_void>(),
                &mut content_type_bytes,
                null_mut(),
            )
        };
        (success != 0).then(|| {
            let written =
                usize::try_from(content_type_bytes).unwrap_or(0) / std::mem::size_of::<u16>();
            String::from_utf16_lossy(&buffer[..written.saturating_sub(1)])
        })
    } else {
        None
    };
    let location = qicut_winhttp_read_custom_header(request.0, "Location", 16_384)?;
    let mut sse_watcher = content_type
        .as_deref()
        .and_then(|content_type| {
            let media_type = content_type.split(';').next().unwrap_or_default().trim();
            media_type
                .eq_ignore_ascii_case("text/event-stream")
                .then_some(response_completion)
        })
        .flatten()
        .map(|completion| match completion {
            QiCutServiceResponseCompletion::McpJsonRpcResponseId(request_id) => {
                QiCutSseResponseWatch::new(request_id)
            }
        });

    let session_header = wide("MCP-Session-Id");
    let mut session_id_bytes = 0_u32;
    // SAFETY: the header name is NUL-terminated and WinHTTP only writes the required size here.
    let _ = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CUSTOM,
            session_header.as_ptr(),
            null_mut(),
            &mut session_id_bytes,
            null_mut(),
        )
    };
    let session_id = if session_id_bytes > 0 {
        if !(2..=8192).contains(&session_id_bytes) || !session_id_bytes.is_multiple_of(2) {
            return Err(QiCutServiceError::Request(
                "MCP-Session-Id response header exceeds QiCut's 4 KiB limit".to_owned(),
            ));
        }
        let unit_count = usize::try_from(session_id_bytes)
            .unwrap_or(0)
            .checked_div(std::mem::size_of::<u16>())
            .unwrap_or(0);
        let mut buffer = vec![0_u16; unit_count];
        // SAFETY: `buffer` is sized from WinHTTP's required byte count and is writable.
        let success = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_CUSTOM,
                session_header.as_ptr(),
                buffer.as_mut_ptr().cast::<c_void>(),
                &mut session_id_bytes,
                null_mut(),
            )
        };
        if success == 0 {
            return Err(failed("read the MCP session header"));
        }
        let written = usize::try_from(session_id_bytes)
            .unwrap_or(0)
            .checked_div(std::mem::size_of::<u16>())
            .unwrap_or(0);
        let value = String::from_utf16_lossy(&buffer[..written.saturating_sub(1)]);
        Some(value.trim().to_owned())
    } else {
        None
    };

    let google_upload_header = wide("x-goog-upload-url");
    let mut google_upload_url_bytes = 0_u32;
    // SAFETY: the fixed header name is NUL-terminated and WinHTTP only writes the required size here.
    let _ = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CUSTOM,
            google_upload_header.as_ptr(),
            null_mut(),
            &mut google_upload_url_bytes,
            null_mut(),
        )
    };
    let google_upload_url = if google_upload_url_bytes > 0 {
        if !(2..=16_384).contains(&google_upload_url_bytes)
            || !google_upload_url_bytes.is_multiple_of(2)
        {
            return Err(QiCutServiceError::Request(
                "Google resumable upload URL response header exceeds QiCut's 8 KiB limit"
                    .to_owned(),
            ));
        }
        let unit_count = usize::try_from(google_upload_url_bytes)
            .unwrap_or(0)
            .checked_div(std::mem::size_of::<u16>())
            .unwrap_or(0);
        let mut buffer = vec![0_u16; unit_count];
        // SAFETY: `buffer` is sized from WinHTTP's required byte count and is writable.
        let success = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_CUSTOM,
                google_upload_header.as_ptr(),
                buffer.as_mut_ptr().cast::<c_void>(),
                &mut google_upload_url_bytes,
                null_mut(),
            )
        };
        if success == 0 {
            return Err(failed("read the Google resumable upload header"));
        }
        let written = usize::try_from(google_upload_url_bytes)
            .unwrap_or(0)
            .checked_div(std::mem::size_of::<u16>())
            .unwrap_or(0);
        Some(Zeroizing::new(
            String::from_utf16_lossy(&buffer[..written.saturating_sub(1)])
                .trim()
                .to_owned(),
        ))
    } else {
        None
    };

    let mut response_body = Vec::new();
    loop {
        qicut_winhttp_check_stream_cancelled(&mut stream)?;
        let mut available = 0_u32;
        // SAFETY: request is valid and `available` is a writable output integer.
        if unsafe { WinHttpQueryDataAvailable(request.0, &mut available) } == 0 {
            let timed_out = qicut_winhttp_is_timeout();
            if stream.is_some() && timed_out && Instant::now() < stream_deadline {
                continue;
            }
            return Err(failed("query the service response size"));
        }
        if available == 0 {
            break;
        }
        if response_body.len() as u64 + u64::from(available) > response_limit {
            return Err(QiCutServiceError::Request(format!(
                "service response exceeds {} bytes",
                response_limit
            )));
        }
        let mut buffer = vec![0_u8; available as usize];
        let mut read = 0_u32;
        // SAFETY: the buffer is writable and exactly `available` bytes long; WinHTTP reports the
        // initialized byte count through `read` before this loop appends it.
        loop {
            qicut_winhttp_check_stream_cancelled(&mut stream)?;
            if unsafe {
                WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast::<c_void>(),
                    available,
                    &mut read,
                )
            } != 0
            {
                break;
            }
            let timed_out = qicut_winhttp_is_timeout();
            if stream.is_some() && timed_out && Instant::now() < stream_deadline {
                continue;
            }
            return Err(failed("read the service response"));
        }
        let chunk = &buffer[..read as usize];
        response_body.extend_from_slice(chunk);
        if let Some(stream) = stream.as_deref_mut() {
            (stream.on_chunk)(chunk).map_err(QiCutServiceError::Request)?;
        }
        if sse_watcher
            .as_mut()
            .is_some_and(|watcher| watcher.push(chunk))
        {
            break;
        }
    }
    Ok(QiCutHttpResponse {
        status: status as u16,
        content_type,
        location,
        session_id,
        google_upload_url,
        body: response_body,
    })
}

#[cfg(windows)]
fn qicut_winhttp_read_custom_header(
    request: *mut std::ffi::c_void,
    name: &str,
    maximum_bytes: u32,
) -> Result<Option<String>, QiCutServiceError> {
    use std::ffi::c_void;
    use windows_sys::Win32::Networking::WinHttp::{WINHTTP_QUERY_CUSTOM, WinHttpQueryHeaders};

    let label = name.to_owned();
    let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut bytes = 0_u32;
    // SAFETY: The header name is NUL terminated; this first query only returns the required size.
    let _ = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CUSTOM,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut bytes,
            std::ptr::null_mut(),
        )
    };
    if bytes == 0 {
        return Ok(None);
    }
    if bytes < 2 || bytes > maximum_bytes || !bytes.is_multiple_of(2) {
        return Err(QiCutServiceError::Request(format!(
            "{label} response header exceeds QiCut's bounded header limit"
        )));
    }
    let mut buffer = vec![0_u16; usize::try_from(bytes / 2).unwrap_or(0)];
    // SAFETY: `buffer` has the exact byte capacity WinHTTP reported and remains live for this call.
    let success = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CUSTOM,
            name.as_ptr(),
            buffer.as_mut_ptr().cast::<c_void>(),
            &mut bytes,
            std::ptr::null_mut(),
        )
    };
    if success == 0 {
        return Err(QiCutServiceError::Request(format!(
            "could not read the bounded {label} response header"
        )));
    }
    let units = usize::try_from(bytes / 2).unwrap_or(0);
    Ok(Some(String::from_utf16_lossy(
        &buffer[..units.saturating_sub(1)],
    )))
}

#[cfg(windows)]
fn qicut_winhttp_check_stream_cancelled(
    stream: &mut Option<&mut QiCutServiceResponseStream<'_>>,
) -> Result<(), QiCutServiceError> {
    if stream
        .as_deref_mut()
        .is_some_and(|stream| (stream.should_cancel)())
    {
        Err(QiCutServiceError::Request(
            "service response stream was cancelled by the caller".to_owned(),
        ))
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn qicut_winhttp_is_timeout() -> bool {
    std::io::Error::last_os_error().raw_os_error() == Some(12002)
}

struct QiCutSseResponseWatch {
    request_id: u64,
    line: Vec<u8>,
    data: Vec<u8>,
}

impl QiCutSseResponseWatch {
    fn new(request_id: u64) -> Self {
        Self {
            request_id,
            line: Vec::new(),
            data: Vec::new(),
        }
    }

    fn push(&mut self, chunk: &[u8]) -> bool {
        for byte in chunk {
            if *byte == b'\n' {
                if self.process_line() {
                    return true;
                }
            } else {
                self.line.push(*byte);
            }
        }
        false
    }

    fn process_line(&mut self) -> bool {
        if self.line.last() == Some(&b'\r') {
            self.line.pop();
        }
        if self.line.is_empty() {
            let matched = serde_json::from_slice::<serde_json::Value>(&self.data)
                .ok()
                .is_some_and(|message| {
                    message.get("jsonrpc").and_then(serde_json::Value::as_str) == Some("2.0")
                        && message.get("id").and_then(serde_json::Value::as_u64)
                            == Some(self.request_id)
                });
            self.data.clear();
            return matched;
        }
        if let Some(value) = self.line.strip_prefix(b"data:") {
            if !self.data.is_empty() {
                self.data.push(b'\n');
            }
            self.data
                .extend_from_slice(value.strip_prefix(b" ").unwrap_or(value));
        }
        self.line.clear();
        false
    }
}

fn qicut_protect_key(key: &str) -> Result<String, QiCutServiceError> {
    let key = key.trim();
    if !(4..=QICUT_SERVICE_KEY_LIMIT).contains(&key.len()) || key.chars().any(char::is_control) {
        return Err(QiCutServiceError::InvalidConfiguration(format!(
            "service key must contain 4 to {QICUT_SERVICE_KEY_LIMIT} non-control characters"
        )));
    }
    #[cfg(windows)]
    {
        qicut_dpapi_protect(key.as_bytes()).map(|ciphertext| STANDARD.encode(ciphertext))
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        Err(QiCutServiceError::Credential(
            "protected provider credentials are currently supported on Windows only".to_owned(),
        ))
    }
}

fn qicut_unprotect_key(protected_key: &str) -> Result<String, QiCutServiceError> {
    let ciphertext = STANDARD.decode(protected_key).map_err(|_| {
        QiCutServiceError::Credential("saved credential is not valid Base64".to_owned())
    })?;
    #[cfg(windows)]
    {
        let mut plaintext = qicut_dpapi_unprotect(&ciphertext)?;
        let secret = match std::str::from_utf8(&plaintext) {
            Ok(secret) => Ok(secret.to_owned()),
            Err(_) => Err(QiCutServiceError::Credential(
                "saved credential is not UTF-8".to_owned(),
            )),
        };
        plaintext.zeroize();
        secret
    }
    #[cfg(not(windows))]
    {
        let _ = ciphertext;
        Err(QiCutServiceError::Credential(
            "protected provider credentials are currently supported on Windows only".to_owned(),
        ))
    }
}

#[cfg(windows)]
fn qicut_dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, QiCutServiceError> {
    qicut_dpapi_protect_with_entropy(plaintext, QICUT_DPAPI_ENTROPY)
}

#[cfg(windows)]
fn qicut_dpapi_protect_with_entropy(
    plaintext: &[u8],
    entropy_bytes: &[u8],
) -> Result<Vec<u8>, QiCutServiceError> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData},
    };

    let entropy = CRYPT_INTEGER_BLOB {
        cbData: entropy_bytes.len() as u32,
        pbData: entropy_bytes.as_ptr().cast_mut(),
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: plaintext
            .len()
            .try_into()
            .map_err(|_| QiCutServiceError::Credential("credential is too large".to_owned()))?,
        pbData: plaintext.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: all input blobs point to live, read-only byte slices for this call; output is a
    // writable zeroed descriptor whose allocation is released with LocalFree below.
    let success = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if success == 0 || output.pbData.is_null() {
        return Err(QiCutServiceError::Credential(
            "Windows DPAPI could not protect the service key".to_owned(),
        ));
    }
    // SAFETY: DPAPI returned `cbData` initialized bytes; copy them before freeing the allocation.
    let ciphertext =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: DPAPI allocated this buffer for the caller, and it is freed exactly once.
    unsafe { LocalFree(output.pbData.cast()) };
    Ok(ciphertext)
}

#[cfg(windows)]
fn qicut_dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, QiCutServiceError> {
    qicut_dpapi_unprotect_with_entropy(ciphertext, QICUT_DPAPI_ENTROPY)
}

#[cfg(windows)]
fn qicut_dpapi_unprotect_with_entropy(
    ciphertext: &[u8],
    entropy_bytes: &[u8],
) -> Result<Vec<u8>, QiCutServiceError> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
        },
    };

    let entropy = CRYPT_INTEGER_BLOB {
        cbData: entropy_bytes.len() as u32,
        pbData: entropy_bytes.as_ptr().cast_mut(),
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len().try_into().map_err(|_| {
            QiCutServiceError::Credential("protected credential is too large".to_owned())
        })?,
        pbData: ciphertext.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: all input blobs point to live, read-only byte slices for this call; output is a
    // writable zeroed descriptor whose allocation is released with LocalFree below.
    let success = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if success == 0 || output.pbData.is_null() {
        return Err(QiCutServiceError::Credential(
            "Windows DPAPI could not open the service key for this user".to_owned(),
        ));
    }
    // SAFETY: DPAPI returned `cbData` initialized bytes; copy then zero them before freeing.
    let plaintext =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    // SAFETY: the buffer is writable and was allocated by DPAPI; erase secret bytes before free.
    unsafe { std::ptr::write_bytes(output.pbData, 0, output.cbData as usize) };
    // SAFETY: DPAPI allocated this buffer for the caller, and it is freed exactly once.
    unsafe { LocalFree(output.pbData.cast()) };
    Ok(plaintext)
}
