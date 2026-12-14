//! Protected fixed-origin Inworld instant voice clone operations.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_media::QICUT_INWORLD_VOICE_SAMPLE_MAX_DURATION_SECONDS;
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};

const QICUT_INWORLD_CLONE_ORIGIN: &str = "https://api.inworld.ai";
const QICUT_INWORLD_CLONE_RESPONSE_LIMIT: u64 = 4 << 20;
const QICUT_INWORLD_CLONE_LIST_RESPONSE_LIMIT: u64 = 16 << 20;
const QICUT_INWORLD_CLONE_PAGE_SIZE: usize = 2000;

pub(super) fn qicut_inworld_create_voice_clone(
    services: &QiCutServiceStore,
    service_id: &str,
    asset_id: &str,
    display_name: &str,
    description: Option<&str>,
    sample_wav: &[u8],
) -> Result<Value, String> {
    if !qicut_inworld_clone_text_is_valid(display_name, 64)
        || description.is_some_and(|value| !qicut_inworld_clone_text_is_valid(value, 500))
    {
        return Err("voice display name or description is invalid".to_owned());
    }
    if !qicut_inworld_clone_sample_is_wav(sample_wav) {
        return Err("voice sample must be a bounded mono 24 kHz, 16-bit PCM WAV".to_owned());
    }

    let mut request_body = serde_json::Map::new();
    request_body.insert("displayName".to_owned(), json!(display_name));
    if let Some(description) = description.filter(|value| !value.is_empty()) {
        request_body.insert("description".to_owned(), json!(description));
    }
    request_body.insert(
        "voiceSamples".to_owned(),
        json!([{"audioData": STANDARD.encode(sample_wav)}]),
    );
    request_body.insert(
        "audioProcessingConfig".to_owned(),
        json!({"removeBackgroundNoise": true}),
    );
    let request_body = serde_json::to_vec(&Value::Object(request_body))
        .map_err(|error| format!("cannot encode Inworld voice clone request: {error}"))?;
    let headers = [("authorization".to_owned(), "Basic {key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_INWORLD_CLONE_ORIGIN,
            QiCutServiceRequest {
                method: "POST",
                path: "/voices/v1/voices:clone",
                headers: &headers,
                content_type: Some("application/json"),
                body: Some(&request_body),
                response_completion: None,
            },
            QICUT_INWORLD_CLONE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("Inworld voice clone request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Inworld voice clone request returned HTTP {}",
            response.status
        ));
    }
    let response_body: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Inworld returned an invalid voice clone response: {error}"))?;
    let voice_id = response_body
        .get("voice")
        .and_then(|voice| qicut_inworld_clone_text(voice.get("voiceId"), 256))
        .ok_or_else(|| {
            "Inworld voice clone response did not include a valid voice ID".to_owned()
        })?;

    Ok(json!({
        "provider": "inworld",
        "service_id": service_id,
        "voice_id": voice_id,
        "display_name": display_name,
        "description": description.filter(|value| !value.is_empty()),
        "source_asset_id": asset_id,
        "sample_max_duration_seconds": QICUT_INWORLD_VOICE_SAMPLE_MAX_DURATION_SECONDS,
        "background_noise_removal": true,
        "automatic_provider_retries": false
    }))
}

pub(super) fn qicut_inworld_delete_voice_clone(
    services: &QiCutServiceStore,
    service_id: &str,
    voice_id: &str,
) -> Result<Value, String> {
    if !qicut_inworld_clone_text_is_valid(voice_id, 256) {
        return Err("voice_id must contain 1-256 printable characters".to_owned());
    }
    let owned_catalog = qicut_inworld_fetch_owned_voice_catalog(services, service_id)?;
    let owned_voices = owned_catalog
        .get("voices")
        .and_then(Value::as_array)
        .ok_or_else(|| "Inworld owned voice response must contain a voices array".to_owned())?;
    if !owned_voices.iter().any(|voice| {
        voice.get("source").and_then(Value::as_str) == Some("IVC")
            && voice.get("voiceId").and_then(Value::as_str) == Some(voice_id)
    }) {
        return Err("voice_id does not identify an owned Inworld instant voice clone".to_owned());
    }
    let encoded_voice_id = qicut_inworld_encode_path_segment(voice_id);
    let path = format!("/voices/v1/voices/{encoded_voice_id}");
    let headers = [("authorization".to_owned(), "Basic {key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_INWORLD_CLONE_ORIGIN,
            QiCutServiceRequest {
                method: "DELETE",
                path: &path,
                headers: &headers,
                content_type: None,
                body: None,
                response_completion: None,
            },
            64 << 10,
        )
        .map_err(|error| format!("Inworld voice deletion request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Inworld voice deletion request returned HTTP {}",
            response.status
        ));
    }
    Ok(json!({
        "provider": "inworld",
        "service_id": service_id,
        "voice_id": voice_id,
        "deleted": true,
        "automatic_provider_retries": false
    }))
}

fn qicut_inworld_fetch_owned_voice_catalog(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<Value, String> {
    let headers = [("authorization".to_owned(), "Basic {key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_INWORLD_CLONE_ORIGIN,
            QiCutServiceRequest {
                method: "GET",
                path: "/voices/v1/voices?pageSize=2000&filter=owned%20%3D%20%22true%22",
                headers: &headers,
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_INWORLD_CLONE_LIST_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("Inworld voice clone listing failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Inworld voice clone listing returned HTTP {}",
            response.status
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Inworld returned an invalid voice clone catalog: {error}"))
}

pub(super) fn qicut_inworld_list_voice_clones(
    services: &QiCutServiceStore,
    service_id: &str,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    if offset > QICUT_INWORLD_CLONE_PAGE_SIZE {
        return Err("Inworld clone listing supports offsets from 0 to 2000".to_owned());
    }
    if limit == 0 || limit > 100 {
        return Err("Inworld clone listing supports page sizes from 1 to 100".to_owned());
    }

    let response_body = qicut_inworld_fetch_owned_voice_catalog(services, service_id)?;
    let raw_voices = response_body
        .get("voices")
        .and_then(Value::as_array)
        .ok_or_else(|| "Inworld voice clone response must contain a voices array".to_owned())?;
    let mut clones = raw_voices
        .iter()
        .filter(|voice| voice.get("source").and_then(Value::as_str) == Some("IVC"))
        .filter_map(qicut_inworld_clone_record)
        .collect::<Vec<_>>();
    let total = clones.len();
    let voices = clones
        .drain(..)
        .skip(offset.min(QICUT_INWORLD_CLONE_PAGE_SIZE))
        .take(limit)
        .collect::<Vec<_>>();
    Ok(json!({
        "provider": "inworld",
        "service_id": service_id,
        "voices": voices,
        "total": total,
        "provider_total": response_body.get("totalSize").and_then(Value::as_u64),
        "offset": offset,
        "limit": limit,
        "provider_page_size": QICUT_INWORLD_CLONE_PAGE_SIZE,
        "automatic_provider_retries": false
    }))
}

fn qicut_inworld_clone_record(value: &Value) -> Option<Value> {
    let voice_id = qicut_inworld_clone_text(value.get("voiceId"), 256)?;
    let display_name =
        qicut_inworld_clone_text(value.get("displayName"), 256).unwrap_or_else(|| voice_id.clone());
    Some(json!({
        "voice_id": voice_id,
        "display_name": display_name,
        "description": qicut_inworld_clone_text(value.get("description"), 1024),
        "language": qicut_inworld_clone_text(value.get("languageCode"), 64),
        "source": "IVC"
    }))
}

fn qicut_inworld_clone_text(value: Option<&Value>, maximum: usize) -> Option<String> {
    let value = value?.as_str()?.trim();
    if value.is_empty() || value.chars().count() > maximum || value.chars().any(char::is_control) {
        return None;
    }
    Some(value.to_owned())
}

fn qicut_inworld_clone_text_is_valid(value: &str, maximum: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= maximum
        && !value.chars().any(char::is_control)
}

fn qicut_inworld_clone_sample_is_wav(bytes: &[u8]) -> bool {
    bytes.len() >= 44
        && bytes.len() <= 3 << 20
        && bytes.starts_with(b"RIFF")
        && bytes.get(8..12) == Some(b"WAVE")
}

fn qicut_inworld_encode_path_segment(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}
