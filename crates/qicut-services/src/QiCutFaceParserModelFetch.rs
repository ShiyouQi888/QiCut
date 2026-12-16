//! Fixed-origin, redirect-bounded download for OpenFilm's optional face-parsing model.

use super::{QiCutOpenFilmLibraryFile, QiCutServiceError, qicut_send_service_request};
use url::Url;

const QICUT_FACE_PARSER_MODEL_URL: &str =
    "https://github.com/yakhyo/face-parsing/releases/download/weights/resnet18.onnx";
const QICUT_FACE_PARSER_MAX_BYTES: u64 = 120 << 20;
const QICUT_FACE_PARSER_REDIRECT_LIMIT: usize = 3;

/// Fetch the pinned OpenFilm face parser without credentials or caller-selected URLs.
/// The caller verifies the exact model length and SHA-256 before storing it.
pub fn qicut_fetch_openfilm_face_parser_model(
    response_limit: u64,
) -> Result<QiCutOpenFilmLibraryFile, QiCutServiceError> {
    if !(1..=QICUT_FACE_PARSER_MAX_BYTES).contains(&response_limit) {
        return Err(QiCutServiceError::InvalidConfiguration(
            "face-parser response limit is outside QiCut's pinned model bounds".to_owned(),
        ));
    }

    let mut target = Url::parse(QICUT_FACE_PARSER_MODEL_URL).map_err(|error| {
        QiCutServiceError::InvalidConfiguration(format!(
            "fixed face-parser model URL is invalid: {error}"
        ))
    })?;
    for redirect in 0..=QICUT_FACE_PARSER_REDIRECT_LIMIT {
        qicut_validate_face_parser_target(&target)?;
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
                    "pinned face-parser download returned unexpected content type {content_type}"
                )));
            }
            if response.body.is_empty() {
                return Err(QiCutServiceError::Request(
                    "pinned face-parser download returned an empty model".to_owned(),
                ));
            }
            return Ok(QiCutOpenFilmLibraryFile {
                content_type,
                bytes: response.body,
            });
        }

        if !matches!(response.status, 301 | 302 | 303 | 307 | 308)
            || redirect == QICUT_FACE_PARSER_REDIRECT_LIMIT
        {
            return Err(QiCutServiceError::Request(format!(
                "pinned face-parser model origin returned HTTP {}",
                response.status
            )));
        }
        let location = response.location.ok_or_else(|| {
            QiCutServiceError::Request(
                "pinned face-parser redirect did not include a Location header".to_owned(),
            )
        })?;
        target = target.join(&location).map_err(|error| {
            QiCutServiceError::Request(format!(
                "pinned face-parser redirect target is invalid: {error}"
            ))
        })?;
    }

    Err(QiCutServiceError::Request(
        "pinned face-parser redirect limit was exceeded".to_owned(),
    ))
}

fn qicut_validate_face_parser_target(target: &Url) -> Result<(), QiCutServiceError> {
    let host = target.host_str().unwrap_or_default().to_ascii_lowercase();
    let allowed_host = host == "github.com" || host.ends_with(".githubusercontent.com");
    if target.scheme() != "https"
        || target.username() != ""
        || target.password().is_some()
        || target.port().is_some_and(|port| port != 443)
        || !allowed_host
    {
        return Err(QiCutServiceError::Request(
            "pinned face-parser redirect left the HTTPS GitHub asset origin set".to_owned(),
        ));
    }
    Ok(())
}
