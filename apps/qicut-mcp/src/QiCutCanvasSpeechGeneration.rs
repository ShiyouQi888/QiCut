//! Preparation and provenance checks for Canvas speech generation.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{Mutex, OnceLock},
};

use qicut_project::{
    QiCutAsset, QiCutAssetGeneration, QiCutAssetKind, QiCutCanvasBoard, QiCutCanvasGeneration,
    QiCutCanvasMediaKind, QiCutCanvasNodeKind,
};
use serde_json::{Value, json};

pub(super) const QICUT_ELEVENLABS_SPEECH_ORIGIN: &str = "https://api.elevenlabs.io";
pub(super) const QICUT_INWORLD_SPEECH_ORIGIN: &str = "https://api.inworld.ai";
pub(super) const QICUT_GROQ_SPEECH_ORIGIN: &str = "https://api.groq.com";

#[derive(Clone, Hash, PartialEq, Eq)]
struct QiCutCanvasSpeechOperationKey {
    project_id: String,
    board_id: String,
    node_id: String,
    operation_id: String,
}

static QICUT_CANVAS_SPEECH_OPERATIONS: OnceLock<Mutex<HashSet<QiCutCanvasSpeechOperationKey>>> =
    OnceLock::new();

pub(super) struct QiCutCanvasSpeechOperationClaim(QiCutCanvasSpeechOperationKey);

impl Drop for QiCutCanvasSpeechOperationClaim {
    fn drop(&mut self) {
        if let Some(claims) = QICUT_CANVAS_SPEECH_OPERATIONS.get() {
            claims
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&self.0);
        }
    }
}

pub(super) fn qicut_claim_canvas_speech_operation(
    project_id: &str,
    board_id: &str,
    node_id: &str,
    operation_id: &str,
) -> Result<QiCutCanvasSpeechOperationClaim, ()> {
    let key = QiCutCanvasSpeechOperationKey {
        project_id: project_id.to_owned(),
        board_id: board_id.to_owned(),
        node_id: node_id.to_owned(),
        operation_id: operation_id.to_owned(),
    };
    let claims = QICUT_CANVAS_SPEECH_OPERATIONS.get_or_init(|| Mutex::new(HashSet::new()));
    let mut claims = claims
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !claims.insert(key.clone()) {
        return Err(());
    }
    Ok(QiCutCanvasSpeechOperationClaim(key))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutCanvasSpeechProvider {
    OpenAiCompatible,
    Azure,
    ElevenLabs,
    Inworld,
    Groq,
}

impl QiCutCanvasSpeechProvider {
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "openai_compatible",
            Self::Azure => "azure",
            Self::ElevenLabs => "elevenlabs",
            Self::Inworld => "inworld",
            Self::Groq => "groq",
        }
    }

    pub(super) fn fixed_origin(self) -> Option<&'static str> {
        match self {
            Self::OpenAiCompatible | Self::Azure => None,
            Self::ElevenLabs => Some(QICUT_ELEVENLABS_SPEECH_ORIGIN),
            Self::Inworld => Some(QICUT_INWORLD_SPEECH_ORIGIN),
            Self::Groq => Some(QICUT_GROQ_SPEECH_ORIGIN),
        }
    }
}

pub(super) fn qicut_select_speech_provider(
    provider_override: Option<&str>,
    model: Option<&str>,
) -> Result<QiCutCanvasSpeechProvider, QiCutCanvasSpeechGenerationError> {
    match provider_override
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("openai_compatible") | Some("openai-compatible") => {
            Ok(QiCutCanvasSpeechProvider::OpenAiCompatible)
        }
        Some("azure") => Ok(QiCutCanvasSpeechProvider::Azure),
        Some("elevenlabs") => Ok(QiCutCanvasSpeechProvider::ElevenLabs),
        Some("inworld") => Ok(QiCutCanvasSpeechProvider::Inworld),
        Some("groq") => Ok(QiCutCanvasSpeechProvider::Groq),
        Some(other) => Err(qicut_error(
            "UNSUPPORTED_SPEECH_PROVIDER",
            format!("speech provider {other:?} is not supported by this adapter"),
        )),
        None if matches!(
            model,
            Some("canopylabs/orpheus-v1-english" | "canopylabs/orpheus-arabic-saudi")
        ) =>
        {
            Ok(QiCutCanvasSpeechProvider::Groq)
        }
        None if matches!(model, Some("azure-neural-tts")) => Ok(QiCutCanvasSpeechProvider::Azure),
        None if matches!(model, Some("eleven_v4" | "eleven_v4_turbo")) => {
            Ok(QiCutCanvasSpeechProvider::ElevenLabs)
        }
        None if matches!(model, Some("inworld-tts-2" | "inworld-tts-2-flash")) => {
            Ok(QiCutCanvasSpeechProvider::Inworld)
        }
        None => Ok(QiCutCanvasSpeechProvider::OpenAiCompatible),
    }
}

pub(super) fn qicut_speech_provider_headers(
    provider: QiCutCanvasSpeechProvider,
) -> Vec<(String, String)> {
    match provider {
        QiCutCanvasSpeechProvider::OpenAiCompatible | QiCutCanvasSpeechProvider::Azure => {
            Vec::new()
        }
        QiCutCanvasSpeechProvider::ElevenLabs => {
            vec![("xi-api-key".to_owned(), "{key}".to_owned())]
        }
        QiCutCanvasSpeechProvider::Inworld => {
            vec![("authorization".to_owned(), "Basic {key}".to_owned())]
        }
        QiCutCanvasSpeechProvider::Groq => {
            vec![("authorization".to_owned(), "Bearer {key}".to_owned())]
        }
    }
}

pub(super) struct QiCutCanvasSpeechPlan {
    pub(super) service_id: String,
    pub(super) provider: QiCutCanvasSpeechProvider,
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) path: String,
    pub(super) body: Value,
    pub(super) response_base64_json_pointer: Option<String>,
    pub(super) expected_generation: QiCutAssetGeneration,
}

pub(super) struct QiCutCanvasSpeechPlanOverrides {
    pub(super) provider: Option<String>,
    pub(super) service_id: Option<String>,
    pub(super) model: Option<String>,
    pub(super) voice: Option<String>,
    pub(super) path: Option<String>,
}

pub(super) struct QiCutCanvasSpeechGenerationError {
    pub(super) code: &'static str,
    pub(super) message: String,
}

pub(super) struct QiCutSpeechProviderRequest {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    pub(super) instructions: Option<String>,
    pub(super) format: String,
    pub(super) path: String,
    pub(super) body: Value,
    pub(super) response_base64_json_pointer: Option<String>,
}

pub(super) struct QiCutSpeechProviderRequestInput {
    pub(super) provider: QiCutCanvasSpeechProvider,
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    pub(super) instructions: Option<String>,
    pub(super) path_override: Option<String>,
    pub(super) format: String,
    pub(super) speed: Option<f64>,
}

pub(super) fn qicut_prepare_speech_provider_request(
    input: QiCutSpeechProviderRequestInput,
) -> Result<QiCutSpeechProviderRequest, QiCutCanvasSpeechGenerationError> {
    let QiCutSpeechProviderRequestInput {
        provider,
        model,
        voice,
        text,
        instructions,
        path_override,
        format,
        speed,
    } = input;
    let model = model.trim().to_owned();
    if model.is_empty() || model.chars().count() > 256 || model.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            "model must contain 1-256 printable characters",
        ));
    }
    let model_supported = match provider {
        QiCutCanvasSpeechProvider::OpenAiCompatible => true,
        QiCutCanvasSpeechProvider::Azure => model == "azure-neural-tts",
        QiCutCanvasSpeechProvider::ElevenLabs => {
            matches!(model.as_str(), "eleven_v4" | "eleven_v4_turbo")
        }
        QiCutCanvasSpeechProvider::Inworld => {
            matches!(model.as_str(), "inworld-tts-2" | "inworld-tts-2-flash")
        }
        QiCutCanvasSpeechProvider::Groq => matches!(
            model.as_str(),
            "canopylabs/orpheus-v1-english" | "canopylabs/orpheus-arabic-saudi"
        ),
    };
    if !model_supported {
        return Err(qicut_error(
            "UNSUPPORTED_AUDIO_MODEL",
            format!(
                "speech model {model:?} is not supported by {}",
                provider.id()
            ),
        ));
    }

    let voice = voice.trim().to_owned();
    if voice.is_empty()
        || voice.chars().count() > 256
        || voice.chars().any(char::is_control)
        || (provider == QiCutCanvasSpeechProvider::ElevenLabs
            && (!voice.is_ascii()
                || voice.chars().any(|character| {
                    !(character.is_ascii_alphanumeric() || "_-".contains(character))
                })))
    {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            "voice must contain 1-256 printable characters; ElevenLabs voice IDs may contain only ASCII letters, digits, underscores, and hyphens",
        ));
    }

    let maximum_text_characters = match provider {
        QiCutCanvasSpeechProvider::Inworld => 2000,
        QiCutCanvasSpeechProvider::Groq => 200,
        QiCutCanvasSpeechProvider::OpenAiCompatible
        | QiCutCanvasSpeechProvider::ElevenLabs
        | QiCutCanvasSpeechProvider::Azure => 4096,
    };
    if text.trim().is_empty()
        || text.chars().count() > maximum_text_characters
        || text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            format!(
                "speech text must contain 1-{maximum_text_characters} printable characters for {}",
                provider.id()
            ),
        ));
    }

    let instructions = instructions.filter(|instructions| !instructions.trim().is_empty());
    if instructions.as_ref().is_some_and(|instructions| {
        instructions.chars().count() > 4096
            || instructions
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    }) {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            "instructions are limited to 4096 printable characters",
        ));
    }
    if provider != QiCutCanvasSpeechProvider::OpenAiCompatible && instructions.is_some() {
        return Err(qicut_error(
            "UNSUPPORTED_SPEECH_OPTION",
            format!(
                "{} speech does not support delivery instructions",
                provider.id()
            ),
        ));
    }

    let format = format.trim().to_ascii_lowercase();
    if provider == QiCutCanvasSpeechProvider::OpenAiCompatible {
        if !matches!(format.as_str(), "mp3" | "opus" | "aac" | "flac" | "wav") {
            return Err(qicut_error(
                "INVALID_SYNTHESIS_REQUEST",
                "format must be one of mp3, opus, aac, flac, or wav",
            ));
        }
        if speed.is_some_and(|speed| !speed.is_finite() || !(0.25..=4.0).contains(&speed)) {
            return Err(qicut_error(
                "INVALID_SYNTHESIS_REQUEST",
                "speed must be finite and between 0.25 and 4.0",
            ));
        }
    } else if provider == QiCutCanvasSpeechProvider::Azure {
        if format != "wav" || speed.is_some() {
            return Err(qicut_error(
                "UNSUPPORTED_SPEECH_OPTION",
                "Azure Speech supports WAV output without a speed override",
            ));
        }
    } else if provider == QiCutCanvasSpeechProvider::Groq {
        if format != "wav" || speed.is_some() {
            return Err(qicut_error(
                "UNSUPPORTED_SPEECH_OPTION",
                "Groq Orpheus supports WAV output without a speed override",
            ));
        }
    } else if format != "mp3" || speed.is_some() {
        return Err(qicut_error(
            "UNSUPPORTED_SPEECH_OPTION",
            format!(
                "{} speech supports MP3 output without a speed override",
                provider.id()
            ),
        ));
    }

    if provider == QiCutCanvasSpeechProvider::Azure {
        super::qicut_azure_speech::qicut_prepare_azure_speech_request(
            Some(&model),
            &voice,
            &text,
            Some(&format),
            speed,
            instructions.as_deref(),
            path_override.as_deref(),
        )
        .map_err(|message| qicut_error("INVALID_SYNTHESIS_REQUEST", message))?;
    }
    if provider == QiCutCanvasSpeechProvider::Groq {
        super::qicut_groq_speech::qicut_prepare_groq_speech_request(
            &model,
            &voice,
            &text,
            Some(&format),
            speed,
            instructions.as_deref(),
            path_override.as_deref(),
        )
        .map_err(|message| qicut_error("INVALID_SYNTHESIS_REQUEST", message))?;
    }

    let path = match provider {
        QiCutCanvasSpeechProvider::OpenAiCompatible => path_override
            .filter(|path| !path.trim().is_empty())
            .unwrap_or_else(|| "/v1/audio/speech".to_owned()),
        QiCutCanvasSpeechProvider::Azure => "/cognitiveservices/v1".to_owned(),
        QiCutCanvasSpeechProvider::Groq => "/openai/v1/audio/speech".to_owned(),
        QiCutCanvasSpeechProvider::ElevenLabs => {
            if path_override.is_some() {
                return Err(qicut_error(
                    "UNSUPPORTED_SPEECH_OPTION",
                    "ElevenLabs speech uses its fixed text-to-speech endpoint; path overrides are not supported",
                ));
            }
            format!("/v1/text-to-speech/{voice}/with-timestamps?output_format=mp3_44100_128")
        }
        QiCutCanvasSpeechProvider::Inworld => {
            if path_override.is_some() {
                return Err(qicut_error(
                    "UNSUPPORTED_SPEECH_OPTION",
                    "Inworld speech uses its fixed voice endpoint; path overrides are not supported",
                ));
            }
            "/tts/v1/voice".to_owned()
        }
    };

    let body = match provider {
        QiCutCanvasSpeechProvider::OpenAiCompatible => {
            let mut body = json!({
                "model": model,
                "input": text,
                "voice": voice,
                "response_format": format,
            });
            if let Some(speed) = speed {
                body["speed"] = json!(speed);
            }
            if let Some(instructions) = &instructions {
                body["instructions"] = json!(instructions);
            }
            body
        }
        QiCutCanvasSpeechProvider::ElevenLabs => json!({
            "text": text,
            "model_id": model,
        }),
        QiCutCanvasSpeechProvider::Inworld => json!({
            "text": text,
            "voiceId": voice,
            "modelId": model,
            "audioConfig": { "audioEncoding": "MP3", "bitRate": 128000 },
            "timestampType": "WORD"
        }),
        QiCutCanvasSpeechProvider::Azure => json!({}),
        QiCutCanvasSpeechProvider::Groq => json!({
            "model": model,
            "input": text,
            "voice": voice,
            "response_format": "wav"
        }),
    };
    let response_base64_json_pointer = match provider {
        QiCutCanvasSpeechProvider::OpenAiCompatible => None,
        QiCutCanvasSpeechProvider::ElevenLabs => Some("/audio_base64".to_owned()),
        QiCutCanvasSpeechProvider::Inworld => Some("/audioContent".to_owned()),
        QiCutCanvasSpeechProvider::Azure | QiCutCanvasSpeechProvider::Groq => None,
    };

    Ok(QiCutSpeechProviderRequest {
        model,
        voice,
        text,
        instructions,
        format,
        path,
        body,
        response_base64_json_pointer,
    })
}

pub(super) fn qicut_prepare_canvas_speech_plan(
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    overrides: QiCutCanvasSpeechPlanOverrides,
) -> Result<QiCutCanvasSpeechPlan, QiCutCanvasSpeechGenerationError> {
    if task.media_kind != QiCutCanvasMediaKind::Speech {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION",
            "canvas.generate_speech executes speech generation briefs only",
        ));
    }
    let options = task.options.clone().unwrap_or_default();
    if options.aspect_ratio.is_some()
        || options.duration_us.is_some()
        || options.frames
        || options.quality.is_some()
        || options.size.is_some()
        || options.mode.is_some()
        || options.transparent
        || options.format.is_some()
        || options.frame_count.is_some()
        || options.frame_duration_ms.is_some()
        || options.mask_asset_id.is_some()
        || options.effect.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "Canvas speech does not support visual, duration, frame, format, effect, or camera options",
        ));
    }
    if options.count.is_some_and(|count| count != 1) {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "one speech generation call creates one provider output; create separate nodes for additional takes",
        ));
    }

    let model_override = overrides.model;
    let requested_model = model_override
        .clone()
        .or_else(|| task.model_id.clone())
        .map(|model| model.trim().to_owned());
    let provider =
        qicut_select_speech_provider(overrides.provider.as_deref(), requested_model.as_deref())?;

    let service_id = overrides
        .service_id
        .or_else(|| task.provider_id.clone())
        .unwrap_or_default();
    let service_id = service_id.trim().to_owned();
    if service_id.is_empty() || service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            "service_id is required or must contain 1-64 printable characters",
        ));
    }
    let model = if provider == QiCutCanvasSpeechProvider::Azure {
        if model_override
            .as_deref()
            .is_some_and(|model| !matches!(model.trim(), "azure" | "azure-neural-tts"))
        {
            return Err(qicut_error(
                "UNSUPPORTED_AUDIO_MODEL",
                "Azure Speech selects a voice directly; omit the model ID",
            ));
        }
        "azure-neural-tts".to_owned()
    } else {
        requested_model.unwrap_or_else(|| match provider {
            QiCutCanvasSpeechProvider::OpenAiCompatible => String::new(),
            QiCutCanvasSpeechProvider::Azure => "azure-neural-tts".to_owned(),
            QiCutCanvasSpeechProvider::ElevenLabs => "eleven_v4".to_owned(),
            QiCutCanvasSpeechProvider::Inworld => "inworld-tts-2".to_owned(),
            QiCutCanvasSpeechProvider::Groq => "canopylabs/orpheus-v1-english".to_owned(),
        })
    };
    let model = model.trim().to_owned();
    if model.is_empty() || model.chars().count() > 256 || model.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            "model is required or must contain 1-256 printable characters",
        ));
    }
    let voice = overrides
        .voice
        .or(options.voice)
        .unwrap_or_else(|| match provider {
            QiCutCanvasSpeechProvider::OpenAiCompatible => "alloy".to_owned(),
            QiCutCanvasSpeechProvider::ElevenLabs => String::new(),
            QiCutCanvasSpeechProvider::Inworld => String::new(),
            QiCutCanvasSpeechProvider::Azure => String::new(),
            QiCutCanvasSpeechProvider::Groq => {
                if model == "canopylabs/orpheus-arabic-saudi" {
                    "aisha".to_owned()
                } else {
                    "autumn".to_owned()
                }
            }
        });
    let voice = voice.trim().to_owned();
    if voice.is_empty()
        || voice.chars().count() > 256
        || voice.chars().any(char::is_control)
        || (provider == QiCutCanvasSpeechProvider::ElevenLabs
            && (!voice.is_ascii()
                || voice.chars().any(|character| {
                    !(character.is_ascii_alphanumeric() || "_-".contains(character))
                })))
    {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            "voice must contain 1-256 printable characters; ElevenLabs voice IDs may contain only ASCII letters, digits, underscores, and hyphens",
        ));
    }

    let text = task.prompt.clone();
    let maximum_text_characters = match provider {
        QiCutCanvasSpeechProvider::Inworld => 2000,
        QiCutCanvasSpeechProvider::Groq => 200,
        QiCutCanvasSpeechProvider::OpenAiCompatible
        | QiCutCanvasSpeechProvider::ElevenLabs
        | QiCutCanvasSpeechProvider::Azure => 4096,
    };
    if text.trim().is_empty()
        || text.chars().count() > maximum_text_characters
        || text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            format!(
                "speech text must contain 1-{maximum_text_characters} printable characters for {}",
                provider.id()
            ),
        ));
    }

    let mut incoming_edges = board
        .edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| edge.to == node_id)
        .collect::<Vec<_>>();
    incoming_edges.sort_by_key(|(index, edge)| (edge.order.unwrap_or(usize::MAX), *index));
    let mut note_context = Vec::new();
    for (_, edge) in incoming_edges {
        let source = board
            .nodes
            .iter()
            .find(|candidate| candidate.id == edge.from)
            .ok_or_else(|| {
                qicut_error(
                    "INVALID_CANVAS_GRAPH",
                    "an incoming speech-generation edge has no source node",
                )
            })?;
        match &source.kind {
            QiCutCanvasNodeKind::Note { text, title, .. } => {
                note_context.push(match title {
                    Some(title) => format!("{title}: {text}"),
                    None => text.clone(),
                });
            }
            QiCutCanvasNodeKind::Asset { .. }
            | QiCutCanvasNodeKind::Generation { .. }
            | QiCutCanvasNodeKind::Group { .. }
            | QiCutCanvasNodeKind::Cut => {
                return Err(qicut_error(
                    "INVALID_CANVAS_INPUT",
                    "Canvas speech accepts note inputs only; audio cloning and media-conditioned speech are not supported by the configured endpoint",
                ));
            }
        }
    }

    let mut instruction_parts = Vec::new();
    if let Some(style) = options
        .style
        .as_deref()
        .filter(|style| !style.trim().is_empty())
    {
        instruction_parts.push(style.trim().to_owned());
    }
    if let Some(markup) = options
        .markup
        .as_deref()
        .filter(|markup| !markup.trim().is_empty())
    {
        instruction_parts.push(format!("Additional delivery direction:\n{}", markup.trim()));
    }
    if !note_context.is_empty() {
        instruction_parts.push(format!("Canvas notes:\n{}", note_context.join("\n")));
    }
    let instructions = (!instruction_parts.is_empty()).then(|| instruction_parts.join("\n\n"));
    if instructions.as_ref().is_some_and(|instructions| {
        instructions.chars().count() > 4096
            || instructions
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    }) {
        return Err(qicut_error(
            "INVALID_SYNTHESIS_REQUEST",
            "combined Canvas speech style and note context must contain at most 4096 printable characters",
        ));
    }

    if provider != QiCutCanvasSpeechProvider::OpenAiCompatible && instructions.is_some() {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            format!(
                "{} Canvas speech does not support delivery instructions; remove connected notes, style, and markup or use an OpenAI-compatible provider",
                provider.id()
            ),
        ));
    }

    let request = qicut_prepare_speech_provider_request(QiCutSpeechProviderRequestInput {
        provider,
        model,
        voice,
        text,
        instructions,
        path_override: overrides.path,
        format: if matches!(
            provider,
            QiCutCanvasSpeechProvider::Groq | QiCutCanvasSpeechProvider::Azure
        ) {
            "wav".to_owned()
        } else {
            "mp3".to_owned()
        },
        speed: None,
    })?;
    let mut parameters = BTreeMap::from([
        ("provider_adapter".to_owned(), provider.id().to_owned()),
        ("voice".to_owned(), request.voice.clone()),
        (
            "response_format".to_owned(),
            match provider {
                QiCutCanvasSpeechProvider::ElevenLabs => "mp3_44100_128",
                QiCutCanvasSpeechProvider::Azure | QiCutCanvasSpeechProvider::Groq => "wav",
                QiCutCanvasSpeechProvider::Inworld
                | QiCutCanvasSpeechProvider::OpenAiCompatible => request.format.as_str(),
            }
            .to_owned(),
        ),
    ]);
    if let Some(instructions) = &request.instructions {
        parameters.insert("instructions".to_owned(), instructions.clone());
    }
    let expected_generation = QiCutAssetGeneration {
        provider: service_id.clone(),
        model: Some(request.model.clone()),
        prompt: Some(request.text.clone()),
        parameters,
    };
    Ok(QiCutCanvasSpeechPlan {
        service_id,
        provider,
        model: request.model,
        voice: request.voice,
        path: request.path,
        body: request.body,
        response_base64_json_pointer: request.response_base64_json_pointer,
        expected_generation,
    })
}

pub(super) fn qicut_canvas_speech_asset_matches(
    asset: &QiCutAsset,
    plan: &QiCutCanvasSpeechPlan,
) -> bool {
    asset.kind == QiCutAssetKind::Audio
        && asset
            .provenance
            .as_ref()
            .and_then(|provenance| provenance.generation.as_ref())
            == Some(&plan.expected_generation)
}

pub(super) fn qicut_canvas_speech_plan_matches(
    current_board: &QiCutCanvasBoard,
    node_id: &str,
    current_task: &QiCutCanvasGeneration,
    original_plan: &QiCutCanvasSpeechPlan,
) -> Result<bool, QiCutCanvasSpeechGenerationError> {
    let current_plan = qicut_prepare_canvas_speech_plan(
        current_board,
        node_id,
        current_task,
        QiCutCanvasSpeechPlanOverrides {
            provider: Some(original_plan.provider.id().to_owned()),
            service_id: Some(original_plan.service_id.clone()),
            model: Some(original_plan.model.clone()),
            voice: Some(original_plan.voice.clone()),
            path: match original_plan.provider {
                QiCutCanvasSpeechProvider::OpenAiCompatible => Some(original_plan.path.clone()),
                QiCutCanvasSpeechProvider::Azure
                | QiCutCanvasSpeechProvider::ElevenLabs
                | QiCutCanvasSpeechProvider::Inworld
                | QiCutCanvasSpeechProvider::Groq => None,
            },
        },
    )?;
    Ok(current_plan.expected_generation == original_plan.expected_generation)
}

fn qicut_error(code: &'static str, message: impl Into<String>) -> QiCutCanvasSpeechGenerationError {
    QiCutCanvasSpeechGenerationError {
        code,
        message: message.into(),
    }
}
