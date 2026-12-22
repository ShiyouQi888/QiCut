//! Volcengine Ark Seedance model rules, request construction, and task API.

use std::{collections::HashSet, fs, io::Cursor};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetKind, QiCutProject};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const QICUT_VOLCENGINE_VIDEO_ORIGIN: &str = "https://ark.cn-beijing.volces.com";
pub const QICUT_VOLCENGINE_VIDEO_OUTPUT_LIMIT: u64 = 200 << 20;
const QICUT_VOLCENGINE_VIDEO_JSON_LIMIT: u64 = 8 << 20;
const QICUT_VOLCENGINE_VIDEO_IMAGE_LIMIT: u64 = 32 << 20;
const QICUT_VOLCENGINE_VIDEO_AUDIO_LIMIT: usize = 15 << 20;
const QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET: usize = 48 << 20;
const QICUT_VOLCENGINE_VIDEO_PROMPT_LIMIT: usize = 8192;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutVolcengineVideoModel {
    pub id: &'static str,
    pub name: &'static str,
    pub minimum_duration_seconds: u32,
    pub maximum_duration_seconds: u32,
    pub reference_image_limit: u8,
    pub reference_audio_limit: u8,
    pub reference_audio_max_clip_duration_seconds: u32,
    pub reference_audio_total_duration_seconds: u32,
    pub reference_audio_requires_visual: bool,
    pub reference_video_limit: u8,
    pub reference_video_total_duration_seconds: u32,
    pub resolutions: &'static [&'static str],
    pub preserves_first_frame_ratio: bool,
}

const QICUT_VOLCENGINE_VIDEO_MODELS: &[QiCutVolcengineVideoModel] = &[
    QiCutVolcengineVideoModel {
        id: "doubao-seedance-2-0-fast-260128",
        name: "Seedance 2.0 Fast",
        minimum_duration_seconds: 4,
        maximum_duration_seconds: 15,
        reference_image_limit: 9,
        reference_audio_limit: 3,
        reference_audio_max_clip_duration_seconds: 15,
        reference_audio_total_duration_seconds: 15,
        reference_audio_requires_visual: true,
        reference_video_limit: 3,
        reference_video_total_duration_seconds: 15,
        resolutions: &["480p", "720p"],
        preserves_first_frame_ratio: false,
    },
    QiCutVolcengineVideoModel {
        id: "doubao-seedance-2-0-mini-260615",
        name: "Seedance 2.0 Mini",
        minimum_duration_seconds: 4,
        maximum_duration_seconds: 15,
        reference_image_limit: 9,
        reference_audio_limit: 3,
        reference_audio_max_clip_duration_seconds: 15,
        reference_audio_total_duration_seconds: 15,
        reference_audio_requires_visual: true,
        reference_video_limit: 3,
        reference_video_total_duration_seconds: 15,
        resolutions: &["480p", "720p"],
        preserves_first_frame_ratio: false,
    },
    QiCutVolcengineVideoModel {
        id: "doubao-seedance-2-0-260128",
        name: "Seedance 2.0",
        minimum_duration_seconds: 4,
        maximum_duration_seconds: 15,
        reference_image_limit: 9,
        reference_audio_limit: 3,
        reference_audio_max_clip_duration_seconds: 15,
        reference_audio_total_duration_seconds: 15,
        reference_audio_requires_visual: true,
        reference_video_limit: 3,
        reference_video_total_duration_seconds: 15,
        resolutions: &["480p", "720p", "1080p", "4K"],
        preserves_first_frame_ratio: false,
    },
    QiCutVolcengineVideoModel {
        id: "doubao-seedance-2-5-flash-261115",
        name: "Seedance 2.5 Flash",
        minimum_duration_seconds: 4,
        maximum_duration_seconds: 30,
        reference_image_limit: 10,
        reference_audio_limit: 5,
        reference_audio_max_clip_duration_seconds: 15,
        reference_audio_total_duration_seconds: 30,
        reference_audio_requires_visual: false,
        reference_video_limit: 5,
        reference_video_total_duration_seconds: 30,
        resolutions: &["480p", "720p"],
        preserves_first_frame_ratio: true,
    },
    QiCutVolcengineVideoModel {
        id: "doubao-seedance-2-5-260628",
        name: "Seedance 2.5",
        minimum_duration_seconds: 4,
        maximum_duration_seconds: 30,
        reference_image_limit: 30,
        reference_audio_limit: 10,
        reference_audio_max_clip_duration_seconds: 15,
        reference_audio_total_duration_seconds: 30,
        reference_audio_requires_visual: false,
        reference_video_limit: 10,
        reference_video_total_duration_seconds: 30,
        resolutions: &["480p", "720p", "1080p"],
        preserves_first_frame_ratio: true,
    },
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct QiCutVolcengineVideoPlan {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub duration_seconds: u32,
    pub aspect_ratio: String,
    pub resolution: String,
    pub first_frame_asset_id: Option<String>,
    pub last_frame_asset_id: Option<String>,
    pub reference_image_asset_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_audio_asset_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_video_ark_asset_ids: Vec<String>,
    /// SHA-256 fingerprints only. Public URLs can contain temporary access tokens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_video_url_sha256s: Vec<String>,
    pub provider_notes: Vec<String>,
}

pub struct QiCutVolcengineVideoPlanRequest<'a> {
    pub service_id: &'a str,
    pub model_id: &'a str,
    pub prompt: &'a str,
    pub duration_seconds: Option<u32>,
    pub aspect_ratio: Option<&'a str>,
    pub resolution: Option<&'a str>,
    pub first_frame_asset_id: Option<&'a str>,
    pub last_frame_asset_id: Option<&'a str>,
    pub reference_image_asset_ids: &'a [String],
    pub reference_audio_asset_ids: &'a [String],
    pub reference_video_ark_asset_ids: &'a [String],
    pub reference_video_urls: &'a [String],
}

#[derive(Clone, Debug, Deserialize)]
pub struct QiCutVolcengineVideoTaskStatus {
    pub status: String,
    pub error: Option<String>,
    pub video_url: Option<String>,
    pub duration_seconds: Option<f64>,
    pub completion_tokens: Option<u64>,
}

pub fn qicut_volcengine_video_model_id(model_id: &str) -> Option<&'static str> {
    let normalized = model_id.strip_prefix("volcengine/").unwrap_or(model_id);
    QICUT_VOLCENGINE_VIDEO_MODELS
        .iter()
        .find(|model| model.id == normalized)
        .map(|model| model.id)
}

pub fn qicut_volcengine_video_default_model_id() -> &'static str {
    QICUT_VOLCENGINE_VIDEO_MODELS[0].id
}
pub fn qicut_volcengine_video_models() -> Value {
    json!({
        "provider": "Volcengine Seedance",
        "api_origin": QICUT_VOLCENGINE_VIDEO_ORIGIN,
        "aspect_ratios": ["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"],
        "adaptive_aspect_ratio": "adaptive",
        "generates_audio": true,
        "supports_registered_image_frames_and_references": true,
        "supports_registered_audio_references": true,
        "supports_registered_video_references": false,
        "supports_ark_video_asset_references": true,
        "supports_public_video_url_references": true,
        "models": QICUT_VOLCENGINE_VIDEO_MODELS.iter().map(|model| json!({
            "id": model.id,
            "name": model.name,
            "duration_seconds": {"minimum": model.minimum_duration_seconds, "maximum": model.maximum_duration_seconds},
            "maximum_reference_images": model.reference_image_limit,
            "maximum_reference_audio": model.reference_audio_limit,
            "maximum_reference_audio_clip_duration_seconds": model.reference_audio_max_clip_duration_seconds,
            "reference_audio_total_duration_seconds": {
                "minimum_per_clip": 2,
                "maximum_total": model.reference_audio_total_duration_seconds
            },
            "reference_audio_requires_image": model.reference_audio_requires_visual,
            "reference_audio_requires_image_or_video": model.reference_audio_requires_visual,
            "reference_video_ark_asset_ids": {
                "maximum_count": model.reference_video_limit,
                "maximum_total_duration_seconds": model.reference_video_total_duration_seconds,
                "reference_kind": "Ark Asset API ID formatted as asset://<id>",
                "QiCut_project_asset_upload": false
            },
            "reference_video_urls": {
                "maximum_count": model.reference_video_limit,
                "maximum_url_bytes": super::qicut_openrouter_video::QICUT_OPENROUTER_REFERENCE_VIDEO_URL_BYTES_LIMIT,
                "maximum_total_bytes": super::qicut_openrouter_video::QICUT_OPENROUTER_REFERENCE_VIDEO_URL_TOTAL_BYTES_LIMIT,
                "persistent_storage": "SHA-256 fingerprints only"
            },
            "resolutions": model.resolutions,
            "first_frame_preserves_aspect_ratio": model.preserves_first_frame_ratio,
            "supports_first_and_last_frames": true,
            "supports_audio_reference": true,
            "supports_video_reference": true
        })).collect::<Vec<_>>(),
        "input_policy": {
            "prompt_characters": {"minimum": 1, "maximum": QICUT_VOLCENGINE_VIDEO_PROMPT_LIMIT},
            "reference_image_bytes_each": QICUT_VOLCENGINE_VIDEO_IMAGE_LIMIT,
            "reference_audio_bytes_each": QICUT_VOLCENGINE_VIDEO_AUDIO_LIMIT,
            "encoded_image_budget_bytes": QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET,
            "encoded_reference_media_budget_bytes": QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET,
            "automatic_submit_retry": false
        }
    })
}

pub fn qicut_volcengine_video_plan(
    request: QiCutVolcengineVideoPlanRequest<'_>,
) -> Result<QiCutVolcengineVideoPlan, String> {
    let QiCutVolcengineVideoPlanRequest {
        service_id,
        model_id,
        prompt,
        duration_seconds,
        aspect_ratio,
        resolution,
        first_frame_asset_id,
        last_frame_asset_id,
        reference_image_asset_ids,
        reference_audio_asset_ids,
        reference_video_ark_asset_ids,
        reference_video_urls,
    } = request;
    if service_id.trim().is_empty()
        || service_id.len() > 64
        || service_id.chars().any(char::is_control)
    {
        return Err("service_id must contain 1-64 printable characters".to_owned());
    }
    let model = QICUT_VOLCENGINE_VIDEO_MODELS
        .iter()
        .find(|model| model.id == model_id)
        .ok_or_else(|| format!("unsupported Volcengine Seedance model: {model_id}"))?;
    if prompt.trim().is_empty()
        || prompt.chars().count() > QICUT_VOLCENGINE_VIDEO_PROMPT_LIMIT
        || prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(format!(
            "prompt must contain 1-{} printable characters",
            QICUT_VOLCENGINE_VIDEO_PROMPT_LIMIT
        ));
    }
    if reference_image_asset_ids.len() > 30 {
        return Err("reference_image_asset_ids accepts at most 30 asset IDs".to_owned());
    }
    if reference_audio_asset_ids.len() > 10 {
        return Err("reference_audio_asset_ids accepts at most 10 asset IDs".to_owned());
    }
    if reference_video_ark_asset_ids.len() > 10 {
        return Err("reference_video_ark_asset_ids accepts at most 10 Ark asset IDs".to_owned());
    }
    let reference_video_urls =
        super::qicut_openrouter_video::qicut_openrouter_normalize_reference_video_urls(
            reference_video_urls,
        )?;
    let reference_video_url_sha256s =
        super::qicut_openrouter_video::qicut_openrouter_reference_video_url_sha256s(
            &reference_video_urls,
        )?;
    if reference_video_ark_asset_ids.iter().any(|id| {
        id.trim() != id || id.starts_with("asset://") || id.chars().any(char::is_whitespace)
    }) {
        return Err(
            "reference_video_ark_asset_ids must contain bare Ark Asset IDs without asset:// prefixes or whitespace"
                .to_owned(),
        );
    }
    let mut seen = HashSet::new();
    for id in reference_image_asset_ids
        .iter()
        .map(String::as_str)
        .chain(first_frame_asset_id)
        .chain(last_frame_asset_id)
        .chain(reference_audio_asset_ids.iter().map(String::as_str))
        .chain(reference_video_ark_asset_ids.iter().map(String::as_str))
    {
        if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
            return Err("reference asset IDs must contain 1-128 printable characters".to_owned());
        }
        if !seen.insert(id) {
            return Err(format!("duplicate reference asset ID: {id}"));
        }
    }
    if last_frame_asset_id.is_some() && first_frame_asset_id.is_none() {
        return Err("last_frame_asset_id requires first_frame_asset_id".to_owned());
    }
    if first_frame_asset_id.is_some()
        && (!reference_video_ark_asset_ids.is_empty() || !reference_video_urls.is_empty())
    {
        return Err(
            "reference video inputs cannot be combined with first_frame_asset_id or last_frame_asset_id"
                .to_owned(),
        );
    }
    let video_reference_count = reference_video_ark_asset_ids.len() + reference_video_urls.len();
    if video_reference_count > model.reference_video_limit as usize {
        return Err(format!(
            "{} accepts at most {} combined Ark Asset ID and public URL video references",
            model.name, model.reference_video_limit
        ));
    }
    let mut provider_notes = Vec::new();
    let frame_mode = first_frame_asset_id.is_some();
    let mut references = reference_image_asset_ids.to_vec();
    if frame_mode && !references.is_empty() {
        references.clear();
        provider_notes.push(
            "Seedance uses first/last frames instead of simultaneous reference images.".to_owned(),
        );
    }
    if references.len() > model.reference_image_limit as usize {
        references.truncate(model.reference_image_limit as usize);
        provider_notes.push(format!(
            "{} accepts at most {} reference images; excess references were omitted.",
            model.name, model.reference_image_limit
        ));
    }
    if reference_audio_asset_ids.len() > model.reference_audio_limit as usize {
        return Err(format!(
            "{} accepts at most {} reference audio clips",
            model.name, model.reference_audio_limit
        ));
    }
    if model.reference_audio_requires_visual
        && !reference_audio_asset_ids.is_empty()
        && !frame_mode
        && references.is_empty()
        && reference_video_ark_asset_ids.is_empty()
        && reference_video_urls.is_empty()
    {
        return Err(format!(
            "{} requires at least one image frame, reference image, or reference video alongside reference audio",
            model.name
        ));
    }

    let requested_duration = duration_seconds.unwrap_or(5);
    let duration_seconds = requested_duration.clamp(
        model.minimum_duration_seconds,
        model.maximum_duration_seconds,
    );
    if duration_seconds != requested_duration {
        provider_notes.push(format!(
            "{} makes {}–{} second clips; duration was adjusted to {} seconds.",
            model.name,
            model.minimum_duration_seconds,
            model.maximum_duration_seconds,
            duration_seconds
        ));
    }
    let asked_ratio = aspect_ratio.unwrap_or("adaptive");
    if !matches!(
        asked_ratio,
        "adaptive" | "21:9" | "16:9" | "4:3" | "1:1" | "3:4" | "9:16"
    ) {
        return Err("aspect_ratio must be adaptive, 21:9, 16:9, 4:3, 1:1, 3:4, or 9:16".to_owned());
    }
    let aspect_ratio = if model.preserves_first_frame_ratio && frame_mode {
        if asked_ratio != "adaptive" {
            provider_notes.push(format!(
                "{} preserves the first-frame aspect ratio; the requested {asked_ratio} ratio was not sent.",
                model.name
            ));
        }
        "adaptive"
    } else {
        asked_ratio
    };
    let requested_resolution =
        qicut_volcengine_video_resolution_label(resolution.unwrap_or("720p"))?;
    let chosen_resolution = model
        .resolutions
        .iter()
        .min_by_key(|candidate| {
            let current = qicut_volcengine_video_resolution_lines(candidate);
            let wanted = qicut_volcengine_video_resolution_lines(&requested_resolution);
            (current.abs_diff(wanted), std::cmp::Reverse(current))
        })
        .copied()
        .ok_or_else(|| "Seedance model has no output resolution".to_owned())?;
    if requested_resolution != chosen_resolution {
        provider_notes.push(format!(
            "{} supports {}; using {chosen_resolution} instead of {requested_resolution}.",
            model.name,
            model.resolutions.join(", ")
        ));
    }

    Ok(QiCutVolcengineVideoPlan {
        service_id: service_id.to_owned(),
        model: model.id.to_owned(),
        prompt: prompt.to_owned(),
        duration_seconds,
        aspect_ratio: aspect_ratio.to_owned(),
        resolution: chosen_resolution.to_owned(),
        first_frame_asset_id: first_frame_asset_id.map(str::to_owned),
        last_frame_asset_id: last_frame_asset_id.map(str::to_owned),
        reference_image_asset_ids: references,
        reference_audio_asset_ids: reference_audio_asset_ids.to_vec(),
        reference_video_ark_asset_ids: reference_video_ark_asset_ids.to_vec(),
        reference_video_url_sha256s,
        provider_notes,
    })
}

pub fn qicut_volcengine_video_submit(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    services: &QiCutServiceStore,
    plan: &QiCutVolcengineVideoPlan,
    reference_video_urls: &[String],
) -> Result<String, String> {
    let reference_video_urls =
        super::qicut_openrouter_video::qicut_openrouter_normalize_reference_video_urls(
            reference_video_urls,
        )?;
    let reference_video_url_sha256s =
        super::qicut_openrouter_video::qicut_openrouter_reference_video_url_sha256s(
            &reference_video_urls,
        )?;
    if reference_video_url_sha256s != plan.reference_video_url_sha256s {
        return Err("reference video URLs do not match the reserved Seedance request".to_owned());
    }
    let mut content = vec![json!({"type": "text", "text": plan.prompt})];
    let mut inline_bytes = 0usize;
    for (asset_id, role) in plan
        .first_frame_asset_id
        .as_deref()
        .map(|id| (id, "first_frame"))
        .into_iter()
        .chain(
            plan.last_frame_asset_id
                .as_deref()
                .map(|id| (id, "last_frame")),
        )
        .chain(
            plan.reference_image_asset_ids
                .iter()
                .map(|id| (id.as_str(), "reference_image")),
        )
    {
        let (_mime_type, data_uri, encoded_size) =
            qicut_volcengine_video_image_data_uri(store, project, asset_id)?;
        inline_bytes = inline_bytes
            .checked_add(encoded_size)
            .ok_or_else(|| "Seedance inline image request size overflow".to_owned())?;
        if inline_bytes > QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET {
            return Err(
                "Seedance reference images exceed QiCut's 48 MiB encoded input limit".to_owned(),
            );
        }
        content.push(json!({
            "type": "image_url",
            "image_url": {"url": data_uri},
            "role": role
        }));
    }
    for asset_id in &plan.reference_video_ark_asset_ids {
        content.push(json!({
            "type": "video_url",
            "video_url": {"url": format!("asset://{asset_id}")},
            "role": "reference_video"
        }));
    }
    for url in &reference_video_urls {
        content.push(json!({
            "type": "video_url",
            "video_url": {"url": url},
            "role": "reference_video"
        }));
    }
    let audio_data_uris = qicut_volcengine_video_audio_data_uris(
        store,
        project,
        plan,
        QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET.saturating_sub(inline_bytes),
    )?;
    for data_uri in audio_data_uris {
        content.push(json!({
            "type": "audio_url",
            "audio_url": {"url": data_uri},
            "role": "reference_audio"
        }));
    }
    let provider_resolution = if plan.resolution == "4K" {
        "4k"
    } else {
        plan.resolution.as_str()
    };
    let body = json!({
        "model": plan.model,
        "content": content,
        "resolution": provider_resolution,
        "ratio": plan.aspect_ratio,
        "duration": plan.duration_seconds,
        "generate_audio": true,
        "watermark": false
    });
    let body = serde_json::to_vec(&body)
        .map_err(|error| format!("Seedance request could not be serialized: {error}"))?;
    if body.len() > QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET + (80 << 10) {
        return Err(
            "Seedance request exceeds QiCut's bounded reference-media request size".to_owned(),
        );
    }
    let headers = [
        ("Accept".to_owned(), "application/json".to_owned()),
        ("Authorization".to_owned(), "Bearer {key}".to_owned()),
    ];
    let response = services
        .call_fixed_origin_bounded(
            &plan.service_id,
            QICUT_VOLCENGINE_VIDEO_ORIGIN,
            QiCutServiceRequest {
                method: "POST",
                path: "/api/v3/contents/generations/tasks",
                headers: &headers,
                content_type: Some("application/json"),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_VOLCENGINE_VIDEO_JSON_LIMIT,
        )
        .map_err(|error| format!("Volcengine Seedance submission failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Volcengine Seedance returned HTTP {}; inspect provider usage before retrying",
            response.status
        ));
    }
    let content_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if content_type != "application/json" {
        return Err(format!(
            "Volcengine Seedance submission response is not JSON ({content_type}); inspect provider usage before retrying"
        ));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Volcengine Seedance submission JSON is invalid: {error}"))?;
    let task_id = answer
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| qicut_volcengine_video_task_id_is_valid(id))
        .ok_or_else(|| {
            "Volcengine Seedance accepted no valid task ID; inspect provider usage before retrying"
                .to_owned()
        })?;
    Ok(task_id.to_owned())
}

pub fn qicut_volcengine_video_validate_assets(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    plan: &QiCutVolcengineVideoPlan,
) -> Result<(), String> {
    if !qicut_volcengine_video_plan_is_valid(plan) {
        return Err("Seedance generation plan is invalid".to_owned());
    }
    let mut inline_bytes = 0usize;
    for asset_id in plan
        .first_frame_asset_id
        .iter()
        .chain(plan.last_frame_asset_id.iter())
        .chain(plan.reference_image_asset_ids.iter())
    {
        let (_, _, encoded_size) = qicut_volcengine_video_image_data_uri(store, project, asset_id)?;
        inline_bytes = inline_bytes
            .checked_add(encoded_size)
            .ok_or_else(|| "Seedance inline image request size overflow".to_owned())?;
        if inline_bytes > QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET {
            return Err(
                "Seedance reference images exceed QiCut's 48 MiB encoded input limit".to_owned(),
            );
        }
    }
    qicut_volcengine_video_audio_data_uris(
        store,
        project,
        plan,
        QICUT_VOLCENGINE_VIDEO_INLINE_BUDGET.saturating_sub(inline_bytes),
    )?;
    Ok(())
}

fn qicut_volcengine_video_audio_data_uris(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    plan: &QiCutVolcengineVideoPlan,
    mut remaining_budget: usize,
) -> Result<Vec<String>, String> {
    let model = QICUT_VOLCENGINE_VIDEO_MODELS
        .iter()
        .find(|model| model.id == plan.model)
        .ok_or_else(|| format!("unsupported Volcengine Seedance model: {}", plan.model))?;
    if plan.reference_audio_asset_ids.len() > model.reference_audio_limit as usize {
        return Err(format!(
            "{} accepts at most {} reference audio clips",
            model.name, model.reference_audio_limit
        ));
    }
    let max_clip_duration_us = u64::from(model.reference_audio_max_clip_duration_seconds)
        .checked_mul(1_000_000)
        .ok_or_else(|| "Seedance reference audio duration limit overflow".to_owned())?;
    let max_total_duration_us = u64::from(model.reference_audio_total_duration_seconds)
        .checked_mul(1_000_000)
        .ok_or_else(|| "Seedance reference audio duration limit overflow".to_owned())?;
    let mut total_duration_us = 0u64;
    for asset_id in &plan.reference_audio_asset_ids {
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .ok_or_else(|| {
                format!("reference audio {asset_id} is not registered in this project")
            })?;
        let duration_us = asset.duration_us.ok_or_else(|| {
            format!(
                "reference audio {asset_id} must have a known duration; refresh its media probe"
            )
        })?;
        if !(2_000_000..=max_clip_duration_us).contains(&duration_us) {
            return Err(format!(
                "reference audio {asset_id} must be 2-{} seconds long",
                model.reference_audio_max_clip_duration_seconds
            ));
        }
        total_duration_us = total_duration_us
            .checked_add(duration_us)
            .ok_or_else(|| "Seedance reference audio duration overflow".to_owned())?;
        if total_duration_us > max_total_duration_us {
            return Err(format!(
                "{} reference audio clips may total no more than {} seconds",
                model.name, model.reference_audio_total_duration_seconds
            ));
        }
    }
    if model.reference_audio_requires_visual
        && !plan.reference_audio_asset_ids.is_empty()
        && plan.first_frame_asset_id.is_none()
        && plan.reference_image_asset_ids.is_empty()
        && plan.reference_video_ark_asset_ids.is_empty()
        && plan.reference_video_url_sha256s.is_empty()
    {
        return Err(format!(
            "{} requires at least one image frame, reference image, or reference video alongside reference audio",
            model.name
        ));
    }

    let mut data_uris = Vec::with_capacity(plan.reference_audio_asset_ids.len());
    for asset_id in &plan.reference_audio_asset_ids {
        let data_uri = super::qicut_video_references::qicut_prepare_registered_audio_reference(
            store,
            project,
            asset_id,
            QICUT_VOLCENGINE_VIDEO_AUDIO_LIMIT,
            remaining_budget,
        )?;
        if !data_uri.starts_with("data:audio/wav;base64,")
            && !data_uri.starts_with("data:audio/mpeg;base64,")
        {
            return Err(format!(
                "Seedance reference audio {asset_id} must be WAV or MP3"
            ));
        }
        remaining_budget = remaining_budget
            .checked_sub(data_uri.len())
            .ok_or_else(|| {
                "Seedance reference audio exceeds the encoded request budget".to_owned()
            })?;
        data_uris.push(data_uri);
    }
    Ok(data_uris)
}

pub fn qicut_volcengine_video_status(
    services: &QiCutServiceStore,
    service_id: &str,
    task_id: &str,
) -> Result<QiCutVolcengineVideoTaskStatus, String> {
    if !qicut_volcengine_video_task_id_is_valid(task_id) {
        return Err("Volcengine task ID is invalid".to_owned());
    }
    let path = format!("/api/v3/contents/generations/tasks/{task_id}");
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_VOLCENGINE_VIDEO_ORIGIN,
            QiCutServiceRequest {
                method: "GET",
                path: &path,
                headers: &[],
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_VOLCENGINE_VIDEO_JSON_LIMIT,
        )
        .map_err(|error| format!("Volcengine Seedance status request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Volcengine Seedance status returned HTTP {}",
            response.status
        ));
    }
    let content_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if content_type != "application/json" {
        return Err(format!(
            "Volcengine Seedance status response is not JSON ({content_type})"
        ));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Volcengine Seedance status JSON is invalid: {error}"))?;
    let response_id = answer.get("id").and_then(Value::as_str).unwrap_or(task_id);
    if response_id != task_id {
        return Err("Volcengine status response task ID does not match the journal".to_owned());
    }
    let status = answer
        .get("status")
        .and_then(Value::as_str)
        .filter(|status| {
            matches!(
                *status,
                "queued" | "pending" | "running" | "succeeded" | "failed" | "expired" | "cancelled"
            )
        })
        .ok_or_else(|| "Volcengine Seedance returned an unknown task state".to_owned())?;
    let error = answer
        .pointer("/error/message")
        .and_then(Value::as_str)
        .map(qicut_volcengine_video_sanitize_error);
    let video_url = answer
        .pointer("/content/video_url")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if status == "succeeded" && video_url.is_none() {
        return Err("Volcengine Seedance succeeded but returned no video URL".to_owned());
    }
    let duration_seconds = answer
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|duration| duration.is_finite() && *duration > 0.0 && *duration <= 180.0);
    let completion_tokens = answer
        .pointer("/usage/completion_tokens")
        .and_then(Value::as_u64);
    Ok(QiCutVolcengineVideoTaskStatus {
        status: status.to_owned(),
        error,
        video_url,
        duration_seconds,
        completion_tokens,
    })
}

fn qicut_volcengine_video_sanitize_error(message: &str) -> String {
    message
        .split_whitespace()
        .filter(|part| !part.contains("://"))
        .map(|part| {
            part.chars()
                .filter(|character| !character.is_control())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(1000)
        .collect()
}

fn qicut_volcengine_video_image_data_uri(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
) -> Result<(&'static str, String, usize), String> {
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| format!("reference image {asset_id} is not registered in this project"))?;
    if asset.kind != QiCutAssetKind::Image {
        return Err(format!("reference asset {asset_id} is not an image"));
    }
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("cannot resolve reference image {asset_id}: {error}"))?;
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot inspect reference image {asset_id}: {error}"))?;
    if !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > QICUT_VOLCENGINE_VIDEO_IMAGE_LIMIT
    {
        return Err(format!(
            "reference image {asset_id} must be a regular file between 1 byte and 32 MiB"
        ));
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("cannot read reference image {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > QICUT_VOLCENGINE_VIDEO_IMAGE_LIMIT {
        return Err(format!(
            "reference image {asset_id} exceeds the 32 MiB limit"
        ));
    }
    let image_format = image::guess_format(&bytes).map_err(|error| {
        format!("reference image {asset_id} has an invalid image header: {error}")
    })?;
    let mime_type = match image_format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::WebP => "image/webp",
        _ => {
            return Err(format!(
                "reference image {asset_id} must be PNG, JPEG, or WebP"
            ));
        }
    };
    let reader = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|error| format!("reference image {asset_id} has an invalid header: {error}"))?;
    let (width, height) = reader.into_dimensions().map_err(|error| {
        format!("reference image {asset_id} dimensions are unreadable: {error}")
    })?;
    if width == 0
        || height == 0
        || width > 16_384
        || height > 16_384
        || u64::from(width) * u64::from(height) > 100_000_000
    {
        return Err(format!(
            "reference image {asset_id} exceeds QiCut image dimension limits"
        ));
    }
    let encoded = STANDARD.encode(bytes);
    let uri = format!("data:{mime_type};base64,{encoded}");
    let size = uri.len();
    Ok((mime_type, uri, size))
}

fn qicut_volcengine_video_resolution_label(value: &str) -> Result<String, String> {
    let normalized = value.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "360p" => Ok("360p".to_owned()),
        "480p" => Ok("480p".to_owned()),
        "720p" => Ok("720p".to_owned()),
        "768p" => Ok("768p".to_owned()),
        "1080p" => Ok("1080p".to_owned()),
        "2k" => Ok("2K".to_owned()),
        "4k" => Ok("4K".to_owned()),
        _ => Err("resolution must be 360p, 480p, 720p, 768p, 1080p, 2K, or 4K".to_owned()),
    }
}

fn qicut_volcengine_video_resolution_lines(value: &str) -> u16 {
    match value {
        "360p" => 360,
        "480p" => 480,
        "720p" => 720,
        "768p" => 768,
        "1080p" => 1080,
        "2K" => 1440,
        "4K" => 2160,
        _ => 720,
    }
}

pub fn qicut_volcengine_video_task_id_is_valid(task_id: &str) -> bool {
    !task_id.is_empty()
        && task_id.len() <= 256
        && task_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn qicut_volcengine_video_resolution_is_supported(plan: &QiCutVolcengineVideoPlan) -> bool {
    QICUT_VOLCENGINE_VIDEO_MODELS
        .iter()
        .find(|model| model.id == plan.model)
        .is_some_and(|model| model.resolutions.contains(&plan.resolution.as_str()))
}

pub fn qicut_volcengine_video_plan_is_valid(plan: &QiCutVolcengineVideoPlan) -> bool {
    let Some(model) = QICUT_VOLCENGINE_VIDEO_MODELS
        .iter()
        .find(|model| model.id == plan.model)
    else {
        return false;
    };
    let valid_id = |value: &str, maximum: usize| {
        !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
    };
    let frame_mode = plan.first_frame_asset_id.is_some();
    valid_id(&plan.service_id, 64)
        && !plan.prompt.trim().is_empty()
        && plan.prompt.chars().count() <= QICUT_VOLCENGINE_VIDEO_PROMPT_LIMIT
        && !plan
            .prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
        && (model.minimum_duration_seconds..=model.maximum_duration_seconds)
            .contains(&plan.duration_seconds)
        && qicut_volcengine_video_resolution_is_supported(plan)
        && matches!(
            plan.aspect_ratio.as_str(),
            "adaptive" | "21:9" | "16:9" | "4:3" | "1:1" | "3:4" | "9:16"
        )
        && (!model.preserves_first_frame_ratio || !frame_mode || plan.aspect_ratio == "adaptive")
        && (plan.last_frame_asset_id.is_none() || frame_mode)
        && (!frame_mode || plan.reference_image_asset_ids.is_empty())
        && (!frame_mode
            || (plan.reference_video_ark_asset_ids.is_empty()
                && plan.reference_video_url_sha256s.is_empty()))
        && plan.reference_image_asset_ids.len() <= model.reference_image_limit as usize
        && plan.reference_audio_asset_ids.len() <= model.reference_audio_limit as usize
        && plan.reference_video_ark_asset_ids.len() + plan.reference_video_url_sha256s.len()
            <= model.reference_video_limit as usize
        && plan
            .reference_video_ark_asset_ids
            .iter()
            .all(|id| !id.starts_with("asset://") && !id.chars().any(char::is_whitespace))
        && plan
            .reference_video_url_sha256s
            .iter()
            .all(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
        && plan
            .reference_video_url_sha256s
            .iter()
            .collect::<HashSet<_>>()
            .len()
            == plan.reference_video_url_sha256s.len()
        && plan
            .first_frame_asset_id
            .iter()
            .chain(plan.last_frame_asset_id.iter())
            .chain(plan.reference_image_asset_ids.iter())
            .chain(plan.reference_audio_asset_ids.iter())
            .chain(plan.reference_video_ark_asset_ids.iter())
            .all(|id| valid_id(id, 128))
        && (!model.reference_audio_requires_visual
            || plan.reference_audio_asset_ids.is_empty()
            || frame_mode
            || !plan.reference_image_asset_ids.is_empty()
            || !plan.reference_video_ark_asset_ids.is_empty()
            || !plan.reference_video_url_sha256s.is_empty())
        && {
            let mut references = HashSet::new();
            plan.first_frame_asset_id
                .iter()
                .chain(plan.last_frame_asset_id.iter())
                .chain(plan.reference_image_asset_ids.iter())
                .chain(plan.reference_audio_asset_ids.iter())
                .chain(plan.reference_video_ark_asset_ids.iter())
                .all(|asset_id| references.insert(asset_id))
        }
        && plan.provider_notes.len() <= 8
        && plan
            .provider_notes
            .iter()
            .all(|note| note.len() <= 512 && !note.chars().any(char::is_control))
}
