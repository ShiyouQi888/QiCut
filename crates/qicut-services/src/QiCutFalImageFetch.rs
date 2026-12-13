//! Fixed-origin, bounded Fal storage downloads for generated PNG images.

use super::{QiCutServiceError, qicut_send_service_request};
use url::Url;

pub struct QiCutFalImageFile {
    pub content_type: String,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
}

/// Fetch Fal's unsigned PNG result without forwarding the queue API key to the storage CDN.
/// Redirects are disabled by the shared QiCut transport.
pub fn qicut_fetch_fal_image_file(
    image_url: &str,
    response_limit: u64,
) -> Result<QiCutFalImageFile, QiCutServiceError> {
    const MAX_IMAGE_BYTES: u64 = 64 << 20;
    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    let target = Url::parse(image_url).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!("Fal image URL is invalid: {error}"))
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
        || !(1..=MAX_IMAGE_BYTES).contains(&response_limit)
    {
        return Err(QiCutServiceError::InvalidConfiguration(
            "Fal image downloads require an HTTPS *.fal.media /files/ URL and a response limit up to 64 MiB".to_owned(),
        ));
    }
    let response =
        qicut_send_service_request("GET", target, &[], Vec::new(), response_limit, None, None)?;
    if response.status != 200 {
        return Err(QiCutServiceError::Request(format!(
            "Fal image download returned HTTP {}",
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
        "" | "application/octet-stream" | "image/png"
    ) {
        return Err(QiCutServiceError::Request(format!(
            "Fal image download returned unsupported content type {response_content_type}"
        )));
    }
    if response.body.len() < PNG_SIGNATURE.len() || !response.body.starts_with(PNG_SIGNATURE) {
        return Err(QiCutServiceError::Request(
            "Fal image download did not contain a valid PNG signature".to_owned(),
        ));
    }
    Ok(QiCutFalImageFile {
        content_type: "image/png".to_owned(),
        extension: ".png",
        bytes: response.body,
    })
}
