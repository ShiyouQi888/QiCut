//! Direct Volcengine Seedream image generation over QiCut's protected service layer.

use std::{collections::BTreeMap, fs, io::Cursor};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetKind, QiCutProject};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};

const QICUT_VOLCENGINE_IMAGE_ORIGIN: &str = "https://ark.cn-beijing.volces.com";
const QICUT_VOLCENGINE_IMAGE_MODEL: &str = "doubao-seedream-5-5-261028";
const QICUT_VOLCENGINE_IMAGE_JSON_LIMIT: u64 = 96 << 20;
const QICUT_VOLCENGINE_IMAGE_OUTPUT_LIMIT: usize = 64 << 20;
const QICUT_VOLCENGINE_IMAGE_REFERENCE_BYTES: usize = 8 << 20;
const QICUT_VOLCENGINE_IMAGE_ENCODED_REFERENCE_BUDGET: usize = 12 << 20;
const QICUT_VOLCENGINE_IMAGE_MAX_REFERENCES: usize = 10;
const QICUT_VOLCENGINE_IMAGE_PROMPT_LIMIT: usize = 8192;

#[derive(Clone, Debug)]
pub struct QiCutVolcengineImageRequest {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: Option<String>,
    pub size: Option<String>,
    pub transparent: bool,
    pub reference_image_asset_ids: Vec<String>,
}

pub struct QiCutVolcengineImageOutput {
    pub bytes: Vec<u8>,
    pub plan: QiCutVolcengineImagePlan,
}

#[derive(Clone, Debug)]
pub struct QiCutVolcengineImagePlan {
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: String,
    pub requested_size: String,
    pub effective_size: String,
    pub provider_notes: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub transparent: bool,
    pub reference_image_asset_ids: Vec<String>,
}

pub fn qicut_volcengine_image_models() -> Value {
    json!({
        "provider": "Volcengine Seedream",
        "api_origin": QICUT_VOLCENGINE_IMAGE_ORIGIN,
        "aspect_ratios": ["16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3", "21:9"],
        "output_formats": ["png"],
        "models": [{
            "id": QICUT_VOLCENGINE_IMAGE_MODEL,
            "name": "Seedream 5.5",
            "maximum_reference_images": QICUT_VOLCENGINE_IMAGE_MAX_REFERENCES,
            "sizes": ["1k", "2k"],
            "supports_transparency": true,
            "supports_mask_or_markup": false
        }],
        "input_policy": {
            "prompt_characters": {"minimum": 1, "maximum": QICUT_VOLCENGINE_IMAGE_PROMPT_LIMIT},
            "reference_image_bytes_each": 33554432,
            "maximum_inline_reference_bytes": QICUT_VOLCENGINE_IMAGE_REFERENCE_BYTES,
            "automatic_provider_retries": false
        }
    })
}

pub fn qicut_volcengine_image_validate_request(
    request: &QiCutVolcengineImageRequest,
) -> Result<(), String> {
    if request.service_id.trim().is_empty()
        || request.service_id.len() > 64
        || request.service_id.chars().any(char::is_control)
    {
        return Err("service_id must contain 1-64 printable characters".to_owned());
    }
    if request.model != QICUT_VOLCENGINE_IMAGE_MODEL {
        return Err(format!(
            "unsupported Volcengine Seedream image model: {}",
            request.model
        ));
    }
    if request.prompt.trim().is_empty()
        || request.prompt.chars().count() > QICUT_VOLCENGINE_IMAGE_PROMPT_LIMIT
        || request
            .prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(format!(
            "prompt must contain 1-{} printable characters",
            QICUT_VOLCENGINE_IMAGE_PROMPT_LIMIT
        ));
    }
    if request.reference_image_asset_ids.len() > QICUT_VOLCENGINE_IMAGE_MAX_REFERENCES {
        return Err(format!(
            "Seedream 5.5 accepts at most {QICUT_VOLCENGINE_IMAGE_MAX_REFERENCES} reference images"
        ));
    }
    let mut seen = std::collections::HashSet::new();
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
    if let Some(ratio) = request.aspect_ratio.as_deref()
        && !qicut_volcengine_image_ratio_is_supported(ratio)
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
    Ok(())
}

pub fn qicut_volcengine_image_plan(
    request: &QiCutVolcengineImageRequest,
) -> Result<QiCutVolcengineImagePlan, String> {
    qicut_volcengine_image_validate_request(request)?;
    let aspect_ratio = request.aspect_ratio.as_deref().unwrap_or("3:2").to_owned();
    let requested_size = request.size.as_deref().unwrap_or("1k").to_ascii_lowercase();
    let effective_size = if requested_size == "1k" { "1k" } else { "2k" };
    let provider_notes = if requested_size == effective_size {
        Vec::new()
    } else {
        vec![format!(
            "Seedream supports 1k and 2k output; requested {requested_size} was clamped to 2k."
        )]
    };
    let (width, height) = super::qicut_openfilm_image_dimensions(&aspect_ratio, effective_size)
        .ok_or_else(|| "Seedream output dimensions could not be calculated".to_owned())?;
    Ok(QiCutVolcengineImagePlan {
        model: request.model.clone(),
        prompt: request.prompt.clone(),
        aspect_ratio,
        requested_size,
        effective_size: effective_size.to_owned(),
        provider_notes,
        width,
        height,
        transparent: request.transparent,
        reference_image_asset_ids: request.reference_image_asset_ids.clone(),
    })
}

pub fn qicut_volcengine_image_generate(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    services: &QiCutServiceStore,
    request: &QiCutVolcengineImageRequest,
) -> Result<QiCutVolcengineImageOutput, String> {
    let plan = qicut_volcengine_image_plan(request)?;

    let mut reference_images = Vec::with_capacity(plan.reference_image_asset_ids.len());
    let mut encoded_reference_bytes = 0usize;
    let mut raw_reference_bytes = 0usize;
    for asset_id in &plan.reference_image_asset_ids {
        let remaining =
            QICUT_VOLCENGINE_IMAGE_ENCODED_REFERENCE_BUDGET.saturating_sub(encoded_reference_bytes);
        let image = qicut_volcengine_prepare_image(store, project, asset_id, remaining)?;
        let data_uri = format!("data:{};base64,{}", image.mime_type, image.base64_data);
        raw_reference_bytes = raw_reference_bytes
            .checked_add(image.original_bytes)
            .ok_or_else(|| "reference image size overflow".to_owned())?;
        if raw_reference_bytes > QICUT_VOLCENGINE_IMAGE_REFERENCE_BYTES {
            return Err(
                "Seedream inline reference images exceed the 8 MiB combined input limit".to_owned(),
            );
        }
        encoded_reference_bytes = encoded_reference_bytes
            .checked_add(data_uri.len())
            .ok_or_else(|| "encoded reference image size overflow".to_owned())?;
        reference_images.push(data_uri);
    }

    let mut body = json!({
        "model": request.model,
        "prompt": request.prompt,
        "size": format!("{}x{}", plan.width, plan.height),
        "output_format": "png",
        "background": if plan.transparent { "transparent" } else { "opaque" },
        "response_format": "b64_json",
        "watermark": false
    });
    if !reference_images.is_empty() {
        body["image"] = json!(reference_images);
    }
    let body_bytes = serde_json::to_vec(&body)
        .map_err(|error| format!("Seedream request could not be serialized: {error}"))?;
    if body_bytes.len() > QICUT_VOLCENGINE_IMAGE_ENCODED_REFERENCE_BUDGET + 16_384 {
        return Err("Seedream request exceeded QiCut's bounded request limit".to_owned());
    }
    let headers = [
        ("Accept".to_owned(), "application/json".to_owned()),
        ("Authorization".to_owned(), "Bearer {key}".to_owned()),
    ];
    let response = services
        .call_fixed_origin_bounded(
            &request.service_id,
            QICUT_VOLCENGINE_IMAGE_ORIGIN,
            QiCutServiceRequest {
                method: "POST",
                path: "/api/v3/images/generations",
                headers: &headers,
                content_type: Some("application/json"),
                body: Some(&body_bytes),
                response_completion: None,
            },
            QICUT_VOLCENGINE_IMAGE_JSON_LIMIT,
        )
        .map_err(|error| format!("Volcengine Seedream request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Volcengine Seedream API returned HTTP {}; inspect provider usage before retrying",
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
            "Volcengine Seedream response is not JSON ({content_type})"
        ));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Volcengine Seedream response JSON is invalid: {error}"))?;
    let encoded = answer
        .pointer("/data/0/b64_json")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            format!(
                "Volcengine Seedream returned no image{}",
                answer
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .filter(|message| !message.chars().any(char::is_control))
                    .map(|message| format!(": {}", message.chars().take(512).collect::<String>()))
                    .unwrap_or_default()
            )
        })?;
    if encoded.len() > (QICUT_VOLCENGINE_IMAGE_OUTPUT_LIMIT * 4 / 3 + 16) {
        return Err("Volcengine Seedream image exceeds QiCut's 64 MiB output limit".to_owned());
    }
    let bytes = STANDARD.decode(encoded).map_err(|error| {
        format!("Volcengine Seedream returned invalid base64 image data: {error}")
    })?;
    if bytes.is_empty() || bytes.len() > QICUT_VOLCENGINE_IMAGE_OUTPUT_LIMIT {
        return Err("Volcengine Seedream image must contain 1 byte to 64 MiB".to_owned());
    }
    if image::guess_format(&bytes)
        .map_err(|error| format!("Volcengine Seedream image header is invalid: {error}"))?
        != image::ImageFormat::Png
    {
        return Err("Volcengine Seedream returned a non-PNG image".to_owned());
    }

    Ok(QiCutVolcengineImageOutput { bytes, plan })
}

struct QiCutVolcengineReferenceImage {
    mime_type: &'static str,
    base64_data: String,
    original_bytes: usize,
}

fn qicut_volcengine_prepare_image(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    encoded_budget: usize,
) -> Result<QiCutVolcengineReferenceImage, String> {
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| {
            format!("reference image asset {asset_id} is not registered in this project")
        })?;
    if asset.kind != QiCutAssetKind::Image {
        return Err(format!("reference asset {asset_id} is not an image"));
    }
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("cannot resolve reference image {asset_id}: {error}"))?;
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot inspect reference image {asset_id}: {error}"))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > (32 << 20) {
        return Err(format!(
            "reference image {asset_id} must be a regular file between 1 byte and 32 MiB"
        ));
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("cannot read reference image {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() > (32 << 20) {
        return Err(format!(
            "reference image {asset_id} exceeds the 32 MiB per-image limit"
        ));
    }
    let format = image::guess_format(&bytes).map_err(|error| {
        format!("reference image {asset_id} has an unreadable image header: {error}")
    })?;
    let mime_type = match format {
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
        .map_err(|error| {
            format!("reference image {asset_id} has an invalid image header: {error}")
        })?;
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
    let base64_data = STANDARD.encode(&bytes);
    let encoded_size = format!("data:{mime_type};base64,").len() + base64_data.len();
    if encoded_size > encoded_budget {
        return Err(
            "Seedream inline reference images exceed the 12 MiB encoded request limit".to_owned(),
        );
    }
    Ok(QiCutVolcengineReferenceImage {
        mime_type,
        base64_data,
        original_bytes: bytes.len(),
    })
}

fn qicut_volcengine_image_ratio_is_supported(ratio: &str) -> bool {
    matches!(
        ratio,
        "16:9" | "9:16" | "1:1" | "4:3" | "3:4" | "3:2" | "2:3" | "21:9"
    )
}

pub fn qicut_volcengine_image_generation(
    output: &QiCutVolcengineImageOutput,
    service_id: &str,
) -> qicut_project::QiCutAssetGeneration {
    qicut_volcengine_image_generation_from_plan(&output.plan, service_id)
}

pub fn qicut_volcengine_image_generation_for_plan(
    plan: &QiCutVolcengineImagePlan,
    service_id: &str,
) -> qicut_project::QiCutAssetGeneration {
    qicut_volcengine_image_generation_from_plan(plan, service_id)
}

fn qicut_volcengine_image_generation_from_plan(
    plan: &QiCutVolcengineImagePlan,
    service_id: &str,
) -> qicut_project::QiCutAssetGeneration {
    let mut parameters = BTreeMap::from([
        ("aspect_ratio".to_owned(), plan.aspect_ratio.clone()),
        ("requested_size".to_owned(), plan.requested_size.clone()),
        ("effective_size".to_owned(), plan.effective_size.clone()),
        (
            "pixel_size".to_owned(),
            format!("{}x{}", plan.width, plan.height),
        ),
        (
            "background".to_owned(),
            if plan.transparent {
                "transparent"
            } else {
                "opaque"
            }
            .to_owned(),
        ),
        ("watermark".to_owned(), "false".to_owned()),
        ("service_id".to_owned(), service_id.to_owned()),
    ]);
    if !plan.provider_notes.is_empty() {
        parameters.insert("provider_notes".to_owned(), plan.provider_notes.join("; "));
    }
    if !plan.reference_image_asset_ids.is_empty() {
        parameters.insert(
            "reference_image_asset_ids".to_owned(),
            plan.reference_image_asset_ids.join(","),
        );
    }
    qicut_project::QiCutAssetGeneration {
        provider: "Volcengine Seedream".to_owned(),
        model: Some(plan.model.clone()),
        prompt: Some(plan.prompt.clone()),
        parameters,
    }
}
