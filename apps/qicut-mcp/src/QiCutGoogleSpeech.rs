//! Google Gemini's prebuilt-voice TTS workflow over QiCut's protected service layer.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_services::QiCutServiceStore;
use serde_json::{Value, json};

const QICUT_GOOGLE_TTS_JSON_LIMIT: u64 = 96 << 20;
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
