//! Fixed-origin, bounded Pixabay photo and video download primitives.

use super::{QiCutServiceError, qicut_send_service_request};
use url::Url;

pub struct QiCutPixabayImageFile {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

pub struct QiCutPixabayVideoFile {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Download one Pixabay API image URL from its fixed HTTPS `/get/` endpoint.
pub fn qicut_fetch_pixabay_image_file(
    image_url: &str,
    response_limit: u64,
) -> Result<QiCutPixabayImageFile, QiCutServiceError> {
    const MAX_IMAGE_BYTES: u64 = 64 << 20;
    let target = Url::parse(image_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Pixabay image URL is invalid: {error}"))
    })?;
    if target.scheme() != "https"
        || target.host_str() != Some("pixabay.com")
        || target.port().is_some()
        || !target.username().is_empty()
        || target.password().is_some()
        || target.query().is_some()
        || target.fragment().is_some()
        || !target.path().starts_with("/get/")
        || !(1..=MAX_IMAGE_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Pixabay image downloads require an HTTPS pixabay.com /get/ URL and a response limit up to 64 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Pixabay image download returned HTTP {}",
            response.status
        )));
    }
    let content_type = qicut_pixabay_content_type(&response.content_type);
    if !matches!(
        content_type.as_str(),
        "image/jpeg" | "image/png" | "image/webp"
    ) || response.body.is_empty()
    {
        return Err(QiCutServiceError::Request(format!(
            "Pixabay image download returned an empty file or unsupported content type {content_type}"
        )));
    }
    Ok(QiCutPixabayImageFile {
        content_type,
        bytes: response.body,
    })
}

/// Download one Pixabay API MP4 URL from the fixed HTTPS Pixabay video CDN.
pub fn qicut_fetch_pixabay_video_file(
    video_url: &str,
    response_limit: u64,
) -> Result<QiCutPixabayVideoFile, QiCutServiceError> {
    const MAX_VIDEO_BYTES: u64 = 200 << 20;
    let target = Url::parse(video_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Pixabay video URL is invalid: {error}"))
    })?;
    if target.scheme() != "https"
        || target.host_str() != Some("cdn.pixabay.com")
        || target.port().is_some()
        || !target.username().is_empty()
        || target.password().is_some()
        || target.query().is_some()
        || target.fragment().is_some()
        || !target.path().starts_with("/video/")
        || !(1..=MAX_VIDEO_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Pixabay video downloads require an HTTPS cdn.pixabay.com /video/ URL and a response limit up to 200 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Pixabay video download returned HTTP {}",
            response.status
        )));
    }
    let content_type = qicut_pixabay_content_type(&response.content_type);
    if content_type != "video/mp4" || response.body.is_empty() {
        return Err(QiCutServiceError::Request(format!(
            "Pixabay video download returned an empty file or unexpected content type {content_type}"
        )));
    }
    Ok(QiCutPixabayVideoFile {
        content_type,
        bytes: response.body,
    })
}

fn qicut_pixabay_content_type(value: &Option<String>) -> String {
    value
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}
