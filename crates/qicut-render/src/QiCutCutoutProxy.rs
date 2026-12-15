//! Source-range AI cutout proxies shared by QiCut timeline preview and export.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::UNIX_EPOCH,
};

use qicut_core::QiCutProjectStore;
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe, QiCutVideoStream};
use qicut_project::{
    QiCutAsset, QiCutAssetKind, QiCutClip, QiCutEffect, QiCutProject, QiCutVideoCutoutModel,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use super::{QiCutRenderError, qicut_proxy};

const QICUT_CUTOUT_PROXY_SCHEMA_VERSION: u32 = 2;
const QICUT_CUTOUT_PROXY_MAX_BYTES: u64 = 1 << 30;

static QICUT_CUTOUT_PROXY_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(Serialize)]
struct QiCutVideoCutoutProxyIdentity<'a> {
    schema_version: u32,
    project_id: &'a str,
    asset_id: &'a str,
    source_relative_path: &'a str,
    source_path: &'a str,
    linked_source_path: Option<&'a str>,
    source_size_bytes: u64,
    source_modified_unix_ns: u128,
    source_in_us: u64,
    source_out_us: u64,
    model: QiCutVideoCutoutModel,
    edge: f64,
    shrink: f64,
    temporal_stability: f64,
}

pub(super) struct QiCutVideoCutoutProxyRequest<'a> {
    pub probe: &'a QiCutMediaProbe,
    pub store: &'a QiCutProjectStore,
    pub project: &'a QiCutProject,
    pub asset: &'a QiCutAsset,
    pub source_path: &'a Path,
    pub source_media: &'a QiCutMediaInfo,
    pub clip: &'a QiCutClip,
    pub effect: &'a QiCutEffect,
}

pub(super) async fn qicut_resolve_video_cutout_proxy(
    request: QiCutVideoCutoutProxyRequest<'_>,
) -> Result<(PathBuf, QiCutMediaInfo), QiCutRenderError> {
    let QiCutVideoCutoutProxyRequest {
        probe,
        store,
        project,
        asset,
        source_path,
        source_media,
        clip,
        effect,
    } = request;
    let QiCutEffect::VideoCutout {
        model,
        edge,
        shrink,
        temporal_stability,
    } = effect
    else {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "the source-range cutout proxy requires a VideoCutout effect".to_owned(),
        });
    };
    if asset.kind != QiCutAssetKind::Video {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "AI VideoCutout only applies to video assets".to_owned(),
        });
    }
    let source_video = source_media
        .video_streams
        .first()
        .ok_or_else(|| QiCutRenderError::VideoStreamMissing(clip.id.clone()))?;
    let source_signature = qicut_cutout_proxy_source_signature(source_path)?;
    let source_path_identity = source_path.to_string_lossy();
    let identity = QiCutVideoCutoutProxyIdentity {
        schema_version: QICUT_CUTOUT_PROXY_SCHEMA_VERSION,
        project_id: &project.project_id,
        asset_id: &asset.id,
        source_relative_path: &asset.relative_path,
        source_path: source_path_identity.as_ref(),
        linked_source_path: asset.linked_source_path.as_deref(),
        source_size_bytes: source_signature.0,
        source_modified_unix_ns: source_signature.1,
        source_in_us: clip.source_in_us,
        source_out_us: clip.source_out_us,
        model: *model,
        edge: *edge,
        shrink: *shrink,
        temporal_stability: *temporal_stability,
    };
    let identity_json = serde_json::to_vec(&identity)?;
    let digest = Sha256::digest(&identity_json);
    let cache_file_name = format!("QiCut-Proxy-{digest:x}.mov");
    let cache_path = store.resolve_proxy_cache_path(&cache_file_name)?;
    let source_duration_us = clip
        .source_out_us
        .checked_sub(clip.source_in_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "VideoCutout requires a positive source range".to_owned(),
        })?;

    if let Some(cache_media) =
        qicut_valid_video_cutout_proxy(probe, &cache_path, source_video, source_duration_us).await
    {
        qicut_proxy::qicut_touch_proxy_cache_file(&cache_path);
        return Ok((cache_path, cache_media));
    }

    let cache_lock = QICUT_CUTOUT_PROXY_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = cache_lock.lock().await;
    if let Some(cache_media) =
        qicut_valid_video_cutout_proxy(probe, &cache_path, source_video, source_duration_us).await
    {
        qicut_proxy::qicut_touch_proxy_cache_file(&cache_path);
        return Ok((cache_path, cache_media));
    }
    if let Ok(metadata) = fs::symlink_metadata(&cache_path) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(QiCutRenderError::Media(
                "the QiCut cutout proxy cache entry is not a regular file".to_owned(),
            ));
        }
        fs::remove_file(&cache_path)?;
    }

    let model = match model {
        QiCutVideoCutoutModel::PersonFast => qicut_vision::QiCutVisionVideoModel::PersonFast,
        QiCutVideoCutoutModel::Portrait => qicut_vision::QiCutVisionVideoModel::Portrait,
        QiCutVideoCutoutModel::Subject => qicut_vision::QiCutVisionVideoModel::Subject,
        QiCutVideoCutoutModel::VitMatte => qicut_vision::QiCutVisionVideoModel::VitMatte,
    };
    qicut_vision::qicut_cutout_video_segment(
        source_path,
        &cache_path,
        clip.source_in_us,
        clip.source_out_us,
        model,
        qicut_vision::QiCutVisionMaskOptions {
            edge: *edge as f32,
            shrink: *shrink as f32,
            temporal_stability: *temporal_stability as f32,
            chroma_key: qicut_vision::QiCutVisionChromaKeySettings::default(),
        },
    )
    .await
    .map_err(|error| {
        QiCutRenderError::Media(format!(
            "AI video cutout failed for clip {}: {error}",
            clip.id
        ))
    })?;

    if qicut_cutout_proxy_source_signature(source_path)? != source_signature {
        let _ = fs::remove_file(&cache_path);
        return Err(QiCutRenderError::Media(format!(
            "the source for clip {} changed while its AI cutout proxy was being generated",
            clip.id
        )));
    }
    let Some(cache_media) =
        qicut_valid_video_cutout_proxy(probe, &cache_path, source_video, source_duration_us).await
    else {
        let _ = fs::remove_file(&cache_path);
        return Err(QiCutRenderError::Media(format!(
            "the AI cutout proxy for clip {} failed validation",
            clip.id
        )));
    };
    if let Some(cache_directory) = cache_path.parent() {
        qicut_proxy::qicut_prune_proxy_cache(cache_directory, &cache_file_name);
    }
    Ok((cache_path, cache_media))
}

async fn qicut_valid_video_cutout_proxy(
    probe: &QiCutMediaProbe,
    cache_path: &Path,
    source_video: &QiCutVideoStream,
    expected_duration_us: u64,
) -> Option<QiCutMediaInfo> {
    let metadata = fs::symlink_metadata(cache_path).ok()?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() == 0
        || metadata.len() > QICUT_CUTOUT_PROXY_MAX_BYTES
    {
        return None;
    }
    let media = probe.probe_file(cache_path).await.ok()?;
    let video = media.video_streams.first()?;
    let width = source_video.width.filter(|value| *value > 0)?;
    let height = source_video.height.filter(|value| *value > 0)?;
    if video.codec.as_deref() != Some("qtrle")
        || video.pixel_format.as_deref() != Some("argb")
        || video.width != Some(width)
        || video.height != Some(height)
        || !qicut_proxy::qicut_proxy_duration_matches(
            Some(expected_duration_us),
            video.duration_us.or(media.duration_us),
            source_video.frame_rate.as_ref(),
        )
    {
        return None;
    }
    Some(media)
}

fn qicut_cutout_proxy_source_signature(path: &Path) -> Result<(u64, u128), QiCutRenderError> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(QiCutRenderError::Media(
            "AI cutout source must be a regular non-symlink file".to_owned(),
        ));
    }
    let modified_unix_ns = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(|error| QiCutRenderError::Media(error.to_string()))?
        .as_nanos();
    Ok((metadata.len(), modified_unix_ns))
}
