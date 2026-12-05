//! Direct Google Gemini image generation through QiCut's protected service layer.

use std::collections::HashSet;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use qicut_services::QiCutServiceStore;
use serde_json::{Value, json};

use super::qicut_google_video::{QiCutGoogleImageInput, qicut_google_prepare_image};

pub const QICUT_GOOGLE_IMAGE_JSON_LIMIT: u64 = 96 << 20;
const QICUT_GOOGLE_IMAGE_INLINE_BUDGET: usize = 120 << 20;
const QICUT_GOOGLE_IMAGE_OUTPUT_LIMIT: usize = 64 << 20;
const QICUT_GOOGLE_ONE_K_ONLY_MODEL: &str = "gemini-3.1-flash-lite-image";
const QICUT_GOOGLE_IMAGE_MODELS: &[QiCutGoogleImageModel] = &[
    QiCutGoogleImageModel {
        id: "gemini-3.1-flash-image",
        name: "Gemini 3.1 Flash Image",
        maximum_references: 14,
        maximum_size: "4k",
    },
    QiCutGoogleImageModel {
        id: "gemini-3-pro-image",
        name: "Nano Banana Pro",
        maximum_references: 14,
        maximum_size: "4k",
    },
    QiCutGoogleImageModel {
        id: QICUT_GOOGLE_ONE_K_ONLY_MODEL,
        name: "Gemini 3.1 Flash-Lite Image",
        maximum_references: 1,
        maximum_size: "1k",
    },
];

struct QiCutGoogleImageModel {
    id: &'static str,
    name: &'static str,
    maximum_references: usize,
    maximum_size: &'static str,
}

#[derive(Clone, Debug)]
pub struct QiCutGoogleImageRequest {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: Option<String>,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub reference_image_asset_ids: Vec<String>,
}

pub struct QiCutGoogleImageOutput {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub model: String,
    pub aspect_ratio: String,
    pub requested_size: String,
    pub effective_size: String,
    pub reference_image_asset_ids: Vec<String>,
}

pub fn qicut_google_image_models() -> Value {
    json!({
        "provider": "Google Gemini",
        "api_origin": "https://generativelanguage.googleapis.com",
        "aspect_ratios": ["16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3", "21:9"],
        "models": QICUT_GOOGLE_IMAGE_MODELS.iter().map(|model| json!({
            "id": model.id,
            "name": model.name,
            "maximum_reference_images": model.maximum_references,
            "sizes": if model.maximum_size == "1k" { vec!["1k"] } else { vec!["1k", "2k", "4k"] },
            "returns_transparency": false,
            "supports_mask_or_markup": false
        })).collect::<Vec<_>>(),
        "reference_image_limits": {
            "maximum_bytes_per_image": 33554432,
            "maximum_encoded_bytes_per_request": QICUT_GOOGLE_IMAGE_INLINE_BUDGET
        }
    })
}

pub fn qicut_google_image_validate_request(
    request: &QiCutGoogleImageRequest,
) -> Result<(), String> {
    if request.prompt.trim().is_empty()
        || request.prompt.chars().count() > 8192
        || request
            .prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("prompt must contain 1-8192 printable characters".to_owned());
    }
    let model = qicut_google_image_model(&request.model)
        .ok_or_else(|| format!("unsupported Google Gemini image model: {}", request.model))?;
    if request.reference_image_asset_ids.len() > model.maximum_references {
        return Err(format!(
            "{} accepts at most {} reference image(s)",
            model.name, model.maximum_references
        ));
    }
    let mut unique_asset_ids = HashSet::new();
    for asset_id in &request.reference_image_asset_ids {
        if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
            return Err(
                "reference image asset IDs must contain 1-128 printable characters".to_owned(),
            );
        }
        if !unique_asset_ids.insert(asset_id) {
            return Err(format!("duplicate reference image asset ID: {asset_id}"));
        }
    }
    if let Some(aspect_ratio) = request.aspect_ratio.as_deref()
        && !qicut_google_image_ratio_is_supported(aspect_ratio)
    {
        return Err(
            "aspect_ratio must be one of 16:9, 9:16, 1:1, 4:3, 3:4, 3:2, 2:3, or 21:9".to_owned(),
        );
    }
    if request
        .size
        .as_deref()
        .is_some_and(|size| !matches!(size.to_ascii_lowercase().as_str(), "1k" | "2k" | "4k"))
    {
        return Err("size must be 1k, 2k, or 4k".to_owned());
    }
    if request.quality.as_deref().is_some_and(|quality| {
        !matches!(
            quality.to_ascii_lowercase().as_str(),
            "low" | "medium" | "high" | "xhigh" | "max"
        )
    }) {
        return Err("quality must be low, medium, high, xhigh, or max".to_owned());
    }
    Ok(())
}

pub fn qicut_google_image_generate(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    services: &QiCutServiceStore,
    request: &QiCutGoogleImageRequest,
) -> Result<QiCutGoogleImageOutput, String> {
    qicut_google_image_validate_request(request)?;
    let model = qicut_google_image_model(&request.model)
        .ok_or_else(|| format!("unsupported Google Gemini image model: {}", request.model))?;
    let ratio = request.aspect_ratio.as_deref().unwrap_or("3:2").to_owned();
    let requested_size = request.size.as_deref().unwrap_or("1k").to_ascii_lowercase();
    let quality_requests_finer_size = request.quality.as_deref().is_some_and(|quality| {
        matches!(
            quality.to_ascii_lowercase().as_str(),
            "high" | "xhigh" | "max"
        )
    });
    let size_wanted = if requested_size != "1k" {
        requested_size.clone()
    } else if quality_requests_finer_size {
        "2k".to_owned()
    } else {
        "1k".to_owned()
    };
    let effective_size = if model.maximum_size == "1k" {
        "1k"
    } else {
        &size_wanted
    };
    let resolution = effective_size.to_ascii_uppercase();
    let mut images = Vec::with_capacity(request.reference_image_asset_ids.len());
    let mut encoded_bytes = 0usize;
    for asset_id in &request.reference_image_asset_ids {
        let image = qicut_google_prepare_image(
            store,
            project,
            asset_id,
            QICUT_GOOGLE_IMAGE_INLINE_BUDGET.saturating_sub(encoded_bytes),
        )?;
        encoded_bytes += qicut_google_image_encoded_size(&image);
        images.push(image);
    }
    let body = qicut_google_image_build_body(request, &images, &ratio, &resolution);
    let answer = super::qicut_google_video::qicut_google_provider_post_json(
        services,
        &request.service_id,
        &format!("/v1beta/models/{}:generateContent", request.model),
        &body,
        QICUT_GOOGLE_IMAGE_JSON_LIMIT,
        "image generation",
    )?;
    let (bytes, content_type) = qicut_google_image_result(&answer)?;
    if bytes.is_empty() || bytes.len() > QICUT_GOOGLE_IMAGE_OUTPUT_LIMIT {
        return Err("Google Gemini image must contain 1 byte to 64 MiB".to_owned());
    }
    Ok(QiCutGoogleImageOutput {
        bytes,
        content_type,
        model: request.model.clone(),
        aspect_ratio: ratio,
        requested_size,
        effective_size: effective_size.to_owned(),
        reference_image_asset_ids: request.reference_image_asset_ids.clone(),
    })
}

fn qicut_google_image_model(model_id: &str) -> Option<&'static QiCutGoogleImageModel> {
    QICUT_GOOGLE_IMAGE_MODELS
        .iter()
        .find(|model| model.id == model_id)
}

fn qicut_google_image_ratio_is_supported(ratio: &str) -> bool {
    matches!(
        ratio,
        "16:9" | "9:16" | "1:1" | "4:3" | "3:4" | "3:2" | "2:3" | "21:9"
    )
}

fn qicut_google_image_encoded_size(image: &QiCutGoogleImageInput) -> usize {
    format!("data:{};base64,", image.mime_type).len() + image.base64_data.len()
}

fn qicut_google_image_build_body(
    request: &QiCutGoogleImageRequest,
    images: &[QiCutGoogleImageInput],
    ratio: &str,
    resolution: &str,
) -> Value {
    let mut parts = Vec::with_capacity(images.len() + 1);
    parts.push(json!({ "text": request.prompt.as_str() }));
    parts.extend(images.iter().map(|image| {
        json!({
            "inline_data": {
                "mime_type": image.mime_type,
                "data": image.base64_data.as_str()
            }
        })
    }));
    json!({
        "contents": [{ "parts": parts }],
        "generationConfig": {
            "responseModalities": ["IMAGE"],
            "imageConfig": { "aspectRatio": ratio, "imageSize": resolution }
        }
    })
}

fn qicut_google_image_result(answer: &Value) -> Result<(Vec<u8>, String), String> {
    let parts = answer
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            let reason = answer
                .pointer("/promptFeedback/blockReason")
                .or_else(|| answer.pointer("/candidates/0/finishReason"))
                .and_then(Value::as_str)
                .unwrap_or("no image part");
            format!("Google Gemini returned no image ({reason})")
        })?;
    for part in parts {
        let image = part.get("inlineData").or_else(|| part.get("inline_data"));
        let Some(data) = image
            .and_then(|image| image.get("data"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let content_type = image
            .and_then(|image| image.get("mimeType").or_else(|| image.get("mime_type")))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            content_type.as_str(),
            "image/png" | "image/jpeg" | "image/webp"
        ) {
            return Err(format!(
                "Google Gemini returned an unsupported image type: {content_type}"
            ));
        }
        let bytes = STANDARD
            .decode(data)
            .map_err(|error| format!("Google Gemini returned invalid image data: {error}"))?;
        return Ok((bytes, content_type));
    }
    Err("Google Gemini returned no inline image data".to_owned())
}
