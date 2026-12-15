//! Preparation and idempotency helpers for MCP-driven Canvas image generation.

use std::collections::{BTreeMap, HashSet};

use qicut_project::{
    QiCutAssetGeneration, QiCutCanvasBoard, QiCutCanvasGeneration, QiCutCanvasGenerationOptions,
    QiCutCanvasMaterialKind, QiCutCanvasMediaKind, QiCutCanvasNodeKind, qicut_canvas_material,
};

pub(super) struct QiCutCanvasImagePlan {
    pub(super) provider: QiCutCanvasImageProvider,
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) prompt: String,
    pub(super) ratio: String,
    pub(super) size: String,
    pub(super) quality: String,
    pub(super) format: String,
    pub(super) transparent: bool,
    pub(super) reference_asset_ids: Vec<String>,
    pub(super) mask_asset_id: Option<String>,
    pub(super) frame_count: Option<u8>,
    pub(super) frame_duration_ms: Option<u32>,
    pub(super) provider_notes: Vec<String>,
    pub(super) expected_generation: QiCutAssetGeneration,
}

pub(super) fn qicut_canvas_material_prompt_prefix(
    options: &QiCutCanvasGenerationOptions,
    allow_style: bool,
    allow_effect: bool,
) -> Result<String, String> {
    let mut words = Vec::with_capacity(2);
    if let Some(style_id) = options.style.as_deref() {
        if !allow_style {
            return Err("style options are not supported for this Canvas media kind".to_owned());
        }
        words.push(
            qicut_canvas_material(QiCutCanvasMaterialKind::Style, style_id)
                .map(|style| style.prompt)
                .unwrap_or(style_id),
        );
    }
    if let Some(effect_id) = options.effect.as_deref() {
        if !allow_effect {
            return Err("camera-move effects are supported only for Canvas video".to_owned());
        }
        words.push(
            qicut_canvas_material(QiCutCanvasMaterialKind::Effect, effect_id)
                .map(|effect| effect.prompt)
                .unwrap_or(effect_id),
        );
    }
    Ok(words.join(", "))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutCanvasImageProvider {
    OpenAiCompatible,
    OpenAi,
    GoogleGemini,
    Fal,
    OpenRouter,
    Volcengine,
}

impl QiCutCanvasImageProvider {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::OpenAiCompatible => "openai_compatible",
            Self::OpenAi => "openai",
            Self::GoogleGemini => "google_gemini",
            Self::Fal => "fal",
            Self::OpenRouter => "openrouter",
            Self::Volcengine => "volcengine",
        }
    }
}

pub(super) struct QiCutCanvasGenerationError {
    pub(super) code: &'static str,
    pub(super) message: String,
}

pub(super) struct QiCutCanvasImagePlanRequest<'a> {
    pub(super) board: &'a QiCutCanvasBoard,
    pub(super) node_id: &'a str,
    pub(super) task: &'a QiCutCanvasGeneration,
    pub(super) provider: QiCutCanvasImageProvider,
    pub(super) service_override: Option<String>,
    pub(super) model_override: Option<String>,
    pub(super) fal_operation_id: &'a str,
}

pub(super) fn qicut_select_canvas_image_provider(
    provider_override: Option<&str>,
    model_hint: Option<&str>,
) -> Result<QiCutCanvasImageProvider, String> {
    if let Some(provider) = provider_override
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return match provider {
            "openai_compatible" => Ok(QiCutCanvasImageProvider::OpenAiCompatible),
            "openai" => Ok(QiCutCanvasImageProvider::OpenAi),
            "google_gemini" => Ok(QiCutCanvasImageProvider::GoogleGemini),
            "fal" => Ok(QiCutCanvasImageProvider::Fal),
            "openrouter" => Ok(QiCutCanvasImageProvider::OpenRouter),
            "volcengine" => Ok(QiCutCanvasImageProvider::Volcengine),
            _ => Err(
                "provider must be openai_compatible, openai, google_gemini, fal, openrouter, or volcengine"
                    .to_owned(),
            ),
        };
    }
    Ok(match model_hint.unwrap_or_default() {
        model if model.starts_with("gpt-image-") => QiCutCanvasImageProvider::OpenAi,
        model if model.starts_with("gemini-") => QiCutCanvasImageProvider::GoogleGemini,
        model if model.starts_with("fal-ai/") => QiCutCanvasImageProvider::Fal,
        model if model.starts_with("doubao-seedream-") => QiCutCanvasImageProvider::Volcengine,
        model
            if super::qicut_openrouter_image::qicut_openrouter_image_model_is_supported(model) =>
        {
            QiCutCanvasImageProvider::OpenRouter
        }
        _ => QiCutCanvasImageProvider::OpenAiCompatible,
    })
}

pub(super) fn qicut_prepare_canvas_image_plan(
    request: QiCutCanvasImagePlanRequest<'_>,
) -> Result<QiCutCanvasImagePlan, QiCutCanvasGenerationError> {
    let QiCutCanvasImagePlanRequest {
        board,
        node_id,
        task,
        provider,
        service_override,
        model_override,
        fal_operation_id,
    } = request;
    if task.media_kind != QiCutCanvasMediaKind::Image {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION",
            "canvas.generate_image currently executes image generation briefs only",
        ));
    }

    let options = task.options.clone().unwrap_or_default();
    if options.duration_us.is_some()
        || options.mode.is_some()
        || options.voice.is_some()
        || options.effect.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "duration, mode, voice, camera-move effects, and camera options are not supported by the image endpoint",
        ));
    }
    if options.count.is_some_and(|count| count > 1) {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "one image generation node call creates one provider output; create separate nodes for multiple outputs",
        ));
    }

    let service_id = service_override
        .or_else(|| task.provider_id.clone())
        .unwrap_or_default();
    let service_id = service_id.trim().to_owned();
    if service_id.is_empty() || service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "service_id is required or must contain 1-64 printable characters",
        ));
    }
    let model = model_override
        .or_else(|| task.model_id.clone())
        .unwrap_or_default();
    let mut model = model.trim().to_owned();
    if model.is_empty() || model.chars().count() > 256 || model.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "model is required or must contain 1-256 printable characters",
        ));
    }

    let ratio = options
        .aspect_ratio
        .as_deref()
        .unwrap_or("3:2")
        .trim()
        .to_owned();
    let size = options
        .size
        .as_deref()
        .unwrap_or("1k")
        .trim()
        .to_ascii_lowercase();
    if super::qicut_openfilm_image_dimensions(&ratio, &size).is_none() {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "Canvas image ratio must be 16:9, 9:16, 1:1, 4:3, 3:4, 3:2, 2:3, or 21:9; size must be 1k, 2k, or 4k",
        ));
    }
    let quality = options
        .quality
        .as_deref()
        .unwrap_or("low")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        quality.as_str(),
        "low" | "medium" | "high" | "xhigh" | "max"
    ) {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "quality must be low, medium, high, xhigh, or max",
        ));
    }
    let format = options
        .format
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| if options.frames { "gif" } else { "png" }.to_owned());
    if format == "svg" && provider != QiCutCanvasImageProvider::OpenAi {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_FORMAT",
            "SVG generation is available only through the native OpenAI GPT Image provider",
        ));
    }
    if !matches!(format.as_str(), "png" | "jpeg" | "webp" | "gif" | "svg") {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "image format must be png, jpeg, webp, gif, or svg",
        ));
    }
    let frame_count = if format == "gif" {
        Some(options.frame_count.unwrap_or(9))
    } else {
        if options.frames || options.frame_count.is_some() || options.frame_duration_ms.is_some() {
            return Err(qicut_error(
                "INVALID_IMAGE_REQUEST",
                "Canvas frame settings require GIF output",
            ));
        }
        None
    };
    let frame_duration_ms =
        (format == "gif").then(|| u32::from(options.frame_duration_ms.unwrap_or(200)));
    if provider == QiCutCanvasImageProvider::OpenRouter && format != "png" {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_FORMAT",
            "OpenRouter Canvas image generation supports PNG output only",
        ));
    }
    if provider == QiCutCanvasImageProvider::Volcengine && format != "png" {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_FORMAT",
            "Volcengine Seedream Canvas generation supports PNG output only",
        ));
    }

    let style_prefix = qicut_canvas_material_prompt_prefix(&options, true, false)
        .map_err(|message| qicut_error("UNSUPPORTED_CANVAS_GENERATION_OPTION", message))?;
    let mut prompt = String::with_capacity(task.prompt.len() + style_prefix.len() + 2);
    if !style_prefix.is_empty() {
        prompt.push_str(&style_prefix);
        prompt.push_str("\n\n");
    }
    prompt.push_str(&task.prompt);
    let mut reference_asset_ids = Vec::new();
    let mut seen_references = HashSet::new();
    let mut note_context = Vec::new();
    for edge in board.edges.iter().filter(|edge| edge.to == node_id) {
        let Some(source) = board
            .nodes
            .iter()
            .find(|candidate| candidate.id == edge.from)
        else {
            return Err(qicut_error(
                "INVALID_CANVAS_GRAPH",
                "an incoming generation edge has no source node",
            ));
        };
        match &source.kind {
            QiCutCanvasNodeKind::Asset { asset_id, .. } => {
                if seen_references.insert(asset_id.clone()) {
                    reference_asset_ids.push(asset_id.clone());
                }
            }
            QiCutCanvasNodeKind::Generation { task } => {
                if let Some(asset_id) = &task.active_asset_id
                    && seen_references.insert(asset_id.clone())
                {
                    reference_asset_ids.push(asset_id.clone());
                } else if task.active_asset_id.is_none() {
                    return Err(qicut_error(
                        "UNRESOLVED_CANVAS_INPUT",
                        format!(
                            "incoming generation node `{}` has no active output",
                            source.id
                        ),
                    ));
                }
            }
            QiCutCanvasNodeKind::Note { text, title, .. } => {
                note_context.push(match title {
                    Some(title) => format!("{title}: {text}"),
                    None => text.clone(),
                });
            }
            QiCutCanvasNodeKind::Group { .. } | QiCutCanvasNodeKind::Cut => {
                return Err(qicut_error(
                    "INVALID_CANVAS_INPUT",
                    "incoming generation edges must come from image assets, completed generation nodes, or notes",
                ));
            }
        }
    }
    if !note_context.is_empty() {
        prompt.push_str("\n\nCanvas notes:\n");
        prompt.push_str(&note_context.join("\n"));
    }
    if let Some(markup) = &options.markup {
        prompt.push_str("\n\nAdditional visual instructions:\n");
        prompt.push_str(markup);
    }
    let prompt_limit = if provider == QiCutCanvasImageProvider::OpenAiCompatible {
        4096
    } else {
        8192
    };
    if prompt.trim().is_empty()
        || prompt.chars().count() > prompt_limit
        || prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            format!(
                "combined Canvas prompt and note context must contain 1-{prompt_limit} printable characters"
            ),
        ));
    }
    let mask_asset_id = options.mask_asset_id.clone();
    if provider == QiCutCanvasImageProvider::OpenRouter
        && (mask_asset_id.is_some() || options.markup.is_some())
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "OpenRouter Canvas image generation does not support masks or markup options",
        ));
    }
    if provider == QiCutCanvasImageProvider::Volcengine && mask_asset_id.is_some() {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "Volcengine Seedream Canvas generation supports registered reference images but not image masks",
        ));
    }
    if provider == QiCutCanvasImageProvider::OpenAiCompatible
        && reference_asset_ids.len() + usize::from(mask_asset_id.is_some()) > 16
    {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "connected image references and mask together are limited to 16 assets",
        ));
    }
    if provider == QiCutCanvasImageProvider::OpenAiCompatible
        && mask_asset_id.is_some()
        && reference_asset_ids.is_empty()
    {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "a Canvas mask requires at least one incoming image reference",
        ));
    }

    let mut provider_notes = Vec::new();
    let (provider_name, mut parameters) = match provider {
        QiCutCanvasImageProvider::OpenAiCompatible => {
            let (width, height) = super::qicut_openfilm_image_dimensions(&ratio, &size)
                .ok_or_else(|| qicut_error("INVALID_IMAGE_REQUEST", "invalid image dimensions"))?;
            let mut parameters = BTreeMap::from([
                ("aspect_ratio".to_owned(), ratio.clone()),
                ("size".to_owned(), size.clone()),
                ("width".to_owned(), width.to_string()),
                ("height".to_owned(), height.to_string()),
                ("quality".to_owned(), quality.clone()),
                ("output_format".to_owned(), format.clone()),
                ("transparent".to_owned(), options.transparent.to_string()),
            ]);
            if let Some(frames) = frame_count {
                parameters.insert("frame_count".to_owned(), frames.to_string());
            }
            if let Some(frame_duration_ms) = frame_duration_ms {
                parameters.insert(
                    "frame_duration_ms".to_owned(),
                    frame_duration_ms.to_string(),
                );
            }
            if !reference_asset_ids.is_empty() {
                parameters.insert(
                    "reference_asset_ids".to_owned(),
                    reference_asset_ids.join(","),
                );
            }
            if let Some(mask_asset_id) = &mask_asset_id {
                parameters.insert("mask_asset_id".to_owned(), mask_asset_id.clone());
            }
            (service_id.clone(), parameters)
        }
        QiCutCanvasImageProvider::OpenAi => {
            let request = super::qicut_openai_image::QiCutOpenAiImageRequest {
                service_id: service_id.clone(),
                model: model.clone(),
                prompt: prompt.clone(),
                aspect_ratio: Some(ratio.clone()),
                size: Some(size.clone()),
                quality: Some(quality.clone()),
                transparent: options.transparent,
                format: Some(format.clone()),
                frame_count,
                frame_duration_ms,
                reference_image_asset_ids: reference_asset_ids.clone(),
                mask_asset_id: mask_asset_id.clone(),
                markup_asset_id: None,
            };
            let image_plan = super::qicut_openai_image::qicut_openai_image_plan(&request)
                .map_err(|message| qicut_error("INVALID_IMAGE_REQUEST", message))?;
            model = image_plan.model.clone();
            provider_notes.extend(image_plan.provider_notes.iter().cloned());
            ("OpenAI".to_owned(), image_plan.provenance_parameters)
        }
        QiCutCanvasImageProvider::GoogleGemini => {
            if format != "png" || options.transparent || mask_asset_id.is_some() {
                return Err(qicut_error(
                    "UNSUPPORTED_CANVAS_GENERATION_OPTION",
                    "Google Gemini Canvas image generation supports PNG only and does not support transparency or masks",
                ));
            }
            let request = super::qicut_google_image::QiCutGoogleImageRequest {
                service_id: service_id.clone(),
                model: model.clone(),
                prompt: prompt.clone(),
                aspect_ratio: Some(ratio.clone()),
                size: Some(size.clone()),
                quality: Some(quality.clone()),
                reference_image_asset_ids: reference_asset_ids.clone(),
            };
            super::qicut_google_image::qicut_google_image_validate_request(&request)
                .map_err(|message| qicut_error("INVALID_IMAGE_REQUEST", message))?;
            let effective_size = if model == "gemini-3.1-flash-lite-image" {
                "1k"
            } else if size != "1k" {
                size.as_str()
            } else if matches!(quality.as_str(), "high" | "xhigh" | "max") {
                "2k"
            } else {
                "1k"
            };
            let mut parameters = BTreeMap::from([
                ("aspect_ratio".to_owned(), ratio.clone()),
                ("requested_size".to_owned(), size.clone()),
                ("effective_size".to_owned(), effective_size.to_owned()),
                ("quality".to_owned(), quality.clone()),
            ]);
            if !reference_asset_ids.is_empty() {
                parameters.insert(
                    "reference_image_asset_ids".to_owned(),
                    reference_asset_ids.join(","),
                );
            }
            ("Google Gemini".to_owned(), parameters)
        }
        QiCutCanvasImageProvider::Fal => {
            if format != "png" || options.transparent || mask_asset_id.is_some() {
                return Err(qicut_error(
                    "UNSUPPORTED_CANVAS_GENERATION_OPTION",
                    "Fal FLUX.2 Canvas generation supports PNG only and does not support transparency or masks",
                ));
            }
            if size == "4k" {
                return Err(qicut_error(
                    "INVALID_IMAGE_REQUEST",
                    "Fal FLUX.2 Canvas generation supports only 1k or 2k output",
                ));
            }
            if options.quality.is_some() {
                provider_notes.push("Fal FLUX.2 does not accept a quality setting; the Canvas quality hint was not sent.".to_owned());
            }
            if !reference_asset_ids.is_empty() {
                provider_notes.push(format!(
                    "Fal FLUX.2 does not support image references; {} connected media input(s) were not sent.",
                    reference_asset_ids.len()
                ));
            }
            let request = super::qicut_fal_image::QiCutFalImageRequest {
                model: model.clone(),
                prompt: prompt.clone(),
                aspect_ratio: Some(ratio.clone()),
                size: Some(size.clone()),
            };
            let plan = super::qicut_fal_image::qicut_fal_image_plan(&request)
                .map_err(|message| qicut_error("INVALID_IMAGE_REQUEST", message))?;
            let parameters = BTreeMap::from([
                ("operation_id".to_owned(), fal_operation_id.to_owned()),
                ("service_id".to_owned(), service_id.clone()),
                (
                    "queue_endpoint".to_owned(),
                    super::qicut_fal_image::QICUT_FAL_IMAGE_QUEUE_ORIGIN.to_owned(),
                ),
                ("aspect_ratio".to_owned(), plan.aspect_ratio),
                ("size".to_owned(), plan.size),
                ("requested_width".to_owned(), plan.width.to_string()),
                ("requested_height".to_owned(), plan.height.to_string()),
                ("output_format".to_owned(), "png".to_owned()),
            ]);
            ("Fal AI".to_owned(), parameters)
        }
        QiCutCanvasImageProvider::OpenRouter => {
            let request = super::qicut_openrouter_image::QiCutOpenRouterImageRequest {
                service_id: service_id.clone(),
                model: model.clone(),
                prompt: prompt.clone(),
                aspect_ratio: Some(ratio.clone()),
                size: Some(size.clone()),
                quality: Some(quality.clone()),
                transparent: options.transparent,
                reference_image_asset_ids: reference_asset_ids.clone(),
            };
            let image_plan = super::qicut_openrouter_image::qicut_openrouter_image_plan(&request)
                .map_err(|message| qicut_error("INVALID_IMAGE_REQUEST", message))?;
            provider_notes.extend(image_plan.provider_notes.iter().cloned());
            ("OpenRouter".to_owned(), image_plan.provenance_parameters)
        }
        QiCutCanvasImageProvider::Volcengine => {
            let request = super::qicut_volcengine_image::QiCutVolcengineImageRequest {
                service_id: service_id.clone(),
                model: model.clone(),
                prompt: prompt.clone(),
                aspect_ratio: Some(ratio.clone()),
                size: Some(size.clone()),
                transparent: options.transparent,
                reference_image_asset_ids: reference_asset_ids.clone(),
            };
            let image_plan = super::qicut_volcengine_image::qicut_volcengine_image_plan(&request)
                .map_err(|message| qicut_error("INVALID_IMAGE_REQUEST", message))?;
            model = image_plan.model.clone();
            provider_notes.extend(image_plan.provider_notes.iter().cloned());
            if options.quality.is_some() {
                provider_notes.push(
                    "Volcengine Seedream does not accept a quality setting; the Canvas quality hint was not sent."
                        .to_owned(),
                );
            }
            let generation =
                super::qicut_volcengine_image::qicut_volcengine_image_generation_for_plan(
                    &image_plan,
                    &service_id,
                );
            (generation.provider, generation.parameters)
        }
    };
    if let Some(style_id) = options.style.as_ref() {
        parameters.insert("canvas_style_id".to_owned(), style_id.clone());
    }
    let expected_generation = QiCutAssetGeneration {
        provider: provider_name,
        model: Some(model.clone()),
        prompt: Some(prompt.clone()),
        parameters,
    };
    Ok(QiCutCanvasImagePlan {
        provider,
        service_id,
        model,
        prompt,
        ratio,
        size,
        quality,
        format,
        transparent: options.transparent,
        reference_asset_ids,
        mask_asset_id,
        frame_count,
        frame_duration_ms,
        provider_notes,
        expected_generation,
    })
}

pub(super) fn qicut_canvas_image_generation_matches(
    generation: &QiCutAssetGeneration,
    plan: &QiCutCanvasImagePlan,
) -> bool {
    let mut actual_parameters = generation.parameters.clone();
    if plan.provider == QiCutCanvasImageProvider::Fal {
        actual_parameters.remove("request_id");
    }
    generation.provider == plan.expected_generation.provider
        && generation.model == plan.expected_generation.model
        && generation.prompt == plan.expected_generation.prompt
        && actual_parameters == plan.expected_generation.parameters
}

pub(super) fn qicut_canvas_generation_asset_id(
    project_id: &str,
    board_id: &str,
    node_id: &str,
    operation_id: &str,
) -> String {
    // The ID is stable so a completed asset import can be linked after a process interruption.
    let mut hash = 0xcbf29ce484222325_u64;
    for part in [project_id, board_id, node_id, operation_id] {
        for byte in part.bytes().chain([0xff]) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    format!("canvasgen_{hash:016x}")
}

pub(super) fn qicut_canvas_generation_brief_matches(
    current: &QiCutCanvasGeneration,
    original: &QiCutCanvasGeneration,
) -> bool {
    current.media_kind == original.media_kind
        && current.prompt == original.prompt
        && current.title == original.title
        && current.provider_id == original.provider_id
        && current.model_id == original.model_id
        && current.options == original.options
}

fn qicut_error(code: &'static str, message: impl Into<String>) -> QiCutCanvasGenerationError {
    QiCutCanvasGenerationError {
        code,
        message: message.into(),
    }
}
