//! Native Pixabay photo/video search and selected-asset take flows.

use qicut_services::{
    QiCutPixabayImageFile, QiCutPixabayVideoFile, QiCutServiceRequest, QiCutServiceStore,
    qicut_fetch_pixabay_image_file, qicut_fetch_pixabay_video_file,
};
use serde::Serialize;
use serde_json::Value;
use url::Url;

const QICUT_PIXABAY_API_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_PIXABAY_IMAGE_RESPONSE_LIMIT: u64 = 64 << 20;
const QICUT_PIXABAY_VIDEO_RESPONSE_LIMIT: u64 = 200 << 20;

#[derive(Clone, Debug, Serialize)]
pub struct QiCutPixabayPhoto {
    pub photo_id: u64,
    pub page_url: String,
    pub user: String,
    pub width: u32,
    pub height: u32,
    pub tags: Option<String>,
    pub thumbnail_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutPixabayVideo {
    pub video_id: u64,
    pub page_url: String,
    pub user: String,
    pub duration_seconds: Option<u64>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutPixabayPhotoSearch {
    pub provider: String,
    pub query: String,
    pub query_truncated: bool,
    pub image_type: String,
    pub photos: Vec<QiCutPixabayPhoto>,
    pub count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutPixabayVideoSearch {
    pub provider: String,
    pub query: String,
    pub query_truncated: bool,
    pub video_type: String,
    pub videos: Vec<QiCutPixabayVideo>,
    pub count: usize,
}

pub struct QiCutPixabayPhotoDownload {
    pub photo: QiCutPixabayPhoto,
    pub file: QiCutPixabayImageFile,
}

pub struct QiCutPixabayVideoDownload {
    pub video: QiCutPixabayVideo,
    pub file: QiCutPixabayVideoFile,
}

pub fn qicut_pixabay_photo_search(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    image_type: Option<&str>,
    limit: usize,
) -> Result<QiCutPixabayPhotoSearch, String> {
    let (query, query_truncated) = qicut_pixabay_query(query)?;
    let image_type = qicut_pixabay_type(image_type, &["photo", "illustration", "all"], "photo")?;
    let hits = qicut_pixabay_search(services, service_id, &query, "image", &image_type, limit)?;
    let mut photos = Vec::with_capacity(limit);
    for hit in hits {
        if let Some(photo) = qicut_pixabay_photo_from_api(&hit)
            && photos.len() < limit
        {
            photos.push(photo);
        }
    }
    let count = photos.len();
    Ok(QiCutPixabayPhotoSearch {
        provider: "pixabay".to_owned(),
        query,
        query_truncated,
        image_type,
        photos,
        count,
    })
}

pub fn qicut_pixabay_video_search(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    video_type: Option<&str>,
    limit: usize,
) -> Result<QiCutPixabayVideoSearch, String> {
    let (query, query_truncated) = qicut_pixabay_query(query)?;
    let video_type = qicut_pixabay_type(video_type, &["film", "animation", "all"], "film")?;
    let hits = qicut_pixabay_search(services, service_id, &query, "video", &video_type, limit)?;
    let mut videos = Vec::with_capacity(limit);
    for hit in hits {
        if let Some(video) = qicut_pixabay_video_from_api(&hit)
            && videos.len() < limit
        {
            videos.push(video);
        }
    }
    let count = videos.len();
    Ok(QiCutPixabayVideoSearch {
        provider: "pixabay".to_owned(),
        query,
        query_truncated,
        video_type,
        videos,
        count,
    })
}

pub fn qicut_pixabay_photo_download(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    image_type: Option<&str>,
    photo_id: u64,
) -> Result<QiCutPixabayPhotoDownload, String> {
    if photo_id == 0 {
        return Err("photo_id must be a positive Pixabay photo ID".to_owned());
    }
    let (query, _) = qicut_pixabay_query(query)?;
    let image_type = qicut_pixabay_type(image_type, &["photo", "illustration", "all"], "photo")?;
    let hit =
        qicut_pixabay_find_selected(services, service_id, &query, "image", &image_type, photo_id)?;
    let photo = qicut_pixabay_photo_from_api(&hit).ok_or_else(|| {
        "Pixabay photo is no longer available with a supported image URL".to_owned()
    })?;
    let image_url = qicut_pixabay_photo_file_url(&hit)
        .ok_or_else(|| "Pixabay photo has no supported large image URL".to_owned())?;
    let file = qicut_fetch_pixabay_image_file(&image_url, QICUT_PIXABAY_IMAGE_RESPONSE_LIMIT)
        .map_err(|error| error.to_string())?;
    Ok(QiCutPixabayPhotoDownload { photo, file })
}

pub fn qicut_pixabay_video_download(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    video_type: Option<&str>,
    video_id: u64,
) -> Result<QiCutPixabayVideoDownload, String> {
    if video_id == 0 {
        return Err("video_id must be a positive Pixabay video ID".to_owned());
    }
    let (query, _) = qicut_pixabay_query(query)?;
    let video_type = qicut_pixabay_type(video_type, &["film", "animation", "all"], "film")?;
    let hit =
        qicut_pixabay_find_selected(services, service_id, &query, "video", &video_type, video_id)?;
    let video = qicut_pixabay_video_from_api(&hit).ok_or_else(|| {
        "Pixabay video is no longer available with a supported MP4 URL".to_owned()
    })?;
    let video_url = qicut_pixabay_video_file_url(&hit)
        .map(|file| file.0)
        .ok_or_else(|| "Pixabay video has no supported rendition URL".to_owned())?;
    let file = qicut_fetch_pixabay_video_file(&video_url, QICUT_PIXABAY_VIDEO_RESPONSE_LIMIT)
        .map_err(|error| error.to_string())?;
    Ok(QiCutPixabayVideoDownload { video, file })
}

fn qicut_pixabay_query(query: &str) -> Result<(String, bool), String> {
    let query = query.trim();
    if query.is_empty() || query.chars().any(char::is_control) {
        return Err("query must contain printable search text".to_owned());
    }
    let mut chars = query.chars();
    let shortened = chars.by_ref().take(100).collect::<String>();
    let truncated = chars.next().is_some();
    Ok((shortened, truncated))
}

fn qicut_pixabay_type(
    value: Option<&str>,
    allowed: &[&str],
    default: &str,
) -> Result<String, String> {
    let value = value.unwrap_or(default);
    if !allowed.contains(&value) {
        return Err(format!("media type must be one of {}", allowed.join(", ")));
    }
    Ok(value.to_owned())
}

fn qicut_pixabay_search(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    media_kind: &str,
    media_type: &str,
    limit: usize,
) -> Result<Vec<Value>, String> {
    qicut_validate_pixabay_service(services, service_id)?;
    if !(1..=40).contains(&limit) {
        return Err("limit must be between 1 and 40".to_owned());
    }
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("q", query);
    params.append_pair(
        if media_kind == "video" {
            "video_type"
        } else {
            "image_type"
        },
        media_type,
    );
    params.append_pair("safesearch", "true");
    params.append_pair(
        "per_page",
        &limit.saturating_add(2).clamp(3, 200).to_string(),
    );
    let route = if media_kind == "video" {
        "/api/videos/"
    } else {
        "/api/"
    };
    let path = format!("{route}?key={{key}}&{}", params.finish());
    let response = qicut_pixabay_api_json(services, service_id, &path)?;
    response
        .get("hits")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| "Pixabay API response has no hits array".to_owned())
}

fn qicut_pixabay_find_selected(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    media_kind: &str,
    media_type: &str,
    selected_id: u64,
) -> Result<Value, String> {
    let hits = qicut_pixabay_search(services, service_id, query, media_kind, media_type, 40)?;
    hits.into_iter()
        .find(|hit| hit.get("id").and_then(Value::as_u64) == Some(selected_id))
        .ok_or_else(|| {
            "the selected Pixabay result is no longer in the current search; search again before taking it".to_owned()
        })
}

fn qicut_validate_pixabay_service(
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
        .map_err(|error| format!("configured Pixabay API URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some("pixabay.com")
        || base.port().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(
            "the selected service must use the exact HTTPS origin https://pixabay.com".to_owned(),
        );
    }
    if !service.has_key {
        return Err("the selected Pixabay service has no saved API key".to_owned());
    }
    Ok(())
}

fn qicut_pixabay_api_json(
    services: &QiCutServiceStore,
    service_id: &str,
    path: &str,
) -> Result<Value, String> {
    let response = services
        .call_bounded(
            service_id,
            QiCutServiceRequest {
                method: "GET",
                path,
                headers: &[],
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_PIXABAY_API_RESPONSE_LIMIT,
        )
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Pixabay API returned HTTP {}; verify the saved key and Pixabay account limits",
            response.status
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Pixabay API returned invalid JSON: {error}"))
}

fn qicut_pixabay_photo_from_api(hit: &Value) -> Option<QiCutPixabayPhoto> {
    let photo_id = hit.get("id")?.as_u64().filter(|id| *id > 0)?;
    let page_url = hit.get("pageURL")?.as_str()?.to_owned();
    if !qicut_pixabay_page_url_is_valid(&page_url, "photos") {
        return None;
    }
    qicut_pixabay_photo_file_url(hit)?;
    let width = qicut_pixabay_dimension(hit.get("imageWidth")?.as_u64()?)?;
    let height = qicut_pixabay_dimension(hit.get("imageHeight")?.as_u64()?)?;
    let user = qicut_pixabay_text(hit.get("user").and_then(Value::as_str), 256);
    let tags = qicut_pixabay_text_option(hit.get("tags").and_then(Value::as_str), 512);
    let thumbnail_url = hit
        .get("previewURL")
        .and_then(Value::as_str)
        .filter(|url| qicut_pixabay_image_url_is_valid(url))
        .map(str::to_owned);
    Some(QiCutPixabayPhoto {
        photo_id,
        page_url,
        user,
        width,
        height,
        tags,
        thumbnail_url,
    })
}

fn qicut_pixabay_video_from_api(hit: &Value) -> Option<QiCutPixabayVideo> {
    let video_id = hit.get("id")?.as_u64().filter(|id| *id > 0)?;
    let page_url = hit.get("pageURL")?.as_str()?.to_owned();
    if !qicut_pixabay_page_url_is_valid(&page_url, "videos") {
        return None;
    }
    let (_, width, height) = qicut_pixabay_video_file_url(hit)?;
    let duration_seconds = hit
        .get("duration")
        .and_then(Value::as_u64)
        .filter(|duration| *duration > 0 && *duration <= 86_400);
    Some(QiCutPixabayVideo {
        video_id,
        page_url,
        user: qicut_pixabay_text(hit.get("user").and_then(Value::as_str), 256),
        duration_seconds,
        width,
        height,
    })
}

fn qicut_pixabay_photo_file_url(hit: &Value) -> Option<String> {
    ["largeImageURL", "webformatURL"]
        .into_iter()
        .filter_map(|key| hit.get(key).and_then(Value::as_str))
        .find(|url| qicut_pixabay_image_url_is_valid(url))
        .map(str::to_owned)
}

fn qicut_pixabay_video_file_url(hit: &Value) -> Option<(String, u32, u32)> {
    let videos = hit.get("videos")?;
    ["medium", "large", "small", "tiny"]
        .into_iter()
        .filter_map(|quality| videos.get(quality))
        .find_map(|file| {
            let url = file.get("url")?.as_str()?.to_owned();
            let width = qicut_pixabay_dimension(file.get("width")?.as_u64()?)?;
            let height = qicut_pixabay_dimension(file.get("height")?.as_u64()?)?;
            qicut_pixabay_video_url_is_valid(&url).then_some((url, width, height))
        })
}

fn qicut_pixabay_dimension(value: u64) -> Option<u32> {
    let dimension = u32::try_from(value).ok()?;
    (1..=16_384).contains(&dimension).then_some(dimension)
}

fn qicut_pixabay_text(value: Option<&str>, maximum: usize) -> String {
    value
        .map(str::trim)
        .filter(|text| {
            !text.is_empty()
                && text.chars().count() <= maximum
                && !text.chars().any(char::is_control)
        })
        .unwrap_or("unknown")
        .to_owned()
}

fn qicut_pixabay_text_option(value: Option<&str>, maximum: usize) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| {
            !text.is_empty()
                && text.chars().count() <= maximum
                && !text.chars().any(char::is_control)
        })
        .map(str::to_owned)
}

fn qicut_pixabay_page_url_is_valid(value: &str, media_kind: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    let expected_path = if media_kind == "video" {
        "/videos/"
    } else {
        "/photos/"
    };
    url.scheme() == "https"
        && url.host_str() == Some("pixabay.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path().starts_with(expected_path)
}

fn qicut_pixabay_image_url_is_valid(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("pixabay.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().starts_with("/get/")
}

fn qicut_pixabay_video_url_is_valid(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("cdn.pixabay.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().starts_with("/video/")
}
