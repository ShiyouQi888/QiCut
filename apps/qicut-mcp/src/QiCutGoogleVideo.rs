//! Direct Google Gemini Omni video generation for QiCut MCP.

use std::{collections::HashSet, fs, io::Cursor, path::Path, thread, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::ImageReader;
use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetKind, QiCutProject};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use url::Url;
use zeroize::Zeroizing;

pub const QICUT_GOOGLE_VIDEO_MODEL_ID: &str = "gemini-omni-1.2-flash";
const QICUT_GOOGLE_VIDEO_API_ORIGIN: &str = "https://generativelanguage.googleapis.com";
const QICUT_GOOGLE_VIDEO_IMAGE_LIMIT: u64 = 32 << 20;
const QICUT_GOOGLE_VIDEO_INLINE_BUDGET: usize = 64 << 20;
const QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_GOOGLE_VIDEO_OUTPUT_LIMIT: u64 = 200 << 20;
const QICUT_GOOGLE_VIDEO_FILE_POLL_INTERVAL: Duration = Duration::from_secs(10);
const QICUT_GOOGLE_VIDEO_FILE_POLL_LIMIT: usize = 60;

#[derive(Clone, Debug)]
pub struct QiCutGoogleVideoRequest {
    pub service_id: String,
    pub prompt: String,
    pub duration_seconds: Option<u32>,
    pub aspect_ratio: Option<String>,
    pub resolution: String,
    pub first_frame_asset_id: Option<String>,
    pub last_frame_asset_id: Option<String>,
    pub reference_image_asset_ids: Vec<String>,
    pub reference_video_asset_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutGoogleVideoOutput {
    pub bytes: Vec<u8>,
    pub duration_seconds: u32,
    pub aspect_ratio: Option<String>,
    pub resolution: String,
}

pub struct QiCutGoogleImageInput {
    pub asset_id: String,
    pub mime_type: &'static str,
    pub base64_data: String,
    pub width: u32,
    pub height: u32,
}

struct QiCutGoogleVideoUploadedFile {
    name: String,
    uri: String,
    mime_type: String,
    duration_us: u64,
}

pub fn qicut_google_video_models() -> Value {
    json!({
        "provider": "Google Gemini",
        "api_origin": QICUT_GOOGLE_VIDEO_API_ORIGIN,
        "models": [{
            "id": QICUT_GOOGLE_VIDEO_MODEL_ID,
            "name": "Gemini Omni 1.2 Flash",
            "input_modes": ["text_prompt", "first_frame", "first_and_last_frames", "reference_images", "reference_video_clip"],
            "aspect_ratios": ["16:9", "9:16"],
            "duration_seconds": { "minimum": 3, "maximum": 15, "first_and_last_frames_maximum": 10 },
            "maximum_reference_images": 6,
            "resolutions": ["360p", "720p", "1080p", "4k"],
            "generates_audio": true,
            "reference_video_preserves_source_ratio_when_unspecified": true,
            "clip_input_editing": true,
            "clip_input": { "maximum_duration_seconds": 30, "formats": ["MP4", "QuickTime", "WebM"], "can_combine_with_reference_images": true }
        }]
    })
}

pub fn qicut_google_video_generate(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    services: &QiCutServiceStore,
    request: &QiCutGoogleVideoRequest,
) -> Result<QiCutGoogleVideoOutput, String> {
    qicut_google_video_validate_request(request)?;
    qicut_google_video_validate_service(services, &request.service_id)?;
    let (images, resolved_aspect) = qicut_google_video_prepare_images(store, project, request)?;
    let uploaded_clip = request
        .reference_video_asset_id
        .as_deref()
        .map(|asset_id| {
            qicut_google_video_upload_clip(store, project, services, &request.service_id, asset_id)
        })
        .transpose()?;
    let duration_seconds = request.duration_seconds.unwrap_or_else(|| {
        uploaded_clip.as_ref().map_or(8, |clip| {
            ((clip.duration_us + 500_000) / 1_000_000).clamp(3, 15) as u32
        })
    });
    let resolution = request.resolution.to_ascii_lowercase();
    let body = qicut_google_video_build_body(
        request,
        &images,
        resolved_aspect.as_deref(),
        uploaded_clip.as_ref(),
        duration_seconds,
        &resolution,
    );
    let output = qicut_google_video_call_json(
        services,
        &request.service_id,
        "POST",
        "/v1beta/interactions",
        Some(&body),
    )
    .and_then(|response| {
        let video = qicut_google_video_result(&response)?;
        match video {
            QiCutGoogleVideoResult::Inline {
                bytes,
                content_type,
            } => Ok((bytes, content_type, None)),
            QiCutGoogleVideoResult::Uri { uri, file_id } => {
                let downloaded = qicut_google_video_download_uri(
                    services,
                    &request.service_id,
                    &uri,
                    file_id.as_deref(),
                )?;
                Ok((downloaded.0, downloaded.1, file_id))
            }
        }
    });
    if let Some(clip) = uploaded_clip.as_ref() {
        qicut_google_video_delete_file(services, &request.service_id, &clip.name);
    }
    let (bytes, content_type, file_id) = output?;
    if let Some(file_id) = file_id {
        let _ = qicut_google_video_call_bytes(
            services,
            &request.service_id,
            "DELETE",
            &format!("/v1beta/files/{file_id}"),
            None,
            QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
        );
    }
    if content_type != "video/mp4" {
        return Err(format!(
            "Google Gemini returned {content_type}, but QiCut requires an MP4 video"
        ));
    }
    if bytes.is_empty() || bytes.len() as u64 > QICUT_GOOGLE_VIDEO_OUTPUT_LIMIT {
        return Err("Google Gemini video must contain 1 byte to 200 MiB".to_owned());
    }
    Ok(QiCutGoogleVideoOutput {
        bytes,
        duration_seconds,
        aspect_ratio: resolved_aspect,
        resolution,
    })
}

pub fn qicut_google_video_validate_request(
    request: &QiCutGoogleVideoRequest,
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
    if request.reference_image_asset_ids.len() > 6 {
        return Err("Gemini Omni accepts at most 6 reference images".to_owned());
    }
    if request.last_frame_asset_id.is_some() && request.first_frame_asset_id.is_none() {
        return Err("last_frame_asset_id requires first_frame_asset_id".to_owned());
    }
    if request.reference_video_asset_id.is_some()
        && (request.first_frame_asset_id.is_some() || request.last_frame_asset_id.is_some())
    {
        return Err(
            "reference_video_asset_id cannot be combined with first_frame_asset_id or last_frame_asset_id"
                .to_owned(),
        );
    }
    if !request.reference_image_asset_ids.is_empty()
        && (request.first_frame_asset_id.is_some() || request.last_frame_asset_id.is_some())
    {
        return Err(
            "reference_image_asset_ids cannot be combined with first_frame_asset_id or last_frame_asset_id"
                .to_owned(),
        );
    }
    let mut asset_ids = HashSet::new();
    for asset_id in request
        .first_frame_asset_id
        .iter()
        .chain(request.last_frame_asset_id.iter())
        .chain(request.reference_image_asset_ids.iter())
        .chain(request.reference_video_asset_id.iter())
    {
        if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
            return Err("image asset IDs must contain 1-128 printable characters".to_owned());
        }
        if !asset_ids.insert(asset_id) {
            return Err(format!("duplicate image asset ID: {asset_id}"));
        }
    }
    let maximum_duration =
        if request.first_frame_asset_id.is_some() && request.last_frame_asset_id.is_some() {
            10
        } else {
            15
        };
    if request
        .duration_seconds
        .is_some_and(|duration| !(3..=maximum_duration).contains(&duration))
    {
        return Err(format!(
            "duration_seconds must be between 3 and {maximum_duration} for the selected image mode"
        ));
    }
    if let Some(aspect_ratio) = request.aspect_ratio.as_deref()
        && !matches!(aspect_ratio, "16:9" | "9:16")
    {
        return Err("aspect_ratio must be 16:9 or 9:16".to_owned());
    }
    if !matches!(
        request.resolution.to_ascii_lowercase().as_str(),
        "360p" | "720p" | "1080p" | "4k"
    ) {
        return Err("resolution must be 360p, 720p, 1080p, or 4k".to_owned());
    }
    Ok(())
}

fn qicut_google_video_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("Google Gemini service was not found: {service_id}"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("Google Gemini service base URL is invalid: {error}"))?;
    let auth = service
        .auth_header
        .split_once(':')
        .map(|(name, value)| (name.trim(), value.trim()));
    if base.scheme() != "https"
        || base.host_str() != Some("generativelanguage.googleapis.com")
        || base.port_or_known_default() != Some(443)
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return Err(format!(
            "service {service_id} must use the exact base URL {QICUT_GOOGLE_VIDEO_API_ORIGIN}"
        ));
    }
    if !auth.is_some_and(|(name, value)| {
        name.eq_ignore_ascii_case("x-goog-api-key") && value == "{key}"
    }) {
        return Err("Google Gemini service auth_header must be `x-goog-api-key: {key}`".to_owned());
    }
    if !service.has_key {
        return Err(format!(
            "service {service_id} has no protected Google Gemini API key"
        ));
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct QiCutGoogleProviderFile {
    pub name: String,
    pub uri: String,
    pub mime_type: String,
}

pub fn qicut_google_provider_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    qicut_google_video_validate_service(services, service_id)
}

pub fn qicut_google_provider_upload_file(
    services: &QiCutServiceStore,
    service_id: &str,
    bytes: &[u8],
    display_name: &str,
    mime_type: &str,
) -> Result<QiCutGoogleProviderFile, String> {
    qicut_google_video_validate_service(services, service_id)?;
    if bytes.is_empty() || bytes.len() as u64 > QICUT_GOOGLE_VIDEO_OUTPUT_LIMIT {
        return Err("Google Gemini file uploads must contain 1 byte to 200 MiB".to_owned());
    }
    if display_name.is_empty()
        || display_name.len() > 128
        || display_name.chars().any(char::is_control)
        || mime_type.is_empty()
        || mime_type.len() > 128
        || !mime_type.is_ascii()
        || mime_type.chars().any(char::is_control)
    {
        return Err("Google Gemini upload name or MIME type is invalid".to_owned());
    }
    let start_body = serde_json::to_vec(&json!({ "file": { "display_name": display_name } }))
        .map_err(|error| {
            format!("Google Gemini upload request JSON could not be encoded: {error}")
        })?;
    let start_headers = vec![
        ("x-goog-upload-protocol".to_owned(), "resumable".to_owned()),
        ("x-goog-upload-command".to_owned(), "start".to_owned()),
        (
            "x-goog-upload-header-content-length".to_owned(),
            bytes.len().to_string(),
        ),
        (
            "x-goog-upload-header-content-type".to_owned(),
            mime_type.to_owned(),
        ),
    ];
    let started = qicut_google_video_call_with_headers(
        services,
        service_id,
        QiCutGoogleVideoCall {
            method: "POST",
            path: "/upload/v1beta/files",
            headers: &start_headers,
            content_type: Some("application/json"),
            body: Some(&start_body),
            response_limit: QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
        },
    )?;
    if !(200..300).contains(&started.status) {
        return Err(format!(
            "Google Gemini upload setup returned HTTP {}",
            started.status
        ));
    }
    let upload_url = started
        .google_upload_url
        .as_deref()
        .ok_or_else(|| "Google Gemini did not return its resumable upload URL".to_owned())?;
    let upload_path = qicut_google_video_validate_upload_uri(upload_url)?;
    let upload_headers = vec![
        ("x-goog-upload-offset".to_owned(), "0".to_owned()),
        (
            "x-goog-upload-command".to_owned(),
            "upload, finalize".to_owned(),
        ),
    ];
    let uploaded = qicut_google_video_call_with_headers(
        services,
        service_id,
        QiCutGoogleVideoCall {
            method: "POST",
            path: &upload_path,
            headers: &upload_headers,
            content_type: Some(mime_type),
            body: Some(bytes),
            response_limit: QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
        },
    )?;
    let uploaded_body = qicut_google_video_json_response(&uploaded, "file upload")?;
    let file = uploaded_body
        .get("file")
        .ok_or_else(|| "Google Gemini did not retain the uploaded file".to_owned())?;
    let name = file.get("name").and_then(Value::as_str).unwrap_or_default();
    let Some(file_id) = name.strip_prefix("files/") else {
        return Err("Google Gemini returned an invalid uploaded file name".to_owned());
    };
    if file_id.is_empty()
        || !file_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err("Google Gemini returned an invalid uploaded file ID".to_owned());
    }
    let name = format!("files/{file_id}");
    let uri = file.get("uri").and_then(Value::as_str).unwrap_or_default();
    let uri = match qicut_google_video_validate_output_uri(uri) {
        Ok(uri) => uri,
        Err(error) => {
            qicut_google_video_delete_file(services, service_id, &name);
            return Err(error);
        }
    };
    if let Err(error) = qicut_google_video_wait_file_ready(
        services,
        service_id,
        file_id,
        "prepare the uploaded file",
    ) {
        qicut_google_video_delete_file(services, service_id, &name);
        return Err(error);
    }
    let returned_mime = file
        .get("mime_type")
        .or_else(|| file.get("mimeType"))
        .and_then(Value::as_str)
        .unwrap_or(mime_type);
    if !returned_mime.eq_ignore_ascii_case(mime_type) {
        qicut_google_video_delete_file(services, service_id, &name);
        return Err(format!(
            "Google Gemini stored the file as {returned_mime}, but QiCut uploaded it as {mime_type}"
        ));
    }
    Ok(QiCutGoogleProviderFile {
        name,
        uri,
        mime_type: mime_type.to_owned(),
    })
}

pub fn qicut_google_provider_delete_file(
    services: &QiCutServiceStore,
    service_id: &str,
    name: &str,
) {
    if qicut_google_video_validate_service(services, service_id).is_ok() {
        qicut_google_video_delete_file(services, service_id, name);
    }
}

pub fn qicut_google_provider_post_json(
    services: &QiCutServiceStore,
    service_id: &str,
    path: &str,
    body: &Value,
    response_limit: u64,
    response_label: &str,
) -> Result<Value, String> {
    qicut_google_video_validate_service(services, service_id)?;
    let body = serde_json::to_vec(body)
        .map_err(|error| format!("Google Gemini request JSON could not be encoded: {error}"))?;
    let headers = Vec::new();
    let response = qicut_google_video_call_with_headers(
        services,
        service_id,
        QiCutGoogleVideoCall {
            method: "POST",
            path,
            headers: &headers,
            content_type: Some("application/json"),
            body: Some(&body),
            response_limit,
        },
    )?;
    qicut_google_video_json_response(&response, response_label)
}

pub fn qicut_google_prepare_image(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    remaining_encoded_budget: usize,
) -> Result<QiCutGoogleImageInput, String> {
    if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
        return Err("image asset ID must contain 1-128 printable characters".to_owned());
    }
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
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > QICUT_GOOGLE_VIDEO_IMAGE_LIMIT
    {
        return Err(format!(
            "image asset {asset_id} must be a regular file between 1 byte and 32 MiB"
        ));
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("cannot read image asset {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > QICUT_GOOGLE_VIDEO_IMAGE_LIMIT {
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
    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|error| format!("image asset {asset_id} has an invalid image header: {error}"))?;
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
            "image asset {asset_id} exceeds QiCut image dimension limits"
        ));
    }
    let base64_data = STANDARD.encode(bytes);
    let base64_size = base64_data.len();
    let prefix_size = format!("data:{mime_type};base64,").len();
    if prefix_size + base64_size > remaining_encoded_budget {
        return Err(
            "Google Gemini reference images exceed the remaining encoded request budget".to_owned(),
        );
    }
    Ok(QiCutGoogleImageInput {
        asset_id: asset_id.to_owned(),
        mime_type,
        base64_data,
        width,
        height,
    })
}

fn qicut_google_video_prepare_images(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    request: &QiCutGoogleVideoRequest,
) -> Result<(Vec<QiCutGoogleImageInput>, Option<String>), String> {
    let asset_ids = request
        .first_frame_asset_id
        .iter()
        .chain(request.last_frame_asset_id.iter())
        .chain(request.reference_image_asset_ids.iter());
    let mut images = Vec::new();
    let mut encoded_bytes = 0usize;
    for asset_id in asset_ids {
        let remaining_budget = QICUT_GOOGLE_VIDEO_INLINE_BUDGET.saturating_sub(encoded_bytes);
        let image = qicut_google_prepare_image(store, project, asset_id, remaining_budget)?;
        encoded_bytes +=
            format!("data:{};base64,", image.mime_type).len() + image.base64_data.len();
        images.push(image);
    }
    let aspect_ratio = request
        .aspect_ratio
        .clone()
        .or_else(|| {
            request.first_frame_asset_id.as_ref().and_then(|first_id| {
                images
                    .iter()
                    .find(|image| image.asset_id == *first_id)
                    .map(|image| {
                        if image.height > image.width {
                            "9:16"
                        } else {
                            "16:9"
                        }
                        .to_owned()
                    })
            })
        })
        .or_else(|| {
            request
                .reference_video_asset_id
                .is_none()
                .then(|| "16:9".to_owned())
        });
    Ok((images, aspect_ratio))
}

fn qicut_google_video_build_body(
    request: &QiCutGoogleVideoRequest,
    images: &[QiCutGoogleImageInput],
    aspect_ratio: Option<&str>,
    clip: Option<&QiCutGoogleVideoUploadedFile>,
    duration_seconds: u32,
    resolution: &str,
) -> Value {
    let mut body = json!({
        "model": QICUT_GOOGLE_VIDEO_MODEL_ID,
        "response_format": {
            "type": "video",
            "delivery": "uri",
            "resolution": resolution,
            "duration": format!("{duration_seconds}s")
        }
    });
    if let Some(aspect_ratio) = aspect_ratio {
        body["response_format"]["aspect_ratio"] = Value::String(aspect_ratio.to_owned());
    }
    if images.is_empty() && clip.is_none() {
        body["input"] = Value::String(request.prompt.clone());
    } else {
        let mut parts = Vec::with_capacity(images.len() + usize::from(clip.is_some()) + 1);
        if let Some(clip) = clip {
            parts.push(json!({
                "type": "video",
                "uri": clip.uri.as_str(),
                "mime_type": clip.mime_type.as_str()
            }));
        }
        parts.extend(images.iter().map(|image| {
            json!({
                "type": "image",
                "data": image.base64_data.as_str(),
                "mime_type": image.mime_type
            })
        }));
        parts.push(json!({ "type": "text", "text": request.prompt.as_str() }));
        body["input"] = Value::Array(parts);
        if clip.is_none() {
            let task = if request.first_frame_asset_id.is_some()
                && request.last_frame_asset_id.is_none()
            {
                Some("image_to_video")
            } else if !request.reference_image_asset_ids.is_empty() {
                Some("reference_to_video")
            } else {
                None
            };
            if let Some(task) = task {
                body["generation_config"] = json!({ "video_config": { "task": task } });
            }
        }
    }
    body
}

fn qicut_google_video_upload_clip(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    services: &QiCutServiceStore,
    service_id: &str,
    asset_id: &str,
) -> Result<QiCutGoogleVideoUploadedFile, String> {
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| {
            format!("reference video asset {asset_id} is not registered in this project")
        })?;
    if asset.kind != QiCutAssetKind::Video {
        return Err(format!("reference asset {asset_id} is not a video"));
    }
    let duration_us = asset.duration_us.ok_or_else(|| {
        format!(
            "reference video asset {asset_id} must have a known duration no longer than 30 seconds"
        )
    })?;
    if duration_us == 0 || duration_us > 30_050_000 {
        return Err(format!(
            "reference video asset {asset_id} is {:.1} seconds; Gemini Omni accepts up to 30 seconds",
            duration_us as f64 / 1_000_000.0
        ));
    }
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("cannot resolve reference video asset {asset_id}: {error}"))?;
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot inspect reference video asset {asset_id}: {error}"))?;
    if !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > QICUT_GOOGLE_VIDEO_OUTPUT_LIMIT
    {
        return Err(format!(
            "reference video asset {asset_id} must be a regular file between 1 byte and 200 MiB"
        ));
    }
    let extension = Path::new(&asset.relative_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime_type = match extension.as_str() {
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        _ => {
            return Err(format!(
                "reference video asset {asset_id} must use MP4, QuickTime, or WebM"
            ));
        }
    };
    let bytes = fs::read(&path)
        .map_err(|error| format!("cannot read reference video asset {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > QICUT_GOOGLE_VIDEO_OUTPUT_LIMIT {
        return Err(format!(
            "reference video asset {asset_id} exceeds the 200 MiB upload limit"
        ));
    }
    let display_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && !name.chars().any(char::is_control))
        .unwrap_or("qicut-reference-video");
    let start_body = serde_json::to_vec(&json!({ "file": { "display_name": display_name } }))
        .map_err(|error| {
            format!("Google Gemini upload request JSON could not be encoded: {error}")
        })?;
    let start_headers = vec![
        ("x-goog-upload-protocol".to_owned(), "resumable".to_owned()),
        ("x-goog-upload-command".to_owned(), "start".to_owned()),
        (
            "x-goog-upload-header-content-length".to_owned(),
            bytes.len().to_string(),
        ),
        (
            "x-goog-upload-header-content-type".to_owned(),
            mime_type.to_owned(),
        ),
    ];
    let started = qicut_google_video_call_with_headers(
        services,
        service_id,
        QiCutGoogleVideoCall {
            method: "POST",
            path: "/upload/v1beta/files",
            headers: &start_headers,
            content_type: Some("application/json"),
            body: Some(&start_body),
            response_limit: QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
        },
    )?;
    if !(200..300).contains(&started.status) {
        return Err(format!(
            "Google Gemini resumable upload setup returned HTTP {}",
            started.status
        ));
    }
    let upload_url = started
        .google_upload_url
        .as_deref()
        .ok_or_else(|| "Google Gemini did not return its resumable upload URL".to_owned())?;
    let upload_path = qicut_google_video_validate_upload_uri(upload_url)?;
    let finalize_headers = vec![
        ("x-goog-upload-offset".to_owned(), "0".to_owned()),
        (
            "x-goog-upload-command".to_owned(),
            "upload, finalize".to_owned(),
        ),
    ];
    let uploaded = qicut_google_video_call_with_headers(
        services,
        service_id,
        QiCutGoogleVideoCall {
            method: "POST",
            path: &upload_path,
            headers: &finalize_headers,
            content_type: Some(mime_type),
            body: Some(&bytes),
            response_limit: QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
        },
    )?;
    let uploaded_body = qicut_google_video_json_response(&uploaded, "reference video upload")?;
    let Some(file) = uploaded_body.get("file") else {
        return Err("Google Gemini did not retain the uploaded reference clip".to_owned());
    };
    let name = file.get("name").and_then(Value::as_str).unwrap_or_default();
    let Some(file_id) = name.strip_prefix("files/") else {
        return Err("Google Gemini returned an invalid uploaded file name".to_owned());
    };
    if file_id.is_empty()
        || !file_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err("Google Gemini returned an invalid uploaded file ID".to_owned());
    }
    let file_id = file_id.to_owned();
    let uri = file.get("uri").and_then(Value::as_str).unwrap_or_default();
    let uri = match qicut_google_video_validate_output_uri(uri) {
        Ok(uri) => uri,
        Err(error) => {
            qicut_google_video_delete_file(services, service_id, &format!("files/{file_id}"));
            return Err(error);
        }
    };
    if let Err(error) = qicut_google_video_wait_file_ready(
        services,
        service_id,
        &file_id,
        "prepare the reference clip",
    ) {
        qicut_google_video_delete_file(services, service_id, &format!("files/{file_id}"));
        return Err(error);
    }
    let returned_mime = file
        .get("mime_type")
        .or_else(|| file.get("mimeType"))
        .and_then(Value::as_str)
        .unwrap_or(mime_type);
    if returned_mime != mime_type {
        qicut_google_video_delete_file(services, service_id, &format!("files/{file_id}"));
        return Err(format!(
            "Google Gemini stored the reference clip as {returned_mime}, but QiCut uploaded it as {mime_type}"
        ));
    }
    Ok(QiCutGoogleVideoUploadedFile {
        name: format!("files/{file_id}"),
        uri,
        mime_type: mime_type.to_owned(),
        duration_us,
    })
}

enum QiCutGoogleVideoResult {
    Inline {
        bytes: Vec<u8>,
        content_type: String,
    },
    Uri {
        uri: String,
        file_id: Option<String>,
    },
}

fn qicut_google_video_result(
    response: &QiCutGoogleVideoHttpResponse,
) -> Result<QiCutGoogleVideoResult, String> {
    let answer = qicut_google_video_json_response(response, "video generation")?;
    let steps = answer
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            format!(
                "Google Gemini returned no interaction steps (HTTP {})",
                response.status
            )
        })?;
    for step in steps {
        let step_type = step.get("type").and_then(Value::as_str);
        if step_type.is_some_and(|value| value != "model_output") {
            continue;
        }
        let Some(contents) = step.get("content").and_then(Value::as_array) else {
            continue;
        };
        for content in contents {
            if content.get("type").and_then(Value::as_str) != Some("video") {
                continue;
            }
            if let Some(data) = content.get("data").and_then(Value::as_str) {
                let bytes = STANDARD.decode(data).map_err(|error| {
                    format!("Google Gemini returned invalid inline video data: {error}")
                })?;
                let content_type = content
                    .get("mime_type")
                    .or_else(|| content.get("mimeType"))
                    .and_then(Value::as_str)
                    .unwrap_or("video/mp4")
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                return Ok(QiCutGoogleVideoResult::Inline {
                    bytes,
                    content_type,
                });
            }
            if let Some(uri) = content.get("uri").and_then(Value::as_str) {
                let uri = qicut_google_video_validate_output_uri(uri)?;
                let file_id = qicut_google_video_file_id(&uri);
                return Ok(QiCutGoogleVideoResult::Uri { uri, file_id });
            }
        }
    }
    let state = answer
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let error = answer
        .pointer("/error/message")
        .and_then(Value::as_str)
        .map(|message| message.chars().take(500).collect::<String>());
    Err(format!(
        "Google Gemini returned no video output (status: {state}){}",
        error.map_or_else(String::new, |message| format!(": {message}"))
    ))
}

fn qicut_google_video_download_uri(
    services: &QiCutServiceStore,
    service_id: &str,
    uri: &str,
    file_id: Option<&str>,
) -> Result<(Vec<u8>, String), String> {
    if let Some(file_id) = file_id {
        qicut_google_video_wait_file_ready(
            services,
            service_id,
            file_id,
            "finish the generated video",
        )?;
    }
    let parsed =
        Url::parse(uri).map_err(|error| format!("Google Gemini output URI is invalid: {error}"))?;
    let mut path = parsed.path().to_owned();
    if let Some(query) = parsed.query() {
        path.push('?');
        path.push_str(query);
    }
    let response = qicut_google_video_call_bytes(
        services,
        service_id,
        "GET",
        &path,
        None,
        QICUT_GOOGLE_VIDEO_OUTPUT_LIMIT,
    )?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Google Gemini video download returned HTTP {}",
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
    Ok((response.body, content_type))
}

fn qicut_google_video_wait_file_ready(
    services: &QiCutServiceStore,
    service_id: &str,
    file_id: &str,
    action: &str,
) -> Result<(), String> {
    for poll_index in 0..QICUT_GOOGLE_VIDEO_FILE_POLL_LIMIT {
        let response = qicut_google_video_call_bytes(
            services,
            service_id,
            "GET",
            &format!("/v1beta/files/{file_id}"),
            None,
            QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
        )?;
        let answer = qicut_google_video_json_response(&response, "file status")?;
        match answer.get("state").and_then(Value::as_str) {
            Some("ACTIVE") | None => return Ok(()),
            Some("FAILED") => {
                let message = answer
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("file processing failed");
                return Err(format!("Google Gemini could not {action}: {message}"));
            }
            Some(_) if poll_index + 1 < QICUT_GOOGLE_VIDEO_FILE_POLL_LIMIT => {
                thread::sleep(QICUT_GOOGLE_VIDEO_FILE_POLL_INTERVAL);
            }
            Some(_) => {}
        }
    }
    Err(format!(
        "Google Gemini could not {action} within 10 minutes"
    ))
}

fn qicut_google_video_delete_file(services: &QiCutServiceStore, service_id: &str, name: &str) {
    let Some(file_id) = name.strip_prefix("files/") else {
        return;
    };
    if file_id.is_empty()
        || !file_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return;
    }
    let _ = qicut_google_video_call_bytes(
        services,
        service_id,
        "DELETE",
        &format!("/v1beta/files/{file_id}"),
        None,
        QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
    );
}

fn qicut_google_video_validate_upload_uri(uri: &str) -> Result<Zeroizing<String>, String> {
    let url =
        Url::parse(uri).map_err(|error| format!("Google Gemini upload URL is invalid: {error}"))?;
    if url.scheme() != "https"
        || url.host_str() != Some("generativelanguage.googleapis.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.path() != "/upload/v1beta/files"
        || url.query().is_none_or(str::is_empty)
    {
        return Err(
            "Google Gemini resumable upload URL must stay on the exact configured upload endpoint"
                .to_owned(),
        );
    }
    let mut path = Zeroizing::new(url.path().to_owned());
    path.push('?');
    path.push_str(url.query().unwrap_or_default());
    Ok(path)
}

fn qicut_google_video_validate_output_uri(uri: &str) -> Result<String, String> {
    if uri.len() > 8192 {
        return Err("Google Gemini output URI exceeds QiCut's 8 KiB limit".to_owned());
    }
    let url =
        Url::parse(uri).map_err(|error| format!("Google Gemini output URI is invalid: {error}"))?;
    if url.scheme() != "https"
        || url.host_str() != Some("generativelanguage.googleapis.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query().is_some_and(|query| query.len() > 2048)
    {
        return Err("Google Gemini output URI must stay on its configured HTTPS origin".to_owned());
    }
    let path = url.path();
    let is_file_path = path.strip_prefix("/v1beta/files/").is_some()
        || path.strip_prefix("/download/v1beta/files/").is_some();
    if !is_file_path || qicut_google_video_file_id(uri).is_none() {
        return Err("Google Gemini output URI must address one Google Files API object".to_owned());
    }
    Ok(url.to_string())
}

fn qicut_google_video_file_id(uri: &str) -> Option<String> {
    let url = Url::parse(uri).ok()?;
    let segments = url.path_segments()?.collect::<Vec<_>>();
    let files_index = segments.iter().position(|segment| *segment == "files")?;
    if segments.len() != files_index + 2 {
        return None;
    }
    let file_id = *segments.get(files_index + 1)?;
    let file_id = file_id.strip_suffix(":download").unwrap_or(file_id);
    if file_id.is_empty()
        || !file_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return None;
    }
    Some(file_id.to_owned())
}

struct QiCutGoogleVideoHttpResponse {
    status: u16,
    content_type: Option<String>,
    google_upload_url: Option<Zeroizing<String>>,
    body: Vec<u8>,
}

struct QiCutGoogleVideoCall<'a> {
    method: &'a str,
    path: &'a str,
    headers: &'a [(String, String)],
    content_type: Option<&'a str>,
    body: Option<&'a [u8]>,
    response_limit: u64,
}

fn qicut_google_video_call_json(
    services: &QiCutServiceStore,
    service_id: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<QiCutGoogleVideoHttpResponse, String> {
    let body = body
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|error| format!("Google Gemini request JSON could not be encoded: {error}"))?;
    qicut_google_video_call_bytes(
        services,
        service_id,
        method,
        path,
        body.as_deref(),
        QICUT_GOOGLE_VIDEO_JSON_RESPONSE_LIMIT,
    )
}

fn qicut_google_video_call_bytes(
    services: &QiCutServiceStore,
    service_id: &str,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    response_limit: u64,
) -> Result<QiCutGoogleVideoHttpResponse, String> {
    let headers = Vec::new();
    qicut_google_video_call_with_headers(
        services,
        service_id,
        QiCutGoogleVideoCall {
            method,
            path,
            headers: &headers,
            content_type: body.map(|_| "application/json"),
            body,
            response_limit,
        },
    )
}

fn qicut_google_video_call_with_headers(
    services: &QiCutServiceStore,
    service_id: &str,
    call: QiCutGoogleVideoCall<'_>,
) -> Result<QiCutGoogleVideoHttpResponse, String> {
    let response = services
        .call_bounded(
            service_id,
            QiCutServiceRequest {
                method: call.method,
                path: call.path,
                headers: call.headers,
                content_type: call.content_type,
                body: call.body,
                response_completion: None,
            },
            call.response_limit,
        )
        .map_err(|error| error.to_string())?;
    Ok(QiCutGoogleVideoHttpResponse {
        status: response.status,
        content_type: response.content_type,
        google_upload_url: response.google_upload_url,
        body: response.body,
    })
}

fn qicut_google_video_json_response(
    response: &QiCutGoogleVideoHttpResponse,
    label: &str,
) -> Result<Value, String> {
    if !(200..300).contains(&response.status) {
        let detail = serde_json::from_slice::<Value>(&response.body)
            .ok()
            .and_then(|value| {
                value
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .map(|message| format!(": {}", message.chars().take(500).collect::<String>()))
            .unwrap_or_default();
        return Err(format!(
            "Google Gemini {label} returned HTTP {}{detail}",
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
    if !content_type.contains("json") {
        return Err(format!(
            "Google Gemini {label} response is not JSON ({content_type})"
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Google Gemini {label} response JSON is invalid: {error}"))
}
