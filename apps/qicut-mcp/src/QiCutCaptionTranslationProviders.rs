//! Fixed-origin OpenAI Responses and Google Gemini adapters for subtitle translation.

use serde_json::{Value, json};

const QICUT_OPENAI_TRANSLATION_MODELS: &[(&str, &str)] = &[
    ("gpt-6-luna", "GPT-6 Luna"),
    ("gpt-6.2-sol", "GPT-6.2 Sol"),
    ("gpt-6.2-astra", "GPT-6.2 Astra"),
];
const QICUT_GOOGLE_TRANSLATION_MODELS: &[(&str, &str)] = &[
    ("gemini-3.8-flash", "Gemini 3.8 Flash"),
    ("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite"),
    ("gemini-3.1-pro-preview", "Gemini 3.1 Pro"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutCaptionTranslationProvider {
    OpenAi,
    Google,
    OpenAiCompatible,
}

impl QiCutCaptionTranslationProvider {
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Google => "google",
            Self::OpenAiCompatible => "openai_compatible",
        }
    }
}

pub(super) fn qicut_select_caption_translation_provider(
    provider: Option<&str>,
    model: &str,
) -> Result<QiCutCaptionTranslationProvider, String> {
    match provider
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("openai")
            if qicut_translation_model_is_supported(QICUT_OPENAI_TRANSLATION_MODELS, model) =>
        {
            Ok(QiCutCaptionTranslationProvider::OpenAi)
        }
        Some("openai") => Err(format!(
            "native OpenAI caption translation supports only {}",
            qicut_translation_model_ids(QICUT_OPENAI_TRANSLATION_MODELS)
        )),
        Some("google")
            if qicut_translation_model_is_supported(QICUT_GOOGLE_TRANSLATION_MODELS, model) =>
        {
            Ok(QiCutCaptionTranslationProvider::Google)
        }
        Some("google") => Err(format!(
            "native Google caption translation supports only {}",
            qicut_translation_model_ids(QICUT_GOOGLE_TRANSLATION_MODELS)
        )),
        Some("openai_compatible" | "openai-compatible") | None => {
            Ok(QiCutCaptionTranslationProvider::OpenAiCompatible)
        }
        Some(provider) => Err(format!(
            "unsupported caption translation provider: {provider}"
        )),
    }
}

pub(super) fn qicut_caption_translation_models() -> Value {
    json!({
        "providers": [
            {
                "id": "openai",
                "name": "OpenAI",
                "api_origin": super::qicut_openai_service::QICUT_OPENAI_API_ORIGIN,
                "endpoint_path": "/v1/responses",
                "models": QICUT_OPENAI_TRANSLATION_MODELS.iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>(),
                "path_override_supported": false,
                "automatic_retry": false
            },
            {
                "id": "google",
                "name": "Google Gemini",
                "api_origin": "https://generativelanguage.googleapis.com",
                "endpoint_path_template": "/v1beta/models/{model}:generateContent",
                "credential_header": "x-goog-api-key",
                "models": QICUT_GOOGLE_TRANSLATION_MODELS.iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>(),
                "path_override_supported": false,
                "automatic_retry": false
            },
            {"id": "openai_compatible", "name": "OpenAI-compatible Chat Completions", "models": "configured by endpoint", "default_endpoint_path": "/v1/chat/completions", "path_override_supported": true, "automatic_retry": false}
        ],
        "response_contract": {"type": "object", "required": ["translations"], "item_fields": ["id", "text"], "cue_ids_must_be_preserved": true, "inline_webvtt_tags_and_timestamps_must_be_preserved": true},
        "request_limits": {"maximum_cues": super::qicut_caption_translation::QICUT_CAPTION_TRANSLATION_MAX_CUES, "source_text_bytes": super::qicut_caption_translation::QICUT_CAPTION_TRANSLATION_MAX_SOURCE_BYTES, "response_bytes": super::qicut_caption_translation::QICUT_CAPTION_TRANSLATION_MAX_RESPONSE_BYTES}
    })
}

pub(super) fn qicut_native_caption_translation_request(
    provider: QiCutCaptionTranslationProvider,
    compatible_request: &Value,
) -> Result<Value, String> {
    let system = compatible_request
        .pointer("/messages/0/content")
        .and_then(Value::as_str)
        .ok_or_else(|| "QiCut could not prepare translation instructions".to_owned())?;
    let input = compatible_request
        .pointer("/messages/1/content")
        .and_then(Value::as_str)
        .ok_or_else(|| "QiCut could not prepare translation input".to_owned())?;
    match provider {
        QiCutCaptionTranslationProvider::OpenAi => Ok(json!({
            "model": compatible_request.get("model"),
            "instructions": system,
            "input": input,
            "text": {
                "format": {
                    "type": "json_schema",
                    "name": "qicut_caption_translations",
                    "strict": true,
                    "schema": {
                        "type": "object",
                        "properties": {
                            "translations": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "properties": {"id": {"type": "string"}, "text": {"type": "string"}},
                                    "required": ["id", "text"],
                                    "additionalProperties": false
                                }
                            }
                        },
                        "required": ["translations"],
                        "additionalProperties": false
                    }
                }
            }
        })),
        QiCutCaptionTranslationProvider::Google => Ok(json!({
            "systemInstruction": {"parts": [{"text": system}]},
            "contents": [{"role": "user", "parts": [{"text": input}]}],
            "generationConfig": {"responseMimeType": "application/json"}
        })),
        QiCutCaptionTranslationProvider::OpenAiCompatible => Err(
            "native translation request is unavailable for the OpenAI-compatible adapter"
                .to_owned(),
        ),
    }
}

pub(super) fn qicut_openai_responses_text(body: &[u8]) -> Result<String, String> {
    let response: Value = serde_json::from_slice(body)
        .map_err(|error| format!("OpenAI Responses JSON is invalid: {error}"))?;
    let mut text = String::new();
    if let Some(items) = response.get("output").and_then(Value::as_array) {
        for item in items {
            if item.get("type").and_then(Value::as_str) != Some("message") {
                continue;
            }
            if let Some(parts) = item.get("content").and_then(Value::as_array) {
                for part in parts {
                    if part.get("type").and_then(Value::as_str) == Some("output_text")
                        && let Some(value) = part.get("text").and_then(Value::as_str)
                    {
                        text.push_str(value);
                    }
                }
            }
        }
    }
    if text.trim().is_empty() {
        return Err("OpenAI Responses returned no output_text".to_owned());
    }
    Ok(text)
}

pub(super) fn qicut_google_generate_content_text(body: &Value) -> Result<String, String> {
    let parts = body
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .ok_or_else(|| "Google Gemini response has no candidate content parts".to_owned())?;
    let text = parts
        .iter()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<String>();
    if text.trim().is_empty() {
        return Err("Google Gemini response contains no translation text".to_owned());
    }
    Ok(text)
}

fn qicut_translation_model_is_supported(models: &[(&str, &str)], model: &str) -> bool {
    models.iter().any(|(id, _)| *id == model.trim())
}

fn qicut_translation_model_ids(models: &[(&str, &str)]) -> String {
    models
        .iter()
        .map(|(id, _)| *id)
        .collect::<Vec<_>>()
        .join(", ")
}
