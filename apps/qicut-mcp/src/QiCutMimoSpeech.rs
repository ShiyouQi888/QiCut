//! Native Xiaomi MiMo TTS adapter using QiCut's protected service store.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use url::Url;

const QICUT_MIMO_TTS_RESPONSE_LIMIT: u64 = 88 << 20;
const QICUT_MIMO_TTS_AUDIO_LIMIT: usize = 64 << 20;
const QICUT_MIMO_TTS_MODEL: &str = "mimo-v2.5-tts";
const QICUT_MIMO_TTS_ORIGINS: &[&str] = &[
    "https://api.xiaomimimo.com",
    "https://token-plan-cn.xiaomimimo.com",
];
const QICUT_MIMO_TTS_VOICES: &[(&str, &str)] = &[
    ("mimo_default", "Default"),
    ("冰糖", "冰糖"),
    ("茉莉", "茉莉"),
    ("苏打", "苏打"),
    ("白桦", "白桦"),
    ("Mia", "Mia"),
    ("Chloe", "Chloe"),
    ("Milo", "Milo"),
    ("Dean", "Dean"),
];

pub(super) fn qicut_select_mimo_speech_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    let supported_model = model.trim() == QICUT_MIMO_TTS_MODEL;
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("mimo" | "xiaomi_mimo") if supported_model => Ok(true),
        Some("mimo" | "xiaomi_mimo") => {
            Err(format!("MiMo TTS supports only {QICUT_MIMO_TTS_MODEL}"))
        }
        Some(_) => Ok(false),
        None => Ok(supported_model),
    }
}

pub(super) struct QiCutMimoSpeechRequestInput {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    pub(super) format: Option<String>,
    pub(super) speed: Option<f64>,
    pub(super) instructions: Option<String>,
    pub(super) path_override: Option<String>,
}

pub(super) struct QiCutMimoSpeechRequest {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    body: Value,
}

pub(super) fn qicut_prepare_mimo_speech_request(
    input: QiCutMimoSpeechRequestInput,
) -> Result<QiCutMimoSpeechRequest, String> {
    let model = input.model.trim().to_owned();
    if model != QICUT_MIMO_TTS_MODEL {
        return Err(format!("unsupported MiMo TTS model: {model}"));
    }
    let voice = input.voice.trim().to_owned();
    if !QICUT_MIMO_TTS_VOICES
        .iter()
        .any(|(voice_id, _)| *voice_id == voice)
    {
        return Err(format!("unsupported MiMo TTS voice: {voice}"));
    }
    if input.text.trim().is_empty()
        || input.text.chars().count() > 4096
        || input
            .text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("speech text must contain 1-4096 printable characters".to_owned());
    }
    if input
        .instructions
        .is_some_and(|value| !value.trim().is_empty())
    {
        return Err("MiMo TTS does not support delivery instructions".to_owned());
    }
    if input.speed.is_some() {
        return Err("MiMo TTS does not support a speed override".to_owned());
    }
    if input
        .path_override
        .is_some_and(|value| !value.trim().is_empty())
    {
        return Err("MiMo TTS uses a fixed endpoint; path overrides are not supported".to_owned());
    }
    if input
        .format
        .as_deref()
        .is_some_and(|value| !value.trim().eq_ignore_ascii_case("wav"))
    {
        return Err("MiMo TTS returns WAV audio only".to_owned());
    }
    let body = json!({
        "model": model,
        "messages": [{ "role": "assistant", "content": input.text }],
        "audio": { "format": "wav", "voice": voice }
    });
    Ok(QiCutMimoSpeechRequest {
        model,
        voice,
        text: input.text,
        body,
    })
}

pub(super) struct QiCutMimoSpeechOutput {
    pub(super) bytes: Vec<u8>,
}

pub(super) fn qicut_mimo_synthesize_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    request: &QiCutMimoSpeechRequest,
) -> Result<QiCutMimoSpeechOutput, String> {
    let origin = qicut_mimo_service_origin(services, service_id)?;
    let body = serde_json::to_vec(&request.body)
        .map_err(|error| format!("could not encode MiMo TTS request: {error}"))?;
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            origin,
            QiCutServiceRequest {
                method: "POST",
                path: "/v1/chat/completions",
                headers: &[("api-key".to_owned(), "{key}".to_owned())],
                content_type: Some("application/json"),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_MIMO_TTS_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("MiMo TTS request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("MiMo TTS returned HTTP {}", response.status));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("MiMo TTS returned invalid JSON: {error}"))?;
    let encoded = answer
        .pointer("/choices/0/message/audio/data")
        .and_then(Value::as_str)
        .ok_or_else(|| "MiMo TTS response did not include audio data".to_owned())?;
    let max_encoded = QICUT_MIMO_TTS_AUDIO_LIMIT.div_ceil(3).saturating_mul(4);
    if encoded.len() > max_encoded {
        return Err("MiMo TTS audio exceeds QiCut's 64 MiB decoded limit".to_owned());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|error| format!("MiMo TTS returned invalid base64 audio: {error}"))?;
    if bytes.is_empty() || bytes.len() > QICUT_MIMO_TTS_AUDIO_LIMIT {
        return Err("MiMo TTS audio must contain 1 byte to 64 MiB".to_owned());
    }
    if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("MiMo TTS declared WAV audio without a valid RIFF/WAVE header".to_owned());
    }
    Ok(QiCutMimoSpeechOutput { bytes })
}

fn qicut_mimo_service_origin(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<&'static str, String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("MiMo service was not found: {service_id}"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("MiMo service base URL is invalid: {error}"))?;
    if !service.has_key {
        return Err(format!(
            "MiMo service {service_id} has no protected API key"
        ));
    }
    if base.scheme() != "https"
        || base.port_or_known_default() != Some(443)
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(
            "MiMo requires one of its exact HTTPS API origins with no base path".to_owned(),
        );
    }
    QICUT_MIMO_TTS_ORIGINS
        .iter()
        .copied()
        .find(|origin| Url::parse(origin).is_ok_and(|expected| base.origin() == expected.origin()))
        .ok_or_else(|| {
            format!(
                "MiMo service must use one of these exact origins: {}",
                QICUT_MIMO_TTS_ORIGINS.join(" or ")
            )
        })
}

pub(super) fn qicut_mimo_speech_voice_catalog() -> Value {
    json!({
        "provider": {
            "id": "mimo",
            "name": "Xiaomi MiMo",
            "models": [{ "id": QICUT_MIMO_TTS_MODEL, "name": "MiMo v2.5 TTS" }]
        },
        "voices": QICUT_MIMO_TTS_VOICES.iter().map(|(id, name)| json!({
            "provider": "mimo",
            "id": id,
            "name": name,
            "description": "MiMo v2.5 TTS voice",
            "gender": null,
            "age": null,
            "language": null,
            "accent": null,
            "tags": ["mimo"],
            "featured": false
        })).collect::<Vec<_>>()
    })
}
