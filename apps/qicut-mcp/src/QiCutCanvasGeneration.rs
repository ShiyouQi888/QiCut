//! Preparation and idempotency helpers for MCP-driven Canvas image generation.

use std::collections::{BTreeMap, HashSet};

use qicut_project::{
    QiCutAssetGeneration, QiCutCanvasBoard, QiCutCanvasGeneration, QiCutCanvasMediaKind,
    QiCutCanvasNodeKind,
};

pub(super) struct QiCutCanvasImagePlan {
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
    pub(super) expected_generation: QiCutAssetGeneration,
}

pub(super) struct QiCutCanvasGenerationError {
    pub(super) code: &'static str,
    pub(super) message: String,
}

pub(super) fn qicut_prepare_canvas_image_plan(
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    service_override: Option<String>,
    model_override: Option<String>,
) -> Result<QiCutCanvasImagePlan, QiCutCanvasGenerationError> {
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
        || options.style.is_some()
        || options.effect.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "duration, mode, voice, style, effect, and camera options are not supported by the image endpoint",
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
    let model = model.trim().to_owned();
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
    if format == "svg" {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_FORMAT",
            "the configured image endpoint returns raster media; SVG generation is not available",
        ));
    }
    if !matches!(format.as_str(), "png" | "jpeg" | "webp" | "gif") {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "image format must be png, jpeg, webp, or gif",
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

    let mut prompt = task.prompt.clone();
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
    if prompt.trim().is_empty()
        || prompt.chars().count() > 4096
        || prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "combined Canvas prompt and note context must contain 1-4096 printable characters",
        ));
    }
    let mask_asset_id = options.mask_asset_id.clone();
    if reference_asset_ids.len() + usize::from(mask_asset_id.is_some()) > 16 {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "connected image references and mask together are limited to 16 assets",
        ));
    }
    if mask_asset_id.is_some() && reference_asset_ids.is_empty() {
        return Err(qicut_error(
            "INVALID_IMAGE_REQUEST",
            "a Canvas mask requires at least one incoming image reference",
        ));
    }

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
    let expected_generation = QiCutAssetGeneration {
        provider: service_id.clone(),
        model: Some(model.clone()),
        prompt: Some(prompt.clone()),
        parameters,
    };
    Ok(QiCutCanvasImagePlan {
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
        expected_generation,
    })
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
