//! Bounded, non-destructive single-frame previews for the native video cutout models.

#[path = "QiCutVisionVideoPreviewCache.rs"]
mod qicut_video_preview_cache;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use qicut_media::QiCutMediaProbe;
use tokio::{process::Command, time::timeout};

pub(super) const QICUT_VISION_FRAME_PREVIEW_MAX_EDGE: u32 = 1280;
const QICUT_VISION_FRAME_PREVIEW_TIMEOUT: Duration = Duration::from_secs(120);
const QICUT_VISION_FRAME_PREVIEW_MODEL_TIMEOUT: Duration = Duration::from_secs(60);

/// One ephemeral transparent RGBA frame produced with QiCut's normal local cutout models.
#[derive(Clone, Debug)]
pub struct QiCutVisionVideoFramePreview {
    pub width: u32,
    pub height: u32,
    pub time_us: u64,
    pub foreground_coverage: f64,
    pub temporal_stability_applied: bool,
    pub temporal_reference_time_us: Option<u64>,
    /// Whether this result was returned from the process-local preview LRU.
    pub cache_hit: bool,
    pub rgba: Vec<u8>,
}

/// Segment one frame of a registered video without creating an asset or modifying the project.
/// When requested, its nearest adjacent source frame supplies a scene-cut-gated alpha stability reference.
pub async fn qicut_preview_video_cutout_frame(
    source_path: impl AsRef<Path>,
    time_us: u64,
    model: super::QiCutVisionVideoModel,
    mask_options: super::QiCutVisionMaskOptions,
    max_edge: u32,
) -> Result<QiCutVisionVideoFramePreview, super::QiCutVisionError> {
    let source_path = source_path.as_ref().to_path_buf();
    let source_metadata = fs::symlink_metadata(&source_path)?;
    if source_metadata.file_type().is_symlink() || !source_metadata.is_file() {
        return Err(super::QiCutVisionError::InvalidInput(
            "the video source must be a regular, non-symlink file".to_owned(),
        ));
    }
    if !(128..=QICUT_VISION_FRAME_PREVIEW_MAX_EDGE).contains(&max_edge) {
        return Err(super::QiCutVisionError::InvalidInput(format!(
            "preview max_edge must be within 128..={QICUT_VISION_FRAME_PREVIEW_MAX_EDGE}"
        )));
    }
    if !mask_options.edge.is_finite() || !(0.0..=1.0).contains(&mask_options.edge) {
        return Err(super::QiCutVisionError::InvalidInput(
            "mask edge smoothing must be finite and within 0..=1".to_owned(),
        ));
    }
    if !mask_options.shrink.is_finite() || !(-1.0..=1.0).contains(&mask_options.shrink) {
        return Err(super::QiCutVisionError::InvalidInput(
            "mask shrink must be finite and within -1..=1".to_owned(),
        ));
    }
    if !mask_options.temporal_stability.is_finite()
        || !(0.0..=1.0).contains(&mask_options.temporal_stability)
    {
        return Err(super::QiCutVisionError::InvalidInput(
            "temporal mask stability must be finite and within 0..=1".to_owned(),
        ));
    }
    if !mask_options.chroma_key.tolerance.is_finite()
        || !(0.0..=1.0).contains(&mask_options.chroma_key.tolerance)
        || !mask_options.chroma_key.softness.is_finite()
        || !(0.0..=1.0).contains(&mask_options.chroma_key.softness)
        || !mask_options.chroma_key.despill.is_finite()
        || !(0.0..=1.0).contains(&mask_options.chroma_key.despill)
    {
        return Err(super::QiCutVisionError::InvalidInput(
            "chroma tolerance, softness, and despill must be finite and within 0..=1".to_owned(),
        ));
    }

    let media = QiCutMediaProbe::from_environment()
        .probe_file(&source_path)
        .await?;
    let video = media.video_streams.first().ok_or_else(|| {
        super::QiCutVisionError::InvalidInput("the source has no video stream".to_owned())
    })?;
    let (source_width, source_height) = super::qicut_validate_image_dimensions(video)?;
    let duration_us = video
        .duration_us
        .or(media.duration_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| {
            super::QiCutVisionError::InvalidInput(
                "the source video has no finite duration".to_owned(),
            )
        })?;
    if time_us >= duration_us {
        return Err(super::QiCutVisionError::InvalidInput(
            "time_us must be inside the source video duration".to_owned(),
        ));
    }
    let aligned_time_us = qicut_video_preview_frame_time(
        time_us,
        duration_us,
        video
            .frame_rate
            .as_ref()
            .map(|rate| (rate.numerator, rate.denominator)),
    )?;
    let preview_scale = (f64::from(max_edge) / f64::from(source_width.max(source_height))).min(1.0);
    let width = (f64::from(source_width) * preview_scale)
        .round()
        .clamp(1.0, f64::from(max_edge)) as u32;
    let height = (f64::from(source_height) * preview_scale)
        .round()
        .clamp(1.0, f64::from(max_edge)) as u32;
    let (analysis_width, analysis_height) = match model {
        super::QiCutVisionVideoModel::PersonFast | super::QiCutVisionVideoModel::ChromaKey => {
            (width, height)
        }
        super::QiCutVisionVideoModel::Portrait => {
            super::qicut_modnet_analysis_dimensions(width, height)
        }
        super::QiCutVisionVideoModel::Subject => (512, 512),
        super::QiCutVisionVideoModel::VitMatte => {
            super::qicut_vitmatte_analysis_dimensions(width, height)
        }
    };

    let cache_key = qicut_video_preview_cache::qicut_video_preview_cache_key(
        qicut_video_preview_cache::QiCutVisionVideoPreviewCacheRequest {
            source_path: &source_path,
            source_metadata: &source_metadata,
            time_us: aligned_time_us,
            model,
            options: mask_options,
            max_edge,
            output_width: width,
            output_height: height,
        },
    )?;
    if let Some(preview) = qicut_video_preview_cache::qicut_video_preview_cache_get(&cache_key) {
        return Ok(preview);
    }
    let _permit = timeout(
        super::QICUT_VISION_QUEUE_TIMEOUT,
        super::QICUT_VISION_JOB_GATE.acquire(),
    )
    .await
    .map_err(|_| super::QiCutVisionError::Timeout)?
    .map_err(|error| super::QiCutVisionError::Worker(error.to_string()))?;
    if let Some(preview) = qicut_video_preview_cache::qicut_video_preview_cache_get(&cache_key) {
        return Ok(preview);
    }

    let (model_path, coarse_model_path) = qicut_video_preview_models(model).await?;
    let ffmpeg = std::env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let rgb =
        qicut_decode_preview_frame(&ffmpeg, &source_path, aligned_time_us, width, height).await?;
    let person_segmenter = if model == super::QiCutVisionVideoModel::PersonFast {
        let model_path = model_path.clone().ok_or_else(|| {
            super::QiCutVisionError::ModelCache(
                "MediaPipe segmenter model path is unavailable".to_owned(),
            )
        })?;
        Some(Arc::new(
            timeout(
                QICUT_VISION_FRAME_PREVIEW_MODEL_TIMEOUT,
                tokio::task::spawn_blocking(move || {
                    qicut_mediapipe_vision::QiCutImageSegmenterWorker::start(model_path)
                }),
            )
            .await
            .map_err(|_| super::QiCutVisionError::Timeout)?
            .map_err(|error| super::QiCutVisionError::Worker(error.to_string()))?
            .map_err(super::QiCutVisionError::Inference)?,
        ))
    } else {
        None
    };

    let temporal_reference_time_us = if mask_options.temporal_stability > 0.0 {
        qicut_adjacent_video_preview_frame_time(
            aligned_time_us,
            duration_us,
            video
                .frame_rate
                .as_ref()
                .map(|rate| (rate.numerator, rate.denominator)),
        )?
    } else {
        None
    };
    let reference_rgb = if let Some(reference_time_us) = temporal_reference_time_us {
        Some(
            qicut_decode_preview_frame(&ffmpeg, &source_path, reference_time_us, width, height)
                .await?,
        )
    } else {
        None
    };
    let options = mask_options;
    let preview_model_path = model_path.clone();
    let preview_coarse_model_path = coarse_model_path.clone();
    let (mask, rgba, temporal_stability_applied) = timeout(
        QICUT_VISION_FRAME_PREVIEW_TIMEOUT,
        tokio::task::spawn_blocking(move || {
            let context = QiCutVideoPreviewMaskContext {
                model,
                width,
                height,
                analysis_width,
                analysis_height,
                person_segmenter: person_segmenter.as_deref(),
                model_path: preview_model_path.as_deref(),
                coarse_model_path: preview_coarse_model_path.as_deref(),
                options,
            };
            let mut mask = qicut_preview_video_mask(&rgb, &context)?;
            let temporal_stability_applied = if let Some(reference_rgb) = reference_rgb.as_deref() {
                let reference_mask = qicut_preview_video_mask(reference_rgb, &context)?;
                super::qicut_stabilize_video_mask(
                    &mut mask,
                    &rgb,
                    reference_rgb,
                    &reference_mask.bytes,
                    options.temporal_stability,
                )?
            } else {
                false
            };
            let rgba = if model == super::QiCutVisionVideoModel::ChromaKey {
                let mut source_rgba = Vec::with_capacity(rgb.len().saturating_mul(4) / 3);
                for pixel in rgb.as_chunks::<3>().0 {
                    source_rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
                }
                super::qicut_chroma_key_rgba(&source_rgba, &mask.bytes, options.chroma_key)?
            } else {
                let mut rgba = Vec::with_capacity(rgb.len().saturating_add(mask.bytes.len()));
                for (pixel, alpha) in rgb.as_chunks::<3>().0.iter().zip(&mask.bytes) {
                    rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], *alpha]);
                }
                rgba
            };
            Ok::<_, super::QiCutVisionError>((mask, rgba, temporal_stability_applied))
        }),
    )
    .await
    .map_err(|_| super::QiCutVisionError::Timeout)?
    .map_err(|error| super::QiCutVisionError::Worker(error.to_string()))??;

    if mask.bytes.is_empty() {
        return Err(super::QiCutVisionError::Inference(
            "the model produced an empty preview mask".to_owned(),
        ));
    }
    let preview = QiCutVisionVideoFramePreview {
        width,
        height,
        time_us: aligned_time_us,
        foreground_coverage: (mask.foreground_coverage * 1000.0).round() / 1000.0,
        temporal_stability_applied,
        temporal_reference_time_us,
        cache_hit: false,
        rgba,
    };
    qicut_video_preview_cache::qicut_video_preview_cache_insert(cache_key, preview.clone());
    Ok(preview)
}

fn qicut_adjacent_video_preview_frame_time(
    time_us: u64,
    duration_us: u64,
    frame_rate: Option<(u32, u32)>,
) -> Result<Option<u64>, super::QiCutVisionError> {
    let Some((numerator, denominator)) = frame_rate else {
        return Ok(None);
    };
    if numerator == 0 || denominator == 0 {
        return Err(super::QiCutVisionError::InvalidInput(
            "the source frame rate is invalid".to_owned(),
        ));
    }
    let frame_denominator = u128::from(denominator) * 1_000_000;
    let frame_count = (u128::from(duration_us) * u128::from(numerator))
        .div_ceil(frame_denominator)
        .max(1);
    let frame_index = ((u128::from(time_us) * u128::from(numerator) + frame_denominator / 2)
        / frame_denominator)
        .min(frame_count - 1);
    let adjacent_index = if frame_index > 0 {
        frame_index - 1
    } else if frame_index + 1 < frame_count {
        frame_index + 1
    } else {
        return Ok(None);
    };
    let adjacent_time = adjacent_index * frame_denominator / u128::from(numerator);
    let adjacent_time = adjacent_time.min(u128::from(duration_us - 1));
    let adjacent_time = u64::try_from(adjacent_time).map_err(|error| {
        super::QiCutVisionError::InvalidInput(format!(
            "the adjacent preview timestamp is invalid: {error}"
        ))
    })?;
    Ok((adjacent_time != time_us).then_some(adjacent_time))
}
#[derive(Clone, Copy)]
struct QiCutVideoPreviewMaskContext<'a> {
    model: super::QiCutVisionVideoModel,
    width: u32,
    height: u32,
    analysis_width: u32,
    analysis_height: u32,
    person_segmenter: Option<&'a qicut_mediapipe_vision::QiCutImageSegmenterWorker>,
    model_path: Option<&'a Path>,
    coarse_model_path: Option<&'a Path>,
    options: super::QiCutVisionMaskOptions,
}

fn qicut_preview_video_mask(
    rgb: &[u8],
    context: &QiCutVideoPreviewMaskContext<'_>,
) -> Result<super::QiCutVisionMask, super::QiCutVisionError> {
    let QiCutVideoPreviewMaskContext {
        model,
        width,
        height,
        analysis_width,
        analysis_height,
        person_segmenter,
        model_path,
        coarse_model_path,
        options,
    } = *context;
    let analysis_rgb = if (analysis_width, analysis_height) == (width, height) {
        rgb.to_vec()
    } else {
        super::qicut_resize_rgb_bilinear(rgb, width, height, analysis_width, analysis_height)?
    };
    let mut mask = match model {
        super::QiCutVisionVideoModel::PersonFast => super::qicut_run_person_segmenter(
            person_segmenter.ok_or_else(|| {
                super::QiCutVisionError::Inference(
                    "MediaPipe segmenter worker is unavailable".to_owned(),
                )
            })?,
            &analysis_rgb,
            analysis_width,
            analysis_height,
        )?,
        super::QiCutVisionVideoModel::Portrait => super::qicut_run_modnet(
            model_path.ok_or_else(|| {
                super::QiCutVisionError::ModelCache("MODNet model path is unavailable".to_owned())
            })?,
            &analysis_rgb,
            analysis_width,
            analysis_height,
        )?,
        super::QiCutVisionVideoModel::Subject => super::qicut_run_birefnet(
            model_path.ok_or_else(|| {
                super::QiCutVisionError::ModelCache("BiRefNet model path is unavailable".to_owned())
            })?,
            &analysis_rgb,
        )?,
        super::QiCutVisionVideoModel::ChromaKey => super::qicut_run_chroma_key(
            &analysis_rgb,
            analysis_width,
            analysis_height,
            options.chroma_key,
        )?,
        super::QiCutVisionVideoModel::VitMatte => super::qicut_run_vitmatte(
            model_path.ok_or_else(|| {
                super::QiCutVisionError::ModelCache("ViTMatte model path is unavailable".to_owned())
            })?,
            coarse_model_path.ok_or_else(|| {
                super::QiCutVisionError::ModelCache("MODNet model path is unavailable".to_owned())
            })?,
            &analysis_rgb,
            analysis_width,
            analysis_height,
        )?,
    };
    super::qicut_refine_vision_mask(
        &mut mask,
        &analysis_rgb,
        analysis_width,
        analysis_height,
        options,
    )?;
    if (analysis_width, analysis_height) != (width, height) {
        mask.bytes = super::qicut_resize_gray_bilinear(
            &mask.bytes,
            analysis_width,
            analysis_height,
            width,
            height,
        )?;
    }
    if mask.bytes.is_empty() {
        return Err(super::QiCutVisionError::Inference(
            "the model produced an empty preview mask".to_owned(),
        ));
    }
    mask.foreground_coverage = mask
        .bytes
        .iter()
        .map(|value| f64::from(*value) / 255.0)
        .sum::<f64>()
        / mask.bytes.len() as f64;
    Ok(mask)
}
async fn qicut_video_preview_models(
    model: super::QiCutVisionVideoModel,
) -> Result<(Option<PathBuf>, Option<PathBuf>), super::QiCutVisionError> {
    type QiCutModelPathLoader = fn() -> Result<PathBuf, super::QiCutVisionError>;
    let (model_timeout, load_primary, load_coarse) = match model {
        super::QiCutVisionVideoModel::PersonFast => (
            QICUT_VISION_FRAME_PREVIEW_MODEL_TIMEOUT,
            Some(super::qicut_person_segmenter_model_path as QiCutModelPathLoader),
            None,
        ),
        super::QiCutVisionVideoModel::Portrait => (
            QICUT_VISION_FRAME_PREVIEW_MODEL_TIMEOUT,
            Some(super::qicut_modnet_model_path as QiCutModelPathLoader),
            None,
        ),
        super::QiCutVisionVideoModel::Subject => (
            super::QICUT_MODEL_DOWNLOAD_TIMEOUT,
            Some(super::qicut_ensure_birefnet_model as QiCutModelPathLoader),
            None,
        ),
        super::QiCutVisionVideoModel::ChromaKey => return Ok((None, None)),
        super::QiCutVisionVideoModel::VitMatte => (
            super::QICUT_MODEL_DOWNLOAD_TIMEOUT,
            Some(super::qicut_ensure_vitmatte_model as QiCutModelPathLoader),
            Some(super::qicut_modnet_model_path as QiCutModelPathLoader),
        ),
    };
    let primary = if let Some(load) = load_primary {
        Some(
            timeout(model_timeout, tokio::task::spawn_blocking(load))
                .await
                .map_err(|_| super::QiCutVisionError::Timeout)?
                .map_err(|error| super::QiCutVisionError::Worker(error.to_string()))??,
        )
    } else {
        None
    };
    let coarse = if let Some(load) = load_coarse {
        Some(
            timeout(
                QICUT_VISION_FRAME_PREVIEW_MODEL_TIMEOUT,
                tokio::task::spawn_blocking(load),
            )
            .await
            .map_err(|_| super::QiCutVisionError::Timeout)?
            .map_err(|error| super::QiCutVisionError::Worker(error.to_string()))??,
        )
    } else {
        None
    };
    Ok((primary, coarse))
}

pub(super) fn qicut_video_preview_frame_time(
    time_us: u64,
    duration_us: u64,
    frame_rate: Option<(u32, u32)>,
) -> Result<u64, super::QiCutVisionError> {
    let Some((numerator, denominator)) = frame_rate else {
        return Ok(time_us);
    };
    if numerator == 0 || denominator == 0 {
        return Err(super::QiCutVisionError::InvalidInput(
            "the source frame rate is invalid".to_owned(),
        ));
    }
    let frame_denominator = u128::from(denominator) * 1_000_000;
    let frame_count = (u128::from(duration_us) * u128::from(numerator))
        .div_ceil(frame_denominator)
        .max(1);
    let nearest_frame =
        (u128::from(time_us) * u128::from(numerator) + frame_denominator / 2) / frame_denominator;
    let frame_index = nearest_frame.min(frame_count - 1);
    let aligned_time = frame_index * frame_denominator / u128::from(numerator);
    u64::try_from(aligned_time.min(u128::from(duration_us - 1))).map_err(|error| {
        super::QiCutVisionError::InvalidInput(format!(
            "the aligned preview timestamp is invalid: {error}"
        ))
    })
}

pub(super) async fn qicut_decode_preview_frame(
    ffmpeg: &Path,
    source_path: &Path,
    time_us: u64,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, super::QiCutVisionError> {
    let timestamp = format!("{}.{:06}", time_us / 1_000_000, time_us % 1_000_000);
    let output = timeout(
        super::QICUT_FFMPEG_DECODE_TIMEOUT,
        Command::new(ffmpeg)
            .kill_on_drop(true)
            .args(["-v", "error", "-nostdin", "-ss", &timestamp, "-i"])
            .arg(source_path)
            .args(["-map", "0:v:0", "-frames:v", "1", "-vf"])
            .arg(format!("scale={width}:{height}:flags=bicubic"))
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| super::QiCutVisionError::Timeout)??;
    if !output.status.success() {
        return Err(super::QiCutVisionError::Process(
            super::qicut_process_error(&output.stderr),
        ));
    }
    let expected_bytes = usize::try_from(u64::from(width) * u64::from(height) * 3)
        .map_err(|error| super::QiCutVisionError::InvalidInput(error.to_string()))?;
    if output.stdout.len() != expected_bytes {
        return Err(super::QiCutVisionError::Process(format!(
            "FFmpeg decoded {} bytes for a {width}×{height} preview; expected {expected_bytes}",
            output.stdout.len()
        )));
    }
    Ok(output.stdout)
}
