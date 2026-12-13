//! Fixed-origin, bounded Fal storage downloads for generated video.

use super::{QiCutServiceError, qicut_send_service_request};
use url::Url;

pub struct QiCutFalVideoFile {
    pub content_type: String,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
}

/// Fetch Fal's unsigned storage result without sending the queue API key to the storage CDN.
/// Redirects are disabled by the shared transport.
pub fn qicut_fetch_fal_video_file(
    video_url: &str,
    response_limit: u64,
) -> Result<QiCutFalVideoFile, QiCutServiceError> {
    const MAX_VIDEO_BYTES: u64 = 200 << 20;
    let target = Url::parse(video_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Fal video URL is invalid: {error}"))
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
        || !(1..=MAX_VIDEO_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Fal video downloads require an HTTPS *.fal.media /files/ URL and a response limit up to 200 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Fal video download returned HTTP {}",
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
    let content_type = match response_content_type.as_str() {
        "" | "application/octet-stream" => "video/mp4".to_owned(),
        "video/mp4" => "video/mp4".to_owned(),
        other => {
            return Err(QiCutServiceError::Request(format!(
                "Fal video download returned unsupported content type {other}"
            )));
        }
    };
    if response.body.is_empty() {
        return Err(QiCutServiceError::Request(
            "Fal video download returned an empty file".to_owned(),
        ));
    }
    Ok(QiCutFalVideoFile {
        content_type,
        extension: ".mp4",
        bytes: response.body,
    })
}
