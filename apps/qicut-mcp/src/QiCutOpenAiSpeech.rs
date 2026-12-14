//! Fixed-origin OpenAI Whisper transcription selection and provider metadata.

use serde_json::{Value, json};

pub(super) const QICUT_OPENAI_ASR_MODEL: &str = "whisper-1";
pub(super) const QICUT_OPENAI_ASR_RESPONSE_LIMIT: u64 = 32 << 20;

pub(super) fn qicut_select_openai_asr_provider(
    provider_override: Option<&str>,
    model: &str,
) -> Result<bool, String> {
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("openai") if model.trim() == QICUT_OPENAI_ASR_MODEL => Ok(true),
        Some("openai") => Err(format!(
            "native OpenAI transcription supports only {QICUT_OPENAI_ASR_MODEL}"
        )),
        _ => Ok(false),
    }
}

pub(super) fn qicut_openai_asr_catalog() -> Value {
    json!({
        "provider": "OpenAI",
        "api_origin": super::qicut_openai_service::QICUT_OPENAI_API_ORIGIN,
        "models": [{"id": QICUT_OPENAI_ASR_MODEL, "name": "Whisper-1", "response_format": "verbose_json", "timestamp_granularities": ["word"]}],
        "limits": {"normalized_audio_bytes": 25_u64 << 20},
        "hints": ["language", "prompt"],
        "endpoint_path": "/v1/audio/transcriptions",
        "path_override_supported": false,
        "automatic_retry": false
    })
}
