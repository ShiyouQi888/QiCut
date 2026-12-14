//! QiCut's fixed-origin OpenAI image generation and image-editing adapter.

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Cursor, Read},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::ImageReader;
use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetKind, QiCutProject};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use url::Url;

pub const QICUT_OPENAI_IMAGE_API_ORIGIN: &str = "https://api.openai.com";
pub const QICUT_OPENAI_IMAGE_RESPONSE_LIMIT: u64 = 96 << 20;
const QICUT_OPENAI_IMAGE_OUTPUT_LIMIT: usize = 64 << 20;
const QICUT_OPENAI_IMAGE_PER_INPUT_LIMIT: u64 = 32 << 20;
const QICUT_OPENAI_IMAGE_INPUT_BUDGET: usize = 120 << 20;
const QICUT_OPENAI_IMAGE_PROMPT_LIMIT: usize = 8192;
const QICUT_OPENAI_IMAGE_MODELS: &[QiCutOpenAiImageModel] = &[
    QiCutOpenAiImageModel {
        id: "gpt-image-2.6-flare",
        name: "GPT Image 2.6 Flare",
    },
    QiCutOpenAiImageModel {
        id: "gpt-image-2.6-sunburst",
        name: "GPT Image 2.6 Sunburst",
    },
    QiCutOpenAiImageModel {
        id: "gpt-image-2.5-flare",
        name: "GPT Image 2.5 Flare",
    },
    QiCutOpenAiImageModel {
        id: "gpt-image-2.5-sunburst",
        name: "GPT Image 2.5 Sunburst",
    },
];

struct QiCutOpenAiImageModel {
    id: &'static str,
    name: &'static str,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenAiImageRequest {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub aspect_ratio: Option<String>,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub transparent: bool,
    pub reference_image_asset_ids: Vec<String>,
    pub mask_asset_id: Option<String>,
    pub markup_asset_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenAiImagePlan {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub width: u32,
    pub height: u32,
    pub quality: String,
    pub transparent: bool,
    pub reference_image_asset_ids: Vec<String>,
    pub mask_asset_id: Option<String>,
    pub markup_asset_id: Option<String>,
    pub provider_notes: Vec<String>,
    pub provenance_parameters: BTreeMap<String, String>,
}

pub struct QiCutOpenAiImageOutput {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub plan: QiCutOpenAiImagePlan,
    pub reported_cost_usd: Option<f64>,
}

struct QiCutOpenAiImageInput {
    bytes: Vec<u8>,
    mime_type: &'static str,
}

pub fn qicut_openai_image_models() -> Value {
    json!({
        "provider": "OpenAI",
        "api_origin": QICUT_OPENAI_IMAGE_API_ORIGIN,
        "aspect_ratios": ["16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3", "21:9"],
        "sizes": ["1k", "2k", "4k"],
        "qualities": ["low", "medium", "high", "xhigh", "max"],
        "output_formats": ["png"],
        "models": QICUT_OPENAI_IMAGE_MODELS.iter().map(|model| json!({
            "id": model.id,
            "name": model.name,
            "maximum_reference_images": 16,
            "supports_transparency": true,
            "supports_mask": true,
            "supports_markup": true
        })).collect::<Vec<_>>(),
        "input_policy": {
            "prompt_characters": {"minimum": 1, "maximum": QICUT_OPENAI_IMAGE_PROMPT_LIMIT},
            "reference_image_bytes_each": QICUT_OPENAI_IMAGE_PER_INPUT_LIMIT,
            "combined_image_bytes": QICUT_OPENAI_IMAGE_INPUT_BUDGET,
            "mask_and_markup_are_exclusive": true,
            "automatic_provider_retries": false
        }
    })
}

pub fn qicut_openai_image_plan(
    request: &QiCutOpenAiImageRequest,
) -> Result<QiCutOpenAiImagePlan, String> {
    let model = QICUT_OPENAI_IMAGE_MODELS
        .iter()
        .find(|model| model.id == request.model)
        .ok_or_else(|| format!("unsupported OpenAI image model: {}", request.model))?;
    if request.service_id.trim().is_empty()
        || request.service_id.len() > 64
        || request.service_id.chars().any(char::is_control)
    {
        return Err("service_id must contain 1-64 printable characters".to_owned());
    }
    if request.prompt.trim().is_empty()
        || request.prompt.chars().count() > QICUT_OPENAI_IMAGE_PROMPT_LIMIT
        || request
            .prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(format!(
            "prompt must contain 1-{} printable characters",
            QICUT_OPENAI_IMAGE_PROMPT_LIMIT
        ));
    }
    if request.reference_image_asset_ids.len() > 16 {
        return Err("OpenAI image generation accepts at most 16 reference images".to_owned());
    }
    let mut seen = HashSet::new();
    for asset_id in &request.reference_image_asset_ids {
        qicut_validate_asset_id(asset_id)?;
        if !seen.insert(asset_id) {
            return Err(format!("duplicate reference image asset ID: {asset_id}"));
        }
    }
    if request.mask_asset_id.is_some() && request.markup_asset_id.is_some() {
        return Err(
            "mask_asset_id and markup_asset_id are exclusive; send one edit guide".to_owned(),
        );
    }
    if (request.mask_asset_id.is_some() || request.markup_asset_id.is_some())
        && request.reference_image_asset_ids.is_empty()
    {
        return Err(
            "an OpenAI mask or markup image requires at least one reference image".to_owned(),
        );
    }
    if let Some(asset_id) = request
        .mask_asset_id
        .as_deref()
        .or(request.markup_asset_id.as_deref())
    {
        qicut_validate_asset_id(asset_id)?;
    }

    let aspect_ratio = request
        .aspect_ratio
        .as_deref()
        .unwrap_or("3:2")
        .trim()
        .to_owned();
    let size = request
        .size
        .as_deref()
        .unwrap_or("1k")
        .trim()
        .to_ascii_lowercase();
    let (width, height) =
        super::qicut_openfilm_image_dimensions(&aspect_ratio, &size).ok_or_else(|| {
            "aspect_ratio must be a supported ratio and size must be 1k, 2k, or 4k".to_owned()
        })?;
    let requested_quality = request
        .quality
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("low");
    let mut provider_notes = Vec::new();
    let quality = if matches!(
        requested_quality,
        "low" | "medium" | "high" | "xhigh" | "max"
    ) {
        requested_quality.to_owned()
    } else {
        provider_notes.push(format!(
            "Unsupported quality hint {requested_quality}; using max."
        ));
        "max".to_owned()
    };
    let mut provenance_parameters = BTreeMap::from([
        ("service_id".to_owned(), request.service_id.clone()),
        ("aspect_ratio".to_owned(), aspect_ratio.clone()),
        ("size".to_owned(), size.clone()),
        ("width".to_owned(), width.to_string()),
        ("height".to_owned(), height.to_string()),
        ("quality".to_owned(), quality.clone()),
        ("transparent".to_owned(), request.transparent.to_string()),
        ("output_format".to_owned(), "png".to_owned()),
    ]);
    if !request.reference_image_asset_ids.is_empty() {
        provenance_parameters.insert(
            "reference_image_asset_ids".to_owned(),
            request.reference_image_asset_ids.join(","),
        );
    }
    if let Some(mask_asset_id) = &request.mask_asset_id {
        provenance_parameters.insert("mask_asset_id".to_owned(), mask_asset_id.clone());
    }
    if let Some(markup_asset_id) = &request.markup_asset_id {
        provenance_parameters.insert("markup_asset_id".to_owned(), markup_asset_id.clone());
    }
    Ok(QiCutOpenAiImagePlan {
        service_id: request.service_id.clone(),
        model: model.id.to_owned(),
        prompt: request.prompt.clone(),
        width,
        height,
        quality,
        transparent: request.transparent,
        reference_image_asset_ids: request.reference_image_asset_ids.clone(),
        mask_asset_id: request.mask_asset_id.clone(),
        markup_asset_id: request.markup_asset_id.clone(),
        provider_notes,
        provenance_parameters,
    })
}

pub fn qicut_openai_image_generate(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    services: &QiCutServiceStore,
    request: &QiCutOpenAiImageRequest,
) -> Result<QiCutOpenAiImageOutput, String> {
    let plan = qicut_openai_image_plan(request)?;
    qicut_openai_validate_service(services, &plan.service_id)?;
    let mut inputs = Vec::with_capacity(plan.reference_image_asset_ids.len() + 2);
    let mut input_bytes = 0usize;
    for asset_id in &plan.reference_image_asset_ids {
        let input = qicut_openai_read_image(store, project, asset_id, false)?;
        qicut_openai_retain_input(&mut inputs, &mut input_bytes, input)?;
    }
    let mask_index = if let Some(asset_id) = &plan.mask_asset_id {
        let input = qicut_openai_read_image(store, project, asset_id, true)?;
        Some(qicut_openai_retain_input(
            &mut inputs,
            &mut input_bytes,
            input,
        )?)
    } else {
        None
    };
    let markup_index = if let Some(asset_id) = &plan.markup_asset_id {
        let input = qicut_openai_read_image(store, project, asset_id, true)?;
        Some(qicut_openai_retain_input(
            &mut inputs,
            &mut input_bytes,
            input,
        )?)
    } else {
        None
    };
    let boundary = qicut_openai_image_boundary()?;
    let (path, content_type, body) = if inputs.is_empty() {
        let mut request_body = json!({
            "model": plan.model,
            "prompt": plan.prompt,
            "size": format!("{}x{}", plan.width, plan.height),
            "quality": plan.quality,
            "output_format": "png"
        });
        if plan.transparent {
            request_body["background"] = json!("transparent");
        }
        let body = serde_json::to_vec(&request_body)
            .map_err(|error| format!("OpenAI image request JSON could not be encoded: {error}"))?;
        (
            "/v1/images/generations",
            "application/json".to_owned(),
            body,
        )
    } else {
        let mut body = Vec::with_capacity(input_bytes.saturating_add(16 * 1024));
        qicut_openai_multipart_field(&mut body, &boundary, "model", &plan.model);
        qicut_openai_multipart_field(&mut body, &boundary, "prompt", &plan.prompt);
        qicut_openai_multipart_field(
            &mut body,
            &boundary,
            "size",
            &format!("{}x{}", plan.width, plan.height),
        );
        qicut_openai_multipart_field(&mut body, &boundary, "quality", &plan.quality);
        qicut_openai_multipart_field(&mut body, &boundary, "output_format", "png");
        if plan.transparent {
            qicut_openai_multipart_field(&mut body, &boundary, "background", "transparent");
        }
        for (index, input) in inputs
            .iter()
            .enumerate()
            .take(plan.reference_image_asset_ids.len())
        {
            qicut_openai_multipart_file(
                &mut body,
                &boundary,
                "image[]",
                &format!(
                    "reference-{:02}.{}",
                    index + 1,
                    qicut_openai_extension(input.mime_type)
                ),
                input.mime_type,
                &input.bytes,
            );
        }
        if let Some(index) = mask_index {
            qicut_openai_multipart_file(
                &mut body,
                &boundary,
                "mask",
                "mask.png",
                "image/png",
                &inputs[index].bytes,
            );
        }
        if let Some(index) = markup_index {
            qicut_openai_multipart_file(
                &mut body,
                &boundary,
                "markup",
                "markup.png",
                "image/png",
                &inputs[index].bytes,
            );
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        if body.len() as u64 > 200 << 20 {
            return Err(
                "OpenAI image request exceeds QiCut's 200 MiB service request bound".to_owned(),
            );
        }
        (
            "/v1/images/edits",
            format!("multipart/form-data; boundary={boundary}"),
            body,
        )
    };
    let response = services
        .call_fixed_origin_bounded(
            &plan.service_id,
            QICUT_OPENAI_IMAGE_API_ORIGIN,
            QiCutServiceRequest {
                method: "POST",
                path,
                headers: &[],
                content_type: Some(&content_type),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_OPENAI_IMAGE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("OpenAI image request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        let preview = String::from_utf8_lossy(&response.body)
            .chars()
            .take(1500)
            .collect::<String>();
        return Err(format!(
            "OpenAI returned HTTP {}: {preview}",
            response.status
        ));
    }
    let response_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim();
    if !response_type.eq_ignore_ascii_case("application/json")
        && !response_type.to_ascii_lowercase().ends_with("+json")
    {
        return Err(format!(
            "OpenAI image response is not JSON ({response_type})"
        ));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("OpenAI image response JSON is invalid: {error}"))?;
    let encoded = answer
        .pointer("/data/0/b64_json")
        .and_then(Value::as_str)
        .ok_or_else(|| "OpenAI answered without a base64 PNG image".to_owned())?;
    if encoded.len() > (QICUT_OPENAI_IMAGE_OUTPUT_LIMIT * 4 / 3 + 16) {
        return Err("OpenAI image exceeds QiCut's 64 MiB output limit".to_owned());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|error| format!("OpenAI returned invalid base64 image data: {error}"))?;
    if bytes.is_empty() || bytes.len() > QICUT_OPENAI_IMAGE_OUTPUT_LIMIT {
        return Err("OpenAI image must contain 1 byte to 64 MiB".to_owned());
    }
    if image::guess_format(&bytes)
        .map_err(|error| format!("OpenAI image header is invalid: {error}"))?
        != image::ImageFormat::Png
    {
        return Err("OpenAI returned a non-PNG image despite the requested PNG output".to_owned());
    }
    let reported_cost_usd = qicut_openai_image_reported_cost(&answer, &plan.model);
    Ok(QiCutOpenAiImageOutput {
        bytes,
        content_type: "image/png".to_owned(),
        plan,
        reported_cost_usd,
    })
}

fn qicut_openai_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("OpenAI service was not found: {service_id}"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("OpenAI service base URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some("api.openai.com")
        || base.port_or_known_default() != Some(443)
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return Err(format!(
            "service {service_id} must use the exact base URL {QICUT_OPENAI_IMAGE_API_ORIGIN}"
        ));
    }
    if !service.has_key {
        return Err(format!(
            "service {service_id} has no protected OpenAI API key"
        ));
    }
    Ok(())
}

fn qicut_openai_retain_input(
    inputs: &mut Vec<QiCutOpenAiImageInput>,
    input_bytes: &mut usize,
    input: QiCutOpenAiImageInput,
) -> Result<usize, String> {
    let next_bytes = input_bytes
        .checked_add(input.bytes.len())
        .ok_or_else(|| "image input size overflowed".to_owned())?;
    if next_bytes > QICUT_OPENAI_IMAGE_INPUT_BUDGET {
        return Err("OpenAI image inputs exceed the 120 MiB combined upload limit".to_owned());
    }
    let index = inputs.len();
    *input_bytes = next_bytes;
    inputs.push(input);
    Ok(index)
}

fn qicut_openai_read_image(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    require_png: bool,
) -> Result<QiCutOpenAiImageInput, String> {
    qicut_validate_asset_id(asset_id)?;
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| format!("image asset {asset_id} is not registered in this project"))?;
    if asset.kind != QiCutAssetKind::Image {
        return Err(format!("reference asset {asset_id} is not an image"));
    }
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("cannot resolve image asset {asset_id}: {error}"))?;
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot inspect image asset {asset_id}: {error}"))?;
    if !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > QICUT_OPENAI_IMAGE_PER_INPUT_LIMIT
    {
        return Err(format!(
            "image asset {asset_id} must be a regular file between 1 byte and 32 MiB"
        ));
    }
    let file = fs::File::open(&path)
        .map_err(|error| format!("cannot open image asset {asset_id}: {error}"))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(QICUT_OPENAI_IMAGE_PER_INPUT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read image asset {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > QICUT_OPENAI_IMAGE_PER_INPUT_LIMIT {
        return Err(format!(
            "image asset {asset_id} exceeds the 32 MiB input limit"
        ));
    }
    let format = image::guess_format(&bytes).map_err(|error| {
        format!("image asset {asset_id} has an unreadable image header: {error}")
    })?;
    let mime_type = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::WebP => "image/webp",
        _ => return Err(format!("image asset {asset_id} must be PNG, JPEG, or WebP")),
    };
    if require_png && mime_type != "image/png" {
        return Err(format!("edit guide asset {asset_id} must be a PNG image"));
    }
    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|error| format!("image asset {asset_id} has an invalid header: {error}"))?;
    let (width, height) = reader
        .into_dimensions()
        .map_err(|error| format!("image asset {asset_id} dimensions are unreadable: {error}"))?;
    if width == 0
        || height == 0
        || width > 16_384
        || height > 16_384
        || u64::from(width) * u64::from(height) > 100_000_000
    {
        return Err(format!(
            "image asset {asset_id} exceeds QiCut's 16,384-pixel edge or 100-megapixel limit"
        ));
    }
    Ok(QiCutOpenAiImageInput { bytes, mime_type })
}

fn qicut_validate_asset_id(asset_id: &str) -> Result<(), String> {
    if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
        return Err("image asset IDs must contain 1-128 printable characters".to_owned());
    }
    Ok(())
}

fn qicut_openai_image_boundary() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| format!("could not generate OpenAI multipart boundary: {error}"))?;
    let suffix = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(format!("----QiCutOpenAiImage{suffix}"))
}

fn qicut_openai_multipart_field(body: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(value.as_bytes());
    body.extend_from_slice(b"\r\n");
}

fn qicut_openai_multipart_file(
    body: &mut Vec<u8>,
    boundary: &str,
    name: &str,
    filename: &str,
    mime_type: &str,
    bytes: &[u8],
) {
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {mime_type}\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
}

fn qicut_openai_extension(mime_type: &str) -> &'static str {
    match mime_type {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        _ => "bin",
    }
}

fn qicut_openai_image_reported_cost(answer: &Value, model: &str) -> Option<f64> {
    let usage = answer.get("usage")?;
    let details = usage.get("input_tokens_details");
    let text_tokens = details
        .and_then(|value| value.get("text_tokens"))
        .and_then(Value::as_u64)?;
    let image_tokens = details
        .and_then(|value| value.get("image_tokens"))
        .and_then(Value::as_u64)?;
    let output_tokens = usage.get("output_tokens").and_then(Value::as_u64)?;
    let (text_rate, image_rate, output_rate) = match model {
        "gpt-image-2.6-flare"
        | "gpt-image-2.6-sunburst"
        | "gpt-image-2.5-flare"
        | "gpt-image-2.5-sunburst" => (5e-6, 8e-6, 30e-6),
        _ => return None,
    };
    let cost = text_tokens as f64 * text_rate
        + image_tokens as f64 * image_rate
        + output_tokens as f64 * output_rate;
    cost.is_finite()
        .then_some((cost * 1_000_000.0).round() / 1_000_000.0)
}

pub fn qicut_openai_image_generation(
    plan: &QiCutOpenAiImagePlan,
) -> qicut_project::QiCutAssetGeneration {
    qicut_project::QiCutAssetGeneration {
        provider: "OpenAI".to_owned(),
        model: Some(plan.model.clone()),
        prompt: Some(plan.prompt.clone()),
        parameters: plan.provenance_parameters.clone(),
    }
}
