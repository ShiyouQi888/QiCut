//! Fixed-origin, bounded Pexels photo download primitive.

use super::{QiCutServiceError, qicut_send_service_request};
use url::Url;

pub struct QiCutPexelsImageFile {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Download a photo URL returned by the Pexels API. The HTTPS CDN origin and photo path are fixed,
/// redirects are disabled, and both the URL and response size are bounded.
pub fn qicut_fetch_pexels_image_file(
    photo_url: &str,
    response_limit: u64,
) -> Result<QiCutPexelsImageFile, QiCutServiceError> {
    const MAX_IMAGE_BYTES: u64 = 64 << 20;
    let target = Url::parse(photo_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Pexels photo URL is invalid: {error}"))
    })?;
    if target.scheme() != "https"
        || target.host_str() != Some("images.pexels.com")
        || target.port().is_some()
        || !target.username().is_empty()
        || target.password().is_some()
        || target.fragment().is_some()
        || target.path().len() > 2048
        || !target.path().starts_with("/photos/")
        || target.query().is_some_and(|query| query.len() > 1024)
        || !(1..=MAX_IMAGE_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Pexels photo downloads require an HTTPS images.pexels.com /photos/ URL and a response limit up to 64 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Pexels photo download returned HTTP {}",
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
    if !matches!(
        content_type.as_str(),
        "image/jpeg" | "image/png" | "image/webp"
    ) || response.body.is_empty()
    {
        return Err(QiCutServiceError::Request(format!(
            "Pexels photo download returned an empty file or unsupported content type {content_type}"
        )));
    }
    Ok(QiCutPexelsImageFile {
        content_type,
        bytes: response.body,
    })
}
