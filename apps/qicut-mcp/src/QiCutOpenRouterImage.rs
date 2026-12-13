//! OpenRouter image model rules, request planning, and bounded QiCut image import payloads.

use std::collections::{BTreeMap, HashSet};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};

const QICUT_OPENROUTER_IMAGE_PROMPT_LIMIT: usize = 8192;
const QICUT_OPENROUTER_IMAGE_RESPONSE_LIMIT: u64 = 96 << 20;
const QICUT_OPENROUTER_IMAGE_OUTPUT_LIMIT: usize = 64 << 20;
const QICUT_OPENROUTER_IMAGE_INLINE_BUDGET: usize = 66 << 20;
const QICUT_OPENROUTER_IMAGE_ORIGIN: &str = "https://openrouter.ai";
const QICUT_OPENROUTER_IMAGE_MODELS: &[QiCutOpenRouterImageModel] = &[
    QiCutOpenRouterImageModel {
        id: "openai/gpt-image-2.6-flare",
        name: "GPT Image 2.6 Flare",
        references: 16,
        sizes: &["1k", "2k", "4k"],
        quality: true,
        transparent: true,
        exact_pixels: true,
    },
    QiCutOpenRouterImageModel {
        id: "openai/gpt-image-2.6-sunburst",
        name: "GPT Image 2.6 Sunburst",
        references: 16,
        sizes: &["1k", "2k", "4k"],
        quality: true,
        transparent: true,
        exact_pixels: true,
    },
    QiCutOpenRouterImageModel {
        id: "openai/gpt-image-2.5-flare",
        name: "GPT Image 2.5 Flare",
        references: 16,
        sizes: &["1k", "2k", "4k"],
        quality: true,
        transparent: true,
        exact_pixels: true,
    },
    QiCutOpenRouterImageModel {
        id: "openai/gpt-image-2.5-sunburst",
        name: "GPT Image 2.5 Sunburst",
        references: 16,
        sizes: &["1k", "2k", "4k"],
        quality: true,
        transparent: true,
        exact_pixels: true,
    },
    QiCutOpenRouterImageModel {
        id: "google/gemini-nano-banana-2.1",
        name: "Nano Banana 2.1",
        references: 14,
        sizes: &["1k", "2k", "4k"],
        quality: false,
        transparent: false,
        exact_pixels: false,
    },
    QiCutOpenRouterImageModel {
        id: "google/gemini-3-pro-image",
        name: "Nano Banana Pro",
        references: 14,
        sizes: &["1k", "2k", "4k"],
        quality: false,
        transparent: false,
        exact_pixels: false,
    },
    QiCutOpenRouterImageModel {
        id: "bytedance-seed/seedream-5-0-pro",
        name: "Seedream 5.0 Pro",
        references: 14,
        sizes: &["1k", "2k"],
        quality: false,
        transparent: false,
        exact_pixels: false,
    },
    QiCutOpenRouterImageModel {
        id: "black-forest-labs/flux-3-image",
        name: "FLUX.3",
        references: 10,
        sizes: &["1k", "2k", "4k"],
        quality: false,
        transparent: false,
        exact_pixels: false,
    },
];

#[derive(Clone, Copy)]
struct QiCutOpenRouterImageModel {
    id: &'static str,
    name: &'static str,
    references: usize,
    sizes: &'static [&'static str],
    quality: bool,
    transparent: bool,
    exact_pixels: bool,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenRouterImageRequest {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: Option<String>,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub transparent: bool,
    pub reference_image_asset_ids: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenRouterImagePlan {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: String,
    pub effective_size: String,
    pub quality_sent: Option<String>,
    pub transparent_sent: bool,
    pub reference_image_asset_ids: Vec<String>,
    pub provenance_parameters: BTreeMap<String, String>,
    pub provider_notes: Vec<String>,
    exact_pixels: bool,
}

pub struct QiCutOpenRouterImageOutput {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub plan: QiCutOpenRouterImagePlan,
    pub reported_cost_usd: Option<f64>,
}

pub fn qicut_openrouter_image_models() -> Value {
    json!({
        "provider": "OpenRouter",
        "api_origin": QICUT_OPENROUTER_IMAGE_ORIGIN,
        "aspect_ratios": ["16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3", "21:9"],
        "output_formats": ["png"],
        "models": QICUT_OPENROUTER_IMAGE_MODELS.iter().map(|model| json!({
            "id": model.id,
            "name": model.name,
            "maximum_reference_images": model.references,
            "sizes": model.sizes,
            "quality_options": if model.quality { vec!["low", "medium", "high", "xhigh", "max"] } else { Vec::<&str>::new() },
            "supports_transparency": model.transparent,
            "supports_mask_or_markup": false
        })).collect::<Vec<_>>(),
        "input_policy": {
            "prompt_characters": {"minimum": 1, "maximum": QICUT_OPENROUTER_IMAGE_PROMPT_LIMIT},
            "reference_image_bytes_each": 25165824,
            "encoded_reference_budget_bytes": QICUT_OPENROUTER_IMAGE_INLINE_BUDGET,
            "automatic_provider_retries": false
        }
    })
}

pub fn qicut_openrouter_image_model_is_supported(model_id: &str) -> bool {
    QICUT_OPENROUTER_IMAGE_MODELS
        .iter()
        .any(|model| model.id == model_id)
}

pub fn qicut_openrouter_image_plan(
    request: &QiCutOpenRouterImageRequest,
) -> Result<QiCutOpenRouterImagePlan, String> {
    let model = QICUT_OPENROUTER_IMAGE_MODELS
        .iter()
        .find(|model| model.id == request.model)
        .ok_or_else(|| format!("unsupported OpenRouter image model: {}", request.model))?;
    if request.service_id.trim().is_empty()
        || request.service_id.len() > 64
        || request.service_id.chars().any(char::is_control)
    {
        return Err("service_id must contain 1-64 printable characters".to_owned());
    }
    if request.prompt.trim().is_empty()
        || request.prompt.chars().count() > QICUT_OPENROUTER_IMAGE_PROMPT_LIMIT
        || request
            .prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(format!(
            "prompt must contain 1-{} printable characters",
            QICUT_OPENROUTER_IMAGE_PROMPT_LIMIT
        ));
    }
    let aspect_ratio = request.aspect_ratio.as_deref().unwrap_or("3:2");
    if !matches!(
        aspect_ratio,
        "16:9" | "9:16" | "1:1" | "4:3" | "3:4" | "3:2" | "2:3" | "21:9"
    ) {
        return Err(
            "aspect_ratio must be one of 16:9, 9:16, 1:1, 4:3, 3:4, 3:2, 2:3, or 21:9".to_owned(),
        );
    }
    let requested_size = request.size.as_deref().unwrap_or("1k").to_ascii_lowercase();
    if !matches!(requested_size.as_str(), "1k" | "2k" | "4k") {
        return Err("size must be 1k, 2k, or 4k".to_owned());
    }
    let effective_size = if model.sizes.contains(&requested_size.as_str()) {
        requested_size.clone()
    } else {
        model.sizes[model.sizes.len() - 1].to_owned()
    };
    let mut provider_notes = Vec::new();
    if effective_size != requested_size {
        provider_notes.push(format!(
            "{} does not make {}; using {} instead.",
            model.name, requested_size, effective_size
        ));
    }
    let quality_requested = request
        .quality
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let quality_sent = if model.quality {
        quality_requested.as_deref().map(|quality| {
            if matches!(quality, "low" | "medium" | "high" | "xhigh" | "max") {
                quality.to_owned()
            } else {
                provider_notes.push(format!("Unsupported quality hint {quality}; using max."));
                "max".to_owned()
            }
        })
    } else {
        if quality_requested
            .as_deref()
            .is_some_and(|quality| quality != "low")
        {
            provider_notes.push(format!(
                "{} uses one quality; the requested quality hint was not sent.",
                model.name
            ));
        }
        None
    };
    let transparent_sent = request.transparent && model.transparent;
    if request.transparent && !model.transparent {
        provider_notes.push(format!(
            "{} does not support transparent output; the request will be opaque.",
            model.name
        ));
    }
    let mut seen = HashSet::new();
    if request.reference_image_asset_ids.len() > model.references {
        return Err(format!(
            "{} accepts at most {} reference image(s)",
            model.name, model.references
        ));
    }
    for asset_id in &request.reference_image_asset_ids {
        if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
            return Err(
                "reference image asset IDs must contain 1-128 printable characters".to_owned(),
            );
        }
        if !seen.insert(asset_id) {
            return Err(format!("duplicate reference image asset ID: {asset_id}"));
        }
    }
    let mut provenance_parameters = BTreeMap::from([
        ("service_id".to_owned(), request.service_id.clone()),
        ("aspect_ratio".to_owned(), aspect_ratio.to_owned()),
        ("requested_size".to_owned(), requested_size.clone()),
        ("effective_size".to_owned(), effective_size.clone()),
        (
            "quality_requested".to_owned(),
            quality_requested
                .clone()
                .unwrap_or_else(|| "default".to_owned()),
        ),
        (
            "quality_sent".to_owned(),
            quality_sent.clone().unwrap_or_else(|| "none".to_owned()),
        ),
        (
            "transparent_requested".to_owned(),
            request.transparent.to_string(),
        ),
        ("transparent_sent".to_owned(), transparent_sent.to_string()),
        ("output_format".to_owned(), "png".to_owned()),
    ]);
    if !request.reference_image_asset_ids.is_empty() {
        provenance_parameters.insert(
            "reference_image_asset_ids".to_owned(),
            request.reference_image_asset_ids.join(","),
        );
    }
    Ok(QiCutOpenRouterImagePlan {
        service_id: request.service_id.clone(),
        model: request.model.clone(),
        prompt: request.prompt.clone(),
        aspect_ratio: aspect_ratio.to_owned(),
        effective_size,
        quality_sent,
        transparent_sent,
        reference_image_asset_ids: request.reference_image_asset_ids.clone(),
        provenance_parameters,
        provider_notes,
        exact_pixels: model.exact_pixels,
    })
}

pub fn qicut_openrouter_image_generate(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    services: &QiCutServiceStore,
    request: &QiCutOpenRouterImageRequest,
) -> Result<QiCutOpenRouterImageOutput, String> {
    let plan = qicut_openrouter_image_plan(request)?;
    super::qicut_openrouter_video::qicut_openrouter_validate_service(services, &plan.service_id)?;
    let mut inline_bytes_used = 0usize;
    let mut reference_data_uris = Vec::with_capacity(plan.reference_image_asset_ids.len());
    for asset_id in &plan.reference_image_asset_ids {
        let remaining = QICUT_OPENROUTER_IMAGE_INLINE_BUDGET.saturating_sub(inline_bytes_used);
        let data_uri = super::qicut_openrouter_video::qicut_openrouter_prepare_image(
            store,
            project,
            asset_id,
            &plan.model,
            remaining,
        )?;
        inline_bytes_used = inline_bytes_used.saturating_add(data_uri.len());
        reference_data_uris.push(data_uri);
    }
    let body = qicut_openrouter_image_build_body(&plan, &reference_data_uris)?;
    let body_bytes = serde_json::to_vec(&body)
        .map_err(|error| format!("could not encode OpenRouter image request: {error}"))?;
    let response = services
        .call_bounded(
            &plan.service_id,
            QiCutServiceRequest {
                method: "POST",
                path: "/api/v1/images",
                headers: &[],
                content_type: Some("application/json"),
                body: Some(&body_bytes),
                response_completion: None,
            },
            QICUT_OPENROUTER_IMAGE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("OpenRouter image request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        let preview = String::from_utf8_lossy(&response.body)
            .chars()
            .take(1500)
            .collect::<String>();
        return Err(format!(
            "OpenRouter returned HTTP {}: {preview}",
            response.status
        ));
    }
    let response_content_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !response_content_type.contains("json") {
        return Err(format!(
            "OpenRouter image response is not JSON ({response_content_type})"
        ));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("OpenRouter image response JSON is invalid: {error}"))?;
    let image = answer
        .pointer("/data/0")
        .ok_or_else(|| "OpenRouter answered without an image".to_owned())?;
    let encoded = image
        .get("b64_json")
        .and_then(Value::as_str)
        .ok_or_else(|| "OpenRouter answered without a base64 image".to_owned())?;
    if encoded.len() > (QICUT_OPENROUTER_IMAGE_OUTPUT_LIMIT * 4 / 3 + 16) {
        return Err("OpenRouter image exceeds QiCut's 64 MiB output limit".to_owned());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|error| format!("OpenRouter returned invalid base64 image data: {error}"))?;
    if bytes.is_empty() || bytes.len() > QICUT_OPENROUTER_IMAGE_OUTPUT_LIMIT {
        return Err("OpenRouter image must contain 1 byte to 64 MiB".to_owned());
    }
    let format = image::guess_format(&bytes)
        .map_err(|error| format!("OpenRouter image header is invalid: {error}"))?;
    let content_type = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::WebP => "image/webp",
        _ => return Err("OpenRouter returned an unsupported image format".to_owned()),
    };
    if let Some(declared) = image
        .get("media_type")
        .or_else(|| image.get("mime_type"))
        .and_then(Value::as_str)
        && declared != content_type
    {
        return Err(format!(
            "OpenRouter declared {declared}, but returned {content_type}"
        ));
    }
    let reported_cost_usd = answer
        .pointer("/usage/cost")
        .and_then(Value::as_f64)
        .filter(|cost| cost.is_finite() && *cost >= 0.0);
    Ok(QiCutOpenRouterImageOutput {
        bytes,
        content_type: content_type.to_owned(),
        plan,
        reported_cost_usd,
    })
}

fn qicut_openrouter_image_build_body(
    plan: &QiCutOpenRouterImagePlan,
    reference_data_uris: &[String],
) -> Result<Value, String> {
    if reference_data_uris.len() != plan.reference_image_asset_ids.len() {
        return Err("OpenRouter image reference preparation did not match the request".to_owned());
    }
    let mut body = json!({
        "model": plan.model,
        "prompt": plan.prompt,
        "n": 1
    });
    if plan.exact_pixels {
        let (width, height) =
            super::qicut_openfilm_image_dimensions(&plan.aspect_ratio, &plan.effective_size)
                .ok_or_else(|| "OpenRouter image dimensions could not be planned".to_owned())?;
        body["size"] = json!(format!("{width}x{height}"));
    } else {
        body["aspect_ratio"] = json!(plan.aspect_ratio);
        if plan.effective_size != "1k" {
            body["size"] = json!(plan.effective_size.to_ascii_uppercase());
        }
    }
    if let Some(quality) = &plan.quality_sent {
        body["quality"] = json!(quality);
    }
    if plan.transparent_sent {
        body["background"] = json!("transparent");
        body["output_format"] = json!("png");
    }
    if !reference_data_uris.is_empty() {
        body["input_references"] = Value::Array(
            reference_data_uris
                .iter()
                .map(|data_uri| json!({"type": "image_url", "image_url": {"url": data_uri}}))
                .collect(),
        );
    }
    Ok(body)
}

pub fn qicut_openrouter_image_generation(
    plan: &QiCutOpenRouterImagePlan,
) -> qicut_project::QiCutAssetGeneration {
    qicut_project::QiCutAssetGeneration {
        provider: "OpenRouter".to_owned(),
        model: Some(plan.model.clone()),
        prompt: Some(plan.prompt.clone()),
        parameters: plan.provenance_parameters.clone(),
    }
}
