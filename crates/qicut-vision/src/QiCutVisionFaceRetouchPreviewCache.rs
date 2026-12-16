//! Bounded process-local LRU for deterministic face-retouch frame previews.

use std::{
    collections::VecDeque,
    fs::Metadata,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::UNIX_EPOCH,
};

use super::super::QiCutVisionFaceRetouchSettings;
use super::QiCutVisionFaceRetouchFramePreview;

const QICUT_FACE_RETOUCH_PREVIEW_CACHE_CAPACITY_BYTES: usize = 96 * 1024 * 1024;
const QICUT_FACE_RETOUCH_PREVIEW_CACHE_MAX_ENTRIES: usize = 32;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct QiCutFaceRetouchPreviewCacheKey {
    source_path: PathBuf,
    source_length: u64,
    source_modified_ns: u128,
    time_us: u64,
    width: u32,
    height: u32,
    settings_bits: [u32; 25],
}

pub(super) struct QiCutFaceRetouchPreviewCacheRequest<'a> {
    pub source_path: &'a Path,
    pub source_metadata: &'a Metadata,
    pub time_us: u64,
    pub width: u32,
    pub height: u32,
    pub settings: QiCutVisionFaceRetouchSettings,
}

struct QiCutFaceRetouchPreviewCacheEntry {
    key: QiCutFaceRetouchPreviewCacheKey,
    preview: QiCutVisionFaceRetouchFramePreview,
    size_bytes: usize,
}

#[derive(Default)]
struct QiCutFaceRetouchPreviewCache {
    entries: VecDeque<QiCutFaceRetouchPreviewCacheEntry>,
    size_bytes: usize,
}

static QICUT_FACE_RETOUCH_PREVIEW_CACHE: OnceLock<Mutex<QiCutFaceRetouchPreviewCache>> =
    OnceLock::new();

pub(super) fn qicut_face_retouch_preview_cache_key(
    request: QiCutFaceRetouchPreviewCacheRequest<'_>,
) -> std::io::Result<QiCutFaceRetouchPreviewCacheKey> {
    let source_path = std::fs::canonicalize(request.source_path)?;
    let source_modified_ns = request
        .source_metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let settings = request.settings;
    Ok(QiCutFaceRetouchPreviewCacheKey {
        source_path,
        source_length: request.source_metadata.len(),
        source_modified_ns,
        time_us: request.time_us,
        width: request.width,
        height: request.height,
        settings_bits: [
            settings.smooth.to_bits(),
            settings.light.to_bits(),
            settings.warm.to_bits(),
            settings.rosy.to_bits(),
            settings.detail.to_bits(),
            settings.even.to_bits(),
            settings.blemish.to_bits(),
            settings.highlights.to_bits(),
            settings.dark_circles.to_bits(),
            settings.eye_bright.to_bits(),
            settings.teeth.to_bits(),
            settings.slim.to_bits(),
            settings.jaw.to_bits(),
            settings.chin.to_bits(),
            settings.eyes.to_bits(),
            settings.nose.to_bits(),
            settings.lip.to_bits(),
            settings.blush.to_bits(),
            settings.shadow.to_bits(),
            settings.quality.to_bits(),
            settings.protect_glasses.to_bits(),
            u32::from_be_bytes([
                0,
                settings.lip_color[0],
                settings.lip_color[1],
                settings.lip_color[2],
            ]),
            u32::from_be_bytes([
                0,
                settings.blush_color[0],
                settings.blush_color[1],
                settings.blush_color[2],
            ]),
            u32::from_be_bytes([
                0,
                settings.shadow_color[0],
                settings.shadow_color[1],
                settings.shadow_color[2],
            ]),
            settings.texture_retention.to_bits(),
        ],
    })
}

pub(super) fn qicut_face_retouch_preview_cache_get(
    key: &QiCutFaceRetouchPreviewCacheKey,
) -> Option<QiCutVisionFaceRetouchFramePreview> {
    let mut cache = qicut_face_retouch_preview_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let index = cache.entries.iter().position(|entry| &entry.key == key)?;
    let entry = cache.entries.remove(index)?;
    let mut preview = entry.preview.clone();
    preview.cache_hit = true;
    cache.entries.push_back(entry);
    Some(preview)
}

pub(super) fn qicut_face_retouch_preview_cache_insert(
    key: QiCutFaceRetouchPreviewCacheKey,
    mut preview: QiCutVisionFaceRetouchFramePreview,
) {
    let size_bytes = preview.rgb.len();
    if size_bytes == 0 || size_bytes > QICUT_FACE_RETOUCH_PREVIEW_CACHE_CAPACITY_BYTES {
        return;
    }
    preview.cache_hit = false;
    let mut cache = qicut_face_retouch_preview_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(index) = cache.entries.iter().position(|entry| entry.key == key)
        && let Some(entry) = cache.entries.remove(index)
    {
        cache.size_bytes = cache.size_bytes.saturating_sub(entry.size_bytes);
    }
    while cache.entries.len() >= QICUT_FACE_RETOUCH_PREVIEW_CACHE_MAX_ENTRIES
        || cache.size_bytes.saturating_add(size_bytes)
            > QICUT_FACE_RETOUCH_PREVIEW_CACHE_CAPACITY_BYTES
    {
        let Some(entry) = cache.entries.pop_front() else {
            break;
        };
        cache.size_bytes = cache.size_bytes.saturating_sub(entry.size_bytes);
    }
    cache.size_bytes = cache.size_bytes.saturating_add(size_bytes);
    cache.entries.push_back(QiCutFaceRetouchPreviewCacheEntry {
        key,
        preview,
        size_bytes,
    });
}

fn qicut_face_retouch_preview_cache() -> &'static Mutex<QiCutFaceRetouchPreviewCache> {
    QICUT_FACE_RETOUCH_PREVIEW_CACHE
        .get_or_init(|| Mutex::new(QiCutFaceRetouchPreviewCache::default()))
}
