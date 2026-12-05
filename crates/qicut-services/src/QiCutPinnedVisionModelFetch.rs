//! Fixed, integrity-pinned vision model downloads from their upstream repositories.

use super::{QiCutOpenFilmLibraryFile, QiCutServiceError, qicut_send_service_request};
use url::Url;

const QICUT_VITMATTE_URL: &str = "https://huggingface.co/Xenova/vitmatte-small-composition-1k/resolve/6bc1297f6140f055a227b6d2cfe8c093281f35d2/onnx/model.onnx";
const QICUT_VITMATTE_MAX_BYTES: u64 = 120 << 20;
const QICUT_VITMATTE_REDIRECT_LIMIT: usize = 3;

/// Fetch OpenFilm's pinned ViTMatte model without credentials or arbitrary URL support.
///
/// Hugging Face serves immutable revisions through short-lived CDN redirects, so each redirect is
/// followed manually and constrained to HTTPS Hugging Face domains. The caller verifies the
/// expected byte length and SHA-256 before caching the returned bytes.
pub fn qicut_fetch_openfilm_vitmatte_model(
    response_limit: u64,
) -> Result<QiCutOpenFilmLibraryFile, QiCutServiceError> {
    if !(1..=QICUT_VITMATTE_MAX_BYTES).contains(&response_limit) {
        return Err(QiCutServiceError::InvalidConfiguration(
            "ViTMatte response limit is outside QiCut's pinned model bounds".to_owned(),
        ));
    }

    let mut target = Url::parse(QICUT_VITMATTE_URL).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!(
            "fixed ViTMatte model URL is invalid: {error}"
        ))
    })?;
    for redirect in 0..=QICUT_VITMATTE_REDIRECT_LIMIT {
        qicut_validate_vitmatte_target(&target)?;
        let response = qicut_send_service_request(
            "GET",
            target.clone(),
            &[],
            Vec::new(),
            response_limit,
            None,
            None,
        )?;
        if (200..300).contains(&response.status) {
            let content_type = response
                .content_type
                .as_deref()
                .unwrap_or_default()
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if !matches!(
                content_type.as_str(),
                "application/octet-stream" | "application/onnx" | "binary/octet-stream"
            ) {
                return Err(QiCutServiceError::Request(format!(
                    "pinned ViTMatte download returned unexpected content type {content_type}"
                )));
            }
            if response.body.is_empty() {
                return Err(QiCutServiceError::Request(
                    "pinned ViTMatte download returned an empty model".to_owned(),
                ));
            }
            return Ok(QiCutOpenFilmLibraryFile {
                content_type,
                bytes: response.body,
            });
        }

        if !matches!(response.status, 301 | 302 | 303 | 307 | 308)
            || redirect == QICUT_VITMATTE_REDIRECT_LIMIT
        {
            return Err(QiCutServiceError::Request(format!(
                "pinned ViTMatte model origin returned HTTP {}",
                response.status
            )));
        }
        let location = response.location.ok_or_else(|| {
            QiCutServiceError::Request(
                "pinned ViTMatte redirect did not include a Location header".to_owned(),
            )
        })?;
        target = target.join(&location).map_err(|error| {
            QiCutServiceError::Request(format!(
                "pinned ViTMatte redirect target is invalid: {error}"
            ))
        })?;
    }

    Err(QiCutServiceError::Request(
        "pinned ViTMatte redirect limit was exceeded".to_owned(),
    ))
}

fn qicut_validate_vitmatte_target(target: &Url) -> Result<(), QiCutServiceError> {
    let host = target.host_str().unwrap_or_default().to_ascii_lowercase();
    let allowed_host =
        host == "huggingface.co" || host.ends_with(".huggingface.co") || host.ends_with(".hf.co");
    if target.scheme() != "https"
        || target.username() != ""
        || target.password().is_some()
        || target.port().is_some_and(|port| port != 443)
        || !allowed_host
    {
        return Err(QiCutServiceError::Request(
            "pinned ViTMatte redirect left the HTTPS Hugging Face origin set".to_owned(),
        ));
    }
    Ok(())
}
