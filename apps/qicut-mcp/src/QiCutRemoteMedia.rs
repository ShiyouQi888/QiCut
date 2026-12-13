//! Provider-normalized remote media search and download for QiCut.
//!
//! This adapter reuses the provider-specific URL, redirect, size, and attribution
//! checks. It presents one MCP-facing search/take contract without accepting
//! arbitrary media URLs or provider credentials from tool arguments.

use qicut_services::QiCutServiceStore;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{qicut_pexels_media, qicut_pixabay_media};

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutRemoteMediaProvider {
    Pexels,
    Pixabay,
}

impl QiCutRemoteMediaProvider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pexels => "Pexels",
            Self::Pixabay => "Pixabay",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutRemoteMediaType {
    Photo,
    Video,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRemoteMediaSearchInput {
    /// Project ID returned by project.inspect.
    pub project_id: String,
    /// Provider API service configured in QiCut with a protected API key.
    #[schemars(length(min = 1, max = 64))]
    pub service_id: String,
    /// Pexels or Pixabay; the corresponding HTTPS API origin is enforced by QiCut.
    pub provider: QiCutRemoteMediaProvider,
    /// Search photos or videos.
    pub media_type: QiCutRemoteMediaType,
    /// Search phrase.
    #[schemars(length(min = 1, max = 256))]
    pub query: String,
    /// Optional provider filter: Pexels videos use landscape/portrait/square; Pixabay photos use photo/illustration/all; Pixabay videos use film/animation/all.
    pub provider_filter: Option<String>,
    /// Maximum results, from 1 through 40; defaults to 10.
    #[schemars(range(min = 1, max = 40))]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct QiCutRemoteMediaTakeInput {
    /// Project ID returned by project.inspect.
    pub project_id: String,
    /// Provider API service configured in QiCut with a protected API key.
    #[schemars(length(min = 1, max = 64))]
    pub service_id: String,
    pub provider: QiCutRemoteMediaProvider,
    pub media_type: QiCutRemoteMediaType,
    /// Positive remote ID returned by media.search_remote.
    pub remote_id: u64,
    /// Pixabay requires the same query used by media.search_remote to re-resolve the result. Pexels resolves by ID and may omit this.
    #[schemars(length(min = 1, max = 256))]
    pub query: Option<String>,
    /// Reuse the exact filter from media.search_remote, especially for Pixabay result re-resolution.
    pub provider_filter: Option<String>,
    /// Unique asset ID using ASCII letters, digits, '_' or '-'.
    #[schemars(length(min = 1, max = 128))]
    pub asset_id: String,
    /// Current project revision from project.inspect.
    pub expected_revision: u64,
    /// Unique operation key; retries with the same arguments return the original mutation receipt.
    #[schemars(length(min = 1, max = 128))]
    pub operation_id: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutRemoteMediaItem {
    pub provider: QiCutRemoteMediaProvider,
    pub media_type: QiCutRemoteMediaType,
    pub remote_id: u64,
    pub page_url: String,
    pub creator: String,
    pub description: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration_seconds: Option<f64>,
    pub thumbnail_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutRemoteMediaSearch {
    pub provider: QiCutRemoteMediaProvider,
    pub media_type: QiCutRemoteMediaType,
    pub query: String,
    pub query_truncated: bool,
    pub provider_filter: Option<String>,
    pub count: usize,
    pub results: Vec<QiCutRemoteMediaItem>,
}

pub struct QiCutRemoteMediaDownload {
    pub item: QiCutRemoteMediaItem,
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub license: &'static str,
}

pub fn qicut_search_remote_media(
    services: &QiCutServiceStore,
    service_id: &str,
    provider: QiCutRemoteMediaProvider,
    media_type: QiCutRemoteMediaType,
    query: &str,
    provider_filter: Option<&str>,
    limit: usize,
) -> Result<QiCutRemoteMediaSearch, String> {
    match (provider, media_type) {
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Photo) => {
            if provider_filter.is_some() {
                return Err("Pexels photo search does not accept provider_filter".to_owned());
            }
            let results =
                qicut_pexels_media::qicut_pexels_photo_search(services, service_id, query, limit)?
                    .into_iter()
                    .map(|photo| QiCutRemoteMediaItem {
                        provider,
                        media_type,
                        remote_id: photo.photo_id,
                        page_url: photo.page_url,
                        creator: photo.photographer,
                        description: photo.alt_text,
                        width: photo.width,
                        height: photo.height,
                        duration_seconds: None,
                        thumbnail_url: photo.thumbnail_url,
                    })
                    .collect::<Vec<_>>();
            Ok(QiCutRemoteMediaSearch {
                provider,
                media_type,
                query: query.trim().to_owned(),
                query_truncated: false,
                provider_filter: None,
                count: results.len(),
                results,
            })
        }
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Video) => {
            let results = qicut_pexels_media::qicut_pexels_video_search(
                services,
                service_id,
                query,
                provider_filter,
                limit,
            )?
            .into_iter()
            .map(|video| QiCutRemoteMediaItem {
                provider,
                media_type,
                remote_id: video.video_id,
                page_url: video.page_url,
                creator: video.creator,
                description: None,
                width: video.width,
                height: video.height,
                duration_seconds: video.duration_seconds,
                thumbnail_url: video.thumbnail_url,
            })
            .collect::<Vec<_>>();
            Ok(QiCutRemoteMediaSearch {
                provider,
                media_type,
                query: query.trim().to_owned(),
                query_truncated: false,
                provider_filter: provider_filter.map(str::to_owned),
                count: results.len(),
                results,
            })
        }
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Photo) => {
            let search = qicut_pixabay_media::qicut_pixabay_photo_search(
                services,
                service_id,
                query,
                provider_filter,
                limit,
            )?;
            let results = search
                .photos
                .into_iter()
                .map(|photo| QiCutRemoteMediaItem {
                    provider,
                    media_type,
                    remote_id: photo.photo_id,
                    page_url: photo.page_url,
                    creator: photo.user,
                    description: photo.tags,
                    width: photo.width,
                    height: photo.height,
                    duration_seconds: None,
                    thumbnail_url: photo.thumbnail_url,
                })
                .collect::<Vec<_>>();
            Ok(QiCutRemoteMediaSearch {
                provider,
                media_type,
                query: search.query,
                query_truncated: search.query_truncated,
                provider_filter: Some(search.image_type),
                count: results.len(),
                results,
            })
        }
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Video) => {
            let search = qicut_pixabay_media::qicut_pixabay_video_search(
                services,
                service_id,
                query,
                provider_filter,
                limit,
            )?;
            let results = search
                .videos
                .into_iter()
                .map(|video| QiCutRemoteMediaItem {
                    provider,
                    media_type,
                    remote_id: video.video_id,
                    page_url: video.page_url,
                    creator: video.user,
                    description: None,
                    width: video.width,
                    height: video.height,
                    duration_seconds: video.duration_seconds.map(|seconds| seconds as f64),
                    thumbnail_url: None,
                })
                .collect::<Vec<_>>();
            Ok(QiCutRemoteMediaSearch {
                provider,
                media_type,
                query: search.query,
                query_truncated: search.query_truncated,
                provider_filter: Some(search.video_type),
                count: results.len(),
                results,
            })
        }
    }
}

pub fn qicut_download_remote_media(
    services: &QiCutServiceStore,
    service_id: &str,
    provider: QiCutRemoteMediaProvider,
    media_type: QiCutRemoteMediaType,
    remote_id: u64,
    query: Option<&str>,
    provider_filter: Option<&str>,
) -> Result<QiCutRemoteMediaDownload, String> {
    match (provider, media_type) {
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Photo) => {
            let download =
                qicut_pexels_media::qicut_pexels_photo_download(services, service_id, remote_id)?;
            let item = QiCutRemoteMediaItem {
                provider,
                media_type,
                remote_id: download.photo.photo_id,
                page_url: download.photo.page_url,
                creator: download.photo.photographer,
                description: download.photo.alt_text,
                width: download.photo.width,
                height: download.photo.height,
                duration_seconds: None,
                thumbnail_url: download.photo.thumbnail_url,
            };
            Ok(QiCutRemoteMediaDownload {
                item,
                bytes: download.file.bytes,
                content_type: download.file.content_type,
                license: "Pexels License",
            })
        }
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Video) => {
            let download =
                qicut_pexels_media::qicut_pexels_video_download(services, service_id, remote_id)?;
            let item = QiCutRemoteMediaItem {
                provider,
                media_type,
                remote_id: download.video.video_id,
                page_url: download.video.page_url,
                creator: download.video.creator,
                description: None,
                width: download.video.width,
                height: download.video.height,
                duration_seconds: download.video.duration_seconds,
                thumbnail_url: download.video.thumbnail_url,
            };
            Ok(QiCutRemoteMediaDownload {
                item,
                bytes: download.file.bytes,
                content_type: download.file.content_type,
                license: "Pexels License",
            })
        }
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Photo) => {
            let query = query.ok_or_else(|| {
                "Pixabay take requires the query returned by media.search_remote".to_owned()
            })?;
            let download = qicut_pixabay_media::qicut_pixabay_photo_download(
                services,
                service_id,
                query,
                provider_filter,
                remote_id,
            )?;
            let item = QiCutRemoteMediaItem {
                provider,
                media_type,
                remote_id: download.photo.photo_id,
                page_url: download.photo.page_url,
                creator: download.photo.user,
                description: download.photo.tags,
                width: download.photo.width,
                height: download.photo.height,
                duration_seconds: None,
                thumbnail_url: download.photo.thumbnail_url,
            };
            Ok(QiCutRemoteMediaDownload {
                item,
                bytes: download.file.bytes,
                content_type: download.file.content_type,
                license: "Pixabay Content License",
            })
        }
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Video) => {
            let query = query.ok_or_else(|| {
                "Pixabay take requires the query returned by media.search_remote".to_owned()
            })?;
            let download = qicut_pixabay_media::qicut_pixabay_video_download(
                services,
                service_id,
                query,
                provider_filter,
                remote_id,
            )?;
            let item = QiCutRemoteMediaItem {
                provider,
                media_type,
                remote_id: download.video.video_id,
                page_url: download.video.page_url,
                creator: download.video.user,
                description: None,
                width: download.video.width,
                height: download.video.height,
                duration_seconds: download
                    .video
                    .duration_seconds
                    .map(|seconds| seconds as f64),
                thumbnail_url: None,
            };
            Ok(QiCutRemoteMediaDownload {
                item,
                bytes: download.file.bytes,
                content_type: download.file.content_type,
                license: "Pixabay Content License",
            })
        }
    }
}
