//! Preparation, request mapping, and provenance checks for Canvas music and sound-effect generation.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{Mutex, OnceLock},
};

use qicut_project::{
    QiCutAsset, QiCutAssetGeneration, QiCutAssetKind, QiCutCanvasBoard, QiCutCanvasGeneration,
    QiCutCanvasGenerationOptions, QiCutCanvasMediaKind, QiCutCanvasNodeKind,
};
use serde_json::{Value, json};

pub(super) const QICUT_ELEVENLABS_ORIGIN: &str = "https://api.elevenlabs.io";
pub(super) const QICUT_DOUBAO_ORIGIN: &str = "https://openspeech.bytedance.com";
pub(super) const QICUT_FAL_QUEUE_ORIGIN: &str = "https://queue.fal.run";

#[derive(Clone, Hash, PartialEq, Eq)]
struct QiCutCanvasAudioOperationKey {
    project_id: String,
    board_id: String,
    node_id: String,
    operation_id: String,
}

static QICUT_CANVAS_AUDIO_OPERATIONS: OnceLock<Mutex<HashSet<QiCutCanvasAudioOperationKey>>> =
    OnceLock::new();

pub(super) struct QiCutCanvasAudioOperationClaim(QiCutCanvasAudioOperationKey);

impl Drop for QiCutCanvasAudioOperationClaim {
    fn drop(&mut self) {
        if let Some(claims) = QICUT_CANVAS_AUDIO_OPERATIONS.get() {
            claims
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&self.0);
        }
    }
}

pub(super) fn qicut_claim_canvas_audio_operation(
    project_id: &str,
    board_id: &str,
    node_id: &str,
    operation_id: &str,
) -> Result<QiCutCanvasAudioOperationClaim, ()> {
    let key = qicut_operation_key(project_id, board_id, node_id, operation_id);
    let claims = QICUT_CANVAS_AUDIO_OPERATIONS.get_or_init(|| Mutex::new(HashSet::new()));
    let mut claims = claims
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !claims.insert(key.clone()) {
        return Err(());
    }
    Ok(QiCutCanvasAudioOperationClaim(key))
}

fn qicut_operation_key(
    project_id: &str,
    board_id: &str,
    node_id: &str,
    operation_id: &str,
) -> QiCutCanvasAudioOperationKey {
    QiCutCanvasAudioOperationKey {
        project_id: project_id.to_owned(),
        board_id: board_id.to_owned(),
        node_id: node_id.to_owned(),
        operation_id: operation_id.to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutCanvasAudioProvider {
    ElevenLabs,
    Doubao,
    Fal,
}

impl QiCutCanvasAudioProvider {
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::ElevenLabs => "elevenlabs",
            Self::Doubao => "doubao",
            Self::Fal => "fal",
        }
    }

    pub(super) fn origin(self) -> &'static str {
        match self {
            Self::ElevenLabs => QICUT_ELEVENLABS_ORIGIN,
            Self::Doubao => QICUT_DOUBAO_ORIGIN,
            Self::Fal => QICUT_FAL_QUEUE_ORIGIN,
        }
    }
}

pub(super) struct QiCutCanvasAudioPlan {
    pub(super) service_id: String,
    pub(super) provider: QiCutCanvasAudioProvider,
    pub(super) model: String,
    pub(super) path: String,
    pub(super) body: Value,
    pub(super) request_id: Option<String>,
    pub(super) response_base64_json_pointer: Option<String>,
    pub(super) requested_duration_us: Option<u64>,
    pub(super) expected_generation: QiCutAssetGeneration,
}

pub(super) struct QiCutCanvasAudioPlanOverrides {
    pub(super) provider: Option<String>,
    pub(super) service_id: Option<String>,
    pub(super) model: Option<String>,
    pub(super) duration_seconds: Option<f64>,
    pub(super) request_id: Option<String>,
}

pub(super) struct QiCutCanvasAudioGenerationError {
    pub(super) code: &'static str,
    pub(super) message: String,
}

pub(super) fn qicut_prepare_canvas_audio_plan(
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    overrides: QiCutCanvasAudioPlanOverrides,
) -> Result<QiCutCanvasAudioPlan, QiCutCanvasAudioGenerationError> {
    let kind_name = match task.media_kind {
        QiCutCanvasMediaKind::Music => "music",
        QiCutCanvasMediaKind::SoundEffect => "sound_effect",
        _ => {
            return Err(qicut_error(
                "UNSUPPORTED_CANVAS_GENERATION",
                "canvas.generate_audio executes Canvas music and sound_effect briefs only",
            ));
        }
    };

    let requested_model = overrides
        .model
        .or_else(|| task.model_id.clone())
        .map(|model| model.trim().to_owned());
    let provider = match overrides
        .provider
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("elevenlabs") => QiCutCanvasAudioProvider::ElevenLabs,
        Some("doubao") => QiCutCanvasAudioProvider::Doubao,
        Some("fal") => QiCutCanvasAudioProvider::Fal,
        Some(other) => {
            return Err(qicut_error(
                "UNSUPPORTED_AUDIO_PROVIDER",
                format!("Canvas audio provider {other:?} is not supported by this adapter"),
            ));
        }
        None if requested_model.as_deref() == Some("seed-audio-1.0") => {
            QiCutCanvasAudioProvider::Doubao
        }
        None if requested_model
            .as_deref()
            .is_some_and(|model| model.starts_with("fal-ai/")) =>
        {
            QiCutCanvasAudioProvider::Fal
        }
        None => QiCutCanvasAudioProvider::ElevenLabs,
    };
    let default_model = match (provider, task.media_kind) {
        (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::Music) => "music_v2_5",
        (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::SoundEffect) => {
            "eleven_text_to_sound_v3"
        }
        (QiCutCanvasAudioProvider::Doubao, _) => "seed-audio-1.0",
        (QiCutCanvasAudioProvider::Fal, QiCutCanvasMediaKind::Music) => {
            "fal-ai/stable-audio-25/text-to-audio"
        }
        (QiCutCanvasAudioProvider::Fal, QiCutCanvasMediaKind::SoundEffect) => {
            "fal-ai/stable-audio-25/text-to-audio"
        }
        (_, _) => unreachable!("the media kind was checked above"),
    };
    let options = task.options.clone().unwrap_or_default();
    if options.aspect_ratio.is_some()
        || options.frames
        || options.quality.is_some()
        || options.size.is_some()
        || options.mode.is_some()
        || options.transparent
        || options.format.is_some()
        || options.frame_count.is_some()
        || options.frame_duration_ms.is_some()
        || options.mask_asset_id.is_some()
        || options.voice.is_some()
        || options.effect.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "Canvas music and sound effects do not support visual, frame, voice, effect, or camera options",
        ));
    }
    if options.count.is_some_and(|count| count != 1) {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "one audio generation call creates one provider output; create separate nodes for additional takes",
        ));
    }

    let service_id = overrides
        .service_id
        .or_else(|| task.provider_id.clone())
        .unwrap_or_default();
    let service_id = service_id.trim().to_owned();
    if service_id.is_empty() || service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_AUDIO_GENERATION_REQUEST",
            "service_id is required or must contain 1-64 printable characters",
        ));
    }
    let model = requested_model.unwrap_or_else(|| default_model.to_owned());
    let model = model.trim().to_owned();
    let path = match (provider, task.media_kind) {
        (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::Music) => {
            "/v1/music?output_format=mp3_44100_128".to_owned()
        }
        (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::SoundEffect) => {
            "/v1/sound-generation?output_format=mp3_44100_128".to_owned()
        }
        (QiCutCanvasAudioProvider::Doubao, _) => "/api/v3/tts/create".to_owned(),
        (QiCutCanvasAudioProvider::Fal, _) => format!("/{model}"),
        (_, _) => unreachable!("the media kind was checked above"),
    };
    let supported_model = match (provider, task.media_kind) {
        (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::Music) => {
            matches!(model.as_str(), "music_v2_5" | "music_v2")
        }
        (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::SoundEffect) => {
            model == "eleven_text_to_sound_v3"
        }
        (QiCutCanvasAudioProvider::Doubao, _) => model == "seed-audio-1.0",
        (QiCutCanvasAudioProvider::Fal, QiCutCanvasMediaKind::Music) => matches!(
            model.as_str(),
            "fal-ai/stable-audio-25/text-to-audio" | "fal-ai/lyria2"
        ),
        (QiCutCanvasAudioProvider::Fal, QiCutCanvasMediaKind::SoundEffect) => {
            model == "fal-ai/stable-audio-25/text-to-audio"
        }
        (_, _) => false,
    };
    if !supported_model {
        return Err(qicut_error(
            "UNSUPPORTED_AUDIO_MODEL",
            format!(
                "model {model:?} is not supported for {kind_name} by the {} adapter",
                provider.id()
            ),
        ));
    }

    let base_prompt = task.prompt.trim();
    if base_prompt.is_empty()
        || base_prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(qicut_error(
            "INVALID_AUDIO_GENERATION_REQUEST",
            "audio prompt must contain printable text",
        ));
    }
    let mut context = Vec::new();
    if let Some(style) = options
        .style
        .as_deref()
        .filter(|style| !style.trim().is_empty())
    {
        context.push(format!("Style: {}", style.trim()));
    }
    if let Some(markup) = options
        .markup
        .as_deref()
        .filter(|markup| !markup.trim().is_empty())
    {
        context.push(format!("Additional direction:\n{}", markup.trim()));
    }
    let mut incoming_edges = board
        .edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| edge.to == node_id)
        .collect::<Vec<_>>();
    incoming_edges.sort_by_key(|(index, edge)| (edge.order.unwrap_or(usize::MAX), *index));
    for (_, edge) in incoming_edges {
        let source = board
            .nodes
            .iter()
            .find(|candidate| candidate.id == edge.from)
            .ok_or_else(|| {
                qicut_error(
                    "INVALID_CANVAS_GRAPH",
                    "an incoming audio-generation edge has no source node",
                )
            })?;
        match &source.kind {
            QiCutCanvasNodeKind::Note { text, title, .. } => {
                if text.chars().any(|character| {
                    character.is_control() && !matches!(character, '\n' | '\r' | '\t')
                }) {
                    return Err(qicut_error(
                        "INVALID_CANVAS_INPUT",
                        "connected note text contains unsupported control characters",
                    ));
                }
                context.push(match title {
                    Some(title) => format!("Canvas note — {title}: {text}"),
                    None => format!("Canvas note: {text}"),
                });
            }
            QiCutCanvasNodeKind::Asset { .. }
            | QiCutCanvasNodeKind::Generation { .. }
            | QiCutCanvasNodeKind::Group { .. }
            | QiCutCanvasNodeKind::Cut => {
                return Err(qicut_error(
                    "INVALID_CANVAS_INPUT",
                    "Canvas music and sound-effect generation accept note inputs only; reference-audio conditioning is not supported",
                ));
            }
        }
    }

    let mut prompt = if context.is_empty() {
        base_prompt.to_owned()
    } else {
        format!("{base_prompt}\n\n{}", context.join("\n\n"))
    };

    let mut requested_duration_us = options.duration_us;
    if let Some(duration_seconds) = overrides.duration_seconds {
        if !duration_seconds.is_finite() || duration_seconds <= 0.0 || duration_seconds > 600.0 {
            return Err(qicut_error(
                "INVALID_AUDIO_GENERATION_REQUEST",
                "duration_seconds must be finite and greater than 0 and at most 600",
            ));
        }
        requested_duration_us = Some((duration_seconds * 1_000_000.0).round() as u64);
    }
    if provider == QiCutCanvasAudioProvider::Fal && requested_duration_us.is_none() {
        requested_duration_us = Some(if model == "fal-ai/lyria2" {
            30_000_000
        } else if task.media_kind == QiCutCanvasMediaKind::Music {
            60_000_000
        } else {
            5_000_000
        });
    }
    if provider == QiCutCanvasAudioProvider::Fal
        && let Some(duration_us) = requested_duration_us
    {
        if model == "fal-ai/lyria2" {
            requested_duration_us = Some(30_000_000);
        } else {
            let seconds = (duration_us.saturating_add(500_000) / 1_000_000).clamp(1, 190);
            requested_duration_us = Some(seconds * 1_000_000);
        }
    }
    if let Some(duration_us) = requested_duration_us {
        let (minimum, maximum, minimum_seconds) = match (provider, task.media_kind) {
            (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::Music) => {
                (3_000_000, 600_000_000, "3")
            }
            (QiCutCanvasAudioProvider::ElevenLabs, QiCutCanvasMediaKind::SoundEffect) => {
                (500_000, 30_000_000, "0.5")
            }
            (QiCutCanvasAudioProvider::Doubao, _) => (1_000_000, 120_000_000, "1"),
            (QiCutCanvasAudioProvider::Fal, _) => (1_000_000, 190_000_000, "1"),
            _ => unreachable!("the media kind was checked above"),
        };
        if !(minimum..=maximum).contains(&duration_us) {
            return Err(qicut_error(
                "INVALID_AUDIO_GENERATION_REQUEST",
                format!(
                    "{kind_name} duration must be between {minimum_seconds} and {} seconds",
                    maximum / 1_000_000
                ),
            ));
        }
        if provider == QiCutCanvasAudioProvider::Doubao {
            let seconds = ((duration_us + 500_000) / 1_000_000).clamp(1, 120);
            requested_duration_us = Some(seconds * 1_000_000);
        }
    }

    if provider == QiCutCanvasAudioProvider::Doubao
        && let Some(duration_us) = requested_duration_us
    {
        let seconds = duration_us / 1_000_000;
        let length_instruction = if prompt
            .chars()
            .any(|character| ('\u{3400}'..='\u{9fff}').contains(&character))
        {
            format!("\n\n总时长 {seconds} 秒。")
        } else {
            format!("\n\nTotal length: {seconds} seconds.")
        };
        prompt.push_str(&length_instruction);
    }
    let maximum_prompt_characters = if provider == QiCutCanvasAudioProvider::Doubao {
        3000
    } else {
        4096
    };
    if prompt.chars().count() > maximum_prompt_characters
        || prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(qicut_error(
            "INVALID_AUDIO_GENERATION_REQUEST",
            format!(
                "prompt and connected note context must contain at most {maximum_prompt_characters} printable characters for {}",
                provider.id()
            ),
        ));
    }

    let body = match provider {
        QiCutCanvasAudioProvider::ElevenLabs => {
            let mut body = if task.media_kind == QiCutCanvasMediaKind::Music {
                json!({ "model_id": model, "prompt": prompt })
            } else {
                json!({ "model_id": model, "text": prompt })
            };
            if let Some(duration_us) = requested_duration_us {
                if task.media_kind == QiCutCanvasMediaKind::Music {
                    let duration_ms = (duration_us + 500) / 1_000;
                    body["music_length_ms"] = json!(duration_ms);
                    requested_duration_us = Some(duration_ms * 1_000);
                } else {
                    body["duration_seconds"] = json!(duration_us as f64 / 1_000_000.0);
                }
            }
            body
        }
        QiCutCanvasAudioProvider::Doubao => json!({
            "model": model,
            "text_prompt": prompt,
            "audio_config": { "format": "mp3", "sample_rate": 44100 }
        }),
        QiCutCanvasAudioProvider::Fal if model == "fal-ai/lyria2" => json!({ "prompt": prompt }),
        QiCutCanvasAudioProvider::Fal => json!({
            "prompt": prompt,
            "seconds_total": requested_duration_us.unwrap_or(60_000_000) / 1_000_000
        }),
    };
    let mut parameters = BTreeMap::from([
        ("media_kind".to_owned(), kind_name.to_owned()),
        ("provider".to_owned(), provider.id().to_owned()),
        (
            "response_format".to_owned(),
            match provider {
                QiCutCanvasAudioProvider::ElevenLabs => "mp3_44100_128",
                QiCutCanvasAudioProvider::Doubao => "mp3_44100",
                QiCutCanvasAudioProvider::Fal => "provider_default",
            }
            .to_owned(),
        ),
    ]);
    if let Some(duration_us) = requested_duration_us {
        parameters.insert(
            "duration_seconds".to_owned(),
            (duration_us as f64 / 1_000_000.0).to_string(),
        );
    }
    if provider == QiCutCanvasAudioProvider::ElevenLabs
        && task.media_kind == QiCutCanvasMediaKind::Music
        && let Some(duration_us) = requested_duration_us
    {
        parameters.insert(
            "music_length_ms".to_owned(),
            ((duration_us + 500) / 1_000).to_string(),
        );
    }
    let response_base64_json_pointer =
        (provider == QiCutCanvasAudioProvider::Doubao).then(|| "/audio".to_owned());
    let request_id = if provider == QiCutCanvasAudioProvider::Doubao {
        let request_id = overrides.request_id.ok_or_else(|| {
            qicut_error(
                "INVALID_AUDIO_GENERATION_REQUEST",
                "Doubao audio generation requires an operation-derived request ID",
            )
        })?;
        parameters.insert("request_id".to_owned(), request_id.clone());
        Some(request_id)
    } else {
        None
    };
    let expected_generation = QiCutAssetGeneration {
        provider: service_id.clone(),
        model: Some(model.clone()),
        prompt: Some(prompt),
        parameters,
    };

    Ok(QiCutCanvasAudioPlan {
        service_id,
        provider,
        model,
        path,
        body,
        request_id,
        response_base64_json_pointer,
        requested_duration_us,
        expected_generation,
    })
}

/// Prepare the same provider request used by Canvas without requiring a persisted board or node.
pub(super) fn qicut_prepare_standalone_audio_plan(
    media_kind: QiCutCanvasMediaKind,
    prompt: String,
    service_id: String,
    provider: Option<String>,
    model: Option<String>,
    duration_seconds: Option<f64>,
    request_id: String,
) -> Result<QiCutCanvasAudioPlan, QiCutCanvasAudioGenerationError> {
    let board = QiCutCanvasBoard::empty("qicut-standalone-audio", "QiCut standalone audio");
    let task = QiCutCanvasGeneration {
        media_kind,
        prompt,
        title: None,
        provider_id: Some(service_id.clone()),
        model_id: model.clone(),
        options: Some(QiCutCanvasGenerationOptions {
            count: Some(1),
            ..Default::default()
        }),
        output_asset_ids: Vec::new(),
        active_asset_id: None,
    };
    qicut_prepare_canvas_audio_plan(
        &board,
        "qicut-standalone-audio",
        &task,
        QiCutCanvasAudioPlanOverrides {
            provider,
            service_id: Some(service_id),
            model,
            duration_seconds,
            request_id: Some(request_id),
        },
    )
}

pub(super) fn qicut_canvas_audio_asset_matches(
    asset: &QiCutAsset,
    plan: &QiCutCanvasAudioPlan,
) -> bool {
    asset.kind == QiCutAssetKind::Audio
        && asset
            .provenance
            .as_ref()
            .and_then(|provenance| provenance.generation.as_ref())
            == Some(&plan.expected_generation)
}

pub(super) fn qicut_canvas_audio_plan_matches(
    current_board: &QiCutCanvasBoard,
    node_id: &str,
    current_task: &QiCutCanvasGeneration,
    original_plan: &QiCutCanvasAudioPlan,
) -> Result<bool, QiCutCanvasAudioGenerationError> {
    let duration_seconds = original_plan
        .requested_duration_us
        .map(|duration_us| duration_us as f64 / 1_000_000.0);
    let current_plan = qicut_prepare_canvas_audio_plan(
        current_board,
        node_id,
        current_task,
        QiCutCanvasAudioPlanOverrides {
            provider: Some(original_plan.provider.id().to_owned()),
            service_id: Some(original_plan.service_id.clone()),
            model: Some(original_plan.model.clone()),
            duration_seconds,
            request_id: original_plan.request_id.clone(),
        },
    )?;
    Ok(current_plan.expected_generation == original_plan.expected_generation)
}

pub(super) fn qicut_doubao_request_id(
    project_id: &str,
    board_id: &str,
    node_id: &str,
    operation_id: &str,
) -> String {
    fn hash(parts: [&str; 4], seed: u64) -> u64 {
        let mut value = 0xcbf29ce484222325_u64 ^ seed;
        for part in parts {
            for byte in part.bytes().chain([0xff]) {
                value ^= u64::from(byte);
                value = value.wrapping_mul(0x100000001b3);
            }
        }
        value
    }

    let parts = [project_id, board_id, node_id, operation_id];
    let high = hash(parts, 0x5169_4375_7441_7564);
    let low = hash(
        [operation_id, node_id, board_id, project_id],
        0x446f_7562_616f_0001,
    );
    let mut bytes = [0_u8; 16];
    bytes[..8].copy_from_slice(&high.to_be_bytes());
    bytes[8..].copy_from_slice(&low.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

fn qicut_error(code: &'static str, message: impl Into<String>) -> QiCutCanvasAudioGenerationError {
    QiCutCanvasAudioGenerationError {
        code,
        message: message.into(),
    }
}
