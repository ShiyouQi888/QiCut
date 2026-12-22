//! Preparation and provenance checks for Canvas video generation through Gemini Omni.

use std::collections::HashSet;

use qicut_core::QiCutProjectStore;
use qicut_project::{
    QiCutAsset, QiCutAssetKind, QiCutCanvasBoard, QiCutCanvasGeneration, QiCutCanvasMediaKind,
    QiCutCanvasNodeKind, QiCutProject,
};
use qicut_services::QiCutServiceStore;
use serde_json::Value;

use super::qicut_fal_video::QiCutFalVideoInputProfile;
use super::qicut_google_video::{QICUT_GOOGLE_VIDEO_MODEL_ID, QiCutGoogleVideoRequest};
use super::qicut_openrouter_video::{
    QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES, QiCutOpenRouterVideoBodyInput,
    QiCutOpenRouterVideoCanvasRequest, QiCutOpenRouterVideoCanvasTarget, QiCutOpenRouterVideoJob,
    QiCutOpenRouterVideoJobs, QiCutOpenRouterVideoNewJob, qicut_openrouter_apply_status,
    qicut_openrouter_build_video_body, qicut_openrouter_new_job,
    qicut_openrouter_normalize_reference_video_urls, qicut_openrouter_prepare_image,
    qicut_openrouter_prepare_reference_video, qicut_openrouter_reference_video_url_sha256s,
    qicut_openrouter_submit_video, qicut_openrouter_task_id,
    qicut_openrouter_validate_video_request, qicut_openrouter_video_input_mode,
};
use super::qicut_volcengine_video::QiCutVolcengineVideoPlan;

#[derive(PartialEq)]
pub(super) struct QiCutCanvasVideoPlan {
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) prompt: String,
    pub(super) duration_seconds: Option<u32>,
    pub(super) aspect_ratio: Option<String>,
    pub(super) resolution: String,
    pub(super) first_frame_asset_id: Option<String>,
    pub(super) last_frame_asset_id: Option<String>,
    pub(super) reference_image_asset_ids: Vec<String>,
    pub(super) reference_video_asset_id: Option<String>,
    pub(super) input_mode: &'static str,
}

pub(super) struct QiCutCanvasVideoGenerationError {
    pub(super) code: &'static str,
    pub(super) message: String,
}

#[derive(Clone, PartialEq)]
pub(super) struct QiCutCanvasOpenRouterVideoPlan {
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) prompt: String,
    pub(super) duration_seconds: u32,
    pub(super) aspect_ratio: Option<String>,
    pub(super) resolution: String,
    pub(super) first_frame_asset_id: Option<String>,
    pub(super) last_frame_asset_id: Option<String>,
    pub(super) reference_image_asset_ids: Vec<String>,
    pub(super) reference_video_asset_id: Option<String>,
    pub(super) additional_reference_video_asset_ids: Vec<String>,
    pub(super) reference_audio_asset_ids: Vec<String>,
    pub(super) reference_video_urls: Vec<String>,
    pub(super) reference_video_url_sha256s: Vec<String>,
    pub(super) input_mode: &'static str,
}

pub(super) fn qicut_prepare_canvas_openrouter_video_plan(
    project: &QiCutProject,
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    service_override: Option<String>,
    model_override: Option<String>,
    reference_video_urls: &[String],
) -> Result<QiCutCanvasOpenRouterVideoPlan, QiCutCanvasVideoGenerationError> {
    if task.media_kind != QiCutCanvasMediaKind::Video {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION",
            "canvas.generate_video executes video generation briefs only",
        ));
    }
    let options = task.options.clone().unwrap_or_default();
    if options.quality.is_some()
        || options.frames
        || options.frame_count.is_some()
        || options.frame_duration_ms.is_some()
        || options.format.is_some()
        || options.transparent
        || options.mask_asset_id.is_some()
        || options.voice.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "OpenRouter Canvas video does not support quality, frame-count, output-format, transparency, mask, voice, or camera options",
        ));
    }
    if options.count.is_some_and(|count| count != 1) {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "one Canvas video generation call creates one provider output; create separate nodes for additional clips",
        ));
    }
    let service_id = service_override
        .or_else(|| task.provider_id.clone())
        .unwrap_or_default();
    let service_id = service_id.trim().to_owned();
    if service_id.is_empty() || service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_OPENROUTER_VIDEO_REQUEST",
            "service_id is required or must contain 1-64 printable characters",
        ));
    }
    let model = model_override
        .or_else(|| task.model_id.clone())
        .unwrap_or_default();
    let model = model.trim().to_owned();
    let model_spec = super::qicut_openrouter_video::qicut_openrouter_video_models()
        .into_iter()
        .find(|candidate| candidate.id == model)
        .ok_or_else(|| {
            qicut_error(
                "UNSUPPORTED_CANVAS_VIDEO_MODEL",
                format!("`{model}` is not in the supported OpenRouter video model catalog"),
            )
        })?;
    let reference_video_urls =
        qicut_openrouter_normalize_reference_video_urls(reference_video_urls)
            .map_err(|message| qicut_error("INVALID_CANVAS_INPUT", message))?;
    let reference_video_url_sha256s =
        qicut_openrouter_reference_video_url_sha256s(&reference_video_urls)
            .map_err(|message| qicut_error("INVALID_CANVAS_INPUT", message))?;

    let mut image_asset_ids = Vec::new();
    let mut video_asset_ids = Vec::new();
    let mut reference_audio_asset_ids = Vec::new();
    let mut seen_assets = HashSet::new();
    let mut note_context = Vec::new();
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
                    "an incoming generation edge has no source node",
                )
            })?;
        match &source.kind {
            QiCutCanvasNodeKind::Asset { asset_id, .. } => {
                qicut_add_canvas_audio_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                    &mut reference_audio_asset_ids,
                )?;
            }
            QiCutCanvasNodeKind::Generation { task: source_task } => {
                let asset_id = source_task.active_asset_id.as_deref().ok_or_else(|| {
                    qicut_error(
                        "UNRESOLVED_CANVAS_INPUT",
                        format!(
                            "incoming generation node `{}` has no active output",
                            source.id
                        ),
                    )
                })?;
                qicut_add_canvas_audio_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                    &mut reference_audio_asset_ids,
                )?;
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
                    "incoming video-generation edges must come from registered image/video assets, completed generation nodes, or notes",
                ));
            }
        }
    }
    if video_asset_ids.len() + reference_video_urls.len() > 10 {
        return Err(qicut_error(
            "INVALID_CANVAS_INPUT",
            "OpenRouter Canvas video accepts at most ten combined registered clips and public video URLs",
        ));
    }
    let requested_mode = options.mode.as_deref();
    let inferred_mode = if !video_asset_ids.is_empty()
        || !reference_video_urls.is_empty()
        || !reference_audio_asset_ids.is_empty()
    {
        "omni"
    } else if image_asset_ids.len() == 2 {
        "first_last"
    } else if image_asset_ids.len() == 1 {
        "first"
    } else if !image_asset_ids.is_empty() {
        "references"
    } else {
        "text"
    };
    let mode = requested_mode.unwrap_or(inferred_mode);
    let (
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_video_asset_id,
        input_mode,
    ) = match mode {
        "text"
            if image_asset_ids.is_empty()
                && video_asset_ids.is_empty()
                && reference_video_urls.is_empty()
                && reference_audio_asset_ids.is_empty() =>
        {
            (None, None, Vec::new(), None, "text_prompt")
        }
        "first"
            if image_asset_ids.len() == 1
                && video_asset_ids.is_empty()
                && reference_video_urls.is_empty()
                && reference_audio_asset_ids.is_empty() =>
        {
            (
                image_asset_ids.first().cloned(),
                None,
                Vec::new(),
                None,
                "first_frame",
            )
        }
        "first_last"
            if image_asset_ids.len() == 2
                && video_asset_ids.is_empty()
                && reference_video_urls.is_empty()
                && reference_audio_asset_ids.is_empty() =>
        {
            (
                image_asset_ids.first().cloned(),
                image_asset_ids.get(1).cloned(),
                Vec::new(),
                None,
                "first_and_last_frames",
            )
        }
        "references"
            if !image_asset_ids.is_empty()
                && video_asset_ids.is_empty()
                && reference_video_urls.is_empty()
                && reference_audio_asset_ids.is_empty() =>
        {
            (
                None,
                None,
                image_asset_ids.clone(),
                None,
                "reference_images",
            )
        }
        "omni"
            if !video_asset_ids.is_empty()
                || !reference_video_urls.is_empty()
                || !reference_audio_asset_ids.is_empty() =>
        {
            (
                None,
                None,
                image_asset_ids.clone(),
                video_asset_ids.first().cloned(),
                "reference_video",
            )
        }
        "text" | "first" | "first_last" | "references" | "omni" => {
            return Err(qicut_error(
                "INVALID_CANVAS_INPUT_MODE",
                format!(
                    "Canvas mode `{mode}` does not match its connected inputs; connect the required images, video, or public video URLs, or select a matching mode"
                ),
            ));
        }
        _ => {
            return Err(qicut_error(
                "INVALID_CANVAS_INPUT_MODE",
                "mode must be text, first, first_last, references, or omni",
            ));
        }
    };
    let style_prefix =
        super::qicut_canvas_generation::qicut_canvas_material_prompt_prefix(&options, true, true)
            .map_err(|message| qicut_error("UNSUPPORTED_CANVAS_GENERATION_OPTION", message))?;
    let mut prompt = String::with_capacity(task.prompt.len() + style_prefix.len() + 2);
    if !style_prefix.is_empty() {
        prompt.push_str(&style_prefix);
        prompt.push_str("\n\n");
    }
    prompt.push_str(&task.prompt);
    if !note_context.is_empty() {
        prompt.push_str("\n\nCanvas notes:\n");
        prompt.push_str(&note_context.join("\n"));
    }
    if let Some(markup) = options.markup.as_deref() {
        prompt.push_str("\n\nAdditional visual instructions:\n");
        prompt.push_str(markup);
    }
    let duration_seconds = options
        .duration_us
        .map(|duration_us| ((duration_us.saturating_add(500_000)) / 1_000_000).clamp(1, 600) as u32)
        .or_else(|| model_spec.duration_seconds.first().copied())
        .ok_or_else(|| {
            qicut_error(
                "INVALID_OPENROUTER_VIDEO_REQUEST",
                "the selected OpenRouter model has no default duration",
            )
        })?;
    let aspect_ratio = options
        .aspect_ratio
        .as_deref()
        .map(str::trim)
        .filter(|ratio| !ratio.is_empty() && *ratio != "adaptive")
        .map(str::to_owned)
        .or_else(|| {
            (reference_video_asset_id.is_none() && reference_video_urls.is_empty()
                || model != "google/gemini-omni-1.2-flash")
                .then(|| {
                    model_spec
                        .aspect_ratios
                        .iter()
                        .find(|ratio| **ratio == "16:9")
                        .or_else(|| model_spec.aspect_ratios.first())
                        .map(|ratio| (*ratio).to_owned())
                })
                .flatten()
        });
    let requested_resolution = options.size.as_deref().map(str::trim);
    let resolution = requested_resolution
        .and_then(|requested| {
            model_spec
                .resolutions
                .iter()
                .find(|size| size.eq_ignore_ascii_case(requested))
        })
        .or_else(|| {
            requested_resolution
                .is_none()
                .then(|| {
                    model_spec
                        .resolutions
                        .iter()
                        .find(|size| **size == "720p" || **size == "768p")
                        .or_else(|| model_spec.resolutions.first())
                })
                .flatten()
        })
        .map(|size| (*size).to_owned())
        .unwrap_or_else(|| requested_resolution.unwrap_or_default().to_owned());
    super::qicut_openrouter_video::qicut_openrouter_validate_video_request(
        &model,
        &prompt,
        duration_seconds,
        aspect_ratio.as_deref(),
        &resolution,
        super::qicut_openrouter_video::QiCutOpenRouterVideoInputProfile {
            has_first_frame: first_frame_asset_id.is_some(),
            has_last_frame: last_frame_asset_id.is_some(),
            reference_image_count: reference_image_asset_ids.len(),
            reference_video_count: video_asset_ids.len(),
            reference_audio_count: reference_audio_asset_ids.len(),
            reference_video_url_count: reference_video_urls.len(),
        },
    )
    .map_err(|message| qicut_error("INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
    Ok(QiCutCanvasOpenRouterVideoPlan {
        service_id,
        model,
        prompt,
        duration_seconds,
        aspect_ratio,
        resolution,
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_video_asset_id,
        additional_reference_video_asset_ids: video_asset_ids.iter().skip(1).cloned().collect(),
        reference_audio_asset_ids,
        reference_video_urls,
        reference_video_url_sha256s,
        input_mode,
    })
}

pub(super) fn qicut_canvas_openrouter_video_plan_matches(
    current_project: &QiCutProject,
    current_board: &QiCutCanvasBoard,
    node_id: &str,
    current_task: &QiCutCanvasGeneration,
    original_plan: &QiCutCanvasOpenRouterVideoPlan,
) -> Result<bool, QiCutCanvasVideoGenerationError> {
    let current_plan = qicut_prepare_canvas_openrouter_video_plan(
        current_project,
        current_board,
        node_id,
        current_task,
        Some(original_plan.service_id.clone()),
        Some(original_plan.model.clone()),
        &original_plan.reference_video_urls,
    )?;
    Ok(current_plan == *original_plan)
}

pub(super) async fn qicut_submit_openrouter_canvas_video(
    project: QiCutProject,
    store: QiCutProjectStore,
    jobs: QiCutOpenRouterVideoJobs,
    plan: QiCutCanvasOpenRouterVideoPlan,
    canvas_target: QiCutOpenRouterVideoCanvasTarget,
) -> Result<QiCutOpenRouterVideoJob, QiCutCanvasVideoGenerationError> {
    let project_id = project.project_id.clone();
    let job_plan = plan.clone();
    let request = QiCutOpenRouterVideoCanvasRequest {
        service_id: plan.service_id.clone(),
        model: plan.model.clone(),
        prompt: plan.prompt.clone(),
        duration_seconds: plan.duration_seconds,
        aspect_ratio: plan.aspect_ratio.clone(),
        resolution: plan.resolution.clone(),
        first_frame_asset_id: plan.first_frame_asset_id.clone(),
        last_frame_asset_id: plan.last_frame_asset_id.clone(),
        reference_image_asset_ids: plan.reference_image_asset_ids.clone(),
        reference_video_asset_id: plan.reference_video_asset_id.clone(),
        additional_reference_video_asset_ids: plan.additional_reference_video_asset_ids.clone(),
        reference_audio_asset_ids: plan.reference_audio_asset_ids.clone(),
        reference_video_url_sha256s: plan.reference_video_url_sha256s.clone(),
    };
    jobs.reserve_canvas_submission(&project_id, canvas_target.clone(), request)
        .map_err(|code| {
            qicut_error(
                if code == "CANVAS_SUBMISSION_INDETERMINATE" {
                    "OPENROUTER_SUBMISSION_INDETERMINATE"
                } else {
                    code
                },
                if code == "CANVAS_SUBMISSION_INDETERMINATE" {
                    format!(
                        "operation_id `{}` has a durable reservation but no recorded provider task ID; inspect the OpenRouter account before attempting a new request",
                        canvas_target.operation_id
                    )
                } else {
                    format!("OpenRouter Canvas submission could not be reserved: {code}")
                },
            )
        })?;
    let result =
        tokio::task::spawn_blocking(move || -> Result<Value, (bool, &'static str, String)> {
            qicut_openrouter_validate_video_request(
                &plan.model,
                &plan.prompt,
                plan.duration_seconds,
                plan.aspect_ratio.as_deref(),
                &plan.resolution,
                super::qicut_openrouter_video::QiCutOpenRouterVideoInputProfile {
                    has_first_frame: plan.first_frame_asset_id.is_some(),
                    has_last_frame: plan.last_frame_asset_id.is_some(),
                    reference_image_count: plan.reference_image_asset_ids.len(),
                    reference_video_count: usize::from(plan.reference_video_asset_id.is_some()) + plan.additional_reference_video_asset_ids.len(),
                    reference_audio_count: plan.reference_audio_asset_ids.len(),
                    reference_video_url_count: plan.reference_video_urls.len(),
                },
            )
            .map_err(|message| (true, "INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
            let first_frame_data_uri = plan
                .first_frame_asset_id
                .as_deref()
                .map(|asset_id| {
                    qicut_openrouter_prepare_image(
                        &store,
                        &project,
                        asset_id,
                        &plan.model,
                        QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES,
                    )
                })
                .transpose()
                .map_err(|message| (true, "INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
            let last_frame_data_uri = plan
                .last_frame_asset_id
                .as_deref()
                .map(|asset_id| {
                    qicut_openrouter_prepare_image(
                        &store,
                        &project,
                        asset_id,
                        &plan.model,
                        QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES,
                    )
                })
                .transpose()
                .map_err(|message| (true, "INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
            let mut inline_bytes_used = first_frame_data_uri.as_ref().map_or(0, String::len)
                + last_frame_data_uri.as_ref().map_or(0, String::len);
            let mut reference_image_data_uris =
                Vec::with_capacity(plan.reference_image_asset_ids.len());
            for asset_id in &plan.reference_image_asset_ids {
                let remaining_budget = QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES
                    .saturating_sub(inline_bytes_used);
                let data_uri = qicut_openrouter_prepare_image(
                    &store,
                    &project,
                    asset_id,
                    &plan.model,
                    remaining_budget,
                )
                .map_err(|message| (true, "INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
                inline_bytes_used += data_uri.len();
                reference_image_data_uris.push(data_uri);
            }
            let mut reference_video_data_uris = Vec::new();
            for asset_id in plan.reference_video_asset_id.iter().chain(&plan.additional_reference_video_asset_ids) {
                let uri = qicut_openrouter_prepare_reference_video(
                    &store, &project, asset_id, &plan.model,
                    QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES.saturating_sub(inline_bytes_used),
                ).map_err(|message| (true, "INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
                inline_bytes_used += uri.len();
                reference_video_data_uris.push(uri);
            }
            let mut reference_audio_data_uris = Vec::new();
            for asset_id in &plan.reference_audio_asset_ids {
                let uri = super::qicut_video_references::qicut_prepare_registered_audio_reference(
                    &store, &project, asset_id, 24 << 20,
                    QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES.saturating_sub(inline_bytes_used),
                ).map_err(|message| (true, "INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
                inline_bytes_used += uri.len();
                reference_audio_data_uris.push(uri);
            }
            let body = qicut_openrouter_build_video_body(QiCutOpenRouterVideoBodyInput {
                model_id: &plan.model,
                prompt: &plan.prompt,
                duration_seconds: plan.duration_seconds,
                aspect_ratio: plan.aspect_ratio.as_deref(),
                resolution: &plan.resolution,
                first_frame_data_uri: first_frame_data_uri.as_deref(),
                last_frame_data_uri: last_frame_data_uri.as_deref(),
                reference_image_data_uris: &reference_image_data_uris,
                reference_video_data_uris: &reference_video_data_uris,
                reference_audio_data_uris: &reference_audio_data_uris,
                reference_video_urls: &plan.reference_video_urls,
            })
            .map_err(|message| (true, "INVALID_OPENROUTER_VIDEO_REQUEST", message))?;
            let services = QiCutServiceStore::for_current_user()
                .map_err(|error| (true, "OPENROUTER_SERVICE_ACCESS_ERROR", error.to_string()))?;
            qicut_openrouter_submit_video(&services, &plan.service_id, &body)
                .map_err(|message| (false, "OPENROUTER_SUBMIT_FAILED", message))
        })
        .await
        .map_err(|error| {
            qicut_error(
                "OPENROUTER_SUBMISSION_INDETERMINATE",
                format!(
                    "the submission worker stopped after a durable reservation; the request may have reached OpenRouter. Do not retry this operation_id until the provider account is checked: {error}"
                ),
            )
        })?;
    let response = match result {
        Ok(response) => response,
        Err((release_reservation, code, message)) => {
            if release_reservation
                && let Err(release_error) = jobs.release_canvas_submission(
                    &project_id,
                    &canvas_target.operation_id,
                    &canvas_target,
                )
            {
                return Err(qicut_error(
                    "OPENROUTER_RESERVATION_CLEANUP_FAILED",
                    format!(
                        "request was rejected before submission ({message}), but its durable reservation could not be cleared ({release_error})"
                    ),
                ));
            }
            return Err(qicut_error(
                code,
                if release_reservation {
                    message
                } else {
                    format!(
                        "{message}. The request may have reached OpenRouter; do not retry this operation_id until the provider account is checked."
                    )
                },
            ));
        }
    };
    let task_id = qicut_openrouter_task_id(&response).map_err(|message| {
        qicut_error(
            "OPENROUTER_SUBMIT_UNTRACKED",
            format!(
                "OpenRouter accepted the request but did not return a usable task ID: {message}. Do not resubmit automatically; inspect the provider account first."
            ),
        )
    })?;
    let mut job = qicut_openrouter_new_job(QiCutOpenRouterVideoNewJob {
        task_id,
        service_id: job_plan.service_id,
        model: job_plan.model,
        prompt: job_plan.prompt,
        duration_seconds: job_plan.duration_seconds,
        aspect_ratio: job_plan.aspect_ratio,
        resolution: job_plan.resolution,
        first_frame_asset_id: job_plan.first_frame_asset_id,
        last_frame_asset_id: job_plan.last_frame_asset_id,
        reference_image_asset_ids: job_plan.reference_image_asset_ids,
        reference_video_asset_id: job_plan.reference_video_asset_id,
        additional_reference_video_asset_ids: job_plan.additional_reference_video_asset_ids,
        reference_audio_asset_ids: job_plan.reference_audio_asset_ids,
        reference_video_url_sha256s: job_plan.reference_video_url_sha256s,
        canvas_target: Some(canvas_target),
    });
    qicut_openrouter_apply_status(&mut job, &response);
    jobs.register(job.clone()).map_err(|code| {
        qicut_error(
            "OPENROUTER_TASK_PERSISTENCE_FAILED",
            format!(
                "OpenRouter accepted task {}, but QiCut could not persist it ({code}). Do not submit again; inspect the provider account and job journal first.",
                job.task_id
            ),
        )
    })?;
    Ok(job)
}

pub(super) fn qicut_canvas_openrouter_video_asset_matches(
    asset: &QiCutAsset,
    plan: &QiCutCanvasOpenRouterVideoPlan,
    task_id: &str,
) -> bool {
    if asset.kind != QiCutAssetKind::Video {
        return false;
    }
    let Some(provenance) = asset.provenance.as_ref() else {
        return false;
    };
    if provenance.source != format!("openrouter://videos/{task_id}") {
        return false;
    }
    let Some(generation) = provenance.generation.as_ref() else {
        return false;
    };
    if generation.provider != "OpenRouter"
        || generation.model.as_deref() != Some(plan.model.as_str())
        || generation.prompt.as_deref() != Some(plan.prompt.as_str())
    {
        return false;
    }
    let parameters = &generation.parameters;
    let expected_video_input_mode = qicut_openrouter_video_input_mode(
        &plan.model,
        plan.reference_video_asset_id.is_some(),
        !plan.reference_video_url_sha256s.is_empty(),
    );
    if parameters.get("service_id") != Some(&plan.service_id)
        || parameters.get("duration_seconds") != Some(&plan.duration_seconds.to_string())
        || parameters.get("resolution") != Some(&plan.resolution)
        || parameters.get("video_input_mode").map(String::as_str) != expected_video_input_mode
        || plan
            .aspect_ratio
            .as_ref()
            .is_some_and(|ratio| parameters.get("aspect_ratio") != Some(ratio))
        || plan
            .first_frame_asset_id
            .as_ref()
            .is_some_and(|asset_id| parameters.get("first_frame_asset_id") != Some(asset_id))
        || plan
            .last_frame_asset_id
            .as_ref()
            .is_some_and(|asset_id| parameters.get("last_frame_asset_id") != Some(asset_id))
        || plan
            .reference_video_asset_id
            .as_ref()
            .is_some_and(|asset_id| parameters.get("reference_video_asset_id") != Some(asset_id))
    {
        return false;
    }
    if !plan
        .additional_reference_video_asset_ids
        .iter()
        .enumerate()
        .all(|(index, id)| {
            parameters.get(&format!(
                "additional_reference_video_asset_id_{}",
                index + 1
            )) == Some(id)
        })
    {
        return false;
    }
    plan.reference_audio_asset_ids
        .iter()
        .enumerate()
        .all(|(index, asset_id)| {
            parameters.get(&format!("reference_audio_asset_id_{}", index + 1)) == Some(asset_id)
        })
        && parameters.get("reference_video_url_count")
            == Some(&plan.reference_video_url_sha256s.len().to_string())
        && (0..super::qicut_openrouter_video::QICUT_OPENROUTER_REFERENCE_VIDEO_URL_LIMIT).all(
            |index| {
                parameters
                    .get(&format!("reference_video_url_sha256_{}", index + 1))
                    .cloned()
                    == plan.reference_video_url_sha256s.get(index).cloned()
            },
        )
        && plan
            .reference_image_asset_ids
            .iter()
            .enumerate()
            .all(|(index, asset_id)| {
                parameters.get(&format!("reference_image_asset_id_{}", index + 1)) == Some(asset_id)
            })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QiCutCanvasVolcengineVideoPlan {
    pub(super) plan: QiCutVolcengineVideoPlan,
    pub(super) input_mode: &'static str,
}

pub(super) struct QiCutCanvasVolcengineVideoOverrides<'a> {
    pub service_override: Option<String>,
    pub model_override: Option<String>,
    pub reference_video_ark_asset_ids: &'a [String],
    pub reference_video_urls: &'a [String],
}

pub(super) fn qicut_prepare_canvas_volcengine_video_plan(
    project: &QiCutProject,
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    overrides: QiCutCanvasVolcengineVideoOverrides<'_>,
) -> Result<QiCutCanvasVolcengineVideoPlan, QiCutCanvasVideoGenerationError> {
    let QiCutCanvasVolcengineVideoOverrides {
        service_override,
        model_override,
        reference_video_ark_asset_ids,
        reference_video_urls,
    } = overrides;
    if task.media_kind != QiCutCanvasMediaKind::Video {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION",
            "canvas.generate_video executes video generation briefs only",
        ));
    }
    let options = task.options.clone().unwrap_or_default();
    if options.quality.is_some()
        || options.frames
        || options.frame_count.is_some()
        || options.frame_duration_ms.is_some()
        || options.format.is_some()
        || options.transparent
        || options.mask_asset_id.is_some()
        || options.voice.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "Volcengine Canvas video does not support quality, frame-count, output-format, transparency, masks, voice selection, or camera options",
        ));
    }
    if options.count.is_some_and(|count| count != 1) {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "one Canvas video generation call creates one provider output; create separate nodes for additional clips",
        ));
    }
    let service_id = service_override
        .or_else(|| task.provider_id.clone())
        .unwrap_or_default();
    let service_id = service_id.trim().to_owned();
    if service_id.is_empty() || service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_VOLCENGINE_VIDEO_REQUEST",
            "service_id is required or must contain 1-64 printable characters",
        ));
    }
    let requested_model = model_override
        .or_else(|| task.model_id.clone())
        .unwrap_or_else(|| {
            super::qicut_volcengine_video::qicut_volcengine_video_default_model_id().to_owned()
        });
    let model = super::qicut_volcengine_video::qicut_volcengine_video_model_id(&requested_model)
        .ok_or_else(|| {
            qicut_error(
                "UNSUPPORTED_CANVAS_VIDEO_MODEL",
                format!("model {requested_model} is not in the Volcengine Seedance catalog"),
            )
        })?
        .to_owned();

    let mut image_asset_ids = Vec::new();
    let mut video_asset_ids = Vec::new();
    let mut reference_audio_asset_ids = Vec::new();
    let mut seen_assets = HashSet::new();
    let mut note_context = Vec::new();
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
                    "an incoming generation edge has no source node",
                )
            })?;
        match &source.kind {
            QiCutCanvasNodeKind::Asset { asset_id, .. } => {
                qicut_add_canvas_audio_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                    &mut reference_audio_asset_ids,
                )?;
            }
            QiCutCanvasNodeKind::Generation { task: source_task } => {
                let asset_id = source_task.active_asset_id.as_deref().ok_or_else(|| {
                    qicut_error(
                        "UNRESOLVED_CANVAS_INPUT",
                        format!(
                            "incoming generation node {} has no active output",
                            source.id
                        ),
                    )
                })?;
                qicut_add_canvas_audio_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                    &mut reference_audio_asset_ids,
                )?;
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
                    "Volcengine video inputs must come from registered images, audio, or notes",
                ));
            }
        }
    }
    if !video_asset_ids.is_empty() {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_INPUT",
            "connected local QiCut video clips cannot be uploaded to Ark; pass public HTTPS reference_video_urls or existing Ark Asset IDs through reference_video_ark_asset_ids",
        ));
    }

    let inferred_mode = match image_asset_ids.len() {
        0 if !reference_video_ark_asset_ids.is_empty() || !reference_video_urls.is_empty() => {
            "video_references"
        }
        1.. if !reference_video_ark_asset_ids.is_empty() || !reference_video_urls.is_empty() => {
            "references"
        }
        0 if !reference_audio_asset_ids.is_empty() => "audio_reference",
        0 => "text",
        1 => "first",
        2 => "first_last",
        _ => "references",
    };
    let mode = options.mode.as_deref().unwrap_or(inferred_mode);
    let (first_frame_asset_id, last_frame_asset_id, reference_image_asset_ids, input_mode) =
        match mode {
            "text" if image_asset_ids.is_empty() && reference_audio_asset_ids.is_empty() => {
                (None, None, Vec::new(), "text_prompt")
            }
            "audio_reference"
                if image_asset_ids.is_empty() && !reference_audio_asset_ids.is_empty() =>
            {
                (None, None, Vec::new(), "audio_reference")
            }
            "video_references"
                if image_asset_ids.is_empty()
                    && (!reference_video_ark_asset_ids.is_empty()
                        || !reference_video_urls.is_empty()) =>
            {
                (None, None, Vec::new(), "video_references")
            }
            "first" if image_asset_ids.len() == 1 => (
                image_asset_ids.first().cloned(),
                None,
                Vec::new(),
                "first_frame",
            ),
            "first_last" if image_asset_ids.len() == 2 => (
                image_asset_ids.first().cloned(),
                image_asset_ids.get(1).cloned(),
                Vec::new(),
                "first_and_last_frames",
            ),
            "references" if !image_asset_ids.is_empty() => {
                (None, None, image_asset_ids.clone(), "reference_images")
            }
            "text" | "audio_reference" | "video_references" | "first" | "first_last"
            | "references" => {
                return Err(qicut_error(
                    "INVALID_CANVAS_INPUT_MODE",
                    format!(
                        "Canvas mode {mode} does not match connected inputs; connect the required images or audio references, or select a matching mode"
                    ),
                ));
            }
            _ => {
                return Err(qicut_error(
                    "INVALID_CANVAS_INPUT_MODE",
                    "Volcengine Canvas mode must be text, first, first_last, references, audio_reference, or video_references",
                ));
            }
        };

    let style_prefix =
        super::qicut_canvas_generation::qicut_canvas_material_prompt_prefix(&options, true, true)
            .map_err(|message| qicut_error("UNSUPPORTED_CANVAS_GENERATION_OPTION", message))?;
    let mut prompt = String::with_capacity(task.prompt.len() + style_prefix.len() + 2);
    if !style_prefix.is_empty() {
        prompt.push_str(&style_prefix);
        prompt.push_str("\n\n");
    }
    prompt.push_str(&task.prompt);
    if !note_context.is_empty() {
        prompt.push_str("\n\nCanvas notes:\n");
        prompt.push_str(&note_context.join("\n"));
    }
    if let Some(markup) = options.markup.as_deref() {
        prompt.push_str("\n\nAdditional visual instructions:\n");
        prompt.push_str(markup);
    }
    let duration_seconds = options.duration_us.map(|duration_us| {
        ((duration_us.saturating_add(500_000)) / 1_000_000).min(u64::from(u32::MAX)) as u32
    });
    let plan = super::qicut_volcengine_video::qicut_volcengine_video_plan(
        super::qicut_volcengine_video::QiCutVolcengineVideoPlanRequest {
            service_id: &service_id,
            model_id: &model,
            prompt: &prompt,
            duration_seconds,
            aspect_ratio: options.aspect_ratio.as_deref(),
            resolution: options.size.as_deref(),
            first_frame_asset_id: first_frame_asset_id.as_deref(),
            last_frame_asset_id: last_frame_asset_id.as_deref(),
            reference_image_asset_ids: &reference_image_asset_ids,
            reference_audio_asset_ids: &reference_audio_asset_ids,
            reference_video_ark_asset_ids,
            reference_video_urls,
        },
    )
    .map_err(|message| qicut_error("INVALID_VOLCENGINE_VIDEO_REQUEST", message))?;

    Ok(QiCutCanvasVolcengineVideoPlan { plan, input_mode })
}

pub(super) fn qicut_canvas_volcengine_video_plan_matches(
    current_project: &QiCutProject,
    current_board: &QiCutCanvasBoard,
    node_id: &str,
    current_task: &QiCutCanvasGeneration,
    original_plan: &QiCutCanvasVolcengineVideoPlan,
    reference_video_urls: &[String],
) -> Result<bool, QiCutCanvasVideoGenerationError> {
    let current_plan = qicut_prepare_canvas_volcengine_video_plan(
        current_project,
        current_board,
        node_id,
        current_task,
        QiCutCanvasVolcengineVideoOverrides {
            service_override: Some(original_plan.plan.service_id.clone()),
            model_override: Some(original_plan.plan.model.clone()),
            reference_video_ark_asset_ids: &original_plan.plan.reference_video_ark_asset_ids,
            reference_video_urls,
        },
    )?;
    Ok(current_plan == *original_plan)
}

pub(super) fn qicut_canvas_volcengine_video_asset_matches(
    asset: &QiCutAsset,
    plan: &QiCutCanvasVolcengineVideoPlan,
    operation_id: &str,
    task_id: &str,
) -> bool {
    if asset.kind != QiCutAssetKind::Video {
        return false;
    }
    let Some(provenance) = asset.provenance.as_ref() else {
        return false;
    };
    if provenance.source
        != format!(
            "volcengine://ark.cn-beijing.volces.com/api/v3/contents/generations/tasks/{task_id}"
        )
    {
        return false;
    }
    let Some(generation) = provenance.generation.as_ref() else {
        return false;
    };
    if generation.provider != "Volcengine Seedance"
        || generation.model.as_deref() != Some(plan.plan.model.as_str())
        || generation.prompt.as_deref() != Some(plan.plan.prompt.as_str())
    {
        return false;
    }
    let parameters = &generation.parameters;
    if parameters.get("operation_id").map(String::as_str) != Some(operation_id)
        || parameters.get("task_id").map(String::as_str) != Some(task_id)
        || parameters.get("service_id").map(String::as_str) != Some(plan.plan.service_id.as_str())
        || parameters.get("duration_seconds").map(String::as_str)
            != Some(plan.plan.duration_seconds.to_string().as_str())
        || parameters.get("aspect_ratio").map(String::as_str)
            != Some(plan.plan.aspect_ratio.as_str())
        || parameters.get("resolution").map(String::as_str) != Some(plan.plan.resolution.as_str())
        || parameters.get("first_frame_asset_id").map(String::as_str)
            != plan.plan.first_frame_asset_id.as_deref()
        || parameters.get("last_frame_asset_id").map(String::as_str)
            != plan.plan.last_frame_asset_id.as_deref()
        || parameters.get("generate_audio").map(String::as_str) != Some("true")
        || parameters.get("watermark").map(String::as_str) != Some("false")
    {
        return false;
    }
    let reference_keys = parameters
        .keys()
        .filter(|key| key.starts_with("reference_image_asset_id_"))
        .collect::<Vec<_>>();
    if reference_keys.len() != plan.plan.reference_image_asset_ids.len() {
        return false;
    }
    let audio_reference_keys = parameters
        .keys()
        .filter(|key| key.starts_with("reference_audio_asset_id_"))
        .collect::<Vec<_>>();
    if audio_reference_keys.len() != plan.plan.reference_audio_asset_ids.len() {
        return false;
    }
    let video_reference_keys = parameters
        .keys()
        .filter(|key| key.starts_with("reference_video_ark_asset_id_"))
        .collect::<Vec<_>>();
    if video_reference_keys.len() != plan.plan.reference_video_ark_asset_ids.len() {
        return false;
    }
    let video_url_reference_keys = parameters
        .keys()
        .filter(|key| key.starts_with("reference_video_url_sha256_"))
        .collect::<Vec<_>>();
    if video_url_reference_keys.len() != plan.plan.reference_video_url_sha256s.len() {
        return false;
    }
    plan.plan
        .reference_image_asset_ids
        .iter()
        .enumerate()
        .all(|(index, asset_id)| {
            parameters.get(&format!("reference_image_asset_id_{}", index + 1)) == Some(asset_id)
        })
        && plan
            .plan
            .reference_audio_asset_ids
            .iter()
            .enumerate()
            .all(|(index, asset_id)| {
                parameters.get(&format!("reference_audio_asset_id_{}", index + 1)) == Some(asset_id)
            })
        && plan
            .plan
            .reference_video_ark_asset_ids
            .iter()
            .enumerate()
            .all(|(index, asset_id)| {
                parameters.get(&format!("reference_video_ark_asset_id_{}", index + 1))
                    == Some(asset_id)
            })
        && plan
            .plan
            .reference_video_url_sha256s
            .iter()
            .enumerate()
            .all(|(index, fingerprint)| {
                parameters.get(&format!("reference_video_url_sha256_{}", index + 1))
                    == Some(fingerprint)
            })
}
pub(super) fn qicut_prepare_canvas_video_plan(
    project: &QiCutProject,
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    service_override: Option<String>,
    model_override: Option<String>,
) -> Result<QiCutCanvasVideoPlan, QiCutCanvasVideoGenerationError> {
    if task.media_kind != QiCutCanvasMediaKind::Video {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION",
            "canvas.generate_video executes video generation briefs only",
        ));
    }
    let options = task.options.clone().unwrap_or_default();
    if options.quality.is_some()
        || options.frames
        || options.frame_count.is_some()
        || options.frame_duration_ms.is_some()
        || options.format.is_some()
        || options.transparent
        || options.mask_asset_id.is_some()
        || options.voice.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "Gemini Omni Canvas video does not support quality, frame-count, output-format, transparency, mask, voice, or camera options",
        ));
    }
    if options.count.is_some_and(|count| count != 1) {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "one Canvas video generation call creates one provider output; create separate nodes for additional clips",
        ));
    }

    let service_id = service_override
        .or_else(|| task.provider_id.clone())
        .unwrap_or_default();
    let service_id = service_id.trim().to_owned();
    if service_id.is_empty() || service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_GOOGLE_VIDEO_REQUEST",
            "service_id is required or must contain 1-64 printable characters",
        ));
    }
    let model = model_override
        .or_else(|| task.model_id.clone())
        .unwrap_or_else(|| QICUT_GOOGLE_VIDEO_MODEL_ID.to_owned());
    let model = model.trim().to_owned();
    if model != QICUT_GOOGLE_VIDEO_MODEL_ID {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_VIDEO_MODEL",
            format!(
                "Canvas video generation currently supports the direct Google model `{QICUT_GOOGLE_VIDEO_MODEL_ID}`; use media.google_video_models to inspect it"
            ),
        ));
    }

    let mut image_asset_ids = Vec::new();
    let mut video_asset_ids = Vec::new();
    let mut seen_assets = HashSet::new();
    let mut note_context = Vec::new();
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
                    "an incoming generation edge has no source node",
                )
            })?;
        match &source.kind {
            QiCutCanvasNodeKind::Asset { asset_id, .. } => {
                qicut_add_canvas_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                )?;
            }
            QiCutCanvasNodeKind::Generation { task: source_task } => {
                let asset_id = source_task.active_asset_id.as_deref().ok_or_else(|| {
                    qicut_error(
                        "UNRESOLVED_CANVAS_INPUT",
                        format!(
                            "incoming generation node `{}` has no active output",
                            source.id
                        ),
                    )
                })?;
                qicut_add_canvas_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                )?;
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
                    "incoming video-generation edges must come from registered image/video assets, completed generation nodes, or notes",
                ));
            }
        }
    }

    if video_asset_ids.len() > 1 {
        return Err(qicut_error(
            "INVALID_CANVAS_INPUT",
            "Gemini Omni accepts one registered reference video clip per Canvas generation node",
        ));
    }
    if image_asset_ids.len() > 6 {
        return Err(qicut_error(
            "INVALID_CANVAS_INPUT",
            "Gemini Omni accepts at most six registered reference images",
        ));
    }

    let requested_mode = options.mode.as_deref();
    let inferred_mode = if !video_asset_ids.is_empty() {
        "omni"
    } else if image_asset_ids.len() == 2 {
        "first_last"
    } else if image_asset_ids.len() == 1 {
        "first"
    } else if image_asset_ids.len() > 2 {
        "references"
    } else {
        "text"
    };
    let mode = requested_mode.unwrap_or(inferred_mode);
    let (
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_video_asset_id,
        input_mode,
    ) = match mode {
        "text" if image_asset_ids.is_empty() && video_asset_ids.is_empty() => {
            (None, None, Vec::new(), None, "text_prompt")
        }
        "first" if image_asset_ids.len() == 1 && video_asset_ids.is_empty() => (
            image_asset_ids.first().cloned(),
            None,
            Vec::new(),
            None,
            "first_frame",
        ),
        "first_last" if image_asset_ids.len() == 2 && video_asset_ids.is_empty() => (
            image_asset_ids.first().cloned(),
            image_asset_ids.get(1).cloned(),
            Vec::new(),
            None,
            "first_and_last_frames",
        ),
        "references" if !image_asset_ids.is_empty() && video_asset_ids.is_empty() => (
            None,
            None,
            image_asset_ids.clone(),
            None,
            "reference_images",
        ),
        "omni" if video_asset_ids.len() == 1 => (
            None,
            None,
            image_asset_ids.clone(),
            video_asset_ids.first().cloned(),
            if image_asset_ids.is_empty() {
                "reference_video"
            } else {
                "reference_video_with_images"
            },
        ),
        "text" | "first" | "first_last" | "references" | "omni" => {
            return Err(qicut_error(
                "INVALID_CANVAS_INPUT_MODE",
                format!(
                    "Canvas mode `{mode}` does not match its connected inputs; connect the required images or video, or select a matching mode"
                ),
            ));
        }
        _ => {
            return Err(qicut_error(
                "INVALID_CANVAS_INPUT_MODE",
                "mode must be text, first, first_last, references, or omni",
            ));
        }
    };

    let style_prefix =
        super::qicut_canvas_generation::qicut_canvas_material_prompt_prefix(&options, true, true)
            .map_err(|message| qicut_error("UNSUPPORTED_CANVAS_GENERATION_OPTION", message))?;
    let mut prompt = String::with_capacity(task.prompt.len() + style_prefix.len() + 2);
    if !style_prefix.is_empty() {
        prompt.push_str(&style_prefix);
        prompt.push_str("\n\n");
    }
    prompt.push_str(&task.prompt);
    if !note_context.is_empty() {
        prompt.push_str("\n\nCanvas notes:\n");
        prompt.push_str(&note_context.join("\n"));
    }
    if let Some(markup) = options.markup.as_deref() {
        prompt.push_str("\n\nAdditional visual instructions:\n");
        prompt.push_str(markup);
    }
    if prompt.trim().is_empty()
        || prompt.chars().count() > 8192
        || prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(qicut_error(
            "INVALID_GOOGLE_VIDEO_REQUEST",
            "combined Canvas prompt and note context must contain 1-8192 printable characters",
        ));
    }

    let aspect_ratio = options
        .aspect_ratio
        .as_deref()
        .map(str::trim)
        .map(str::to_owned);
    if aspect_ratio
        .as_deref()
        .is_some_and(|ratio| !matches!(ratio, "16:9" | "9:16"))
    {
        return Err(qicut_error(
            "INVALID_GOOGLE_VIDEO_REQUEST",
            "Gemini Omni aspect_ratio must be 16:9 or 9:16",
        ));
    }
    let duration_seconds = options.duration_us.map(|duration_us| {
        ((duration_us.saturating_add(500_000)) / 1_000_000).clamp(1, 600) as u32
    });
    let maximum_duration = if mode == "first_last" { 10 } else { 15 };
    if duration_seconds.is_some_and(|seconds| !(3..=maximum_duration).contains(&seconds)) {
        return Err(qicut_error(
            "INVALID_GOOGLE_VIDEO_REQUEST",
            format!("Canvas duration must round to 3-{maximum_duration} seconds for mode `{mode}`"),
        ));
    }
    let resolution = options
        .size
        .as_deref()
        .unwrap_or("720p")
        .trim()
        .to_ascii_lowercase();
    if !matches!(resolution.as_str(), "360p" | "720p" | "1080p" | "4k") {
        return Err(qicut_error(
            "INVALID_GOOGLE_VIDEO_REQUEST",
            "Canvas size must be 360p, 720p, 1080p, or 4k",
        ));
    }

    let request = QiCutGoogleVideoRequest {
        service_id: service_id.clone(),
        prompt: prompt.clone(),
        duration_seconds,
        aspect_ratio: aspect_ratio.clone(),
        resolution: resolution.clone(),
        first_frame_asset_id: first_frame_asset_id.clone(),
        last_frame_asset_id: last_frame_asset_id.clone(),
        reference_image_asset_ids: reference_image_asset_ids.clone(),
        reference_video_asset_id: reference_video_asset_id.clone(),
    };
    super::qicut_google_video::qicut_google_video_validate_request(&request)
        .map_err(|message| qicut_error("INVALID_GOOGLE_VIDEO_REQUEST", message))?;

    Ok(QiCutCanvasVideoPlan {
        service_id,
        model,
        prompt,
        duration_seconds,
        aspect_ratio,
        resolution,
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_video_asset_id,
        input_mode,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct QiCutCanvasFalVideoPlan {
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) prompt: String,
    pub(super) duration_seconds: u32,
    pub(super) aspect_ratio: Option<String>,
    pub(super) first_frame_asset_id: Option<String>,
    pub(super) last_frame_asset_id: Option<String>,
    pub(super) reference_image_asset_ids: Vec<String>,
    pub(super) reference_video_asset_id: Option<String>,
    pub(super) reference_audio_asset_id: Option<String>,
    pub(super) source_audio_duration_us: Option<u64>,
    pub(super) source_video_asset_id: Option<String>,
    pub(super) source_video_duration_us: Option<u64>,
    pub(super) input_mode: &'static str,
}

pub(super) fn qicut_prepare_canvas_fal_video_plan(
    project: &QiCutProject,
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    service_override: Option<String>,
    model_override: Option<String>,
) -> Result<QiCutCanvasFalVideoPlan, QiCutCanvasVideoGenerationError> {
    if task.media_kind != QiCutCanvasMediaKind::Video {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION",
            "canvas.generate_video executes video generation briefs only",
        ));
    }
    let options = task.options.clone().unwrap_or_default();
    if options.quality.is_some()
        || options.frames
        || options.frame_count.is_some()
        || options.frame_duration_ms.is_some()
        || options.format.is_some()
        || options.transparent
        || options.mask_asset_id.is_some()
        || options.voice.is_some()
        || options.camera.is_some()
    {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "Fal Canvas video does not support quality, frame-count, output-format, transparency, masks, provider voice selection, or camera options",
        ));
    }
    if options.count.is_some_and(|count| count != 1) {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_GENERATION_OPTION",
            "one Canvas video generation call creates one provider output; create separate nodes for additional clips",
        ));
    }
    let service_id = service_override
        .or_else(|| task.provider_id.clone())
        .unwrap_or_default();
    let service_id = service_id.trim().to_owned();
    if service_id.is_empty() || service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(qicut_error(
            "INVALID_GENERATION_REQUEST",
            "service_id is required or must contain 1-64 printable characters",
        ));
    }
    let model = model_override
        .or_else(|| task.model_id.clone())
        .unwrap_or_default();
    let model = model.trim().to_owned();
    let model_spec = super::qicut_fal_video::qicut_fal_video_model(&model);
    let clip_model = super::qicut_fal_video::qicut_fal_video_clip_model(&model);
    let speech_model = super::qicut_fal_video::qicut_fal_video_speech_model(&model);
    if model_spec.is_none() && clip_model.is_none() && speech_model.is_none() {
        return Err(qicut_error(
            "UNSUPPORTED_CANVAS_VIDEO_MODEL",
            format!("`{model}` is not in the supported Fal video model catalog"),
        ));
    }
    let model_name = model_spec
        .map(|candidate| candidate.name)
        .or_else(|| clip_model.map(|candidate| candidate.name))
        .or_else(|| speech_model.map(|candidate| candidate.name))
        .unwrap_or("Fal video model");

    let mut image_asset_ids = Vec::new();
    let mut video_asset_ids = Vec::new();
    let mut audio_asset_ids = Vec::new();
    let mut seen_assets = HashSet::new();
    let mut note_context = Vec::new();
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
                    "an incoming generation edge has no source node",
                )
            })?;
        match &source.kind {
            QiCutCanvasNodeKind::Asset { asset_id, .. } => {
                qicut_add_canvas_audio_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                    &mut audio_asset_ids,
                )?;
            }
            QiCutCanvasNodeKind::Generation { task: source_task } => {
                let asset_id = source_task.active_asset_id.as_deref().ok_or_else(|| {
                    qicut_error(
                        "UNRESOLVED_CANVAS_INPUT",
                        format!(
                            "incoming generation node `{}` has no active output",
                            source.id
                        ),
                    )
                })?;
                qicut_add_canvas_audio_video_input(
                    project,
                    asset_id,
                    &mut seen_assets,
                    &mut image_asset_ids,
                    &mut video_asset_ids,
                    &mut audio_asset_ids,
                )?;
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
                    "incoming Fal video-generation edges must come from registered image, video, or supported voice-reference audio assets, or notes",
                ));
            }
        }
    }
    if video_asset_ids.len() > 1 {
        return Err(qicut_error(
            "INVALID_CANVAS_INPUT",
            "Fal Canvas video modes accept at most one registered video input",
        ));
    }
    if audio_asset_ids.len() > 1 {
        return Err(qicut_error(
            "INVALID_CANVAS_INPUT",
            "Fal Seedance voice-reference mode accepts one registered audio asset",
        ));
    }
    let inferred_mode = if let Some(speech_model) = speech_model {
        match speech_model.source {
            super::qicut_fal_video::QiCutFalVideoSpeechSource::Picture => "talking_picture",
            super::qicut_fal_video::QiCutFalVideoSpeechSource::Clip => "lip_sync",
        }
    } else if clip_model.is_some() {
        "video_to_video"
    } else if !audio_asset_ids.is_empty() {
        "voice_reference"
    } else if !video_asset_ids.is_empty() {
        "omni"
    } else {
        match image_asset_ids.len() {
            0 => "text",
            1 => "first",
            2 => "first_last",
            _ => "references",
        }
    };
    let mode = options.mode.as_deref().unwrap_or(inferred_mode);
    if !audio_asset_ids.is_empty()
        && !matches!(mode, "voice_reference" | "talking_picture" | "lip_sync")
    {
        return Err(qicut_error(
            "INVALID_CANVAS_INPUT_MODE",
            "Fal audio inputs require `voice_reference`, `talking_picture`, or `lip_sync`, according to the selected model",
        ));
    }
    let (
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_video_asset_id,
        reference_audio_asset_id,
        source_video_asset_id,
        input_mode,
    ) = match mode {
        "text" if image_asset_ids.is_empty() && video_asset_ids.is_empty() => {
            (None, None, Vec::new(), None, None, None, "text_prompt")
        }
        "first" if image_asset_ids.len() == 1 && video_asset_ids.is_empty() => (
            image_asset_ids.first().cloned(),
            None,
            Vec::new(),
            None,
            None,
            None,
            "first_frame",
        ),
        "first_last" if image_asset_ids.len() == 2 && video_asset_ids.is_empty() => (
            image_asset_ids.first().cloned(),
            image_asset_ids.get(1).cloned(),
            Vec::new(),
            None,
            None,
            None,
            "first_and_last_frames",
        ),
        "references" if !image_asset_ids.is_empty() && video_asset_ids.is_empty() => (
            None,
            None,
            image_asset_ids.clone(),
            None,
            None,
            None,
            "reference_images",
        ),
        "omni" if video_asset_ids.len() == 1 && audio_asset_ids.is_empty() => (
            None,
            None,
            image_asset_ids.clone(),
            video_asset_ids.first().cloned(),
            None,
            None,
            if image_asset_ids.is_empty() {
                "reference_video"
            } else {
                "reference_video_with_images"
            },
        ),
        "talking_picture"
            if speech_model.is_some_and(|candidate| {
                candidate.source == super::qicut_fal_video::QiCutFalVideoSpeechSource::Picture
            }) && image_asset_ids.len() == 1
                && video_asset_ids.is_empty()
                && audio_asset_ids.len() == 1 =>
        {
            (
                image_asset_ids.first().cloned(),
                None,
                Vec::new(),
                None,
                audio_asset_ids.first().cloned(),
                None,
                "talking_picture",
            )
        }
        "lip_sync"
            if speech_model.is_some_and(|candidate| {
                candidate.source == super::qicut_fal_video::QiCutFalVideoSpeechSource::Clip
            }) && image_asset_ids.is_empty()
                && video_asset_ids.len() == 1
                && audio_asset_ids.len() == 1 =>
        {
            (
                None,
                None,
                Vec::new(),
                None,
                audio_asset_ids.first().cloned(),
                video_asset_ids.first().cloned(),
                "lip_sync",
            )
        }
        "voice_reference"
            if speech_model.is_none()
                && audio_asset_ids.len() == 1
                && (!image_asset_ids.is_empty() || !video_asset_ids.is_empty()) =>
        {
            (
                None,
                None,
                image_asset_ids.clone(),
                video_asset_ids.first().cloned(),
                audio_asset_ids.first().cloned(),
                None,
                "voice_reference",
            )
        }
        "video_to_video"
            if clip_model.is_some() && video_asset_ids.len() == 1 && audio_asset_ids.is_empty() =>
        {
            (
                None,
                None,
                image_asset_ids.clone(),
                None,
                None,
                video_asset_ids.first().cloned(),
                "video_to_video",
            )
        }
        "text" | "first" | "first_last" | "references" | "omni" | "voice_reference"
        | "video_to_video" | "talking_picture" | "lip_sync" => {
            return Err(qicut_error(
                "INVALID_CANVAS_INPUT_MODE",
                format!(
                    "Canvas mode `{mode}` does not match its connected inputs or is unsupported by Fal",
                ),
            ));
        }
        _ => {
            return Err(qicut_error(
                "INVALID_CANVAS_INPUT_MODE",
                "mode must be text, first, first_last, references, omni, voice_reference, video_to_video, talking_picture, or lip_sync for Fal video",
            ));
        }
    };
    let reference_image_limit = model_spec
        .map(|candidate| candidate.reference_image_limit)
        .or_else(|| clip_model.map(|candidate| candidate.max_reference_image_count))
        .unwrap_or(0);
    if reference_image_asset_ids.len() > reference_image_limit as usize {
        return Err(qicut_error(
            "INVALID_CANVAS_INPUT",
            format!("{model_name} accepts at most {reference_image_limit} Canvas reference images"),
        ));
    }

    let style_prefix =
        super::qicut_canvas_generation::qicut_canvas_material_prompt_prefix(&options, true, true)
            .map_err(|message| qicut_error("UNSUPPORTED_CANVAS_GENERATION_OPTION", message))?;
    let mut prompt = String::with_capacity(task.prompt.len() + style_prefix.len() + 2);
    if !style_prefix.is_empty() {
        prompt.push_str(&style_prefix);
        prompt.push_str("\n\n");
    }
    prompt.push_str(&task.prompt);
    if !note_context.is_empty() {
        prompt.push_str("\n\nCanvas notes:\n");
        prompt.push_str(&note_context.join("\n"));
    }
    if let Some(markup) = options.markup.as_deref() {
        prompt.push_str("\n\nAdditional visual instructions:\n");
        prompt.push_str(markup);
    }
    let source_video_duration_us = source_video_asset_id.as_deref().and_then(|asset_id| {
        project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .and_then(|asset| asset.duration_us)
    });
    let source_audio_duration_us = reference_audio_asset_id.as_deref().and_then(|asset_id| {
        project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .and_then(|asset| asset.duration_us)
    });
    let requested_duration_seconds = options.duration_us.map(|duration_us| {
        ((duration_us.saturating_add(500_000)) / 1_000_000).clamp(1, 600) as u32
    });
    let duration_seconds = if let Some(clip_model) = clip_model {
        use super::qicut_fal_video::QiCutFalVideoClipDurationPolicy;
        match clip_model.output_duration_policy {
            QiCutFalVideoClipDurationPolicy::PreserveSource => requested_duration_seconds
                .or_else(|| {
                    source_video_duration_us.map(|duration| {
                        duration.saturating_add(500_000).saturating_div(1_000_000) as u32
                    })
                })
                .unwrap_or(0),
            QiCutFalVideoClipDurationPolicy::Requested => requested_duration_seconds.unwrap_or(3),
            QiCutFalVideoClipDurationPolicy::FiveOrTenFromSource => requested_duration_seconds
                .unwrap_or_else(|| {
                    if source_video_duration_us.is_some_and(|duration| duration > 5_000_000) {
                        10
                    } else {
                        5
                    }
                }),
        }
    } else if speech_model.is_some() {
        requested_duration_seconds.unwrap_or_else(|| {
            source_audio_duration_us
                .map(|duration| duration.saturating_add(500_000) / 1_000_000)
                .unwrap_or(0) as u32
        })
    } else {
        requested_duration_seconds.unwrap_or_else(|| {
            model_spec
                .map(|candidate| candidate.min_duration_seconds)
                .unwrap_or(0)
        })
    };
    let aspect_ratio = options
        .aspect_ratio
        .as_deref()
        .map(str::trim)
        .map(str::to_owned);
    if let Some(requested_resolution) = options.size.as_deref() {
        let Some(model_resolution) = model_spec.and_then(|candidate| candidate.resolution) else {
            return Err(qicut_error(
                "UNSUPPORTED_CANVAS_GENERATION_OPTION",
                format!("{model_name} does not expose a resolution option"),
            ));
        };
        if !requested_resolution
            .trim()
            .eq_ignore_ascii_case(model_resolution)
        {
            return Err(qicut_error(
                "UNSUPPORTED_CANVAS_GENERATION_OPTION",
                format!("{model_name} always generates at {model_resolution}"),
            ));
        }
    }
    super::qicut_fal_video::qicut_fal_video_validate_request(
        &model,
        &prompt,
        duration_seconds,
        aspect_ratio.as_deref(),
        QiCutFalVideoInputProfile {
            has_first_frame: first_frame_asset_id.is_some(),
            has_last_frame: last_frame_asset_id.is_some(),
            reference_image_count: reference_image_asset_ids.len(),
            has_reference_video: reference_video_asset_id.is_some(),
            has_reference_audio: reference_audio_asset_id.is_some(),
            source_video_duration_us,
            source_audio_duration_us,
        },
    )
    .map_err(|message| qicut_error("INVALID_GENERATION_REQUEST", message))?;
    Ok(QiCutCanvasFalVideoPlan {
        service_id,
        model,
        prompt,
        duration_seconds,
        aspect_ratio,
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_video_asset_id,
        reference_audio_asset_id,
        source_audio_duration_us,
        source_video_asset_id,
        source_video_duration_us,
        input_mode,
    })
}

pub(super) fn qicut_canvas_fal_video_plan_matches(
    project: &QiCutProject,
    board: &QiCutCanvasBoard,
    node_id: &str,
    task: &QiCutCanvasGeneration,
    plan: &QiCutCanvasFalVideoPlan,
) -> Result<bool, QiCutCanvasVideoGenerationError> {
    let current = qicut_prepare_canvas_fal_video_plan(
        project,
        board,
        node_id,
        task,
        Some(plan.service_id.clone()),
        Some(plan.model.clone()),
    )?;
    Ok(current == *plan)
}

pub(super) fn qicut_canvas_fal_video_asset_matches(
    asset: &QiCutAsset,
    plan: &QiCutCanvasFalVideoPlan,
    job: &super::qicut_fal_video_jobs::QiCutFalVideoJob,
) -> bool {
    if asset.kind != QiCutAssetKind::Video
        || job.model != plan.model
        || job.service_id != plan.service_id
        || job.prompt != plan.prompt
        || job.duration_seconds != plan.duration_seconds
        || job.aspect_ratio != plan.aspect_ratio
        || job.first_frame_asset_id != plan.first_frame_asset_id
        || job.last_frame_asset_id != plan.last_frame_asset_id
        || job.reference_image_asset_ids != plan.reference_image_asset_ids
        || job.reference_video_asset_id != plan.reference_video_asset_id
        || job.reference_audio_asset_id != plan.reference_audio_asset_id
        || job.source_audio_duration_us != plan.source_audio_duration_us
        || job.source_video_asset_id != plan.source_video_asset_id
        || job.source_video_duration_us != plan.source_video_duration_us
        || job
            .canvas_target
            .as_ref()
            .is_none_or(|target| target.asset_id != asset.id)
        || job
            .imported_asset_id
            .as_deref()
            .is_some_and(|id| id != asset.id)
    {
        return false;
    }
    let Some(request_id) = job.request_id.as_deref() else {
        return false;
    };
    let Some(provenance) = asset.provenance.as_ref() else {
        return false;
    };
    if provenance.source != format!("fal://queue/{}/requests/{request_id}", job.endpoint) {
        return false;
    }
    let Some(generation) = provenance.generation.as_ref() else {
        return false;
    };
    if generation.provider != "Fal AI"
        || generation.model.as_deref() != Some(plan.model.as_str())
        || generation.prompt.as_deref() != Some(plan.prompt.as_str())
    {
        return false;
    }
    let parameters = &generation.parameters;
    let speech_source =
        super::qicut_fal_video::qicut_fal_video_speech_model(&plan.model).map(|model| model.source);
    let expected_audio_input_mode =
        plan.reference_audio_asset_id
            .as_ref()
            .map(|_| match speech_source {
                Some(super::qicut_fal_video::QiCutFalVideoSpeechSource::Picture) => {
                    "talking_picture"
                }
                Some(super::qicut_fal_video::QiCutFalVideoSpeechSource::Clip) => "lip_sync",
                None => "seedance_voice_reference",
            });
    let expected_video_input_mode = plan.source_video_asset_id.as_ref().map(|_| {
        if speech_source == Some(super::qicut_fal_video::QiCutFalVideoSpeechSource::Clip) {
            "lip_sync"
        } else {
            "video_to_video"
        }
    });
    if parameters.get("operation_id").map(String::as_str) != Some(job.operation_id.as_str())
        || parameters.get("request_id").map(String::as_str) != Some(request_id)
        || parameters.get("service_id").map(String::as_str) != Some(plan.service_id.as_str())
        || parameters.get("queue_endpoint").map(String::as_str) != Some(job.endpoint.as_str())
        || parameters.get("duration_seconds").map(String::as_str)
            != Some(plan.duration_seconds.to_string().as_str())
        || parameters.get("aspect_ratio").cloned() != plan.aspect_ratio
        || parameters.get("first_frame_asset_id").cloned() != plan.first_frame_asset_id
        || parameters.get("last_frame_asset_id").cloned() != plan.last_frame_asset_id
        || parameters.get("reference_video_asset_id").cloned() != plan.reference_video_asset_id
        || parameters.get("reference_audio_asset_id").cloned() != plan.reference_audio_asset_id
        || parameters.get("reference_audio_duration_us").cloned()
            != plan
                .source_audio_duration_us
                .map(|duration| duration.to_string())
        || parameters.get("audio_input_mode").map(String::as_str) != expected_audio_input_mode
        || parameters.get("source_video_asset_id").cloned() != plan.source_video_asset_id
        || parameters.get("source_video_duration_us").cloned()
            != plan
                .source_video_duration_us
                .map(|duration| duration.to_string())
        || parameters.get("video_input_mode").map(String::as_str) != expected_video_input_mode
    {
        return false;
    }
    (0..9).all(|index| {
        let key = format!("reference_image_asset_id_{}", index + 1);
        parameters.get(&key).cloned() == plan.reference_image_asset_ids.get(index).cloned()
    })
}

pub(super) fn qicut_canvas_video_asset_matches(
    asset: &QiCutAsset,
    plan: &QiCutCanvasVideoPlan,
) -> bool {
    if asset.kind != QiCutAssetKind::Video {
        return false;
    }
    let Some(provenance) = asset.provenance.as_ref() else {
        return false;
    };
    if provenance.source != "google://generativelanguage.googleapis.com/v1beta/interactions" {
        return false;
    }
    let Some(generation) = provenance.generation.as_ref() else {
        return false;
    };
    if generation.provider != "Google Gemini"
        || generation.model.as_deref() != Some(plan.model.as_str())
        || generation.prompt.as_deref() != Some(plan.prompt.as_str())
    {
        return false;
    }
    let parameters = &generation.parameters;
    let expected_duration = plan.duration_seconds.map(|seconds| seconds.to_string());
    let actual_duration = parameters.get("duration_seconds");
    if expected_duration
        .as_ref()
        .is_some_and(|expected| actual_duration != Some(expected))
        || actual_duration
            .and_then(|duration| duration.parse::<u32>().ok())
            .is_none_or(|duration| {
                let maximum = if plan.input_mode == "first_and_last_frames" {
                    10
                } else {
                    15
                };
                !(3..=maximum).contains(&duration)
            })
    {
        return false;
    }
    if parameters.get("resolution").map(String::as_str) != Some(plan.resolution.as_str())
        || parameters.get("input_mode").map(String::as_str) != Some(plan.input_mode)
    {
        return false;
    }
    if let Some(aspect_ratio) = &plan.aspect_ratio {
        if parameters.get("aspect_ratio") != Some(aspect_ratio) {
            return false;
        }
    } else if plan.reference_video_asset_id.is_some() {
        if parameters.get("aspect_ratio").map(String::as_str) != Some("preserve_reference_video") {
            return false;
        }
    } else if parameters
        .get("aspect_ratio")
        .is_none_or(|aspect_ratio| !matches!(aspect_ratio.as_str(), "16:9" | "9:16"))
    {
        return false;
    }
    !(plan
        .first_frame_asset_id
        .as_ref()
        .is_some_and(|asset_id| parameters.get("first_frame_asset_id") != Some(asset_id))
        || plan
            .last_frame_asset_id
            .as_ref()
            .is_some_and(|asset_id| parameters.get("last_frame_asset_id") != Some(asset_id))
        || (!plan.reference_image_asset_ids.is_empty()
            && parameters
                .get("reference_image_asset_ids")
                .map(String::as_str)
                != Some(plan.reference_image_asset_ids.join(",").as_str()))
        || plan
            .reference_video_asset_id
            .as_ref()
            .is_some_and(|asset_id| parameters.get("reference_video_asset_id") != Some(asset_id)))
}

pub(super) fn qicut_canvas_video_plan_matches(
    current_project: &QiCutProject,
    current_board: &QiCutCanvasBoard,
    node_id: &str,
    current_task: &QiCutCanvasGeneration,
    original_plan: &QiCutCanvasVideoPlan,
) -> Result<bool, QiCutCanvasVideoGenerationError> {
    let current_plan = qicut_prepare_canvas_video_plan(
        current_project,
        current_board,
        node_id,
        current_task,
        Some(original_plan.service_id.clone()),
        Some(original_plan.model.clone()),
    )?;
    Ok(current_plan == *original_plan)
}

fn qicut_add_canvas_video_input(
    project: &QiCutProject,
    asset_id: &str,
    seen_assets: &mut HashSet<String>,
    image_asset_ids: &mut Vec<String>,
    video_asset_ids: &mut Vec<String>,
) -> Result<(), QiCutCanvasVideoGenerationError> {
    if !seen_assets.insert(asset_id.to_owned()) {
        return Err(qicut_error(
            "DUPLICATE_CANVAS_INPUT",
            format!("asset `{asset_id}` is connected more than once"),
        ));
    }
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| {
            qicut_error(
                "NOT_FOUND",
                format!("Canvas input asset `{asset_id}` is not registered in the project"),
            )
        })?;
    match asset.kind {
        QiCutAssetKind::Image => image_asset_ids.push(asset_id.to_owned()),
        QiCutAssetKind::Video => video_asset_ids.push(asset_id.to_owned()),
        QiCutAssetKind::Audio => {
            return Err(qicut_error(
                "UNSUPPORTED_CANVAS_INPUT",
                "Canvas video generation does not accept audio-reference assets",
            ));
        }
    }
    Ok(())
}

fn qicut_add_canvas_audio_video_input(
    project: &QiCutProject,
    asset_id: &str,
    seen_assets: &mut HashSet<String>,
    image_asset_ids: &mut Vec<String>,
    video_asset_ids: &mut Vec<String>,
    audio_asset_ids: &mut Vec<String>,
) -> Result<(), QiCutCanvasVideoGenerationError> {
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| {
            qicut_error(
                "NOT_FOUND",
                format!("Canvas input asset `{asset_id}` is not registered in the project"),
            )
        })?;
    if asset.kind == QiCutAssetKind::Audio {
        if !seen_assets.insert(asset_id.to_owned()) {
            return Err(qicut_error(
                "DUPLICATE_CANVAS_INPUT",
                format!("asset `{asset_id}` is connected more than once"),
            ));
        }
        audio_asset_ids.push(asset_id.to_owned());
        return Ok(());
    }
    qicut_add_canvas_video_input(
        project,
        asset_id,
        seen_assets,
        image_asset_ids,
        video_asset_ids,
    )
}

fn qicut_error(code: &'static str, message: impl Into<String>) -> QiCutCanvasVideoGenerationError {
    QiCutCanvasVideoGenerationError {
        code,
        message: message.into(),
    }
}
