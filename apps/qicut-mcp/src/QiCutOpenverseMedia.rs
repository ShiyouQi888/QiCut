//! Anonymous Openverse image search and fixed-origin media retrieval.
//!
//! Search metadata is re-resolved against the original query before taking an image. The image
//! bytes are fetched from Openverse's own thumbnail proxy, never from a result-selected URL.

use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde::Deserialize;
use url::Url;

use super::qicut_remote_media::{
    QiCutRemoteMediaId, QiCutRemoteMediaItem, QiCutRemoteMediaProvider, QiCutRemoteMediaType,
};

const QICUT_OPENVERSE_ORIGIN: &str = "https://api.openverse.org";
const QICUT_OPENVERSE_SEARCH_RESPONSE_LIMIT: u64 = 4 << 20;
const QICUT_OPENVERSE_IMAGE_RESPONSE_LIMIT: u64 = 64 << 20;
const QICUT_OPENVERSE_ANONYMOUS_PAGE_SIZE: usize = 20;

#[derive(Deserialize)]
struct QiCutOpenverseSearchResponse {
    results: Vec<QiCutOpenverseImageRecord>,
}

#[derive(Deserialize)]
struct QiCutOpenverseImageRecord {
    id: String,
    title: Option<String>,
    foreign_landing_url: Option<String>,
    creator: Option<String>,
    creator_url: Option<String>,
    license: Option<String>,
    license_version: Option<String>,
    license_url: Option<String>,
    attribution: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

pub struct QiCutOpenverseImageDownload {
    pub item: QiCutRemoteMediaItem,
    pub bytes: Vec<u8>,
    pub content_type: String,
}

pub fn qicut_openverse_image_search(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<QiCutRemoteMediaItem>, String> {
    let query = qicut_openverse_validate_query(query)?;
    if !(1..=40).contains(&limit) {
        return Err("Openverse result limit must be between 1 and 40".to_owned());
    }
    let page_size = limit.min(QICUT_OPENVERSE_ANONYMOUS_PAGE_SIZE);
    let query_string = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("q", query)
        .append_pair("page_size", &page_size.to_string())
        .append_pair("page", "1")
        .append_pair("mature", "false")
        .finish();
    let response = qicut_openverse_get_json(
        services,
        service_id,
        &format!("/v1/images/?{query_string}"),
        QICUT_OPENVERSE_SEARCH_RESPONSE_LIMIT,
    )?;
    let response: QiCutOpenverseSearchResponse = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Openverse returned invalid image search JSON: {error}"))?;
    let results = response
        .results
        .into_iter()
        .filter_map(qicut_openverse_image_record_to_item)
        .take(page_size)
        .collect();
    Ok(results)
}

pub fn qicut_openverse_image_download(
    services: &QiCutServiceStore,
    service_id: &str,
    remote_id: &QiCutRemoteMediaId,
    query: &str,
) -> Result<QiCutOpenverseImageDownload, String> {
    let identifier = match remote_id {
        QiCutRemoteMediaId::Text(value) => qicut_openverse_validate_uuid(value)?,
        QiCutRemoteMediaId::Number(_) => {
            return Err("Openverse remote IDs must be UUID strings".to_owned());
        }
    };
    let query = qicut_openverse_validate_query(query)?;
    let query_string = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("q", query)
        .append_pair(
            "page_size",
            &QICUT_OPENVERSE_ANONYMOUS_PAGE_SIZE.to_string(),
        )
        .append_pair("page", "1")
        .append_pair("mature", "false")
        .finish();
    let response = qicut_openverse_get_json(
        services,
        service_id,
        &format!("/v1/images/?{query_string}"),
        QICUT_OPENVERSE_SEARCH_RESPONSE_LIMIT,
    )?;
    let search: QiCutOpenverseSearchResponse = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Openverse returned invalid image search JSON: {error}"))?;
    let item = search
        .results
        .into_iter()
        .filter_map(qicut_openverse_image_record_to_item)
        .find(|item| {
            matches!(&item.remote_id, QiCutRemoteMediaId::Text(id) if id == &identifier)
        })
        .ok_or_else(|| {
            "Openverse image is no longer present in the supplied search; search again before taking it"
                .to_owned()
        })?;

    let thumbnail_path = format!("/v1/images/{identifier}/thumb/?full_size=true&compressed=false");
    let response = services
        .call_anonymous_fixed_origin_bounded(
            service_id,
            QICUT_OPENVERSE_ORIGIN,
            QiCutServiceRequest {
                method: "GET",
                path: &thumbnail_path,
                headers: &[],
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_OPENVERSE_IMAGE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("Openverse image download failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Openverse image download returned HTTP {}",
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
    if !matches!(
        content_type.as_str(),
        "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "image/svg+xml"
    ) {
        return Err(format!(
            "Openverse image proxy returned an unsupported content type {content_type}"
        ));
    }
    if response.body.is_empty() {
        return Err("Openverse image proxy returned an empty image".to_owned());
    }
    Ok(QiCutOpenverseImageDownload {
        item,
        bytes: response.body,
        content_type,
    })
}

fn qicut_openverse_get_json(
    services: &QiCutServiceStore,
    service_id: &str,
    path: &str,
    response_limit: u64,
) -> Result<qicut_services::QiCutServiceCallResponse, String> {
    let response = services
        .call_anonymous_fixed_origin_bounded(
            service_id,
            QICUT_OPENVERSE_ORIGIN,
            QiCutServiceRequest {
                method: "GET",
                path,
                headers: &[],
                content_type: None,
                body: None,
                response_completion: None,
            },
            response_limit,
        )
        .map_err(|error| format!("Openverse request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Openverse request returned HTTP {}",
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
        .trim();
    if !content_type.eq_ignore_ascii_case("application/json")
        && !content_type.to_ascii_lowercase().ends_with("+json")
    {
        return Err(format!(
            "Openverse returned unexpected JSON content type {content_type}"
        ));
    }
    Ok(response)
}

fn qicut_openverse_image_record_to_item(
    image: QiCutOpenverseImageRecord,
) -> Option<QiCutRemoteMediaItem> {
    let identifier = qicut_openverse_validate_uuid(&image.id).ok()?;
    let page_url = qicut_openverse_validate_page_url(image.foreign_landing_url.as_deref()?)?;
    let license = qicut_openverse_clean_value(image.license.as_deref()?, 64)?;
    let license_url = qicut_openverse_validate_https_url(image.license_url.as_deref()?)?;
    let license_version = image
        .license_version
        .as_deref()
        .and_then(|value| qicut_openverse_clean_value(value, 32));
    let license_label = match license.to_ascii_lowercase().as_str() {
        "cc0" => "CC0".to_owned(),
        "pdm" => "Public Domain Mark".to_owned(),
        "by" => "CC BY".to_owned(),
        "by-sa" => "CC BY-SA".to_owned(),
        "by-nd" => "CC BY-ND".to_owned(),
        "by-nc" => "CC BY-NC".to_owned(),
        "by-nc-sa" => "CC BY-NC-SA".to_owned(),
        "by-nc-nd" => "CC BY-NC-ND".to_owned(),
        _ => license.to_ascii_uppercase(),
    };
    let license = Some(match license_version {
        Some(version) => format!("{license_label} {version}"),
        None => license_label,
    });
    let thumbnail_url = format!("{QICUT_OPENVERSE_ORIGIN}/v1/images/{identifier}/thumb/");
    Some(QiCutRemoteMediaItem {
        provider: QiCutRemoteMediaProvider::Openverse,
        media_type: QiCutRemoteMediaType::Photo,
        remote_id: QiCutRemoteMediaId::Text(identifier),
        page_url,
        creator: image
            .creator
            .as_deref()
            .and_then(|value| qicut_openverse_clean_value(value, 200))
            .unwrap_or_else(|| "Unknown creator".to_owned()),
        description: image
            .title
            .as_deref()
            .and_then(|value| qicut_openverse_clean_value(value, 240)),
        width: image.width.unwrap_or(0),
        height: image.height.unwrap_or(0),
        duration_seconds: None,
        thumbnail_url: Some(thumbnail_url),
        creator_url: image
            .creator_url
            .as_deref()
            .and_then(qicut_openverse_validate_page_url),
        license,
        license_url: Some(license_url),
        attribution: image
            .attribution
            .as_deref()
            .and_then(|value| qicut_openverse_clean_value(value, 1024)),
    })
}

fn qicut_openverse_validate_query(query: &str) -> Result<&str, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 256 || query.chars().any(char::is_control) {
        return Err(
            "Openverse search query must contain 1 to 256 non-control characters".to_owned(),
        );
    }
    Ok(query)
}

fn qicut_openverse_validate_uuid(value: &str) -> Result<String, String> {
    if value.len() != 36
        || !value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
    {
        return Err("Openverse image IDs must be canonical UUID strings".to_owned());
    }
    Ok(value.to_ascii_lowercase())
}

fn qicut_openverse_validate_page_url(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || value.len() > 2048
    {
        return None;
    }
    Some(url.to_string())
}

fn qicut_openverse_validate_https_url(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || value.len() > 2048
    {
        return None;
    }
    Some(url.to_string())
}

fn qicut_openverse_clean_value(value: &str, maximum_characters: usize) -> Option<String> {
    let cleaned = value
        .chars()
        .filter(|character| !character.is_control())
        .take(maximum_characters)
        .collect::<String>()
        .trim()
        .to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}
