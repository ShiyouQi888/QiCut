//! Fixed-origin, bounded Volcengine Ark temporary-video downloads.

use super::{QiCutServiceError, qicut_send_service_request};
use url::Url;

pub struct QiCutVolcengineVideoFile {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Download a completed Seedance result without forwarding the user's Ark credential.
/// Redirects are disabled by the shared transport; only Volcengine HTTPS storage hosts are accepted.
pub fn qicut_fetch_volcengine_video_file(
    video_url: &str,
    response_limit: u64,
) -> Result<QiCutVolcengineVideoFile, QiCutServiceError> {
    const MAX_VIDEO_BYTES: u64 = 200 << 20;
    let target = Url::parse(video_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Volcengine video URL is invalid: {error}"))
    })?;
    let host = target.host_str().unwrap_or_default().to_ascii_lowercase();
    if target.scheme() != "https"
        || !(host == "volces.com" || host.ends_with(".volces.com"))
        || target.port().is_some()
        || !target.username().is_empty()
        || target.password().is_some()
        || target.fragment().is_some()
        || target.path().len() > 4096
        || target.query().is_some_and(|query| query.len() > 8192)
        || !(1..=MAX_VIDEO_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Volcengine video downloads require an HTTPS *.volces.com URL and a response limit up to 200 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Volcengine video download returned HTTP {}",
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
    if !matches!(
        response_content_type.as_str(),
        "video/mp4" | "application/octet-stream"
    ) || response.body.is_empty()
    {
        return Err(QiCutServiceError::Request(format!(
            "Volcengine video download returned an empty file or unsupported content type {response_content_type}"
        )));
    }
    Ok(QiCutVolcengineVideoFile {
        content_type: "video/mp4".to_owned(),
        bytes: response.body,
    })
}
