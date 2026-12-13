//! Fixed-origin, bounded Fal storage downloads for generated audio.

use super::{QiCutServiceError, qicut_send_service_request};
use url::Url;

pub struct QiCutFalAudioFile {
    pub content_type: String,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
}

/// Download a Fal audio result without forwarding the queue API key to its storage CDN.
/// Redirects are disabled by the shared transport.
pub fn qicut_fetch_fal_audio_file(
    audio_url: &str,
    response_limit: u64,
    fallback_content_type: Option<&str>,
) -> Result<QiCutFalAudioFile, QiCutServiceError> {
    const MAX_AUDIO_BYTES: u64 = 256 << 20;
    let target = Url::parse(audio_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Fal audio URL is invalid: {error}"))
    })?;
    let host = target.host_str().unwrap_or_default();
    if target.scheme() != "https"
        || !(host == "fal.media" || host.ends_with(".fal.media"))
        || target.port().is_some()
        || !target.username().is_empty()
        || target.password().is_some()
        || target.fragment().is_some()
        || target.path().len() > 2048
        || !target.path().starts_with("/files/")
        || target.query().is_some_and(|query| query.len() > 2048)
        || !(1..=MAX_AUDIO_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Fal audio downloads require an HTTPS *.fal.media /files/ URL and a response limit up to 256 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Fal audio download returned HTTP {}",
            response.status
        )));
    }
    let response_content_type = response
        .content_type
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let content_type = if matches!(
        response_content_type.as_str(),
        "" | "application/octet-stream"
    ) {
        fallback_content_type
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
    } else {
        response_content_type
    };
    let extension = match content_type.as_str() {
        "audio/mpeg" | "audio/mp3" => ".mp3",
        "audio/wav" | "audio/wave" | "audio/x-wav" => ".wav",
        "audio/mp4" | "audio/x-m4a" => ".m4a",
        "audio/ogg" | "application/ogg" => ".ogg",
        "audio/flac" | "audio/x-flac" => ".flac",
        "audio/aac" => ".aac",
        "audio/webm" => ".webm",
        _ => {
            return Err(QiCutServiceError::Request(format!(
                "Fal audio download returned unsupported content type {content_type}"
            )));
        }
    };
    if response.body.is_empty() {
        return Err(QiCutServiceError::Request(
            "Fal audio download returned an empty file".to_owned(),
        ));
    }
    Ok(QiCutFalAudioFile {
        content_type,
        extension,
        bytes: response.body,
    })
}
