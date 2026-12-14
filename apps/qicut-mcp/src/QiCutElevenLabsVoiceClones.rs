//! Protected fixed-origin ElevenLabs instant voice clone operations.

use qicut_media::QICUT_ELEVENLABS_VOICE_SAMPLE_MAX_DURATION_SECONDS;
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use zeroize::Zeroizing;

const QICUT_ELEVENLABS_CLONE_ORIGIN: &str = "https://api.elevenlabs.io";
const QICUT_ELEVENLABS_CLONE_RESPONSE_LIMIT: u64 = 4 << 20;
const QICUT_ELEVENLABS_CLONE_LIST_RESPONSE_LIMIT: u64 = 4 << 20;
const QICUT_ELEVENLABS_CLONE_CATALOG_RESPONSE_LIMIT: u64 = 32 << 20;
const QICUT_ELEVENLABS_CLONE_REQUEST_LIMIT: usize = 10 << 20;
const QICUT_ELEVENLABS_CLONE_PAGE_SIZE: usize = 100;
const QICUT_ELEVENLABS_CLONE_PAGE_LIMIT: usize = 30;

pub(super) fn qicut_elevenlabs_create_voice_clone(
    services: &QiCutServiceStore,
    service_id: &str,
    asset_id: &str,
    display_name: &str,
    description: Option<&str>,
    language: Option<&str>,
    sample_wav: &[u8],
) -> Result<Value, String> {
    if !qicut_elevenlabs_clone_text_is_valid(display_name, 64)
        || description.is_some_and(|value| !qicut_elevenlabs_clone_text_is_valid(value, 500))
        || language.is_some_and(|value| !qicut_elevenlabs_clone_text_is_valid(value, 64))
    {
        return Err("voice name, description, or language is invalid".to_owned());
    }
    if !qicut_elevenlabs_clone_sample_is_wav(sample_wav) {
        return Err("voice sample must be a bounded mono 24 kHz, 16-bit PCM WAV".to_owned());
    }

    let boundary = format!(
        "QiCut-ElevenLabs-{}",
        super::qicut_speech_stream_adapters::qicut_new_uuid_v4()?
    );
    let mut body = Zeroizing::new(Vec::with_capacity(sample_wav.len().saturating_add(4096)));
    qicut_elevenlabs_multipart_field(&mut body, &boundary, "name", display_name)?;
    if let Some(description) = description.filter(|value| !value.is_empty()) {
        qicut_elevenlabs_multipart_field(&mut body, &boundary, "description", description)?;
    }
    if let Some(language) = language.filter(|value| !value.is_empty()) {
        let labels = serde_json::to_string(&json!({"language": language}))
            .map_err(|error| format!("cannot encode ElevenLabs voice labels: {error}"))?;
        qicut_elevenlabs_multipart_field(&mut body, &boundary, "labels", &labels)?;
    }
    qicut_elevenlabs_multipart_append(
        &mut body,
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"reference.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    )?;
    qicut_elevenlabs_multipart_append(&mut body, sample_wav)?;
    qicut_elevenlabs_multipart_append(&mut body, b"\r\n")?;
    qicut_elevenlabs_multipart_append(&mut body, format!("--{boundary}--\r\n").as_bytes())?;

    let headers = [("xi-api-key".to_owned(), "{key}".to_owned())];
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_ELEVENLABS_CLONE_ORIGIN,
            QiCutServiceRequest {
                method: "POST",
                path: "/v1/voices/add",
                headers: &headers,
                content_type: Some(&content_type),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_ELEVENLABS_CLONE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("ElevenLabs voice clone request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "ElevenLabs voice clone request returned HTTP {}",
            response.status
        ));
    }
    let response_body: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("ElevenLabs returned an invalid voice clone response: {error}"))?;
    let voice_id =
        qicut_elevenlabs_clone_text(response_body.get("voice_id"), 256).ok_or_else(|| {
            "ElevenLabs voice clone response did not include a valid voice ID".to_owned()
        })?;
    Ok(json!({
        "provider": "elevenlabs",
        "service_id": service_id,
        "voice_id": voice_id,
        "display_name": display_name,
        "description": description.filter(|value| !value.is_empty()),
        "language": language.filter(|value| !value.is_empty()),
        "source_asset_id": asset_id,
        "sample_max_duration_seconds": QICUT_ELEVENLABS_VOICE_SAMPLE_MAX_DURATION_SECONDS,
        "automatic_provider_retries": false
    }))
}

pub(super) fn qicut_elevenlabs_delete_voice_clone(
    services: &QiCutServiceStore,
    service_id: &str,
    voice_id: &str,
) -> Result<Value, String> {
    if !qicut_elevenlabs_clone_text_is_valid(voice_id, 256) {
        return Err("voice_id must contain 1-256 printable characters".to_owned());
    }
    let voices = qicut_elevenlabs_fetch_owned_clones(services, service_id)?;
    if !voices
        .iter()
        .any(|voice| voice.get("voice_id").and_then(Value::as_str) == Some(voice_id))
    {
        return Err("voice_id does not identify an owned ElevenLabs cloned voice".to_owned());
    }

    let path = format!(
        "/v1/voices/{}",
        qicut_elevenlabs_encode_path_segment(voice_id)
    );
    let headers = [("xi-api-key".to_owned(), "{key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_ELEVENLABS_CLONE_ORIGIN,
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
        .map_err(|error| format!("ElevenLabs voice deletion request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "ElevenLabs voice deletion request returned HTTP {}",
            response.status
        ));
    }
    Ok(json!({
        "provider": "elevenlabs",
        "service_id": service_id,
        "voice_id": voice_id,
        "deleted": true,
        "automatic_provider_retries": false
    }))
}

pub(super) fn qicut_elevenlabs_list_voice_clones(
    services: &QiCutServiceStore,
    service_id: &str,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    if offset > QICUT_ELEVENLABS_CLONE_PAGE_SIZE * QICUT_ELEVENLABS_CLONE_PAGE_LIMIT {
        return Err("ElevenLabs clone listing supports offsets from 0 to 3000".to_owned());
    }
    if limit == 0 || limit > QICUT_ELEVENLABS_CLONE_PAGE_SIZE {
        return Err("ElevenLabs clone listing supports page sizes from 1 to 100".to_owned());
    }

    let voices = qicut_elevenlabs_fetch_owned_clones(services, service_id)?;
    let total = voices.len();
    let voices = voices
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    Ok(json!({
        "provider": "elevenlabs",
        "service_id": service_id,
        "voices": voices,
        "total": total,
        "provider_page_size": QICUT_ELEVENLABS_CLONE_PAGE_SIZE,
        "provider_page_limit": QICUT_ELEVENLABS_CLONE_PAGE_LIMIT,
        "offset": offset,
        "limit": limit,
        "automatic_provider_retries": false
    }))
}

fn qicut_elevenlabs_fetch_owned_clones(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<Vec<Value>, String> {
    let mut clones = Vec::new();
    let mut cursor = None::<String>;
    let mut total_response_bytes = 0_u64;
    for _ in 0..QICUT_ELEVENLABS_CLONE_PAGE_LIMIT {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("page_size", "100");
        query.append_pair("category", "cloned");
        if let Some(cursor) = cursor.as_deref() {
            query.append_pair("next_page_token", cursor);
        }
        let path = format!("/v2/voices?{}", query.finish());
        let headers = [("xi-api-key".to_owned(), "{key}".to_owned())];
        let response = services
            .call_fixed_origin_bounded(
                service_id,
                QICUT_ELEVENLABS_CLONE_ORIGIN,
                QiCutServiceRequest {
                    method: "GET",
                    path: &path,
                    headers: &headers,
                    content_type: None,
                    body: None,
                    response_completion: None,
                },
                QICUT_ELEVENLABS_CLONE_LIST_RESPONSE_LIMIT,
            )
            .map_err(|error| format!("ElevenLabs voice clone listing failed: {error}"))?;
        total_response_bytes = total_response_bytes
            .checked_add(response.body.len() as u64)
            .ok_or_else(|| "ElevenLabs clone catalog response size overflowed".to_owned())?;
        if total_response_bytes > QICUT_ELEVENLABS_CLONE_CATALOG_RESPONSE_LIMIT {
            return Err(
                "ElevenLabs clone catalog exceeded QiCut's 32 MiB total response limit".to_owned(),
            );
        }
        if !(200..300).contains(&response.status) {
            return Err(format!(
                "ElevenLabs voice clone listing returned HTTP {}",
                response.status
            ));
        }
        let response_body: Value = serde_json::from_slice(&response.body).map_err(|error| {
            format!("ElevenLabs returned an invalid cloned voice catalog: {error}")
        })?;
        let page_voices = response_body
            .get("voices")
            .and_then(Value::as_array)
            .ok_or_else(|| "ElevenLabs clone response must contain a voices array".to_owned())?;
        clones.extend(
            page_voices
                .iter()
                .filter(|voice| voice.get("is_owner").and_then(Value::as_bool) != Some(false))
                .filter_map(qicut_elevenlabs_clone_record),
        );
        if response_body.get("has_more").and_then(Value::as_bool) != Some(true) {
            break;
        }
        let next_cursor = response_body
            .get("next_page_token")
            .and_then(|value| qicut_elevenlabs_clone_text(Some(value), 512));
        let Some(next_cursor) = next_cursor else {
            break;
        };
        if cursor.as_deref() == Some(next_cursor.as_str()) {
            break;
        }
        cursor = Some(next_cursor);
    }
    Ok(clones)
}

fn qicut_elevenlabs_clone_record(value: &Value) -> Option<Value> {
    let voice_id = qicut_elevenlabs_clone_text(value.get("voice_id"), 256)?;
    let display_name =
        qicut_elevenlabs_clone_text(value.get("name"), 256).unwrap_or_else(|| voice_id.clone());
    Some(json!({
        "voice_id": voice_id,
        "display_name": display_name,
        "description": qicut_elevenlabs_clone_text(value.get("description"), 1024),
        "category": "cloned"
    }))
}

fn qicut_elevenlabs_clone_text(value: Option<&Value>, maximum: usize) -> Option<String> {
    let value = value?.as_str()?.trim();
    if value.is_empty() || value.chars().count() > maximum || value.chars().any(char::is_control) {
        return None;
    }
    Some(value.to_owned())
}

fn qicut_elevenlabs_clone_text_is_valid(value: &str, maximum: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= maximum
        && !value.chars().any(char::is_control)
}

fn qicut_elevenlabs_clone_sample_is_wav(bytes: &[u8]) -> bool {
    bytes.len() >= 44
        && bytes.len() <= 9 << 20
        && bytes.starts_with(b"RIFF")
        && bytes.get(8..12) == Some(b"WAVE")
}

fn qicut_elevenlabs_multipart_field(
    body: &mut Vec<u8>,
    boundary: &str,
    name: &str,
    value: &str,
) -> Result<(), String> {
    qicut_elevenlabs_multipart_append(
        body,
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
        .as_bytes(),
    )
}

fn qicut_elevenlabs_multipart_append(body: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    if body
        .len()
        .checked_add(bytes.len())
        .is_none_or(|length| length > QICUT_ELEVENLABS_CLONE_REQUEST_LIMIT)
    {
        return Err(
            "ElevenLabs voice clone upload exceeds QiCut's 10 MiB request limit".to_owned(),
        );
    }
    body.extend_from_slice(bytes);
    Ok(())
}

fn qicut_elevenlabs_encode_path_segment(value: &str) -> String {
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
