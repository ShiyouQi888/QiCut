//! Source-range face-retouch proxies shared by timeline playback and export.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::UNIX_EPOCH,
};

use qicut_core::QiCutProjectStore;
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe, QiCutVideoStream};
use qicut_project::{
    QiCutAsset, QiCutAssetKind, QiCutClip, QiCutEffect, QiCutProject, QiCutRational,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use super::{QiCutRenderError, qicut_proxy};

const QICUT_FACE_RETOUCH_PROXY_SCHEMA_VERSION: u32 = 5;
const QICUT_FACE_RETOUCH_PROXY_MAX_BYTES: u64 = 1 << 30;
const QICUT_FACE_RETOUCH_PROXY_MAX_FRAMES: u64 = 108_000;

static QICUT_FACE_RETOUCH_PROXY_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(Serialize)]
struct QiCutFaceRetouchProxyIdentity<'a> {
    schema_version: u32,
    project_id: &'a str,
    asset_id: &'a str,
    source_relative_path: &'a str,
    linked_source_path: Option<&'a str>,
    source_size_bytes: u64,
    source_modified_unix_ns: u128,
    source_in_us: u64,
    source_out_us: u64,
    animation_offset_us: u64,
    playback_rate: QiCutRational,
    animations: &'a [qicut_project::QiCutAnimationTrack],
    smooth: f64,
    light: f64,
    warm: f64,
    rosy: f64,
    detail: f64,
    even: f64,
    blemish: f64,
    highlights: f64,
    dark_circles: f64,
    eye_bright: f64,
    teeth: f64,
    slim: f64,
    jaw: f64,
    chin: f64,
    eyes: f64,
    nose: f64,
    lip: f64,
    blush: f64,
    shadow: f64,
    quality: f64,
    protect_glasses: f64,
    lip_color: &'a str,
    blush_color: &'a str,
    shadow_color: &'a str,
    texture_retention: f64,
}

pub(super) struct QiCutFaceRetouchProxyRequest<'a> {
    pub probe: &'a QiCutMediaProbe,
    pub store: &'a QiCutProjectStore,
    pub project: &'a QiCutProject,
    pub asset: &'a QiCutAsset,
    pub source_path: &'a Path,
    pub source_media: &'a QiCutMediaInfo,
    pub clip: &'a QiCutClip,
    pub effect: &'a QiCutEffect,
}

pub(super) async fn qicut_resolve_face_retouch_proxy(
    request: QiCutFaceRetouchProxyRequest<'_>,
) -> Result<(PathBuf, QiCutMediaInfo), QiCutRenderError> {
    let QiCutFaceRetouchProxyRequest {
        probe,
        store,
        project,
        asset,
        source_path,
        source_media,
        clip,
        effect,
    } = request;
    let QiCutEffect::FaceRetouch {
        smooth,
        light,
        warm,
        rosy,
        detail,
        even,
        blemish,
        highlights,
        dark_circles,
        eye_bright,
        teeth,
        slim,
        jaw,
        chin,
        eyes,
        nose,
        lip,
        blush,
        shadow,
        quality,
        protect_glasses,
        lip_color,
        blush_color,
        shadow_color,
        texture_retention,
    } = effect
    else {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "the source-range retouch proxy requires a FaceRetouch effect".to_owned(),
        });
    };
    if asset.kind != QiCutAssetKind::Video {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "face retouch only applies to video assets".to_owned(),
        });
    }
    let source_video = source_media
        .video_streams
        .first()
        .ok_or_else(|| QiCutRenderError::VideoStreamMissing(clip.id.clone()))?;
    let (source_size_bytes, source_modified_unix_ns) =
        qicut_face_retouch_proxy_source_signature(source_path)?;
    let identity = QiCutFaceRetouchProxyIdentity {
        schema_version: QICUT_FACE_RETOUCH_PROXY_SCHEMA_VERSION,
        project_id: &project.project_id,
        asset_id: &asset.id,
        source_relative_path: &asset.relative_path,
        linked_source_path: asset.linked_source_path.as_deref(),
        source_size_bytes,
        source_modified_unix_ns,
        source_in_us: clip.source_in_us,
        source_out_us: clip.source_out_us,
        animation_offset_us: clip.animation_offset_us,
        playback_rate: clip.playback_rate,
        animations: &clip.animations,
        smooth: *smooth,
        light: *light,
        warm: *warm,
        rosy: *rosy,
        detail: *detail,
        even: *even,
        blemish: *blemish,
        highlights: *highlights,
        dark_circles: *dark_circles,
        eye_bright: *eye_bright,
        teeth: *teeth,
        slim: *slim,
        jaw: *jaw,
        chin: *chin,
        eyes: *eyes,
        nose: *nose,
        lip: *lip,
        blush: *blush,
        shadow: *shadow,
        quality: *quality,
        protect_glasses: *protect_glasses,
        lip_color,
        blush_color,
        shadow_color,
        texture_retention: *texture_retention,
    };
    let identity_json = serde_json::to_vec(&identity)?;
    let digest = Sha256::digest(&identity_json);
    let cache_file_name = format!("QiCut-FaceRetouch-{digest:x}.mov");
    let cache_path = store.resolve_proxy_cache_path(&cache_file_name)?;
    let source_duration_us = clip
        .source_out_us
        .checked_sub(clip.source_in_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "FaceRetouch requires a positive source range".to_owned(),
        })?;

    if let Some(cache_media) =
        qicut_valid_face_retouch_proxy(probe, &cache_path, source_video, source_duration_us).await
    {
        qicut_proxy::qicut_touch_proxy_cache_file(&cache_path);
        return Ok((cache_path, cache_media));
    }

    let cache_lock = QICUT_FACE_RETOUCH_PROXY_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = cache_lock.lock().await;
    if let Some(cache_media) =
        qicut_valid_face_retouch_proxy(probe, &cache_path, source_video, source_duration_us).await
    {
        qicut_proxy::qicut_touch_proxy_cache_file(&cache_path);
        return Ok((cache_path, cache_media));
    }
    if let Ok(metadata) = fs::symlink_metadata(&cache_path) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(QiCutRenderError::Media(
                "the QiCut face-retouch proxy cache entry is not a regular file".to_owned(),
            ));
        }
        fs::remove_file(&cache_path)?;
    }

    let frame_settings = qicut_face_retouch_frame_settings(clip, effect, source_video)?;
    qicut_vision::qicut_retouch_video_segment_animated(
        source_path,
        &cache_path,
        clip.source_in_us,
        clip.source_out_us,
        qicut_vision::QiCutVisionFaceRetouchSettings {
            smooth: *smooth as f32,
            light: *light as f32,
            warm: *warm as f32,
            rosy: *rosy as f32,
            detail: *detail as f32,
            even: *even as f32,
            blemish: *blemish as f32,
            highlights: *highlights as f32,
            dark_circles: *dark_circles as f32,
            eye_bright: *eye_bright as f32,
            teeth: *teeth as f32,
            slim: *slim as f32,
            jaw: *jaw as f32,
            chin: *chin as f32,
            eyes: *eyes as f32,
            nose: *nose as f32,
            lip: *lip as f32,
            blush: *blush as f32,
            shadow: *shadow as f32,
            quality: *quality as f32,
            protect_glasses: *protect_glasses as f32,
            lip_color: qicut_vision::qicut_face_retouch_color_rgb(lip_color).ok_or_else(|| {
                QiCutRenderError::InvalidEffect {
                    clip_id: clip.id.clone(),
                    message: "face-retouch lip color is invalid".to_owned(),
                }
            })?,
            blush_color: qicut_vision::qicut_face_retouch_color_rgb(blush_color).ok_or_else(
                || QiCutRenderError::InvalidEffect {
                    clip_id: clip.id.clone(),
                    message: "face-retouch blush color is invalid".to_owned(),
                },
            )?,
            shadow_color: qicut_vision::qicut_face_retouch_color_rgb(shadow_color).ok_or_else(
                || QiCutRenderError::InvalidEffect {
                    clip_id: clip.id.clone(),
                    message: "face-retouch shadow color is invalid".to_owned(),
                },
            )?,
            texture_retention: *texture_retention as f32,
        },
        frame_settings,
    )
    .await
    .map_err(|error| {
        QiCutRenderError::Media(format!(
            "face-retouch proxy generation failed for clip {}: {error}",
            clip.id
        ))
    })?;

    if qicut_face_retouch_proxy_source_signature(source_path)?
        != (source_size_bytes, source_modified_unix_ns)
    {
        let _ = fs::remove_file(&cache_path);
        return Err(QiCutRenderError::Media(format!(
            "the source for clip {} changed while its face-retouch proxy was being generated",
            clip.id
        )));
    }
    let Some(cache_media) =
        qicut_valid_face_retouch_proxy(probe, &cache_path, source_video, source_duration_us).await
    else {
        let _ = fs::remove_file(&cache_path);
        return Err(QiCutRenderError::Media(format!(
            "the face-retouch proxy for clip {} failed validation",
            clip.id
        )));
    };
    if let Some(cache_directory) = cache_path.parent() {
        qicut_proxy::qicut_prune_proxy_cache(cache_directory, &cache_file_name);
    }
    Ok((cache_path, cache_media))
}

fn qicut_face_retouch_frame_settings(
    clip: &QiCutClip,
    effect: &QiCutEffect,
    source_video: &QiCutVideoStream,
) -> Result<Vec<qicut_vision::QiCutVisionFaceRetouchSettings>, QiCutRenderError> {
    if !clip.animations.iter().any(|track| {
        matches!(
            track.property,
            qicut_project::QiCutAnimatedProperty::FaceRetouch { .. }
                | qicut_project::QiCutAnimatedProperty::FaceRetouchColor { .. }
        )
    }) {
        return Ok(Vec::new());
    }
    let rate = source_video
        .frame_rate
        .as_ref()
        .filter(|rate| {
            rate.numerator > 0
                && rate.denominator > 0
                && f64::from(rate.numerator) / f64::from(rate.denominator) <= 60.0
        })
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "animated FaceRetouch requires a finite source rate up to 60 fps".to_owned(),
        })?;
    let duration_us = clip
        .source_out_us
        .checked_sub(clip.source_in_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "FaceRetouch requires a positive source range".to_owned(),
        })?;
    let rate_denominator = 1_000_000_u128 * u128::from(rate.denominator);
    let frame_count =
        (u128::from(duration_us) * u128::from(rate.numerator)).div_ceil(rate_denominator);
    if frame_count == 0 || frame_count > u128::from(QICUT_FACE_RETOUCH_PROXY_MAX_FRAMES) {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: format!(
                "animated FaceRetouch is limited to {QICUT_FACE_RETOUCH_PROXY_MAX_FRAMES} source frames"
            ),
        });
    }
    let frame_count = usize::try_from(frame_count).map_err(|_| {
        QiCutRenderError::Media("FaceRetouch frame schedule exceeds addressable memory".to_owned())
    })?;
    let mut settings_by_frame = Vec::new();
    settings_by_frame
        .try_reserve_exact(frame_count)
        .map_err(|_| {
            QiCutRenderError::Media("FaceRetouch frame schedule could not be allocated".to_owned())
        })?;
    for frame_index in 0..frame_count {
        let source_offset_us = (frame_index as u128)
            .checked_mul(1_000_000)
            .and_then(|value| value.checked_mul(u128::from(rate.denominator)))
            .and_then(|value| value.checked_div(u128::from(rate.numerator)))
            .and_then(|value| u64::try_from(value).ok())
            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: "FaceRetouch source-frame time overflowed".to_owned(),
            })?;
        let timeline_offset_us = u128::from(source_offset_us)
            .checked_mul(u128::from(clip.playback_rate.denominator))
            .and_then(|value| value.checked_div(u128::from(clip.playback_rate.numerator)))
            .and_then(|value| u64::try_from(value).ok())
            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: "FaceRetouch timeline-frame time overflowed".to_owned(),
            })?;
        let animation_time_us = clip
            .animation_offset_us
            .checked_add(timeline_offset_us)
            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: "FaceRetouch animation time overflowed".to_owned(),
            })?;
        let settings =
            super::qicut_face_retouch_settings_at(effect, &clip.animations, animation_time_us)
                .ok_or_else(|| QiCutRenderError::InvalidEffect {
                    clip_id: clip.id.clone(),
                    message: "the face-retouch effect parameters are invalid".to_owned(),
                })?;
        settings_by_frame.push(settings);
    }
    Ok(settings_by_frame)
}

async fn qicut_valid_face_retouch_proxy(
    probe: &QiCutMediaProbe,
    cache_path: &Path,
    source_video: &QiCutVideoStream,
    expected_duration_us: u64,
) -> Option<QiCutMediaInfo> {
    let metadata = fs::symlink_metadata(cache_path).ok()?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() == 0
        || metadata.len() > QICUT_FACE_RETOUCH_PROXY_MAX_BYTES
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

fn qicut_face_retouch_proxy_source_signature(path: &Path) -> Result<(u64, u128), QiCutRenderError> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(QiCutRenderError::Media(
            "face-retouch source must be a regular non-symlink file".to_owned(),
        ));
    }
    let modified_unix_ns = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(|error| QiCutRenderError::Media(error.to_string()))?
        .as_nanos();
    Ok((metadata.len(), modified_unix_ns))
}
