//! Bounded process-local cache for deterministic QiCut video cutout frame previews.

use std::{
    collections::VecDeque,
    fs::Metadata,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::UNIX_EPOCH,
};

use super::super::{QiCutVisionMaskOptions, QiCutVisionVideoFramePreview, QiCutVisionVideoModel};

const QICUT_VIDEO_PREVIEW_CACHE_CAPACITY_BYTES: usize = 96 * 1024 * 1024;
const QICUT_VIDEO_PREVIEW_CACHE_MAX_ENTRIES: usize = 32;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct QiCutVisionVideoPreviewCacheKey {
    source_path: PathBuf,
    source_length: u64,
    source_modified_ns: u128,
    time_us: u64,
    model_id: &'static str,
    max_edge: u32,
    output_width: u32,
    output_height: u32,
    options_bits: [u32; 9],
}

pub(super) struct QiCutVisionVideoPreviewCacheRequest<'a> {
    pub source_path: &'a Path,
    pub source_metadata: &'a Metadata,
    pub time_us: u64,
    pub model: QiCutVisionVideoModel,
    pub options: QiCutVisionMaskOptions,
    pub max_edge: u32,
    pub output_width: u32,
    pub output_height: u32,
}

struct QiCutVisionVideoPreviewCacheEntry {
    key: QiCutVisionVideoPreviewCacheKey,
    preview: QiCutVisionVideoFramePreview,
    size_bytes: usize,
}

#[derive(Default)]
struct QiCutVisionVideoPreviewCache {
    entries: VecDeque<QiCutVisionVideoPreviewCacheEntry>,
    size_bytes: usize,
}

static QICUT_VIDEO_PREVIEW_CACHE: OnceLock<Mutex<QiCutVisionVideoPreviewCache>> = OnceLock::new();

pub(super) fn qicut_video_preview_cache_key(
    request: QiCutVisionVideoPreviewCacheRequest<'_>,
) -> std::io::Result<QiCutVisionVideoPreviewCacheKey> {
    let source_path = std::fs::canonicalize(request.source_path)?;
    let source_modified_ns = request
        .source_metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    Ok(QiCutVisionVideoPreviewCacheKey {
        source_path,
        source_length: request.source_metadata.len(),
        source_modified_ns,
        time_us: request.time_us,
        model_id: request.model.id(),
        max_edge: request.max_edge,
        output_width: request.output_width,
        output_height: request.output_height,
        options_bits: [
            request.options.edge.to_bits(),
            request.options.shrink.to_bits(),
            request.options.temporal_stability.to_bits(),
            u32::from(request.options.chroma_key.key_color_rgb[0]),
            u32::from(request.options.chroma_key.key_color_rgb[1]),
            u32::from(request.options.chroma_key.key_color_rgb[2]),
            request.options.chroma_key.tolerance.to_bits(),
            request.options.chroma_key.softness.to_bits(),
            request.options.chroma_key.despill.to_bits(),
        ],
    })
}

pub(super) fn qicut_video_preview_cache_get(
    key: &QiCutVisionVideoPreviewCacheKey,
) -> Option<QiCutVisionVideoFramePreview> {
    let mut cache = qicut_video_preview_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let index = cache.entries.iter().position(|entry| &entry.key == key)?;
    let entry = cache.entries.remove(index)?;
    let mut preview = entry.preview.clone();
    preview.cache_hit = true;
    cache.entries.push_back(entry);
    Some(preview)
}

pub(super) fn qicut_video_preview_cache_insert(
    key: QiCutVisionVideoPreviewCacheKey,
    mut preview: QiCutVisionVideoFramePreview,
) {
    let size_bytes = preview.rgba.len();
    if size_bytes == 0 || size_bytes > QICUT_VIDEO_PREVIEW_CACHE_CAPACITY_BYTES {
        return;
    }
    preview.cache_hit = false;

    let mut cache = qicut_video_preview_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(index) = cache.entries.iter().position(|entry| entry.key == key)
        && let Some(entry) = cache.entries.remove(index)
    {
        cache.size_bytes = cache.size_bytes.saturating_sub(entry.size_bytes);
    }
    while cache.entries.len() >= QICUT_VIDEO_PREVIEW_CACHE_MAX_ENTRIES
        || cache.size_bytes.saturating_add(size_bytes) > QICUT_VIDEO_PREVIEW_CACHE_CAPACITY_BYTES
    {
        let Some(entry) = cache.entries.pop_front() else {
            break;
        };
        cache.size_bytes = cache.size_bytes.saturating_sub(entry.size_bytes);
    }
    cache.size_bytes = cache.size_bytes.saturating_add(size_bytes);
    cache.entries.push_back(QiCutVisionVideoPreviewCacheEntry {
        key,
        preview,
        size_bytes,
    });
}

fn qicut_video_preview_cache() -> &'static Mutex<QiCutVisionVideoPreviewCache> {
    QICUT_VIDEO_PREVIEW_CACHE.get_or_init(|| Mutex::new(QiCutVisionVideoPreviewCache::default()))
}
