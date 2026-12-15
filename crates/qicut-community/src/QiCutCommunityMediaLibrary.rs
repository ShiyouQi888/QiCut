//! Bounded discovery and digest-verified imports from OpenFilm's community library.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use qicut_media::{
    QiCutOpenFilmFilterGrade, qicut_openfilm_filter_effect_from_grade,
    qicut_openfilm_filter_grade_is_valid,
};
use qicut_services::{qicut_fetch_openfilm_community_blob, qicut_fetch_openfilm_community_catalog};

#[path = "QiCutCommunityTextStyles.rs"]
mod qicut_community_text_styles;
pub use qicut_community_text_styles::{
    QiCutCommunityTextStyleApplyResult, QiCutCommunityTextStyleItem,
};
#[path = "QiCutCommunityPages.rs"]
mod qicut_community_pages;
pub use qicut_community_pages::QiCutCommunityPageItem;
use qicut_community_pages::QiCutCommunityPageRecord;
#[path = "QiCutCommunityTemplates.rs"]
mod qicut_community_templates;
pub use qicut_community_templates::QiCutCommunityTemplateWrapper;

const QICUT_COMMUNITY_CATALOG_MAX_BYTES: usize = 2 << 20;
const QICUT_COMMUNITY_MAX_FILE_BYTES: u64 = 8 << 20;
const QICUT_COMMUNITY_MAX_MEDIA_BYTES: u64 = 50 << 20;
const QICUT_COMMUNITY_CACHE_TTL: Duration = Duration::from_secs(60);
const QICUT_COMMUNITY_LANGUAGES: [&str; 5] = ["en", "zh-CN", "ja", "ko", "es"];
const QICUT_COMMUNITY_SHA256_LENGTH: usize = 64;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutCommunityMediaItem {
    /// Exact, versioned ID that callers must pass back to `media.community_take`.
    pub id: String,
    /// Explicit MCP argument alias for `media.community_take` and `media.community_preview`.
    pub community_asset_id: String,
    pub source_id: String,
    pub category: String,
    pub media_type: Option<String>,
    pub revision: String,
    pub version: u64,
    pub name: BTreeMap<String, String>,
    pub about: String,
    pub tags: Vec<String>,
    pub by: String,
    pub group_id: String,
    pub group_name: BTreeMap<String, String>,
    pub group_by: String,
    pub license: Option<String>,
    pub duration_ms: u64,
    pub file_size_bytes: u64,
    pub file_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_px: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_px: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_animation: Option<String>,
    pub downloadable: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutCommunityFilterItem {
    /// Exact versioned ID accepted by `clip.apply_openfilm_filter` and `media.community_preview`.
    pub id: String,
    /// Alias matching the `filter_id` argument of `clip.apply_openfilm_filter`.
    pub filter_id: String,
    pub source_id: String,
    pub category: String,
    pub revision: String,
    pub version: u64,
    pub name: BTreeMap<String, String>,
    pub about: String,
    pub tags: Vec<String>,
    pub by: String,
    pub group_id: String,
    pub group_name: BTreeMap<String, String>,
    pub group_by: String,
    pub license: Option<String>,
    pub duration_ms: u64,
    pub grade: QiCutOpenFilmFilterGrade,
    pub sample_file_size_bytes: u64,
    pub sample_file_sha256: String,
}

#[derive(Clone, Debug)]
pub struct QiCutCommunityFilterResolution {
    pub effect: qicut_project::QiCutEffect,
    pub catalog_stale: bool,
    pub refresh_error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutCommunityTextStyleResolution {
    pub style: QiCutCommunityTextStyleItem,
    pub catalog_stale: bool,
    pub refresh_error: Option<String>,
}

#[derive(Clone, Debug)]
struct QiCutCommunityMediaRecord {
    item: QiCutCommunityMediaItem,
    extension: String,
    video_poster: Option<QiCutCommunityBlobManifest>,
}

#[derive(Clone, Debug)]
struct QiCutCommunityMediaCatalog {
    read_at_unix_seconds: u64,
    manifest_sha256: String,
    records: Vec<QiCutCommunityMediaRecord>,
    filters: Vec<QiCutCommunityFilterItem>,
    text_styles: Vec<QiCutCommunityTextStyleItem>,
    pages: Vec<QiCutCommunityPageRecord>,
    skipped_items: usize,
    persistent_cache: bool,
    persistence_error: Option<String>,
}

#[derive(Clone, Debug)]
struct QiCutCommunityPack {
    id: String,
    name: BTreeMap<String, String>,
    by: String,
    license: Option<String>,
    item_ids: Vec<String>,
}

struct QiCutCommunityMediaCache {
    refreshed_at: Instant,
    catalog: QiCutCommunityMediaCatalog,
}

struct QiCutCommunitySearchPage {
    query: String,
    category: Option<String>,
    offset: usize,
    limit: usize,
    stale: bool,
    refresh_error: Option<String>,
    refreshed: bool,
}

pub struct QiCutCommunityMediaDownload {
    pub item: QiCutCommunityMediaItem,
    pub extension: String,
    pub bytes: Vec<u8>,
    pub manifest_sha256: String,
    pub catalog_stale: bool,
}

pub struct QiCutCommunityPageDownload {
    pub community_asset_id: String,
    pub source_id: String,
    pub category: String,
    pub version: u64,
    pub revision: String,
    pub name: BTreeMap<String, String>,
    pub by: String,
    pub license: Option<String>,
    pub duration_ms: u64,
    pub slots: Option<u8>,
    pub saved_json: Vec<u8>,
    pub overlay_html: Vec<u8>,
    pub package_files: BTreeMap<String, Vec<u8>>,
    pub manifest_sha256: String,
    pub catalog_stale: bool,
}

pub struct QiCutCommunityMediaPreview {
    pub item: Value,
    pub content_type: String,
    pub preview_kind: String,
    pub bytes: Vec<u8>,
    pub manifest_sha256: String,
    pub catalog_stale: bool,
}

#[derive(Clone, Debug)]
pub struct QiCutCommunityStickerIdleMotion {
    pub idle_animation: String,
    pub native_preset_id: String,
    pub provenance_source: String,
    pub mapping_is_approximate: bool,
}

static QICUT_COMMUNITY_MEDIA_CACHE: OnceLock<Mutex<Option<QiCutCommunityMediaCache>>> =
    OnceLock::new();

#[path = "QiCutCommunityCatalogCache.rs"]
mod qicut_community_catalog_cache;

/// Return a bounded summary of the official community media catalog.
pub fn qicut_community_media_catalog(refresh: bool) -> Result<Value, String> {
    let (catalog, stale, refresh_error, refreshed) = qicut_get_community_media_catalog(refresh)?;
    Ok(qicut_community_media_catalog_json(
        &catalog,
        stale,
        refresh_error.as_deref(),
        refreshed,
    ))
}

/// Search or page through supported audio, video, image, and static sticker entries from the community catalog.
pub fn qicut_search_community_media(
    query: &str,
    category: Option<&str>,
    offset: usize,
    limit: usize,
    refresh: bool,
) -> Result<Value, String> {
    if query.chars().count() > 256 {
        return Err("query must be at most 256 characters".to_owned());
    }
    if !(1..=100).contains(&limit) || offset > 100_000 {
        return Err("limit must be 1 through 100 and offset must not exceed 100000".to_owned());
    }
    let category = category
        .map(qicut_normalize_community_category)
        .transpose()?;
    let (catalog, stale, refresh_error, refreshed) = qicut_get_community_media_catalog(refresh)?;
    let tokens = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    if matches!(
        category.as_deref(),
        Some("effect" | "transition" | "template")
    ) {
        let page_category = category
            .as_deref()
            .expect("matched community page category");
        let mut matches = catalog
            .pages
            .iter()
            .filter(|record| record.item.category == page_category)
            .filter_map(|record| {
                let searchable =
                    qicut_community_pages::qicut_community_page_search_text(&record.item);
                if !tokens.iter().all(|token| searchable.contains(token)) {
                    return None;
                }
                let query = query.trim().to_lowercase();
                let score = if query.is_empty() {
                    0
                } else if searchable.starts_with(&query) {
                    300
                } else if searchable.contains(&query) {
                    200
                } else {
                    100
                };
                Some((score, record))
            })
            .collect::<Vec<_>>();
        matches.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.item.id.cmp(&right.1.item.id))
        });
        let total_matches = matches.len();
        let items = matches
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(_, record)| &record.item)
            .collect::<Vec<_>>();
        return Ok(json!({
            "library": "OpenFilm community library",
            "manifest_sha256": catalog.manifest_sha256,
            "catalog_stale": stale,
            "refresh_error": refresh_error,
            "refreshed": refreshed,
            "query": query,
            "category": category,
            "offset": offset,
            "limit": limit,
            "total_matches": total_matches,
            "items": items,
            "skipped_unsupported_items": catalog.skipped_items,
            "cache_ttl_seconds": QICUT_COMMUNITY_CACHE_TTL.as_secs(),
            "persistent_cache": catalog.persistent_cache,
            "cache_persistence_error": catalog.persistence_error,
            "remote_metadata_is_untrusted": true,
            "arbitrary_code_executed": false
        }));
    }
    if matches!(category.as_deref(), Some("filter" | "text")) {
        if category.as_deref() == Some("text") {
            return qicut_search_community_text_styles(
                &catalog,
                &tokens,
                QiCutCommunitySearchPage {
                    query: query.to_owned(),
                    category,
                    offset,
                    limit,
                    stale,
                    refresh_error,
                    refreshed,
                },
            );
        }
        let mut matches = catalog
            .filters
            .iter()
            .filter_map(|item| {
                let searchable = qicut_community_filter_search_text(item);
                if !tokens.iter().all(|token| searchable.contains(token)) {
                    return None;
                }
                let trimmed_query = query.trim().to_lowercase();
                let score = if trimmed_query.is_empty() {
                    0
                } else if searchable.starts_with(&trimmed_query) {
                    300
                } else if searchable.contains(&trimmed_query) {
                    200
                } else {
                    100
                };
                Some((score, item))
            })
            .collect::<Vec<_>>();
        matches.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.id.cmp(&right.1.id))
        });
        let total_matches = matches.len();
        let items = matches
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(_, item)| item)
            .collect::<Vec<_>>();
        return Ok(json!({
            "library": "OpenFilm community library",
            "manifest_sha256": catalog.manifest_sha256,
            "catalog_stale": stale,
            "refresh_error": refresh_error,
            "refreshed": refreshed,
            "query": query,
            "category": category,
            "offset": offset,
            "limit": limit,
            "total_matches": total_matches,
            "items": items,
            "skipped_unsupported_items": catalog.skipped_items,
            "cache_ttl_seconds": QICUT_COMMUNITY_CACHE_TTL.as_secs(),
            "persistent_cache": catalog.persistent_cache,
            "cache_persistence_error": catalog.persistence_error,
            "remote_metadata_is_untrusted": true,
            "arbitrary_code_executed": false
        }));
    }
    let mut matches = catalog
        .records
        .iter()
        .filter(|record| match category.as_deref() {
            None => true,
            Some("video" | "image") => {
                record.item.category == "media"
                    && record.item.media_type.as_deref() == category.as_deref()
            }
            Some("audio") => {
                record.item.media_type.as_deref() == Some("audio")
                    || matches!(record.item.category.as_str(), "sound" | "music")
            }
            Some(category) => record.item.category == category,
        })
        .filter_map(|record| {
            let searchable = qicut_community_search_text(&record.item);
            if !tokens.iter().all(|token| searchable.contains(token)) {
                return None;
            }
            let query = query.trim().to_lowercase();
            let score = if query.is_empty() {
                0
            } else if searchable.starts_with(&query) {
                300
            } else if searchable.contains(&query) {
                200
            } else {
                100
            };
            Some((score, record))
        })
        .collect::<Vec<_>>();
    matches.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.item.id.cmp(&right.1.item.id))
    });
    let total_matches = matches.len();
    let items = matches
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(_, record)| &record.item)
        .collect::<Vec<_>>();
    Ok(json!({
        "library": "OpenFilm community library",
        "manifest_sha256": catalog.manifest_sha256,
        "catalog_stale": stale,
        "refresh_error": refresh_error,
        "refreshed": refreshed,
        "query": query,
        "category": category,
        "offset": offset,
        "limit": limit,
        "total_matches": total_matches,
        "items": items,
        "skipped_unsupported_items": catalog.skipped_items,
        "cache_ttl_seconds": QICUT_COMMUNITY_CACHE_TTL.as_secs(),
        "persistent_cache": catalog.persistent_cache,
        "cache_persistence_error": catalog.persistence_error,
        "remote_metadata_is_untrusted": true,
        "arbitrary_code_executed": false
    }))
}

fn qicut_search_community_text_styles(
    catalog: &QiCutCommunityMediaCatalog,
    tokens: &[String],
    page: QiCutCommunitySearchPage,
) -> Result<Value, String> {
    let mut matches = catalog
        .text_styles
        .iter()
        .filter_map(|item| {
            let searchable =
                qicut_community_text_styles::qicut_community_text_style_search_text(item);
            if !tokens.iter().all(|token| searchable.contains(token)) {
                return None;
            }
            let query = page.query.trim().to_lowercase();
            let score = if query.is_empty() {
                0
            } else if searchable.starts_with(&query) {
                300
            } else if searchable.contains(&query) {
                200
            } else {
                100
            };
            Some((score, item))
        })
        .collect::<Vec<_>>();
    matches.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.id.cmp(&right.1.id))
    });
    let total_matches = matches.len();
    let items = matches
        .into_iter()
        .skip(page.offset)
        .take(page.limit)
        .map(|(_, item)| item)
        .collect::<Vec<_>>();
    Ok(json!({
        "library": "OpenFilm community library",
        "manifest_sha256": catalog.manifest_sha256,
        "catalog_stale": page.stale,
        "refresh_error": page.refresh_error,
        "refreshed": page.refreshed,
        "query": page.query,
        "category": page.category,
        "offset": page.offset,
        "limit": page.limit,
        "total_matches": total_matches,
        "items": items,
        "skipped_unsupported_items": catalog.skipped_items,
        "cache_ttl_seconds": QICUT_COMMUNITY_CACHE_TTL.as_secs(),
        "persistent_cache": catalog.persistent_cache,
        "cache_persistence_error": catalog.persistence_error,
        "remote_metadata_is_untrusted": true,
        "arbitrary_code_executed": false
    }))
}

/// Resolve an exact current catalog item, fetch its content-addressed blob, and verify size and SHA-256.
pub fn qicut_download_community_media_item(
    stable_id: &str,
) -> Result<QiCutCommunityMediaDownload, String> {
    if stable_id.is_empty() || stable_id.len() > 512 || stable_id.chars().any(char::is_control) {
        return Err("community library item ID is invalid".to_owned());
    }
    let (catalog, stale, _, _) = qicut_get_community_media_catalog(true)?;
    let record = catalog.records.iter().find(|record| record.item.id == stable_id).ok_or_else(|| {
        if let Some(record) = catalog.pages.iter().find(|record| record.item.id == stable_id) {
            if matches!(record.item.category.as_str(), "effect" | "transition") {
                "community effect and transition packages are applied with clip.apply_community_page, not imported as media assets".to_owned()
            } else {
                "community templates currently support discovery and poster preview only; native group import is unavailable".to_owned()
            }
        } else {
            "community media item is not present in the refreshed catalog".to_owned()
        }
    })?;
    let bytes =
        qicut_fetch_verified_community_blob(&record.item.file_sha256, record.item.file_size_bytes)?;
    Ok(QiCutCommunityMediaDownload {
        item: record.item.clone(),
        extension: record.extension.clone(),
        bytes,
        manifest_sha256: catalog.manifest_sha256,
        catalog_stale: stale,
    })
}

/// Fetch the catalog-pinned, static HTML bundle for one effect or transition page.
pub fn qicut_download_community_page(
    stable_id: &str,
) -> Result<QiCutCommunityPageDownload, String> {
    if stable_id.is_empty() || stable_id.len() > 512 || stable_id.chars().any(char::is_control) {
        return Err("community page ID is invalid".to_owned());
    }
    let (catalog, stale, _, _) = qicut_get_community_media_catalog(true)?;
    let record = catalog
        .pages
        .iter()
        .find(|record| record.item.id == stable_id)
        .ok_or_else(|| {
            "community effect or transition is not present in the refreshed catalog".to_owned()
        })?;
    let overlay_file = record.overlay_file.as_ref().ok_or_else(|| {
        "community templates are not yet available for native page import".to_owned()
    })?;
    let saved_json =
        qicut_fetch_verified_community_blob(&record.saved_file.sha256, record.saved_file.bytes)?;
    let overlay_html =
        qicut_fetch_verified_community_blob(&overlay_file.sha256, overlay_file.bytes)?;
    qicut_community_pages::qicut_validate_community_page_saved_json(
        &saved_json,
        record.item.duration_ms,
    )?;
    Ok(QiCutCommunityPageDownload {
        community_asset_id: record.item.community_asset_id.clone(),
        source_id: record.item.source_id.clone(),
        category: record.item.category.clone(),
        version: record.item.version,
        revision: record.item.revision.clone(),
        name: record.item.name.clone(),
        by: record.item.by.clone(),
        license: record.item.license.clone(),
        duration_ms: record.item.duration_ms,
        slots: record.item.slots,
        saved_json,
        overlay_html,
        package_files: BTreeMap::new(),
        manifest_sha256: catalog.manifest_sha256,
        catalog_stale: stale,
    })
}

/// Fetch the saved group and catalog-pinned local template parts for one exact community template.
pub fn qicut_download_community_template(
    stable_id: &str,
) -> Result<QiCutCommunityPageDownload, String> {
    if stable_id.is_empty() || stable_id.len() > 512 || stable_id.chars().any(char::is_control) {
        return Err("community template ID is invalid".to_owned());
    }
    let (catalog, stale, _, _) = qicut_get_community_media_catalog(true)?;
    let record = catalog
        .pages
        .iter()
        .find(|record| record.item.id == stable_id && record.item.category == "template")
        .ok_or_else(|| "community template is not present in the refreshed catalog".to_owned())?;
    let saved_json =
        qicut_fetch_verified_community_blob(&record.saved_file.sha256, record.saved_file.bytes)?;
    let mut package_bytes = record.saved_file.bytes;
    let mut package_files = BTreeMap::new();
    for (path, manifest) in &record.package_files {
        if !path.starts_with("files/") {
            continue;
        }
        package_bytes = package_bytes
            .checked_add(manifest.bytes)
            .filter(|total| *total <= 50 << 20)
            .ok_or_else(|| "community template exceeds the 50 MiB import limit".to_owned())?;
        let bytes = qicut_fetch_verified_community_blob(&manifest.sha256, manifest.bytes)?;
        package_files.insert(path.clone(), bytes);
    }
    qicut_community_templates::qicut_validate_community_template_saved_json(
        &saved_json,
        record.item.duration_ms,
        record.item.slots.unwrap_or_default(),
        &package_files,
    )?;
    Ok(QiCutCommunityPageDownload {
        community_asset_id: record.item.community_asset_id.clone(),
        source_id: record.item.source_id.clone(),
        category: record.item.category.clone(),
        version: record.item.version,
        revision: record.item.revision.clone(),
        name: record.item.name.clone(),
        by: record.item.by.clone(),
        license: record.item.license.clone(),
        duration_ms: record.item.duration_ms,
        slots: record.item.slots,
        saved_json,
        overlay_html: Vec::new(),
        package_files,
        manifest_sha256: catalog.manifest_sha256,
        catalog_stale: stale,
    })
}

pub fn qicut_build_community_template_wrapper(
    download: &QiCutCommunityPageDownload,
    canvas: (u32, u32),
) -> Result<QiCutCommunityTemplateWrapper, String> {
    if download.category != "template" {
        return Err("selected community item is not a template".to_owned());
    }
    qicut_community_templates::qicut_build_community_template_wrapper(
        &download.saved_json,
        download.duration_ms,
        download.slots.unwrap_or_default(),
        &download.package_files,
        canvas,
    )
}

/// Resolve the native loop motion for one exact community sticker version.
pub fn qicut_community_sticker_idle_motion(
    stable_id: &str,
) -> Result<QiCutCommunityStickerIdleMotion, String> {
    if stable_id.is_empty() || stable_id.len() > 512 || stable_id.chars().any(char::is_control) {
        return Err("community sticker item ID is invalid".to_owned());
    }
    let (catalog, _, _, _) = qicut_get_community_media_catalog(false)?;
    let item = catalog
        .records
        .iter()
        .find(|record| record.item.id == stable_id)
        .map(|record| &record.item)
        .filter(|item| item.category == "sticker")
        .ok_or_else(|| {
            "community sticker version is not present in the current catalog".to_owned()
        })?;
    let idle_animation = item
        .idle_animation
        .clone()
        .ok_or_else(|| "community sticker does not declare an idle animation".to_owned())?;
    let (native_preset_id, mapping_is_approximate) = match idle_animation.as_str() {
        "bounce" => ("motions/loop-beat", true),
        "wiggle" => ("motions/loop-shake", true),
        "pulse" => ("motions/loop-pulse", false),
        "float" => ("motions/loop-float", false),
        "spin" => ("motions/loop-swing", true),
        "pop" => ("motions/loop-pulse", true),
        _ => return Err("community sticker idle animation is unsupported".to_owned()),
    };
    Ok(QiCutCommunityStickerIdleMotion {
        idle_animation,
        native_preset_id: native_preset_id.to_owned(),
        provenance_source: format!(
            "qicut://library/openfilm/community/{}@v{}-{}",
            item.source_id, item.version, item.revision
        ),
        mapping_is_approximate,
    })
}

/// Fetch an exact catalog item preview without importing or changing the project.
pub fn qicut_download_community_media_preview(
    stable_id: &str,
) -> Result<QiCutCommunityMediaPreview, String> {
    if stable_id.is_empty() || stable_id.len() > 512 || stable_id.chars().any(char::is_control) {
        return Err("community library item ID is invalid".to_owned());
    }
    let (catalog, stale, _, _) = qicut_get_community_media_catalog(true)?;
    if let Some(record) = catalog
        .pages
        .iter()
        .find(|record| record.item.id == stable_id)
    {
        let bytes =
            qicut_fetch_verified_community_blob(&record.poster_sha256, record.poster_bytes)?;
        return Ok(QiCutCommunityMediaPreview {
            item: json!(record.item),
            content_type: "image/jpeg".to_owned(),
            preview_kind: format!("{}_poster", record.item.category),
            bytes,
            manifest_sha256: catalog.manifest_sha256,
            catalog_stale: stale,
        });
    }
    if let Some(item) = catalog.filters.iter().find(|item| item.id == stable_id) {
        if item.sample_file_size_bytes > (8 << 20) {
            return Err("community filter sample exceeds the 8 MiB MCP inline limit".to_owned());
        }
        let bytes = qicut_fetch_verified_community_blob(
            &item.sample_file_sha256,
            item.sample_file_size_bytes,
        )?;
        return Ok(QiCutCommunityMediaPreview {
            item: json!(item),
            content_type: "image/jpeg".to_owned(),
            preview_kind: "filter_sample".to_owned(),
            bytes,
            manifest_sha256: catalog.manifest_sha256,
            catalog_stale: stale,
        });
    }
    let record = catalog
        .records
        .iter()
        .find(|record| record.item.id == stable_id)
        .ok_or_else(|| "community media item is not present in the refreshed catalog".to_owned())?;
    let (sha256, bytes, content_type, preview_kind) = match (
        record.item.category.as_str(),
        record.item.media_type.as_deref(),
    ) {
        ("sound" | "music", _) | ("media", Some("audio")) => {
            if record.item.file_size_bytes > (16 << 20) {
                return Err(
                    "community audio preview exceeds the 16 MiB MCP inline limit".to_owned(),
                );
            }
            (
                record.item.file_sha256.as_str(),
                record.item.file_size_bytes,
                qicut_community_preview_content_type(&record.extension)?,
                "audio",
            )
        }
        ("media" | "sticker", Some("image")) => {
            if record.item.file_size_bytes > (8 << 20) {
                return Err("community image preview exceeds the 8 MiB MCP inline limit".to_owned());
            }
            (
                record.item.file_sha256.as_str(),
                record.item.file_size_bytes,
                qicut_community_preview_content_type(&record.extension)?,
                "image",
            )
        }
        ("media", Some("video")) => {
            let poster = record
                .video_poster
                .as_ref()
                .ok_or_else(|| "community video has no catalog-pinned poster preview".to_owned())?;
            (
                poster.sha256.as_str(),
                poster.bytes,
                "image/jpeg".to_owned(),
                "video_poster",
            )
        }
        _ => return Err("community media preview is not supported for this item".to_owned()),
    };
    let bytes = qicut_fetch_verified_community_blob(sha256, bytes)?;
    Ok(QiCutCommunityMediaPreview {
        item: json!(record.item),
        content_type,
        preview_kind: preview_kind.to_owned(),
        bytes,
        manifest_sha256: catalog.manifest_sha256,
        catalog_stale: stale,
    })
}

/// Convert an exact versioned community filter into QiCut's self-contained native effect snapshot.
pub fn qicut_community_filter_effect(
    stable_id: &str,
    amount: f64,
) -> Result<qicut_project::QiCutEffect, String> {
    qicut_resolve_community_filter_effect(stable_id, amount).map(|resolution| resolution.effect)
}

/// Resolve a numeric community filter and report whether the last verified catalog had to be used.
pub fn qicut_resolve_community_filter_effect(
    stable_id: &str,
    amount: f64,
) -> Result<QiCutCommunityFilterResolution, String> {
    if stable_id.is_empty() || stable_id.len() > 512 || stable_id.chars().any(char::is_control) {
        return Err("community filter ID is invalid".to_owned());
    }
    let (catalog, catalog_stale, refresh_error, _) = qicut_get_community_media_catalog(true)?;
    let item = catalog
        .filters
        .iter()
        .find(|item| item.id == stable_id)
        .ok_or_else(|| "community filter is not present in the refreshed catalog".to_owned())?;
    let effect = qicut_openfilm_filter_effect_from_grade(stable_id, amount, &item.grade)
        .map_err(|error| error.to_string())?;
    Ok(QiCutCommunityFilterResolution {
        effect,
        catalog_stale,
        refresh_error,
    })
}

/// Resolve one exact versioned community text style from the latest verified catalog snapshot.
pub fn qicut_community_text_style(stable_id: &str) -> Result<QiCutCommunityTextStyleItem, String> {
    qicut_resolve_community_text_style(stable_id).map(|resolution| resolution.style)
}

/// Resolve one exact versioned community text style and report stale-catalog fallback state.
pub fn qicut_resolve_community_text_style(
    stable_id: &str,
) -> Result<QiCutCommunityTextStyleResolution, String> {
    if stable_id.is_empty() || stable_id.len() > 512 || stable_id.chars().any(char::is_control) {
        return Err("community text style ID is invalid".to_owned());
    }
    let (catalog, catalog_stale, refresh_error, _) = qicut_get_community_media_catalog(true)?;
    let style = catalog
        .text_styles
        .iter()
        .find(|item| item.id == stable_id)
        .cloned()
        .ok_or_else(|| "community text style is not present in the refreshed catalog".to_owned())?;
    Ok(QiCutCommunityTextStyleResolution {
        style,
        catalog_stale,
        refresh_error,
    })
}

pub fn qicut_apply_community_text_style(
    content: &mut qicut_project::QiCutLayerContent,
    visual: &mut qicut_project::QiCutLayerVisual,
    vars: &BTreeMap<String, String>,
    stage_dimensions: (u32, u32),
) -> Result<QiCutCommunityTextStyleApplyResult, String> {
    qicut_community_text_styles::qicut_apply_community_text_style(
        content,
        visual,
        vars,
        stage_dimensions,
    )
}

fn qicut_fetch_verified_community_blob(
    sha256: &str,
    expected_bytes: u64,
) -> Result<Vec<u8>, String> {
    let response = qicut_fetch_openfilm_community_blob(sha256, expected_bytes)
        .map_err(|error| error.to_string())?;
    if response.bytes.len() as u64 != expected_bytes {
        return Err("community media file size does not match its catalog manifest".to_owned());
    }
    if qicut_sha256_hex(&response.bytes) != sha256 {
        return Err("community media file SHA-256 does not match its catalog manifest".to_owned());
    }
    Ok(response.bytes)
}

fn qicut_community_preview_content_type(extension: &str) -> Result<String, String> {
    match extension {
        "m4a" => Ok("audio/mp4".to_owned()),
        "mp3" => Ok("audio/mpeg".to_owned()),
        "wav" => Ok("audio/wav".to_owned()),
        "jpg" | "jpeg" => Ok("image/jpeg".to_owned()),
        "png" => Ok("image/png".to_owned()),
        "webp" => Ok("image/webp".to_owned()),
        _ => Err("community item file type has no supported inline preview".to_owned()),
    }
}

fn qicut_community_media_catalog_json(
    catalog: &QiCutCommunityMediaCatalog,
    stale: bool,
    refresh_error: Option<&str>,
    refreshed: bool,
) -> Value {
    let mut category_counts = BTreeMap::<String, usize>::new();
    let mut groups_by_id = BTreeMap::<String, (BTreeMap<String, String>, String, usize)>::new();
    for record in &catalog.records {
        *category_counts
            .entry(record.item.category.clone())
            .or_default() += 1;
        let group = groups_by_id
            .entry(record.item.group_id.clone())
            .or_insert_with(|| {
                (
                    record.item.group_name.clone(),
                    record.item.group_by.clone(),
                    0,
                )
            });
        group.2 += 1;
    }
    for item in &catalog.filters {
        *category_counts.entry(item.category.clone()).or_default() += 1;
        let group = groups_by_id
            .entry(item.group_id.clone())
            .or_insert_with(|| (item.group_name.clone(), item.group_by.clone(), 0));
        group.2 += 1;
    }
    for item in &catalog.text_styles {
        *category_counts.entry(item.category.clone()).or_default() += 1;
        let group = groups_by_id
            .entry(item.group_id.clone())
            .or_insert_with(|| (item.group_name.clone(), item.group_by.clone(), 0));
        group.2 += 1;
    }
    for record in &catalog.pages {
        *category_counts
            .entry(record.item.category.clone())
            .or_default() += 1;
        let group = groups_by_id
            .entry(record.item.group_id.clone())
            .or_insert_with(|| {
                (
                    record.item.group_name.clone(),
                    record.item.group_by.clone(),
                    0,
                )
            });
        group.2 += 1;
    }
    let groups = groups_by_id
        .into_iter()
        .map(|(id, (name, by, item_count))| {
            json!({
                "id": id,
                "name": name,
                "by": by,
                "item_count": item_count
            })
        })
        .collect::<Vec<_>>();
    json!({
        "official_catalog_url": "https://openfilm.dev/library/community/v1/catalog.json",
        "read_at_unix_seconds": catalog.read_at_unix_seconds,
        "manifest_sha256": catalog.manifest_sha256,
        "stale": stale,
        "refreshed": refreshed,
        "refresh_error": refresh_error,
        "supported_item_count": catalog.records.len() + catalog.filters.len() + catalog.text_styles.len() + catalog.pages.len(),
        "skipped_unsupported_items": catalog.skipped_items,
        "categories": category_counts,
        "groups": groups,
        "cache_ttl_seconds": QICUT_COMMUNITY_CACHE_TTL.as_secs(),
        "persistent_cache": catalog.persistent_cache,
        "cache_persistence_error": catalog.persistence_error,
        "remote_metadata_is_untrusted": true,
        "arbitrary_code_executed": false
    })
}

fn qicut_get_community_media_catalog(
    refresh: bool,
) -> Result<(QiCutCommunityMediaCatalog, bool, Option<String>, bool), String> {
    let cache = QICUT_COMMUNITY_MEDIA_CACHE.get_or_init(|| Mutex::new(None));
    let mut disk_cache_error = None;
    let cached = {
        let mut cache = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if cache.is_none() {
            match qicut_community_catalog_cache::qicut_read_community_disk_cache() {
                Ok(Some(disk_snapshot)) => {
                    let restored = serde_json::from_str::<Value>(&disk_snapshot.catalog_json)
                        .map_err(|error| {
                            format!("persistent community catalog JSON is invalid: {error}")
                        })
                        .and_then(|json| {
                            qicut_decode_community_media_catalog(
                                &json,
                                disk_snapshot.manifest_sha256,
                            )
                        });
                    match restored {
                        Ok(mut catalog) => {
                            let now = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map_or(0, |duration| duration.as_secs());
                            catalog.read_at_unix_seconds = disk_snapshot.fetched_at_unix_seconds;
                            catalog.persistent_cache = true;
                            let age = Duration::from_secs(
                                now.saturating_sub(disk_snapshot.fetched_at_unix_seconds),
                            );
                            *cache = Some(QiCutCommunityMediaCache {
                                refreshed_at: Instant::now()
                                    .checked_sub(age)
                                    .unwrap_or_else(Instant::now),
                                catalog,
                            });
                        }
                        Err(error) => disk_cache_error = Some(error),
                    }
                }
                Ok(None) => {}
                Err(error) => disk_cache_error = Some(error),
            }
        }
        cache
            .as_ref()
            .map(|cached| (cached.refreshed_at.elapsed(), cached.catalog.clone()))
    };
    if !refresh
        && let Some((age, catalog)) = cached.as_ref()
        && *age < QICUT_COMMUNITY_CACHE_TTL
    {
        return Ok((catalog.clone(), false, None, false));
    }

    match qicut_fetch_and_decode_community_media_catalog() {
        Ok((mut catalog, raw_catalog)) => {
            match qicut_community_catalog_cache::qicut_write_community_disk_cache(
                &raw_catalog,
                &catalog.manifest_sha256,
                catalog.read_at_unix_seconds,
            ) {
                Ok(()) => {
                    catalog.persistent_cache = true;
                    catalog.persistence_error = None;
                }
                Err(error) => {
                    catalog.persistent_cache = false;
                    catalog.persistence_error = Some(error);
                }
            }
            *cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(QiCutCommunityMediaCache {
                    refreshed_at: Instant::now(),
                    catalog: catalog.clone(),
                });
            Ok((catalog, false, None, true))
        }
        Err(error) => match cached {
            Some((_, catalog)) => Ok((catalog, true, Some(error), false)),
            None => Err(disk_cache_error.map_or(error.clone(), |cache_error| {
                format!("{error}; persistent community cache could not be read: {cache_error}")
            })),
        },
    }
}

fn qicut_fetch_and_decode_community_media_catalog()
-> Result<(QiCutCommunityMediaCatalog, String), String> {
    let response = qicut_fetch_openfilm_community_catalog().map_err(|error| error.to_string())?;
    if response.bytes.len() > QICUT_COMMUNITY_CATALOG_MAX_BYTES {
        return Err("community catalog exceeds its 2 MiB limit".to_owned());
    }
    let manifest_sha256 = qicut_sha256_hex(&response.bytes);
    let raw_catalog = String::from_utf8(response.bytes)
        .map_err(|error| format!("community catalog is not UTF-8: {error}"))?;
    let json: Value = serde_json::from_str(&raw_catalog)
        .map_err(|error| format!("community catalog JSON is invalid: {error}"))?;
    let catalog = qicut_decode_community_media_catalog(&json, manifest_sha256)?;
    Ok((catalog, raw_catalog))
}

fn qicut_decode_community_media_catalog(
    json: &Value,
    manifest_sha256: String,
) -> Result<QiCutCommunityMediaCatalog, String> {
    if json.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("community catalog version is unsupported".to_owned());
    }
    let raw_items = json
        .get("items")
        .and_then(Value::as_array)
        .filter(|items| items.len() <= 1000)
        .ok_or_else(|| {
            "community catalog items must be an array with at most 1000 entries".to_owned()
        })?;
    let packs = qicut_decode_community_packs(json.get("packs"))?;
    let mut seen = HashSet::with_capacity(raw_items.len());
    let mut records = Vec::with_capacity(raw_items.len());
    let mut filters = Vec::new();
    let mut text_styles = Vec::new();
    let mut pages = Vec::new();
    let mut group_origins = HashMap::<String, bool>::new();
    let mut skipped_items = 0usize;
    for raw in raw_items {
        let id = raw
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| id.len() < 100 && qicut_valid_item_id(id))
            .ok_or_else(|| "community catalog contains an invalid item ID".to_owned())?;
        if !seen.insert(id.to_owned()) {
            return Err("community catalog contains duplicate item IDs".to_owned());
        }
        let (category, item_slug) = id
            .split_once('/')
            .ok_or_else(|| "community item ID is malformed".to_owned())?;
        if category == "filter" {
            let item = qicut_decode_community_filter_item(raw, id, &packs, &mut group_origins)?;
            filters.push(item);
            continue;
        }
        if category == "text" {
            let item = qicut_community_text_styles::qicut_decode_community_text_style_item(
                raw,
                id,
                &packs,
                &mut group_origins,
            )?;
            text_styles.push(item);
            continue;
        }
        if matches!(category, "effect" | "transition" | "template") {
            pages.push(qicut_community_pages::qicut_decode_community_page_item(
                raw,
                id,
                category,
                &packs,
                &mut group_origins,
            )?);
            continue;
        }
        if !matches!(category, "sound" | "music" | "media" | "sticker") {
            skipped_items += 1;
            continue;
        }
        let version = qicut_required_u64(raw, "version", "community item version")?;
        if version == 0 || version > 9_007_199_254_740_991 {
            return Err("community item version must be positive".to_owned());
        }
        let revision = qicut_required_sha(raw, "revision", "community item revision")?;
        let by = qicut_required_string(raw, "by", 39, "community item creator")?;
        if !qicut_valid_creator(&by) {
            return Err("community item creator is invalid".to_owned());
        }
        let name = qicut_required_localized_names(raw.get("name"), "community item name")?;
        let about = qicut_required_string(raw, "about", 300, "community item description")?;
        let tags = qicut_decode_tags(raw.get("tags"))?;
        let duration_ms = qicut_required_u64(raw, "durationMs", "community item duration")?;
        if duration_ms > 3_600_000 {
            return Err("community item duration exceeds one hour".to_owned());
        }
        let mut width_px = None;
        let mut height_px = None;
        let mut idle_animation = None;
        let media_type = if category == "media" {
            let media = raw
                .get("media")
                .and_then(Value::as_str)
                .filter(|media| matches!(*media, "video" | "image" | "audio"))
                .ok_or_else(|| "community media item has an invalid media type".to_owned())?;
            if media != "image" && duration_ms == 0 {
                return Err("community video and audio media need a positive duration".to_owned());
            }
            Some(media.to_owned())
        } else if category == "sticker" {
            width_px = raw
                .get("w")
                .and_then(Value::as_u64)
                .filter(|value| (1..=1024).contains(value))
                .map(|value| value as u32);
            height_px = raw
                .get("h")
                .and_then(Value::as_u64)
                .filter(|value| (1..=1024).contains(value))
                .map(|value| value as u32);
            if width_px.is_none() || height_px.is_none() {
                return Err("community sticker dimensions must be between 1 and 1024".to_owned());
            }
            if let Some(idle) = raw.get("idle") {
                let idle = idle
                    .as_str()
                    .filter(|idle| {
                        matches!(
                            *idle,
                            "bounce" | "wiggle" | "pulse" | "float" | "spin" | "pop"
                        )
                    })
                    .ok_or_else(|| "community sticker idle animation is invalid".to_owned())?;
                idle_animation = Some(idle.to_owned());
            }
            if duration_ms == 0 {
                return Err("community sticker duration must be positive".to_owned());
            }
            Some("image".to_owned())
        } else {
            if duration_ms == 0 {
                return Err("community sound and music need a positive duration".to_owned());
            }
            None
        };
        let files = raw
            .get("files")
            .and_then(Value::as_object)
            .ok_or_else(|| "community item file manifest is missing".to_owned())?;
        let base = format!("community-{category}-{item_slug}");
        let (extension, main_file) =
            qicut_select_community_media_file(category, media_type.as_deref(), &base, files)?;
        let expected_file_count = if category == "sticker" {
            3
        } else if category == "media" && media_type.as_deref() != Some("video") {
            1
        } else {
            2
        };
        if files.len() != expected_file_count {
            return Err(
                "community item has unexpected files outside its media manifest".to_owned(),
            );
        }
        for (file_name, file) in files {
            let max_bytes = if file_name == &main_file && category == "media" {
                QICUT_COMMUNITY_MAX_MEDIA_BYTES
            } else {
                QICUT_COMMUNITY_MAX_FILE_BYTES
            };
            qicut_decode_community_blob(file, max_bytes)?;
        }
        let (group_id, group_name, group_by, license) = if let Some(pack) = packs.get(id) {
            if !pack.by.eq_ignore_ascii_case(&by) || !pack.item_ids.iter().any(|item| item == id) {
                return Err(
                    "community pack creator or membership does not match its item".to_owned(),
                );
            }
            (
                format!("{}/{}", pack.by.to_lowercase(), pack.id),
                pack.name.clone(),
                pack.by.clone(),
                pack.license.clone(),
            )
        } else {
            (
                format!("{}/{}", by.to_lowercase(), id.replace('/', "-")),
                name.clone(),
                by.clone(),
                None,
            )
        };
        let is_pack_group = packs.contains_key(id);
        match group_origins.get(&group_id) {
            Some(true) if is_pack_group => {}
            Some(_) => {
                return Err("community catalog contains a duplicate pack group ID".to_owned());
            }
            None => {
                group_origins.insert(group_id.clone(), is_pack_group);
            }
        }
        let file_manifest = files
            .get(&main_file)
            .ok_or_else(|| "community media file is missing from its manifest".to_owned())?;
        let blob = qicut_decode_community_blob(
            file_manifest,
            if category == "media" {
                QICUT_COMMUNITY_MAX_MEDIA_BYTES
            } else {
                QICUT_COMMUNITY_MAX_FILE_BYTES
            },
        )?;
        let video_poster = if media_type.as_deref() == Some("video") {
            Some(qicut_decode_community_blob(
                files
                    .get("poster.jpg")
                    .ok_or_else(|| "community video poster is missing".to_owned())?,
                QICUT_COMMUNITY_MAX_FILE_BYTES,
            )?)
        } else {
            None
        };
        let versioned_base = format!("community/v1/{id}-v{version}-{revision}");
        let media_item_id = format!("{versioned_base}/{main_file}");
        records.push(QiCutCommunityMediaRecord {
            item: QiCutCommunityMediaItem {
                id: media_item_id.clone(),
                community_asset_id: media_item_id,
                source_id: id.to_owned(),
                category: category.to_owned(),
                media_type,
                revision,
                version,
                name,
                about,
                tags,
                by,
                group_id,
                group_name,
                group_by,
                license,
                duration_ms,
                file_size_bytes: blob.bytes,
                file_sha256: blob.sha256,
                width_px,
                height_px,
                idle_animation,
                downloadable: true,
            },
            extension,
            video_poster,
        });
    }
    records.sort_by(|left, right| left.item.id.cmp(&right.item.id));
    filters.sort_by(|left, right| left.id.cmp(&right.id));
    text_styles.sort_by(|left, right| left.id.cmp(&right.id));
    pages.sort_by(|left, right| left.item.id.cmp(&right.item.id));
    let read_at_unix_seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    Ok(QiCutCommunityMediaCatalog {
        read_at_unix_seconds,
        manifest_sha256,
        records,
        filters,
        text_styles,
        pages,
        skipped_items,
        persistent_cache: false,
        persistence_error: None,
    })
}

fn qicut_decode_community_filter_item(
    raw: &Value,
    source_id: &str,
    packs: &HashMap<String, QiCutCommunityPack>,
    group_origins: &mut HashMap<String, bool>,
) -> Result<QiCutCommunityFilterItem, String> {
    let version = qicut_required_u64(raw, "version", "community filter version")?;
    if version == 0 || version > 9_007_199_254_740_991 {
        return Err("community filter version must be positive".to_owned());
    }
    let revision = qicut_required_sha(raw, "revision", "community filter revision")?;
    let by = qicut_required_string(raw, "by", 39, "community filter creator")?;
    if !qicut_valid_creator(&by) {
        return Err("community filter creator is invalid".to_owned());
    }
    let name = qicut_required_localized_names(raw.get("name"), "community filter name")?;
    let about = qicut_required_string(raw, "about", 300, "community filter description")?;
    let tags = qicut_decode_tags(raw.get("tags"))?;
    let duration_ms = qicut_required_u64(raw, "durationMs", "community filter duration")?;
    if duration_ms != 0 {
        return Err("community filter duration must be zero".to_owned());
    }
    let raw_grade = raw
        .get("grade")
        .ok_or_else(|| "community filter grade is missing".to_owned())?;
    qicut_validate_community_filter_grade_json(raw_grade)?;
    let grade: QiCutOpenFilmFilterGrade = serde_json::from_value(raw_grade.clone())
        .map_err(|_| "community filter grade is invalid".to_owned())?;
    if !qicut_openfilm_filter_grade_is_valid(&grade) {
        return Err("community filter grade is invalid".to_owned());
    }
    let files = raw
        .get("files")
        .and_then(Value::as_object)
        .filter(|files| files.len() == 1)
        .ok_or_else(|| "community filter must contain only sample.jpg".to_owned())?;
    let sample = files
        .get("sample.jpg")
        .ok_or_else(|| "community filter sample is missing".to_owned())?;
    let sample = qicut_decode_community_blob(sample, QICUT_COMMUNITY_MAX_FILE_BYTES)?;
    let (group_id, group_name, group_by, license) = if let Some(pack) = packs.get(source_id) {
        if !pack.by.eq_ignore_ascii_case(&by) || !pack.item_ids.iter().any(|item| item == source_id)
        {
            return Err(
                "community filter pack creator or membership does not match its item".to_owned(),
            );
        }
        (
            format!("{}/{}", pack.by.to_lowercase(), pack.id),
            pack.name.clone(),
            pack.by.clone(),
            pack.license.clone(),
        )
    } else {
        (
            format!("{}/{}", by.to_lowercase(), source_id.replace('/', "-")),
            name.clone(),
            by.clone(),
            None,
        )
    };
    let is_pack_group = packs.contains_key(source_id);
    match group_origins.get(&group_id) {
        Some(true) if is_pack_group => {}
        Some(_) => return Err("community catalog contains a duplicate pack group ID".to_owned()),
        None => {
            group_origins.insert(group_id.clone(), is_pack_group);
        }
    }
    let versioned_base = format!("community/v1/{source_id}-v{version}-{revision}");
    Ok(QiCutCommunityFilterItem {
        id: versioned_base.clone(),
        filter_id: versioned_base,
        source_id: source_id.to_owned(),
        category: "filter".to_owned(),
        revision,
        version,
        name,
        about,
        tags,
        by,
        group_id,
        group_name,
        group_by,
        license,
        duration_ms,
        grade,
        sample_file_size_bytes: sample.bytes,
        sample_file_sha256: sample.sha256,
    })
}

fn qicut_validate_community_filter_grade_json(grade: &Value) -> Result<(), String> {
    let object = grade
        .as_object()
        .filter(|object| !object.is_empty())
        .ok_or_else(|| "community filter grade is invalid".to_owned())?;
    for (key, value) in object {
        let (expected, minimum, maximum) = match key.as_str() {
            "mix" => (12, -4.0, 4.0),
            "sat" => {
                if value
                    .as_f64()
                    .filter(|value| value.is_finite() && (0.0..=4.0).contains(value))
                    .is_none()
                {
                    return Err("community filter saturation is invalid".to_owned());
                }
                continue;
            }
            "all" | "r" | "g" | "b" => (17, 0.0, 1.0),
            _ => return Err("community filter grade contains an unsupported field".to_owned()),
        };
        let values = value
            .as_array()
            .filter(|values| values.len() == expected)
            .ok_or_else(|| "community filter grade table has an invalid size".to_owned())?;
        if values.iter().any(|value| {
            value
                .as_f64()
                .is_none_or(|value| !value.is_finite() || !(minimum..=maximum).contains(&value))
        }) {
            return Err("community filter grade table contains an invalid value".to_owned());
        }
    }
    Ok(())
}

fn qicut_decode_community_packs(
    packs: Option<&Value>,
) -> Result<HashMap<String, QiCutCommunityPack>, String> {
    let Some(packs) = packs else {
        return Ok(HashMap::new());
    };
    let raw_packs = packs
        .as_array()
        .filter(|packs| packs.len() <= 200)
        .ok_or_else(|| "community packs must be an array with at most 200 entries".to_owned())?;
    let mut result = HashMap::with_capacity(raw_packs.len());
    let mut seen_pack_ids = HashSet::new();
    let mut seen_items = HashSet::new();
    for raw in raw_packs {
        let id = qicut_required_string(raw, "id", 64, "community pack ID")?;
        if !qicut_valid_slug(&id) {
            return Err("community pack ID is invalid or duplicated".to_owned());
        }
        let version = qicut_required_u64(raw, "version", "community pack version")?;
        if version == 0 || version > 9_007_199_254_740_991 {
            return Err("community pack version must be positive".to_owned());
        }
        qicut_required_sha(raw, "revision", "community pack revision")?;
        let by = qicut_required_string(raw, "by", 39, "community pack creator")?;
        if !qicut_valid_creator(&by) {
            return Err("community pack creator is invalid".to_owned());
        }
        let pack_id = format!("{}/{}", by.to_lowercase(), id);
        if !seen_pack_ids.insert(pack_id) {
            return Err("community pack ID is invalid or duplicated".to_owned());
        }
        let name = qicut_required_localized_names(raw.get("name"), "community pack name")?;
        qicut_required_string(raw, "about", 300, "community pack description")?;
        let license = match raw.get("license") {
            None => None,
            Some(Value::String(value))
                if value.chars().count() <= 200 && !value.chars().any(char::is_control) =>
            {
                Some(value.clone())
            }
            _ => return Err("community pack license is invalid".to_owned()),
        };
        if let Some(cover) = raw.get("cover") {
            qicut_decode_community_blob(cover, QICUT_COMMUNITY_MAX_FILE_BYTES)?;
        }
        let item_ids = raw
            .get("items")
            .and_then(Value::as_array)
            .filter(|items| !items.is_empty() && items.len() <= 200)
            .ok_or_else(|| "community pack must list 1 through 200 items".to_owned())?
            .iter()
            .map(|item| {
                item.as_str()
                    .filter(|item| qicut_valid_item_id(item))
                    .map(str::to_owned)
                    .ok_or_else(|| "community pack contains an invalid item ID".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut local_items = HashSet::new();
        for item in &item_ids {
            if !local_items.insert(item.clone()) || !seen_items.insert(item.clone()) {
                return Err("community packs contain a duplicated item membership".to_owned());
            }
        }
        let pack = QiCutCommunityPack {
            id,
            name,
            by,
            license,
            item_ids,
        };
        for item in &pack.item_ids {
            result.insert(item.clone(), pack.clone());
        }
    }
    Ok(result)
}

#[derive(Clone, Debug)]
struct QiCutCommunityBlobManifest {
    sha256: String,
    bytes: u64,
}

fn qicut_decode_community_blob(
    file: &Value,
    max_bytes: u64,
) -> Result<QiCutCommunityBlobManifest, String> {
    let sha256 = file
        .get("sha256")
        .and_then(Value::as_str)
        .filter(|digest| qicut_valid_sha256(digest))
        .ok_or_else(|| "community file has an invalid SHA-256".to_owned())?
        .to_owned();
    let bytes = file
        .get("bytes")
        .and_then(Value::as_u64)
        .filter(|bytes| (1..=max_bytes).contains(bytes))
        .ok_or_else(|| "community file size is missing or exceeds its limit".to_owned())?;
    Ok(QiCutCommunityBlobManifest { sha256, bytes })
}

fn qicut_select_community_media_file(
    category: &str,
    media_type: Option<&str>,
    base: &str,
    files: &serde_json::Map<String, Value>,
) -> Result<(String, String), String> {
    let extension = match (category, media_type) {
        ("sound" | "music", _) => ["m4a", "mp3"]
            .into_iter()
            .find(|extension| files.contains_key(&format!("{base}.{extension}"))),
        ("media", Some("video")) => ["mp4", "mov", "webm"]
            .into_iter()
            .find(|extension| files.contains_key(&format!("{base}.{extension}"))),
        ("media", Some("image")) => ["jpg", "jpeg", "png", "webp"]
            .into_iter()
            .find(|extension| files.contains_key(&format!("{base}.{extension}"))),
        ("sticker", Some("image")) => ["files/sticker.png", "files/sticker.webp"]
            .into_iter()
            .find(|file_name| files.contains_key(*file_name))
            .map(|file_name| file_name.trim_start_matches("files/sticker.")),
        ("media", Some("audio")) => ["m4a", "mp3", "wav"]
            .into_iter()
            .find(|extension| files.contains_key(&format!("{base}.{extension}"))),
        _ => None,
    }
    .ok_or_else(|| "community item does not contain one supported media file".to_owned())?;
    let main_file = if category == "sticker" {
        format!("files/sticker.{extension}")
    } else {
        format!("{base}.{extension}")
    };
    let expected_auxiliary = if category == "sticker" {
        String::new()
    } else if (category == "media" && media_type == Some("video"))
        || matches!(category, "sound" | "music")
    {
        if category == "media" {
            "poster.jpg".to_owned()
        } else {
            format!("waves/{base}.png")
        }
    } else {
        String::new()
    };
    if !expected_auxiliary.is_empty() && !files.contains_key(&expected_auxiliary) {
        return Err("community media item is missing its required poster or waveform".to_owned());
    }
    if category == "sticker" {
        if files.len() != 3
            || !files.contains_key("saved.json")
            || !files.contains_key("files/sticker.html")
        {
            return Err(
                "community sticker must contain saved.json, files/sticker.html, and one raster image"
                    .to_owned(),
            );
        }
    } else if files
        .keys()
        .any(|key| key != &main_file && key != &expected_auxiliary)
    {
        return Err("community media item contains an unexpected file path".to_owned());
    }
    Ok((extension.to_owned(), main_file))
}

fn qicut_decode_tags(tags: Option<&Value>) -> Result<Vec<String>, String> {
    let tags = tags
        .and_then(Value::as_array)
        .filter(|tags| tags.len() <= 12)
        .ok_or_else(|| "community item tags must be an array with at most 12 entries".to_owned())?;
    let mut result = Vec::with_capacity(tags.len());
    for tag in tags {
        let tag = tag
            .as_str()
            .filter(|tag| !tag.is_empty() && tag.len() <= 40)
            .filter(|tag| {
                tag.bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            })
            .ok_or_else(|| "community item contains an invalid tag".to_owned())?;
        result.push(tag.to_owned());
    }
    Ok(result)
}

fn qicut_required_localized_names(
    value: Option<&Value>,
    field: &str,
) -> Result<BTreeMap<String, String>, String> {
    let object = value
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{field} must provide localized names"))?;
    let mut result = BTreeMap::new();
    for language in QICUT_COMMUNITY_LANGUAGES {
        let name = object
            .get(language)
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty() && name.chars().count() <= 60)
            .ok_or_else(|| format!("{field} is missing a valid {language} name"))?;
        result.insert(language.to_owned(), name.to_owned());
    }
    Ok(result)
}

fn qicut_required_string(
    value: &Value,
    field: &str,
    max_chars: usize,
    description: &str,
) -> Result<String, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| value.chars().count() <= max_chars && !value.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| format!("{description} is missing or invalid"))
}

fn qicut_required_u64(value: &Value, field: &str, description: &str) -> Result<u64, String> {
    let number = value
        .get(field)
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite() && *number >= 0.0 && number.fract() == 0.0)
        .filter(|number| *number <= u64::MAX as f64)
        .ok_or_else(|| format!("{description} is missing or invalid"))?;
    Ok(number as u64)
}

fn qicut_required_sha(value: &Value, field: &str, description: &str) -> Result<String, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| qicut_valid_sha256(value))
        .map(str::to_owned)
        .ok_or_else(|| format!("{description} is missing or invalid"))
}

fn qicut_normalize_community_category(category: &str) -> Result<String, String> {
    match category.trim().to_ascii_lowercase().as_str() {
        "sound" | "sfx" | "sound/sfx" => Ok("sound".to_owned()),
        "music" => Ok("music".to_owned()),
        "media" => Ok("media".to_owned()),
        "video" | "image" | "audio" | "filter" | "sticker" => {
            Ok(category.trim().to_ascii_lowercase())
        }
        "text" | "textstyle" | "text_style" => Ok("text".to_owned()),
        "effect" | "transition" | "template" => Ok(category.trim().to_ascii_lowercase()),
        _ => Err(
            "category must be music, sound/sfx, media, video, image, audio, filter, text, sticker, effect, transition, or template"
                .to_owned(),
        ),
    }
}

fn qicut_community_search_text(item: &QiCutCommunityMediaItem) -> String {
    let mut fields = item
        .name
        .values()
        .cloned()
        .chain(item.tags.iter().cloned())
        .chain([
            item.about.clone(),
            item.by.clone(),
            item.group_id.clone(),
            item.group_by.clone(),
            item.category.clone(),
            item.media_type.clone().unwrap_or_default(),
        ])
        .collect::<Vec<_>>();
    fields.push(item.source_id.replace(['/', '-'], " "));
    fields.join(" ").to_lowercase()
}

fn qicut_community_filter_search_text(item: &QiCutCommunityFilterItem) -> String {
    format!(
        "{} {} {} {} {} {} {}",
        item.source_id,
        item.name.values().cloned().collect::<Vec<_>>().join(" "),
        item.about,
        item.by,
        item.group_id,
        item.group_name
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
        item.tags.join(" ")
    )
    .to_lowercase()
}

fn qicut_valid_item_id(id: &str) -> bool {
    let Some((kind, slug)) = id.split_once('/') else {
        return false;
    };
    !kind.is_empty()
        && kind.len() <= 32
        && kind
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && qicut_valid_slug(slug)
}

fn qicut_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 66
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
}

fn qicut_valid_creator(creator: &str) -> bool {
    !creator.is_empty()
        && creator.len() <= 39
        && creator
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn qicut_valid_sha256(value: &str) -> bool {
    value.len() == QICUT_COMMUNITY_SHA256_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn qicut_sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
