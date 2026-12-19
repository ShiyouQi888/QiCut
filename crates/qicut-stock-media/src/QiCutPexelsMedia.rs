//! Native Pexels video search and selected-clip download for QiCut.

use qicut_services::{
    QiCutPexelsImageFile, QiCutPexelsVideoFile, QiCutServiceRequest, QiCutServiceStore,
    qicut_fetch_pexels_image_file, qicut_fetch_pexels_video_file,
};
use serde::Serialize;
use serde_json::Value;
use url::Url;

const QICUT_PEXELS_API_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_PEXELS_VIDEO_RESPONSE_LIMIT: u64 = 200 << 20;
const QICUT_PEXELS_IMAGE_RESPONSE_LIMIT: u64 = 64 << 20;
const QICUT_PEXELS_VIDEO_TARGET_WIDTH: u32 = 1920;

#[derive(Clone, Debug, Serialize)]
pub struct QiCutPexelsVideo {
    pub video_id: u64,
    pub page_url: String,
    pub creator: String,
    pub duration_seconds: Option<f64>,
    pub width: u32,
    pub height: u32,
    pub thumbnail_url: Option<String>,
}

pub struct QiCutPexelsVideoDownload {
    pub video: QiCutPexelsVideo,
    pub file: QiCutPexelsVideoFile,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutPexelsPhoto {
    pub photo_id: u64,
    pub page_url: String,
    pub photographer: String,
    pub width: u32,
    pub height: u32,
    pub alt_text: Option<String>,
    pub thumbnail_url: Option<String>,
}

pub struct QiCutPexelsPhotoDownload {
    pub photo: QiCutPexelsPhoto,
    pub file: QiCutPexelsImageFile,
}

pub fn qicut_pexels_photo_search(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<QiCutPexelsPhoto>, String> {
    qicut_validate_pexels_service(services, service_id)?;
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 256 || query.chars().any(char::is_control) {
        return Err("query must contain 1-256 printable characters".to_owned());
    }
    if !(1..=40).contains(&limit) {
        return Err("limit must be between 1 and 40".to_owned());
    }
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("query", query);
    params.append_pair("per_page", &limit.saturating_add(2).min(80).to_string());
    let path = format!("/v1/search?{}", params.finish());
    let response = qicut_pexels_api_json(services, service_id, &path)?;
    let photos = response
        .get("photos")
        .and_then(Value::as_array)
        .ok_or_else(|| "Pexels photo search response has no photos array".to_owned())?;
    let mut found = Vec::with_capacity(limit);
    for item in photos {
        if let Some(photo) = qicut_pexels_photo_from_api(item)
            && found.len() < limit
        {
            found.push(photo);
        }
    }
    Ok(found)
}

pub fn qicut_pexels_photo_download(
    services: &QiCutServiceStore,
    service_id: &str,
    photo_id: u64,
) -> Result<QiCutPexelsPhotoDownload, String> {
    qicut_validate_pexels_service(services, service_id)?;
    if photo_id == 0 {
        return Err("photo_id must be a positive Pexels photo ID".to_owned());
    }
    let response = qicut_pexels_api_json(services, service_id, &format!("/v1/photos/{photo_id}"))?;
    if response.get("id").and_then(Value::as_u64) != Some(photo_id) {
        return Err("Pexels returned a different photo ID than requested".to_owned());
    }
    let photo = qicut_pexels_photo_from_api(&response).ok_or_else(|| {
        "Pexels returned photo metadata without a supported source image".to_owned()
    })?;
    let image_url = qicut_best_photo_file(&response).ok_or_else(|| {
        "Pexels returned photo metadata without a supported source image".to_owned()
    })?;
    let file = qicut_fetch_pexels_image_file(&image_url, QICUT_PEXELS_IMAGE_RESPONSE_LIMIT)
        .map_err(|error| error.to_string())?;
    Ok(QiCutPexelsPhotoDownload { photo, file })
}

pub fn qicut_pexels_video_search(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    orientation: Option<&str>,
    limit: usize,
) -> Result<Vec<QiCutPexelsVideo>, String> {
    qicut_validate_pexels_service(services, service_id)?;
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 256 || query.chars().any(char::is_control) {
        return Err("query must contain 1-256 printable characters".to_owned());
    }
    if !(1..=40).contains(&limit) {
        return Err("limit must be between 1 and 40".to_owned());
    }
    let orientation = orientation
        .map(|value| match value {
            "landscape" | "portrait" | "square" => Ok(value),
            _ => Err("orientation must be landscape, portrait, or square".to_owned()),
        })
        .transpose()?;
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("query", query);
    params.append_pair("per_page", &limit.saturating_add(2).min(80).to_string());
    if let Some(orientation) = orientation {
        params.append_pair("orientation", orientation);
    }
    let path = format!("/v1/videos/search?{}", params.finish());
    let response = qicut_pexels_api_json(services, service_id, &path)?;
    let videos = response
        .get("videos")
        .and_then(Value::as_array)
        .ok_or_else(|| "Pexels video search response has no videos array".to_owned())?;
    let mut found = Vec::with_capacity(limit);
    for item in videos {
        if let Some(video) = qicut_pexels_video_from_api(item)
            && found.len() < limit
        {
            found.push(video);
        }
    }
    Ok(found)
}

pub fn qicut_pexels_video_download(
    services: &QiCutServiceStore,
    service_id: &str,
    video_id: u64,
) -> Result<QiCutPexelsVideoDownload, String> {
    qicut_validate_pexels_service(services, service_id)?;
    if video_id == 0 {
        return Err("video_id must be a positive Pexels video ID".to_owned());
    }
    let response = qicut_pexels_api_json(
        services,
        service_id,
        &format!("/v1/videos/videos/{video_id}"),
    )?;
    if response.get("id").and_then(Value::as_u64) != Some(video_id) {
        return Err("Pexels returned a different video ID than requested".to_owned());
    }
    let video = qicut_pexels_video_from_api(&response)
        .ok_or_else(|| "Pexels video has no supported Full-HD-near MP4 file".to_owned())?;
    let file_url = qicut_best_video_file(&response)
        .map(|file| file.0)
        .ok_or_else(|| "Pexels video has no supported Full-HD-near MP4 file".to_owned())?;
    let file = qicut_fetch_pexels_video_file(&file_url, QICUT_PEXELS_VIDEO_RESPONSE_LIMIT)
        .map_err(|error| error.to_string())?;
    Ok(QiCutPexelsVideoDownload { video, file })
}

fn qicut_validate_pexels_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("configured QiCut service {service_id} was not found"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("configured Pexels API URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some("api.pexels.com")
        || base.port().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(
            "the selected service must use the exact HTTPS origin https://api.pexels.com"
                .to_owned(),
        );
    }
    if !service.has_key {
        return Err("the selected Pexels service has no saved API key".to_owned());
    }
    Ok(())
}

fn qicut_pexels_api_json(
    services: &QiCutServiceStore,
    service_id: &str,
    path: &str,
) -> Result<Value, String> {
    let headers = [("Authorization".to_owned(), "{key}".to_owned())];
    let response = services
        .call_bounded(
            service_id,
            QiCutServiceRequest {
                method: "GET",
                path,
                headers: &headers,
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_PEXELS_API_RESPONSE_LIMIT,
        )
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        return Err(format!("Pexels API returned HTTP {}", response.status));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Pexels API returned invalid JSON: {error}"))
}

fn qicut_pexels_video_from_api(item: &Value) -> Option<QiCutPexelsVideo> {
    let video_id = item.get("id")?.as_u64().filter(|id| *id > 0)?;
    let page_url = item.get("url")?.as_str()?.to_owned();
    if !qicut_pexels_page_url_is_valid(&page_url) {
        return None;
    }
    let (_, width, height) = qicut_best_video_file(item)?;
    let creator = item
        .get("user")
        .and_then(|user| user.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| {
            !name.is_empty() && name.chars().count() <= 256 && !name.chars().any(char::is_control)
        })
        .unwrap_or("unknown")
        .to_owned();
    let duration_seconds = item
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|duration| duration.is_finite() && *duration > 0.0 && *duration <= 86_400.0);
    let thumbnail_url = item
        .get("image")
        .and_then(Value::as_str)
        .filter(|url| qicut_pexels_thumbnail_url_is_valid(url))
        .map(str::to_owned);
    Some(QiCutPexelsVideo {
        video_id,
        page_url,
        creator,
        duration_seconds,
        width,
        height,
        thumbnail_url,
    })
}

fn qicut_pexels_photo_from_api(item: &Value) -> Option<QiCutPexelsPhoto> {
    let photo_id = item.get("id")?.as_u64().filter(|id| *id > 0)?;
    let page_url = item.get("url")?.as_str()?.to_owned();
    if !qicut_pexels_photo_page_url_is_valid(&page_url) {
        return None;
    }
    qicut_best_photo_file(item)?;
    let width = item
        .get("width")?
        .as_u64()?
        .try_into()
        .ok()
        .filter(|width: &u32| (1..=16_384).contains(width))?;
    let height = item
        .get("height")?
        .as_u64()?
        .try_into()
        .ok()
        .filter(|height: &u32| (1..=16_384).contains(height))?;
    let photographer = item
        .get("photographer")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| {
            !name.is_empty() && name.chars().count() <= 256 && !name.chars().any(char::is_control)
        })
        .unwrap_or("unknown")
        .to_owned();
    let alt_text = item
        .get("alt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| {
            !text.is_empty() && text.chars().count() <= 500 && !text.chars().any(char::is_control)
        })
        .map(str::to_owned);
    let thumbnail_url = item
        .get("src")
        .and_then(|src| src.get("medium").or_else(|| src.get("small")))
        .and_then(Value::as_str)
        .filter(|url| qicut_pexels_image_url_is_valid(url))
        .map(str::to_owned);
    Some(QiCutPexelsPhoto {
        photo_id,
        page_url,
        photographer,
        width,
        height,
        alt_text,
        thumbnail_url,
    })
}

fn qicut_best_photo_file(item: &Value) -> Option<String> {
    let src = item.get("src")?;
    ["large2x", "original"]
        .into_iter()
        .filter_map(|key| src.get(key).and_then(Value::as_str))
        .find(|url| qicut_pexels_image_url_is_valid(url))
        .map(str::to_owned)
}

fn qicut_best_video_file(item: &Value) -> Option<(String, u32, u32)> {
    let files = item.get("video_files")?.as_array()?;
    files
        .iter()
        .filter_map(|file| {
            let url = file.get("link")?.as_str()?.to_owned();
            let content_type = file.get("file_type")?.as_str()?.to_ascii_lowercase();
            let width = file
                .get("width")?
                .as_u64()?
                .try_into()
                .ok()
                .filter(|width: &u32| (1..=16_384).contains(width))?;
            let height = file
                .get("height")?
                .as_u64()?
                .try_into()
                .ok()
                .filter(|height: &u32| (1..=16_384).contains(height))?;
            if content_type.split(';').next().map(str::trim) != Some("video/mp4")
                || !qicut_pexels_file_url_is_valid(&url)
            {
                return None;
            }
            Some((url, width, height))
        })
        .min_by_key(|(_, width, _)| width.abs_diff(QICUT_PEXELS_VIDEO_TARGET_WIDTH))
}

fn qicut_pexels_file_url_is_valid(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("videos.pexels.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().starts_with("/video-files/")
}

fn qicut_pexels_page_url_is_valid(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && matches!(url.host_str(), Some("www.pexels.com" | "pexels.com"))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().starts_with("/video/")
}

fn qicut_pexels_photo_page_url_is_valid(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && matches!(url.host_str(), Some("www.pexels.com" | "pexels.com"))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (url.path().starts_with("/photo/") || url.path().starts_with("/photos/"))
}

fn qicut_pexels_image_url_is_valid(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("images.pexels.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.path().starts_with("/photos/")
        && url.query().is_none_or(|query| query.len() <= 1024)
}

fn qicut_pexels_thumbnail_url_is_valid(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("images.pexels.com" | "videos.pexels.com")
        )
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}
