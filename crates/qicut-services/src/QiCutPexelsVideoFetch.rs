//! Fixed-origin, bounded Pexels MP4 download primitive.

use super::{QiCutServiceError, qicut_send_service_request};
use url::Url;

pub struct QiCutPexelsVideoFile {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Download one Pexels video selected from its API result. The CDN origin and path are fixed,
/// redirects are disabled by the shared transport, and the response size is always bounded.
pub fn qicut_fetch_pexels_video_file(
    video_url: &str,
    response_limit: u64,
) -> Result<QiCutPexelsVideoFile, QiCutServiceError> {
    const MAX_VIDEO_BYTES: u64 = 200 << 20;
    let target = Url::parse(video_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Pexels video URL is invalid: {error}"))
    })?;
    if target.scheme() != "https"
        || target.host_str() != Some("videos.pexels.com")
        || target.port().is_some()
        || !target.username().is_empty()
        || target.password().is_some()
        || target.query().is_some()
        || target.fragment().is_some()
        || !target.path().starts_with("/video-files/")
        || !(1..=MAX_VIDEO_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Pexels video downloads require an HTTPS videos.pexels.com /video-files/ URL and a response limit up to 200 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Pexels video download returned HTTP {}",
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
    if content_type != "video/mp4" || response.body.is_empty() {
        return Err(QiCutServiceError::Request(format!(
            "Pexels video download returned an empty file or unexpected content type {content_type}"
        )));
    }
    Ok(QiCutPexelsVideoFile {
        content_type,
        bytes: response.body,
    })
}
