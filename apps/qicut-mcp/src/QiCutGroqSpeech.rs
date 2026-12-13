//! Fixed-origin native Groq Whisper and Orpheus speech adapters.
use std::{fs, path::Path};

use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use url::Url;
use zeroize::Zeroizing;

const QICUT_GROQ_ORIGIN: &str = "https://api.groq.com";
const QICUT_GROQ_ASR_MODELS: &[(&str, &str)] = &[
    ("whisper-large-v3-turbo", "Whisper Large v3 Turbo"),
    ("whisper-large-v3", "Whisper Large v3"),
];
const QICUT_GROQ_TTS_MODELS: &[(&str, &str)] = &[
    ("canopylabs/orpheus-v1-english", "Orpheus English"),
    ("canopylabs/orpheus-arabic-saudi", "Orpheus Arabic (Saudi)"),
];
const QICUT_GROQ_ENGLISH_VOICES: &[(&str, &str, &str)] = &[
    ("autumn", "Autumn", "f"),
    ("diana", "Diana", "f"),
    ("hannah", "Hannah", "f"),
    ("austin", "Austin", "m"),
    ("daniel", "Daniel", "m"),
    ("troy", "Troy", "m"),
];
const QICUT_GROQ_ARABIC_VOICES: &[(&str, &str, &str)] = &[
    ("abdullah", "Abdullah", "m"),
    ("fahad", "Fahad", "m"),
    ("sultan", "Sultan", "m"),
    ("lulwa", "Lulwa", "f"),
    ("noura", "Noura", "f"),
    ("aisha", "Aisha", "f"),
];
const QICUT_GROQ_MAX_AUDIO_BYTES: u64 = 100 << 20;
const QICUT_GROQ_TTS_AUDIO_LIMIT: u64 = 64 << 20;
const QICUT_GROQ_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_GROQ_MULTIPART_OVERHEAD_LIMIT: usize = 64 << 10;

pub(super) const QICUT_GROQ_ASR_MAX_INPUT_BYTES: u64 = QICUT_GROQ_MAX_AUDIO_BYTES;

pub(super) fn qicut_select_groq_asr_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    let supported_model = QICUT_GROQ_ASR_MODELS
        .iter()
        .any(|(id, _)| *id == model.trim());
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("groq") if supported_model => Ok(true),
        Some("groq") => Err(format!(
            "Groq Whisper supports only {} or {}",
            QICUT_GROQ_ASR_MODELS[0].0, QICUT_GROQ_ASR_MODELS[1].0
        )),
        None => Ok(supported_model),
        _ => Ok(false),
    }
}

pub(super) fn qicut_select_groq_tts_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    let supported_model = QICUT_GROQ_TTS_MODELS
        .iter()
        .any(|(id, _)| *id == model.trim());
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("groq") if supported_model => Ok(true),
        Some("groq") => Err(format!(
            "Groq Orpheus supports only {} or {}",
            QICUT_GROQ_TTS_MODELS[0].0, QICUT_GROQ_TTS_MODELS[1].0
        )),
        None => Ok(supported_model),
        _ => Ok(false),
    }
}

pub(super) fn qicut_groq_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("Groq service was not found: {service_id}"))?;
    if !service.has_key {
        return Err(format!(
            "Groq service {service_id} has no protected API key"
        ));
    }
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("Groq service base URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some("api.groq.com")
        || base.port_or_known_default() != Some(443)
        || base.path() != "/"
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return Err("Groq requires exactly https://api.groq.com with no base path".to_owned());
    }
    Ok(())
}

pub(super) struct QiCutGroqSpeechRequest {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
}

pub(super) fn qicut_prepare_groq_speech_request(
    model: &str,
    voice: &str,
    text: &str,
    format: Option<&str>,
    speed: Option<f64>,
    instructions: Option<&str>,
    path_override: Option<&str>,
) -> Result<QiCutGroqSpeechRequest, String> {
    let model = model.trim();
    let model_is_english = model == QICUT_GROQ_TTS_MODELS[0].0;
    let model_is_arabic = model == QICUT_GROQ_TTS_MODELS[1].0;
    if !model_is_english && !model_is_arabic {
        return Err(format!("unsupported Groq Orpheus model: {model}"));
    }
    let voice = voice.trim();
    let voices = if model_is_english {
        QICUT_GROQ_ENGLISH_VOICES
    } else {
        QICUT_GROQ_ARABIC_VOICES
    };
    if !voices.iter().any(|(id, _, _)| *id == voice) {
        return Err(format!(
            "voice {voice} is not supported by Groq model {model}"
        ));
    }
    if text.trim().is_empty()
        || text.chars().count() > 200
        || text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("Groq Orpheus text must contain 1–200 printable characters".to_owned());
    }
    if format.is_some_and(|value| !value.trim().eq_ignore_ascii_case("wav")) {
        return Err("Groq Orpheus returns WAV audio only".to_owned());
    }
    if speed.is_some() {
        return Err("Groq Orpheus does not support a speed override".to_owned());
    }
    if instructions.is_some_and(|value| !value.trim().is_empty()) {
        return Err("Groq Orpheus does not support delivery instructions".to_owned());
    }
    if path_override.is_some_and(|value| !value.trim().is_empty()) {
        return Err("Groq uses fixed endpoints; path overrides are not supported".to_owned());
    }
    Ok(QiCutGroqSpeechRequest {
        model: model.to_owned(),
        voice: voice.to_owned(),
        text: text.to_owned(),
    })
}

pub(super) struct QiCutGroqSpeechOutput {
    pub(super) bytes: Vec<u8>,
}

pub(super) fn qicut_groq_synthesize_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    request: &QiCutGroqSpeechRequest,
) -> Result<QiCutGroqSpeechOutput, String> {
    qicut_groq_validate_service(services, service_id)?;
    let body = serde_json::to_vec(&json!({
        "model": request.model,
        "input": request.text,
        "voice": request.voice,
        "response_format": "wav"
    }))
    .map_err(|error| format!("could not encode Groq TTS request: {error}"))?;
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_GROQ_ORIGIN,
            QiCutServiceRequest {
                method: "POST",
                path: "/openai/v1/audio/speech",
                headers: &[("authorization".to_owned(), "Bearer {key}".to_owned())],
                content_type: Some("application/json"),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_GROQ_TTS_AUDIO_LIMIT,
        )
        .map_err(|error| format!("Groq TTS request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("Groq TTS returned HTTP {}", response.status));
    }
    if response.body.len() < 12
        || response.body.len() as u64 > QICUT_GROQ_TTS_AUDIO_LIMIT
        || !response.body.starts_with(b"RIFF")
        || response.body.get(8..12) != Some(b"WAVE")
    {
        return Err("Groq TTS response was not a bounded RIFF/WAVE file".to_owned());
    }
    Ok(QiCutGroqSpeechOutput {
        bytes: response.body,
    })
}

pub(super) fn qicut_groq_transcribe_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    model: &str,
    speech_path: &Path,
    language: Option<&str>,
    prompt: Option<&str>,
) -> Result<Value, String> {
    if !QICUT_GROQ_ASR_MODELS
        .iter()
        .any(|(id, _)| *id == model.trim())
    {
        return Err(format!("unsupported Groq Whisper model: {model}"));
    }
    qicut_groq_validate_service(services, service_id)?;
    let metadata = fs::symlink_metadata(speech_path)
        .map_err(|error| format!("cannot inspect prepared Groq speech: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() == 0 {
        return Err("prepared Groq speech is not a non-empty regular file".to_owned());
    }
    if metadata.len() > QICUT_GROQ_MAX_AUDIO_BYTES {
        return Err("prepared Groq speech exceeds the 100 MiB upload limit".to_owned());
    }
    let speech_bytes = Zeroizing::new(
        fs::read(speech_path)
            .map_err(|error| format!("cannot read prepared Groq speech: {error}"))?,
    );
    if speech_bytes.len() as u64 != metadata.len() {
        return Err("prepared Groq speech changed while the upload was assembled".to_owned());
    }
    let boundary = format!(
        "QiCut-Groq-{}",
        super::qicut_speech_stream_adapters::qicut_new_uuid_v4()?
    );
    let upload_limit = usize::try_from(QICUT_GROQ_MAX_AUDIO_BYTES)
        .unwrap_or(usize::MAX)
        .saturating_add(QICUT_GROQ_MULTIPART_OVERHEAD_LIMIT);
    let mut body = Zeroizing::new(Vec::new());
    for (name, value) in [("model", model.trim()), ("response_format", "verbose_json")]
        .into_iter()
        .chain(std::iter::once(("timestamp_granularities[]", "word")))
        .chain(
            language
                .filter(|value| !value.trim().is_empty())
                .map(|value| ("language", value)),
        )
        .chain(
            prompt
                .filter(|value| !value.trim().is_empty())
                .map(|value| ("prompt", value)),
        )
    {
        qicut_groq_multipart_append(
            &mut body,
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
            upload_limit,
        )?;
    }
    qicut_groq_multipart_append(
        &mut body,
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"QiCut-Speech.mp3\"\r\nContent-Type: audio/mpeg\r\n\r\n").as_bytes(),
        upload_limit,
    )?;
    qicut_groq_multipart_append(&mut body, speech_bytes.as_slice(), upload_limit)?;
    qicut_groq_multipart_append(&mut body, b"\r\n", upload_limit)?;
    qicut_groq_multipart_append(
        &mut body,
        format!("--{boundary}--\r\n").as_bytes(),
        upload_limit,
    )?;

    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_GROQ_ORIGIN,
            QiCutServiceRequest {
                method: "POST",
                path: "/openai/v1/audio/transcriptions",
                headers: &[("authorization".to_owned(), "Bearer {key}".to_owned())],
                content_type: Some(&format!("multipart/form-data; boundary={boundary}")),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_GROQ_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("Groq ASR request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("Groq ASR returned HTTP {}", response.status));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Groq ASR returned invalid JSON: {error}"))
}

fn qicut_groq_multipart_append(
    body: &mut Zeroizing<Vec<u8>>,
    value: &[u8],
    limit: usize,
) -> Result<(), String> {
    if body
        .len()
        .checked_add(value.len())
        .is_none_or(|length| length > limit)
    {
        return Err("Groq ASR multipart audio exceeds QiCut's 100 MiB bound".to_owned());
    }
    body.extend_from_slice(value);
    Ok(())
}

pub(super) fn qicut_groq_speech_voice_catalog() -> Value {
    let voices = QICUT_GROQ_TTS_MODELS
        .iter()
        .enumerate()
        .flat_map(|(index, (model, _))| {
            let (language, source) = if index == 0 {
                ("en", QICUT_GROQ_ENGLISH_VOICES)
            } else {
                ("ar", QICUT_GROQ_ARABIC_VOICES)
            };
            source.iter().map(move |(id, name, gender)| {
                json!({
                    "provider": "groq",
                    "model": model,
                    "id": id,
                    "name": name,
                    "description": format!("Groq Orpheus {language} voice"),
                    "gender": gender,
                    "age": null,
                    "language": language,
                    "accent": if index == 0 { "English" } else { "Saudi Arabic" },
                    "tags": ["groq", language],
                    "featured": false
                })
            })
        })
        .collect::<Vec<_>>();
    json!({
        "provider": {
            "id": "groq",
            "name": "Groq",
            "models": QICUT_GROQ_TTS_MODELS.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>()
        },
        "voices": voices
    })
}
