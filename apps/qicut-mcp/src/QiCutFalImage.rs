//! OpenFilm-aligned Fal FLUX.2 image generation for QiCut.

use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const QICUT_FAL_IMAGE_QUEUE_ORIGIN: &str = "https://queue.fal.run";
const QICUT_FAL_IMAGE_JSON_LIMIT: u64 = 16 << 20;
const QICUT_FAL_IMAGE_PROMPT_LIMIT: usize = 8192;
const QICUT_FAL_IMAGE_MODELS: &[QiCutFalImageModel] = &[
    QiCutFalImageModel {
        id: "fal-ai/flux-2-pro",
        name: "FLUX.2 [pro]",
    },
    QiCutFalImageModel {
        id: "fal-ai/flux-2-max",
        name: "FLUX.2 [max]",
    },
];
const QICUT_FAL_IMAGE_RATIOS: &[(&str, u32, u32)] = &[
    ("16:9", 1536, 864),
    ("9:16", 864, 1536),
    ("1:1", 1024, 1024),
    ("4:3", 1344, 1008),
    ("3:4", 1008, 1344),
    ("3:2", 1536, 1024),
    ("2:3", 1024, 1536),
    ("21:9", 1680, 720),
];

#[derive(Clone, Copy)]
struct QiCutFalImageModel {
    id: &'static str,
    name: &'static str,
}

pub struct QiCutFalImageRequest {
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: Option<String>,
    pub size: Option<String>,
}

pub struct QiCutFalImagePlan {
    pub endpoint: String,
    pub body: Vec<u8>,
    pub aspect_ratio: String,
    pub size: String,
    pub width: u32,
    pub height: u32,
}

pub fn qicut_fal_image_models() -> Value {
    json!({
        "provider": "Fal AI",
        "api_origin": QICUT_FAL_IMAGE_QUEUE_ORIGIN,
        "models": QICUT_FAL_IMAGE_MODELS.iter().map(|model| json!({
            "id": model.id,
            "name": model.name,
            "endpoint": model.id,
            "aspect_ratios": QICUT_FAL_IMAGE_RATIOS.iter().map(|(ratio, _, _)| *ratio).collect::<Vec<_>>(),
            "sizes": ["1k", "2k"],
            "output_format": "png",
            "maximum_reference_images": 0,
            "supports_transparency": false,
            "supports_mask_or_markup": false
        })).collect::<Vec<_>>(),
        "input_policy": {
            "prompt_characters": {"minimum": 1, "maximum": QICUT_FAL_IMAGE_PROMPT_LIMIT},
            "references_supported": false,
            "result_download_limit_bytes": 67108864
        }
    })
}

pub fn qicut_fal_image_plan(request: &QiCutFalImageRequest) -> Result<QiCutFalImagePlan, String> {
    if request.prompt.trim().is_empty()
        || request.prompt.chars().count() > QICUT_FAL_IMAGE_PROMPT_LIMIT
        || request
            .prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("prompt must contain 1-8192 printable characters".to_owned());
    }
    let model = QICUT_FAL_IMAGE_MODELS
        .iter()
        .find(|model| model.id == request.model)
        .ok_or_else(|| format!("unsupported Fal FLUX.2 image model: {}", request.model))?;
    let aspect_ratio = request.aspect_ratio.as_deref().unwrap_or("3:2");
    let (base_width, base_height) = QICUT_FAL_IMAGE_RATIOS
        .iter()
        .find(|(ratio, _, _)| *ratio == aspect_ratio)
        .map(|(_, width, height)| (*width, *height))
        .ok_or_else(|| {
            format!(
                "aspect_ratio must be one of {}",
                QICUT_FAL_IMAGE_RATIOS
                    .iter()
                    .map(|(ratio, _, _)| *ratio)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
    let size = request.size.as_deref().unwrap_or("1k").to_ascii_lowercase();
    let (width, height) = match size.as_str() {
        "1k" => (base_width, base_height),
        "2k" => {
            let scale = (2_048.0_f64 * 2_048.0 / f64::from(base_width * base_height))
                .sqrt()
                .min(3_840.0 / f64::from(base_width.max(base_height)));
            let side = |value: u32| ((f64::from(value) * scale / 16.0).floor() as u32) * 16;
            (side(base_width), side(base_height))
        }
        _ => return Err("size must be 1k or 2k".to_owned()),
    };
    let body = serde_json::to_vec(&json!({
        "prompt": request.prompt,
        "image_size": {"width": width, "height": height},
        "output_format": "png"
    }))
    .map_err(|error| format!("could not encode Fal image request: {error}"))?;
    if body.len() > QICUT_FAL_IMAGE_JSON_LIMIT as usize {
        return Err("Fal image request exceeds QiCut's 16 MiB limit".to_owned());
    }
    Ok(QiCutFalImagePlan {
        endpoint: model.id.to_owned(),
        body,
        aspect_ratio: aspect_ratio.to_owned(),
        size,
        width,
        height,
    })
}

pub fn qicut_fal_image_request_fingerprint(endpoint: &str, body: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(endpoint.as_bytes());
    hash.update([0]);
    hash.update(body);
    format!("{:x}", hash.finalize())
}

pub fn qicut_fal_image_submit(
    services: &QiCutServiceStore,
    service_id: &str,
    endpoint: &str,
    body: &[u8],
) -> Result<Value, String> {
    qicut_fal_image_json_request(services, service_id, "POST", endpoint, Some(body))
}

pub fn qicut_fal_image_status(
    services: &QiCutServiceStore,
    service_id: &str,
    model: &str,
    request_id: &str,
) -> Result<Value, String> {
    let path = qicut_fal_image_queue_path(model, request_id, true)?;
    qicut_fal_image_json_request(services, service_id, "GET", &path, None)
}

pub fn qicut_fal_image_result(
    services: &QiCutServiceStore,
    service_id: &str,
    model: &str,
    request_id: &str,
) -> Result<Value, String> {
    let path = qicut_fal_image_queue_path(model, request_id, false)?;
    qicut_fal_image_json_request(services, service_id, "GET", &path, None)
}

pub fn qicut_fal_image_validate_receipt(model: &str, receipt: &Value) -> Result<String, String> {
    if !QICUT_FAL_IMAGE_MODELS
        .iter()
        .any(|candidate| candidate.id == model)
    {
        return Err("Fal endpoint is not part of the selected FLUX.2 model".to_owned());
    }
    let request_id = receipt
        .get("request_id")
        .and_then(Value::as_str)
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 256
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        .ok_or_else(|| "Fal did not return a valid request_id".to_owned())?;
    let expected_status =
        format!("{QICUT_FAL_IMAGE_QUEUE_ORIGIN}/{model}/requests/{request_id}/status");
    let expected_response = format!("{QICUT_FAL_IMAGE_QUEUE_ORIGIN}/{model}/requests/{request_id}");
    if receipt.get("status_url").and_then(Value::as_str) != Some(expected_status.as_str())
        || receipt.get("response_url").and_then(Value::as_str) != Some(expected_response.as_str())
    {
        return Err(
            "Fal returned a status or response URL outside the matching fixed queue path"
                .to_owned(),
        );
    }
    Ok(request_id.to_owned())
}

fn qicut_fal_image_queue_path(
    model: &str,
    request_id: &str,
    status: bool,
) -> Result<String, String> {
    if !QICUT_FAL_IMAGE_MODELS
        .iter()
        .any(|candidate| candidate.id == model)
        || request_id.is_empty()
        || request_id.len() > 256
        || !request_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("Fal queue task path did not match the saved model and request ID".to_owned());
    }
    Ok(if status {
        format!("{model}/requests/{request_id}/status")
    } else {
        format!("{model}/requests/{request_id}")
    })
}

fn qicut_fal_image_json_request(
    services: &QiCutServiceStore,
    service_id: &str,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
) -> Result<Value, String> {
    let headers = [("Authorization".to_owned(), "Key {key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_FAL_IMAGE_QUEUE_ORIGIN,
            QiCutServiceRequest {
                method,
                path,
                headers: &headers,
                content_type: body.map(|_| "application/json"),
                body,
                response_completion: None,
            },
            QICUT_FAL_IMAGE_JSON_LIMIT,
        )
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        let detail = String::from_utf8_lossy(&response.body);
        return Err(format!(
            "Fal queue returned HTTP {}: {}",
            response.status,
            detail.chars().take(2000).collect::<String>()
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Fal queue returned invalid JSON: {error}"))
}
