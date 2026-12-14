//! Google Gemini transcription and prebuilt-voice TTS over QiCut's protected service layer.

use std::{fs, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_services::QiCutServiceStore;
use serde_json::{Value, json};

const QICUT_GOOGLE_TTS_JSON_LIMIT: u64 = 96 << 20;
const QICUT_GOOGLE_ASR_MODEL: &str = "gemini-3.5-transcribe";
pub(super) const QICUT_GOOGLE_ASR_UPLOAD_LIMIT: u64 = 25 << 20;
const QICUT_GOOGLE_ASR_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_GOOGLE_TTS_AUDIO_LIMIT: usize = 64 << 20;
const QICUT_GOOGLE_TTS_MODELS: &[(&str, &str)] = &[
    ("gemini-3.8-flash-tts", "Gemini 3.8 Flash TTS"),
    ("gemini-3.8-flash-lite-tts", "Gemini 3.8 Flash-Lite TTS"),
];
const QICUT_GOOGLE_TTS_VOICES: &[(&str, &str)] = &[
    ("Zephyr", "Bright"),
    ("Puck", "Upbeat"),
    ("Charon", "Informative"),
    ("Kore", "Firm"),
    ("Fenrir", "Excitable"),
    ("Leda", "Youthful"),
    ("Orus", "Firm"),
    ("Aoede", "Breezy"),
    ("Callirrhoe", "Easy-going"),
    ("Autonoe", "Bright"),
    ("Enceladus", "Breathy"),
    ("Iapetus", "Clear"),
    ("Umbriel", "Easy-going"),
    ("Algieba", "Smooth"),
    ("Despina", "Smooth"),
    ("Erinome", "Clear"),
    ("Algenib", "Gravelly"),
    ("Rasalgethi", "Informative"),
    ("Laomedeia", "Upbeat"),
    ("Achernar", "Soft"),
    ("Alnilam", "Firm"),
    ("Schedar", "Even"),
    ("Gacrux", "Mature"),
    ("Pulcherrima", "Forward"),
    ("Achird", "Friendly"),
    ("Zubenelgenubi", "Casual"),
    ("Vindemiatrix", "Gentle"),
    ("Sadachbia", "Lively"),
    ("Sadaltager", "Knowledgeable"),
    ("Sulafat", "Warm"),
];

pub(super) fn qicut_select_google_asr_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    let supported_model = model.trim() == QICUT_GOOGLE_ASR_MODEL;
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("google") if supported_model => Ok(true),
        Some("google") => Err(format!(
            "Google Gemini transcription supports only {QICUT_GOOGLE_ASR_MODEL}"
        )),
        Some(_) => Ok(false),
        None => Ok(supported_model),
    }
}

pub(super) fn qicut_google_asr_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    super::qicut_google_video::qicut_google_provider_validate_service(services, service_id)
}

pub(super) fn qicut_google_asr_catalog() -> Value {
    json!({
        "provider": "Google Gemini",
        "api_origin": "https://generativelanguage.googleapis.com",
        "models": [{
            "id": QICUT_GOOGLE_ASR_MODEL,
            "name": "Gemini 3.5 Transcribe",
            "input_modes": ["registered_audio", "registered_video_first_audio_stream"],
            "output": ["transcript_text", "provider_word_timestamps", "source_relative_webvtt"],
            "timestamp_granularities": ["word"],
            "mime_type": "audio/mpeg"
        }],
        "limits": { "normalized_audio_bytes": QICUT_GOOGLE_ASR_UPLOAD_LIMIT },
        "endpoint_path": "/v1beta/interactions",
        "path_override_supported": false,
        "language_hint_supported": false,
        "prompt_hint_supported": false,
        "automatic_retry": false,
        "uploaded_file_cleanup": "best_effort_after_transcription"
    })
}

pub(super) fn qicut_google_transcribe_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    model: &str,
    speech_path: &Path,
) -> Result<Value, String> {
    if model.trim() != QICUT_GOOGLE_ASR_MODEL {
        return Err(format!(
            "unsupported Google Gemini transcription model: {model}"
        ));
    }
    qicut_google_asr_validate_service(services, service_id)?;
    let metadata = fs::symlink_metadata(speech_path)
        .map_err(|error| format!("cannot inspect normalized speech upload: {error}"))?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() == 0
        || metadata.len() > QICUT_GOOGLE_ASR_UPLOAD_LIMIT
    {
        return Err(
            "normalized Google Gemini speech must be a regular file from 1 byte to 25 MiB"
                .to_owned(),
        );
    }
    let bytes = fs::read(speech_path)
        .map_err(|error| format!("cannot read normalized speech upload: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > QICUT_GOOGLE_ASR_UPLOAD_LIMIT {
        return Err("normalized Google Gemini speech must be from 1 byte to 25 MiB".to_owned());
    }
    let file = super::qicut_google_video::qicut_google_provider_upload_file(
        services,
        service_id,
        &bytes,
        "qicut-speech.mp3",
        "audio/mpeg",
    )?;
    let body = json!({
        "model": model,
        "input": [{ "type": "audio", "uri": file.uri, "mime_type": file.mime_type }],
        "generation_config": {
            "transcription_config": {
                "mode": { "type": "verbatim", "timestamp_granularities": ["word"] }
            }
        }
    });
    let result = super::qicut_google_video::qicut_google_provider_post_json(
        services,
        service_id,
        "/v1beta/interactions",
        &body,
        QICUT_GOOGLE_ASR_RESPONSE_LIMIT,
        "transcription",
    )
    .and_then(qicut_google_asr_parse_interaction);
    // Cleanup is best-effort and must not hide a successful transcription or its primary error.
    super::qicut_google_video::qicut_google_provider_delete_file(services, service_id, &file.name);
    result
}

struct QiCutGoogleAsrWord {
    token: String,
    start: f64,
    end: f64,
}

fn qicut_google_asr_parse_interaction(body: Value) -> Result<Value, String> {
    let contents = body
        .get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|step| {
            step.get("type")
                .and_then(Value::as_str)
                .is_none_or(|kind| kind == "model_output")
        })
        .flat_map(|step| {
            step.get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .collect::<Vec<_>>();
    let direct_text = body
        .get("output_text")
        .or_else(|| body.get("outputText"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let mut said = if direct_text.is_empty() {
        contents
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        direct_text.to_owned()
    };
    let mut words = Vec::new();
    let mut previous_start = 0.0_f64;
    for annotation in contents.iter().flat_map(|part| {
        part.get("annotations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    }) {
        if annotation.get("type").and_then(Value::as_str) != Some("word_info") {
            continue;
        }
        let Some(token) = annotation
            .get("text")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|token| {
                !token.is_empty()
                    && token.chars().count() <= 256
                    && !token.chars().any(char::is_control)
            })
        else {
            continue;
        };
        let Some(start) = annotation
            .get("start_offset")
            .or_else(|| annotation.get("startOffset"))
            .and_then(qicut_google_asr_offset_seconds)
        else {
            continue;
        };
        if !words.is_empty() && start < previous_start {
            return Err("Google Gemini returned word timestamps out of order".to_owned());
        }
        previous_start = start;
        let end = annotation
            .get("end_offset")
            .or_else(|| annotation.get("endOffset"))
            .and_then(qicut_google_asr_offset_seconds)
            .filter(|end| *end >= start)
            .unwrap_or(start);
        words.push(QiCutGoogleAsrWord {
            token: token.to_owned(),
            start,
            end,
        });
        if words.len() > 100_000 {
            return Err(
                "Google Gemini returned more than QiCut's 100,000-word transcription limit"
                    .to_owned(),
            );
        }
    }
    if !said.is_empty() && words.is_empty() {
        return Err(
            "Google Gemini returned transcript text without provider word timestamps".to_owned(),
        );
    }
    if said.is_empty() && !words.is_empty() {
        said = qicut_google_asr_join_tokens(words.iter().map(|word| word.token.as_str()));
    }
    let segments = qicut_google_asr_segments(&words);
    let duration = words.iter().map(|word| word.end).reduce(f64::max);
    Ok(json!({
        "text": said,
        "words": words.iter().map(|word| json!({ "word": word.token, "start": word.start, "end": word.end })).collect::<Vec<_>>(),
        "segments": segments,
        "duration": duration
    }))
}

fn qicut_google_asr_offset_seconds(value: &Value) -> Option<f64> {
    let seconds = match value {
        Value::Number(number) => number.as_f64()?,
        Value::String(value) => value
            .trim()
            .strip_suffix('s')
            .unwrap_or(value.trim())
            .parse()
            .ok()?,
        _ => return None,
    };
    (seconds.is_finite() && (0.0..=86_400.0).contains(&seconds)).then_some(seconds)
}

fn qicut_google_asr_segments(words: &[QiCutGoogleAsrWord]) -> Vec<Value> {
    let mut segments = Vec::new();
    let mut start = None;
    let mut end = 0.0_f64;
    let mut text = String::new();
    for (index, word) in words.iter().enumerate() {
        let pause = !text.is_empty() && word.start - end >= 0.65;
        if pause {
            segments.push(
                json!({ "text": text.trim(), "start": start.unwrap_or(word.start), "end": end }),
            );
            start = None;
            text.clear();
        }
        if start.is_none() {
            start = Some(word.start);
        }
        if qicut_google_asr_needs_space(&text, &word.token) {
            text.push(' ');
        }
        text.push_str(&word.token);
        end = word.end.max(word.start);
        let sentence_end = word
            .token
            .chars()
            .last()
            .is_some_and(|character| ".!?。！？".contains(character));
        let too_long = text.chars().count() >= 48 || end - start.unwrap_or(end) >= 7.0;
        let last_word = index + 1 == words.len();
        if sentence_end || too_long || last_word {
            segments
                .push(json!({ "text": text.trim(), "start": start.unwrap_or(end), "end": end }));
            start = None;
            text.clear();
        }
    }
    segments
}

fn qicut_google_asr_needs_space(current: &str, token: &str) -> bool {
    let Some(previous) = current.chars().last() else {
        return false;
    };
    let Some(next) = token.chars().next() else {
        return false;
    };
    !previous.is_whitespace()
        && !next.is_whitespace()
        && previous.is_ascii_alphanumeric()
        && next.is_ascii_alphanumeric()
}

fn qicut_google_asr_join_tokens<'a>(tokens: impl IntoIterator<Item = &'a str>) -> String {
    let mut text = String::new();
    for token in tokens {
        if qicut_google_asr_needs_space(&text, token) {
            text.push(' ');
        }
        text.push_str(token);
    }
    text
}

pub(super) fn qicut_select_google_speech_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    let supported_model = QICUT_GOOGLE_TTS_MODELS
        .iter()
        .any(|(model_id, _)| *model_id == model.trim());
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("google") if supported_model => Ok(true),
        Some("google") => Err(format!(
            "Google Gemini TTS supports only {}",
            QICUT_GOOGLE_TTS_MODELS
                .iter()
                .map(|(model, _)| *model)
                .collect::<Vec<_>>()
                .join(" or ")
        )),
        Some(
            "openai_compatible" | "openai-compatible" | "elevenlabs" | "inworld" | "cartesia"
            | "doubao",
        ) => Ok(false),
        Some(_) => Ok(false),
        None => Ok(supported_model),
    }
}

pub(super) struct QiCutGoogleSpeechRequestInput {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    pub(super) format: Option<String>,
    pub(super) speed: Option<f64>,
    pub(super) instructions: Option<String>,
    pub(super) path_override: Option<String>,
}

pub(super) struct QiCutGoogleSpeechRequest {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    body: Value,
}

pub(super) fn qicut_prepare_google_speech_request(
    input: QiCutGoogleSpeechRequestInput,
) -> Result<QiCutGoogleSpeechRequest, String> {
    let model = input.model.trim().to_owned();
    if !QICUT_GOOGLE_TTS_MODELS
        .iter()
        .any(|(model_id, _)| *model_id == model)
    {
        return Err(format!("unsupported Google Gemini TTS model: {model}"));
    }
    let voice = input.voice.trim().to_owned();
    if !QICUT_GOOGLE_TTS_VOICES
        .iter()
        .any(|(voice_id, _)| *voice_id == voice)
    {
        return Err(format!("unsupported Google Gemini prebuilt voice: {voice}"));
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
        return Err("Google Gemini TTS does not support delivery instructions".to_owned());
    }
    if input.speed.is_some() {
        return Err("Google Gemini TTS does not support a speed override".to_owned());
    }
    if input
        .path_override
        .is_some_and(|value| !value.trim().is_empty())
    {
        return Err(
            "Google Gemini TTS uses a fixed endpoint; path overrides are not supported".to_owned(),
        );
    }
    if input
        .format
        .as_deref()
        .is_some_and(|value| !value.trim().eq_ignore_ascii_case("wav"))
    {
        return Err("Google Gemini TTS returns WAV audio only".to_owned());
    }
    let body = json!({
        "contents": [{ "parts": [{ "text": input.text }] }],
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": {
                "voiceConfig": {
                    "prebuiltVoiceConfig": { "voiceName": voice }
                }
            }
        }
    });
    Ok(QiCutGoogleSpeechRequest {
        model,
        voice,
        text: input.text,
        body,
    })
}

pub(super) struct QiCutGoogleSpeechOutput {
    pub(super) bytes: Vec<u8>,
}

pub(super) fn qicut_google_synthesize_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    request: &QiCutGoogleSpeechRequest,
) -> Result<QiCutGoogleSpeechOutput, String> {
    let answer = super::qicut_google_video::qicut_google_provider_post_json(
        services,
        service_id,
        &format!("/v1beta/models/{}:generateContent", request.model),
        &request.body,
        QICUT_GOOGLE_TTS_JSON_LIMIT,
        "speech generation",
    )?;
    let (audio, mime) = qicut_google_speech_inline_audio(&answer)?;
    let bytes = if mime.contains("wav") || mime.contains("wave") {
        if !audio.starts_with(b"RIFF") || audio.get(8..12) != Some(b"WAVE") {
            return Err(
                "Google Gemini declared WAV speech without a valid RIFF/WAVE header".to_owned(),
            );
        }
        audio
    } else {
        let sample_rate = qicut_google_speech_sample_rate(&mime)?;
        super::qicut_speech_stream_adapters::qicut_wrap_pcm_as_wav(&audio, sample_rate)?
    };
    if bytes.is_empty() || bytes.len() > QICUT_GOOGLE_TTS_AUDIO_LIMIT {
        return Err("Google Gemini speech must contain 1 byte to 64 MiB".to_owned());
    }
    Ok(QiCutGoogleSpeechOutput { bytes })
}

fn qicut_google_speech_inline_audio(answer: &Value) -> Result<(Vec<u8>, String), String> {
    let parts = answer
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            let reason = answer
                .pointer("/promptFeedback/blockReason")
                .or_else(|| answer.pointer("/candidates/0/finishReason"))
                .and_then(Value::as_str)
                .unwrap_or("no audio part");
            format!("Google Gemini returned no speech audio ({reason})")
        })?;
    for part in parts {
        let audio = part.get("inlineData").or_else(|| part.get("inline_data"));
        let Some(encoded) = audio
            .and_then(|value| value.get("data"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let mime = audio
            .and_then(|value| value.get("mimeType").or_else(|| value.get("mime_type")))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !mime.starts_with("audio/") {
            return Err(format!(
                "Google Gemini returned a non-audio inline part: {mime}"
            ));
        }
        if encoded.len() > QICUT_GOOGLE_TTS_AUDIO_LIMIT.div_ceil(3).saturating_mul(4) + 8 {
            return Err(
                "Google Gemini speech exceeds QiCut's 64 MiB decoded audio limit".to_owned(),
            );
        }
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|error| format!("Google Gemini returned invalid base64 audio: {error}"))?;
        if bytes.is_empty() || bytes.len() > QICUT_GOOGLE_TTS_AUDIO_LIMIT {
            return Err("Google Gemini speech must contain 1 byte to 64 MiB".to_owned());
        }
        if !mime.contains("wav") && !mime.contains("pcm") && !mime.contains("l16") {
            return Err(format!(
                "Google Gemini returned unsupported speech audio: {mime}"
            ));
        }
        return Ok((bytes, mime));
    }
    Err("Google Gemini returned no inline speech audio".to_owned())
}

fn qicut_google_speech_sample_rate(mime: &str) -> Result<u32, String> {
    let declared = mime
        .split(';')
        .find_map(|parameter| parameter.trim().strip_prefix("rate="));
    let sample_rate = declared
        .map(str::parse)
        .transpose()
        .map_err(|error| format!("Google Gemini returned an invalid PCM sample rate: {error}"))?
        .unwrap_or(24_000);
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err(format!(
            "Google Gemini PCM sample rate {sample_rate} is outside QiCut's 8000-192000 Hz limits"
        ));
    }
    Ok(sample_rate)
}

pub(super) fn qicut_google_speech_voice_catalog() -> Value {
    json!({
        "provider": { "id": "google", "name": "Google Gemini", "models": QICUT_GOOGLE_TTS_MODELS.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>() },
        "voices": QICUT_GOOGLE_TTS_VOICES.iter().map(|(id, description)| json!({
            "provider": "google",
            "id": id,
            "name": id,
            "description": description,
            "gender": null,
            "age": null,
            "language": null,
            "accent": null,
            "tags": ["google", description.to_ascii_lowercase()],
            "featured": false
        })).collect::<Vec<_>>()
    })
}
