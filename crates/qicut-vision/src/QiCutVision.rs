//! Native QiCut vision inference backed by ONNX Runtime.

#[path = "QiCutVisionVideoPreview.rs"]
mod qicut_video_preview;
#[path = "QiCutVisionFaceProtection.rs"]
mod qicut_vision_face_protection;
#[path = "QiCutVisionFaceRetouch.rs"]
mod qicut_vision_face_retouch;
#[path = "QiCutVisionFaceRetouchVideo.rs"]
mod qicut_vision_face_retouch_video;

pub use qicut_video_preview::{QiCutVisionVideoFramePreview, qicut_preview_video_cutout_frame};
pub use qicut_vision_face_retouch::{
    QiCutVisionFaceRetouchResult, QiCutVisionFaceRetouchSettings, qicut_face_retouch_color_rgb,
    qicut_retouch_rgb_frame, qicut_retouch_rgba_frame,
};
pub use qicut_vision_face_retouch_video::{
    QiCutVisionFaceRetouchFramePreview, QiCutVisionFaceRetouchVideoResult,
    qicut_preview_face_retouch_frame, qicut_retouch_video_segment,
    qicut_retouch_video_segment_animated,
};

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use ort::{session::Session, value::Tensor};
use qicut_media::{QiCutMediaProbe, QiCutVideoStream};
use qicut_services::{
    QiCutServiceError, qicut_fetch_openfilm_face_parser_model, qicut_fetch_openfilm_library_file,
    qicut_fetch_openfilm_vitmatte_model,
};
use sha2::{Digest, Sha256};
use tempfile::{Builder, NamedTempFile, TempPath};
use thiserror::Error;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::Semaphore,
    time::timeout,
};

const QICUT_BIREFNET_MODEL_LIBRARY_PATH: &str = "models/birefnet-lite/model.onnx";
const QICUT_BIREFNET_MODEL_FILE_NAME: &str = "QiCut-BiRefNetLite.onnx";
const QICUT_BIREFNET_MODEL_BYTES: usize = 98_451_949;
const QICUT_BIREFNET_MODEL_SHA256: &str =
    "cdcc278ab17011c8507c83f368935527a7cde826dec4dff7f3dc6e18474f4a81";
const QICUT_VITMATTE_MODEL_FILE_NAME: &str = "QiCut-ViTMatte.onnx";
const QICUT_VITMATTE_MODEL_BYTES: usize = 103_885_865;
const QICUT_VITMATTE_MODEL_SHA256: &str =
    "bf28d2e0be2c073286e88d60ad649d7123da2749a2d99133fd1098d5887e0225";
const QICUT_MODNET_MODEL_FILE_NAME: &str = "QiCut-MODNet.onnx";
const QICUT_MODNET_MODEL_BYTES: u64 = 12_984_781;
const QICUT_MODNET_MODEL_SHA256: &str =
    "25f165da9bfd30830a575f1f0490f1acd995975cb349bc02f3d79332e1fe5cf6";
const QICUT_PERSON_SEGMENTER_MODEL_FILE_NAME: &str = "QiCut-Person-Segmenter.tflite";
const QICUT_PERSON_SEGMENTER_MODEL_BYTES: u64 = 250_177;
const QICUT_PERSON_SEGMENTER_MODEL_SHA256: &str =
    "490e9ea734313e0de10fa0cd9e3c6133e36ea4db2b7a49bde9ef019f72796b8e";
const QICUT_FACE_LANDMARKER_MODEL_SHA256: &str =
    "64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff";
const QICUT_FACE_PARSER_MODEL_FILE_NAME: &str = "QiCut-FaceParser.onnx";
const QICUT_FACE_PARSER_MODEL_BYTES: u64 = 53_205_364;
const QICUT_FACE_PARSER_MODEL_SHA256: &str =
    "0d9bd318e46987c3bdbfacae9e2c0f461cae1c6ac6ea6d43bbe541a91727e33f";
const QICUT_MODNET_INPUT_SHORT_SIDE: u32 = 512;
const QICUT_MODNET_INPUT_LONG_SIDE_MAX: u32 = 1024;
const QICUT_VITMATTE_INPUT_LONG_SIDE_MAX: u32 = 1024;
const QICUT_BIREFNET_INPUT_SIDE: u32 = 512;
const QICUT_BIREFNET_INPUT_ELEMENTS: usize =
    QICUT_BIREFNET_INPUT_SIDE as usize * QICUT_BIREFNET_INPUT_SIDE as usize;
const QICUT_IMAGE_PIXEL_LIMIT: u64 = 128_000_000;
const QICUT_VIDEO_CUTOUT_MAX_FRAMES: u64 = 600;
const QICUT_VIDEO_CUTOUT_SEGMENT_MAX_FRAMES: u64 = 108_000;
const QICUT_VIDEO_CHROMA_PIXEL_LIMIT: u64 = 16_777_216;
const QICUT_VIDEO_TEMPORAL_PIXEL_DELTA_MAX: f32 = 48.0;
const QICUT_VIDEO_TEMPORAL_SCENE_CUT_MEAN_DELTA: f64 = 24.0;
const QICUT_FFMPEG_DECODE_TIMEOUT: Duration = Duration::from_secs(60);
const QICUT_FFMPEG_ENCODE_TIMEOUT: Duration = Duration::from_secs(120);
const QICUT_VIDEO_CUTOUT_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const QICUT_MODEL_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const QICUT_MODEL_RESPONSE_LIMIT: u64 = 120 << 20;
const QICUT_VISION_QUEUE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const QICUT_CUTOUT_OUTPUT_LIMIT: u64 = 1 << 30;

static QICUT_VISION_JOB_GATE: Semaphore = Semaphore::const_new(1);

#[derive(Debug, Error)]
pub enum QiCutVisionError {
    #[error("local image cutout input is invalid: {0}")]
    InvalidInput(String),
    #[error("local image cutout could not access its files: {0}")]
    Io(#[from] std::io::Error),
    #[error("local image cutout media probe failed: {0}")]
    Probe(#[from] qicut_media::QiCutMediaError),
    #[error("local vision model download failed: {0}")]
    ModelDownload(#[from] QiCutServiceError),
    #[error("local vision inference failed: {0}")]
    Inference(String),
    #[error("local image cutout subprocess failed: {0}")]
    Process(String),
    #[error("local image cutout operation exceeded its time limit")]
    Timeout,
    #[error("local vision model cache is invalid: {0}")]
    ModelCache(String),
    #[error("local vision worker could not be joined: {0}")]
    Worker(String),
}

#[derive(Clone, Debug)]
pub struct QiCutVisionCutoutResult {
    pub width: u32,
    pub height: u32,
    pub foreground_coverage: f64,
    pub output_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct QiCutVisionVideoCutoutResult {
    pub model: QiCutVisionVideoModel,
    pub width: u32,
    pub height: u32,
    pub frame_rate: String,
    pub frame_count: u64,
    pub duration_us: u64,
    pub foreground_coverage: f64,
    pub edge: f32,
    pub shrink: f32,
    pub temporal_stability: f32,
    pub chroma_key: QiCutVisionChromaKeySettings,
    pub output_path: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QiCutVisionVideoModel {
    PersonFast,
    Portrait,
    Subject,
    ChromaKey,
    VitMatte,
}

impl QiCutVisionVideoModel {
    pub fn id(self) -> &'static str {
        match self {
            Self::PersonFast => "mediapipe_selfie_segmenter_fast",
            Self::Portrait => "modnet_portrait",
            Self::Subject => "birefnet_subject",
            Self::ChromaKey => "chroma_key",
            Self::VitMatte => "vitmatte_refinement",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::PersonFast => "MediaPipe Selfie Segmenter Landscape (Fast)",
            Self::Portrait => "MODNet Portrait",
            Self::Subject => "BiRefNet Lite 512",
            Self::ChromaKey => "QiCut Chroma Key",
            Self::VitMatte => "MODNet + ViTMatte",
        }
    }

    pub fn sha256(self) -> Option<&'static str> {
        match self {
            Self::PersonFast => Some(QICUT_PERSON_SEGMENTER_MODEL_SHA256),
            Self::Portrait => Some(QICUT_MODNET_MODEL_SHA256),
            Self::Subject => Some(QICUT_BIREFNET_MODEL_SHA256),
            Self::ChromaKey => None,
            Self::VitMatte => Some(QICUT_VITMATTE_MODEL_SHA256),
        }
    }

    pub fn auxiliary_sha256(self) -> Option<&'static str> {
        match self {
            Self::VitMatte => Some(QICUT_MODNET_MODEL_SHA256),
            Self::PersonFast | Self::Portrait | Self::Subject | Self::ChromaKey => None,
        }
    }

    pub fn face_model_sha256(self) -> Option<&'static str> {
        match self {
            Self::VitMatte => Some(QICUT_FACE_LANDMARKER_MODEL_SHA256),
            Self::PersonFast | Self::Portrait | Self::Subject | Self::ChromaKey => None,
        }
    }

    pub fn face_runtime_version(self) -> Option<&'static str> {
        (self == Self::VitMatte).then_some(mediapipe::MEDIAPIPE_VERSION)
    }

    pub fn runtime_version(self) -> Option<&'static str> {
        matches!(self, Self::PersonFast | Self::VitMatte).then_some(mediapipe::MEDIAPIPE_VERSION)
    }

    pub fn license(self) -> Option<&'static str> {
        match self {
            Self::PersonFast => {
                Some("Apache-2.0 (Google MediaPipe Selfie Segmenter; MediaPipe Tasks C API)")
            }
            Self::Portrait => Some("Apache-2.0"),
            Self::Subject => Some("MIT"),
            Self::ChromaKey => None,
            Self::VitMatte => Some(
                "Apache-2.0 (Xenova ONNX export metadata); MIT (Hust Vision Lab source model); Apache-2.0 (MediaPipe Face Landmarker)",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct QiCutVisionChromaKeySettings {
    pub key_color_rgb: [u8; 3],
    pub tolerance: f32,
    pub softness: f32,
    pub despill: f32,
}

impl Default for QiCutVisionChromaKeySettings {
    fn default() -> Self {
        Self {
            key_color_rgb: [0, 255, 0],
            tolerance: 0.25,
            softness: 0.15,
            despill: 0.35,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct QiCutVisionMaskOptions {
    /// OpenFilm-style image-guided boundary smoothing in 0..=1.
    pub edge: f32,
    /// Positive values contract alpha; negative values expand it, in -1..=1.
    pub shrink: f32,
    /// Previous-frame alpha blend, gated by RGB similarity, in 0..=1.
    pub temporal_stability: f32,
    /// OpenFilm-style chroma key and despill settings (used by `ChromaKey`).
    pub chroma_key: QiCutVisionChromaKeySettings,
}

impl Default for QiCutVisionMaskOptions {
    fn default() -> Self {
        Self {
            edge: 0.25,
            shrink: 0.0,
            temporal_stability: 0.35,
            chroma_key: QiCutVisionChromaKeySettings::default(),
        }
    }
}

type QiCutVisionSessionResult = Result<Mutex<Session>, String>;

static QICUT_BIREFNET_SESSION: OnceLock<QiCutVisionSessionResult> = OnceLock::new();
static QICUT_MODNET_SESSION: OnceLock<QiCutVisionSessionResult> = OnceLock::new();
static QICUT_VITMATTE_SESSION: OnceLock<QiCutVisionSessionResult> = OnceLock::new();
static QICUT_FACE_PARSER_SESSION: OnceLock<QiCutVisionSessionResult> = OnceLock::new();
static QICUT_FACE_PARSER_MODEL_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static QICUT_ONNX_RUNTIME_INITIALIZED: OnceLock<Result<(), String>> = OnceLock::new();

/// Remove the background from one still image using OpenFilm's pinned BiRefNet Lite model.
/// The caller owns project-path validation and should invoke this from a blocking worker.
pub async fn qicut_cutout_image(
    source_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
) -> Result<QiCutVisionCutoutResult, QiCutVisionError> {
    let _permit = timeout(QICUT_VISION_QUEUE_TIMEOUT, QICUT_VISION_JOB_GATE.acquire())
        .await
        .map_err(|_| QiCutVisionError::Timeout)?
        .map_err(|error| QiCutVisionError::Worker(error.to_string()))?;
    let source_path = source_path.as_ref().to_path_buf();
    let output_path = output_path.as_ref().to_path_buf();
    qicut_validate_cutout_paths(&source_path, &output_path)?;

    let probe = QiCutMediaProbe::from_environment();
    let media = probe.probe_file(&source_path).await?;
    let video = media.video_streams.first().ok_or_else(|| {
        QiCutVisionError::InvalidInput("the source has no image stream".to_owned())
    })?;
    let (width, height) = qicut_validate_image_dimensions(video)?;

    let model_path = timeout(
        QICUT_MODEL_DOWNLOAD_TIMEOUT,
        tokio::task::spawn_blocking(qicut_ensure_birefnet_model),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)?
    .map_err(|error| QiCutVisionError::Worker(error.to_string()))??;

    let ffmpeg = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let rgb = qicut_decode_model_input(&ffmpeg, &source_path).await?;
    let model_path_for_worker = model_path.clone();
    let mask =
        tokio::task::spawn_blocking(move || qicut_run_birefnet(&model_path_for_worker, &rgb))
            .await
            .map_err(|error| QiCutVisionError::Worker(error.to_string()))??;

    let parent = qicut_output_parent(&output_path);
    let mask_path = qicut_temp_path(parent, ".gray")?;
    fs::write(&mask_path, &mask.bytes)?;
    let output_temp_path = qicut_temp_path(parent, ".png")?;
    qicut_encode_cutout(
        &ffmpeg,
        &source_path,
        &mask_path,
        &output_temp_path,
        width,
        height,
    )
    .await?;
    let output_metadata = fs::metadata(&output_temp_path)?;
    if output_metadata.len() == 0 || output_metadata.len() > QICUT_CUTOUT_OUTPUT_LIMIT {
        return Err(QiCutVisionError::Process(
            "FFmpeg output PNG is empty or exceeds the 1 GiB safety limit".to_owned(),
        ));
    }
    fs::rename(&output_temp_path, &output_path)?;

    Ok(QiCutVisionCutoutResult {
        width,
        height,
        foreground_coverage: (mask.foreground_coverage * 1000.0).round() / 1000.0,
        output_path,
    })
}

/// Remove a video background by segmenting each normalized frame and smoothing stable pixels.
/// The result is a lossless alpha MOV; the original audio stream is retained as AAC.
/// This bounded offline transform uses RGB-gated mask blending, not motion-vector tracking.
pub async fn qicut_cutout_video(
    source_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    model: QiCutVisionVideoModel,
    mask_options: QiCutVisionMaskOptions,
) -> Result<QiCutVisionVideoCutoutResult, QiCutVisionError> {
    qicut_cutout_video_inner(
        source_path.as_ref(),
        output_path.as_ref(),
        None,
        model,
        mask_options,
    )
    .await
}

/// Remove the background only from a source-time range and return a matching alpha MOV.
pub async fn qicut_cutout_video_segment(
    source_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    source_in_us: u64,
    source_out_us: u64,
    model: QiCutVisionVideoModel,
    mask_options: QiCutVisionMaskOptions,
) -> Result<QiCutVisionVideoCutoutResult, QiCutVisionError> {
    if source_out_us <= source_in_us {
        return Err(QiCutVisionError::InvalidInput(
            "video cutout source_out_us must be greater than source_in_us".to_owned(),
        ));
    }
    qicut_cutout_video_inner(
        source_path.as_ref(),
        output_path.as_ref(),
        Some((source_in_us, source_out_us)),
        model,
        mask_options,
    )
    .await
}

async fn qicut_cutout_video_inner(
    source_path: &Path,
    output_path: &Path,
    source_range_us: Option<(u64, u64)>,
    model: QiCutVisionVideoModel,
    mask_options: QiCutVisionMaskOptions,
) -> Result<QiCutVisionVideoCutoutResult, QiCutVisionError> {
    let _permit = timeout(QICUT_VISION_QUEUE_TIMEOUT, QICUT_VISION_JOB_GATE.acquire())
        .await
        .map_err(|_| QiCutVisionError::Timeout)?
        .map_err(|error| QiCutVisionError::Worker(error.to_string()))?;
    let source_path = source_path.to_path_buf();
    let output_path = output_path.to_path_buf();
    qicut_validate_video_cutout_paths(&source_path, &output_path)?;
    if !mask_options.edge.is_finite() || !(0.0..=1.0).contains(&mask_options.edge) {
        return Err(QiCutVisionError::InvalidInput(
            "mask edge smoothing must be finite and within 0..=1".to_owned(),
        ));
    }
    if !mask_options.shrink.is_finite() || !(-1.0..=1.0).contains(&mask_options.shrink) {
        return Err(QiCutVisionError::InvalidInput(
            "mask shrink must be finite and within -1..=1".to_owned(),
        ));
    }
    if !mask_options.temporal_stability.is_finite()
        || !(0.0..=1.0).contains(&mask_options.temporal_stability)
    {
        return Err(QiCutVisionError::InvalidInput(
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
        return Err(QiCutVisionError::InvalidInput(
            "chroma tolerance, softness, and despill must be finite and within 0..=1".to_owned(),
        ));
    }

    let probe = QiCutMediaProbe::from_environment();
    let media = probe.probe_file(&source_path).await?;
    let video = media.video_streams.first().ok_or_else(|| {
        QiCutVisionError::InvalidInput("the source has no video stream".to_owned())
    })?;
    let (width, height) = qicut_validate_image_dimensions(video)?;
    let (analysis_width, analysis_height) = match model {
        QiCutVisionVideoModel::PersonFast => (width, height),
        QiCutVisionVideoModel::Portrait => qicut_modnet_analysis_dimensions(width, height),
        QiCutVisionVideoModel::Subject => (QICUT_BIREFNET_INPUT_SIDE, QICUT_BIREFNET_INPUT_SIDE),
        QiCutVisionVideoModel::ChromaKey => {
            let pixels = u64::from(width) * u64::from(height);
            if pixels > QICUT_VIDEO_CHROMA_PIXEL_LIMIT {
                return Err(QiCutVisionError::InvalidInput(format!(
                    "chroma key preserves full resolution and is limited to {QICUT_VIDEO_CHROMA_PIXEL_LIMIT} pixels per frame"
                )));
            }
            (width, height)
        }
        QiCutVisionVideoModel::VitMatte => qicut_vitmatte_analysis_dimensions(width, height),
    };
    let source_duration_us = video
        .duration_us
        .or(media.duration_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput("the source video has no finite duration".to_owned())
        })?;
    let (source_in_us, duration_us) = if let Some((source_in_us, source_out_us)) = source_range_us {
        if source_in_us >= source_out_us || source_out_us > source_duration_us {
            return Err(QiCutVisionError::InvalidInput(format!(
                "video cutout source range {source_in_us}..{source_out_us} us exceeds source duration {source_duration_us} us"
            )));
        }
        (source_in_us, source_out_us - source_in_us)
    } else {
        (0, source_duration_us)
    };
    let rate = video
        .frame_rate
        .filter(|rate| {
            rate.numerator > 0
                && rate.denominator > 0
                && f64::from(rate.numerator) / f64::from(rate.denominator) <= 60.0
        })
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput(
                "the source frame rate must be positive and at most 60 fps".to_owned(),
            )
        })?;
    let rate_value = f64::from(rate.numerator) / f64::from(rate.denominator);
    let estimated_frames = ((duration_us as f64 / 1_000_000.0) * rate_value).ceil();
    let max_frames = if source_range_us.is_some() {
        QICUT_VIDEO_CUTOUT_SEGMENT_MAX_FRAMES
    } else {
        QICUT_VIDEO_CUTOUT_MAX_FRAMES
    };
    if !estimated_frames.is_finite()
        || estimated_frames < 1.0
        || estimated_frames > max_frames as f64
    {
        return Err(QiCutVisionError::InvalidInput(format!(
            "video cutout is limited to {max_frames} output frames (about {:.1} seconds at the source frame rate)",
            max_frames as f64 / rate_value
        )));
    }

    let model_path = match model {
        QiCutVisionVideoModel::ChromaKey => None,
        QiCutVisionVideoModel::PersonFast => Some(qicut_person_segmenter_model_path()?),
        QiCutVisionVideoModel::Portrait | QiCutVisionVideoModel::Subject => Some(
            timeout(
                if model == QiCutVisionVideoModel::Subject {
                    QICUT_MODEL_DOWNLOAD_TIMEOUT
                } else {
                    Duration::from_secs(30)
                },
                tokio::task::spawn_blocking(move || match model {
                    QiCutVisionVideoModel::Portrait => qicut_modnet_model_path(),
                    QiCutVisionVideoModel::Subject => qicut_ensure_birefnet_model(),
                    QiCutVisionVideoModel::ChromaKey
                    | QiCutVisionVideoModel::PersonFast
                    | QiCutVisionVideoModel::VitMatte => {
                        unreachable!("handled by another video model branch")
                    }
                }),
            )
            .await
            .map_err(|_| QiCutVisionError::Timeout)?
            .map_err(|error| QiCutVisionError::Worker(error.to_string()))??,
        ),
        QiCutVisionVideoModel::VitMatte => Some(
            timeout(
                QICUT_MODEL_DOWNLOAD_TIMEOUT,
                tokio::task::spawn_blocking(qicut_ensure_vitmatte_model),
            )
            .await
            .map_err(|_| QiCutVisionError::Timeout)?
            .map_err(|error| QiCutVisionError::Worker(error.to_string()))??,
        ),
    };
    let coarse_model_path = if model == QiCutVisionVideoModel::VitMatte {
        Some(
            timeout(
                Duration::from_secs(30),
                tokio::task::spawn_blocking(qicut_modnet_model_path),
            )
            .await
            .map_err(|_| QiCutVisionError::Timeout)?
            .map_err(|error| QiCutVisionError::Worker(error.to_string()))??,
        )
    } else {
        None
    };
    let ffmpeg = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let parent = qicut_output_parent(&output_path);
    let output_temp_path = qicut_temp_path(parent, ".mov")?;

    let result = timeout(
        QICUT_VIDEO_CUTOUT_TIMEOUT,
        qicut_process_video_cutout(QiCutVideoCutoutPlan {
            ffmpeg: &ffmpeg,
            source_path: &source_path,
            output_path: &output_temp_path,
            model_path: model_path.as_deref(),
            coarse_model_path: coarse_model_path.as_deref(),
            model,
            source_in_us,
            max_frames,
            width,
            height,
            analysis_width,
            analysis_height,
            duration_us,
            rate_numerator: rate.numerator,
            rate_denominator: rate.denominator,
            mask_options,
        }),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)??;

    let output_metadata = fs::metadata(&output_temp_path)?;
    if output_metadata.len() == 0 || output_metadata.len() > QICUT_CUTOUT_OUTPUT_LIMIT {
        return Err(QiCutVisionError::Process(
            "FFmpeg alpha MOV is empty or exceeds the 1 GiB output limit".to_owned(),
        ));
    }
    let output_media = QiCutMediaProbe::from_environment()
        .probe_file(&output_temp_path)
        .await?;
    let output_video = output_media.video_streams.first().ok_or_else(|| {
        QiCutVisionError::Process("FFmpeg alpha MOV has no video stream".to_owned())
    })?;
    if output_video.codec.as_deref() != Some("qtrle")
        || output_video.pixel_format.as_deref() != Some("argb")
        || output_video.width != Some(width)
        || output_video.height != Some(height)
    {
        return Err(QiCutVisionError::Process(
            "FFmpeg output did not preserve the expected QTRLE/ARGB alpha video format".to_owned(),
        ));
    }
    if !media.audio_streams.is_empty()
        && !output_media
            .audio_streams
            .iter()
            .any(|stream| stream.codec.as_deref() == Some("aac"))
    {
        return Err(QiCutVisionError::Process(
            "FFmpeg output did not preserve source audio as AAC".to_owned(),
        ));
    }
    fs::rename(&output_temp_path, &output_path)?;
    Ok(QiCutVisionVideoCutoutResult {
        model,
        width,
        height,
        frame_rate: format!("{}/{}", rate.numerator, rate.denominator),
        frame_count: result.frame_count,
        duration_us,
        foreground_coverage: (result.foreground_coverage * 1000.0).round() / 1000.0,
        edge: mask_options.edge,
        shrink: mask_options.shrink,
        temporal_stability: mask_options.temporal_stability,
        chroma_key: mask_options.chroma_key,
        output_path,
    })
}

struct QiCutVideoMaskSummary {
    frame_count: u64,
    foreground_coverage: f64,
}

struct QiCutVideoCutoutPlan<'a> {
    ffmpeg: &'a Path,
    source_path: &'a Path,
    output_path: &'a Path,
    model_path: Option<&'a Path>,
    coarse_model_path: Option<&'a Path>,
    model: QiCutVisionVideoModel,
    source_in_us: u64,
    max_frames: u64,
    width: u32,
    height: u32,
    analysis_width: u32,
    analysis_height: u32,
    duration_us: u64,
    rate_numerator: u32,
    rate_denominator: u32,
    mask_options: QiCutVisionMaskOptions,
}

async fn qicut_process_video_cutout(
    plan: QiCutVideoCutoutPlan<'_>,
) -> Result<QiCutVideoMaskSummary, QiCutVisionError> {
    let QiCutVideoCutoutPlan {
        ffmpeg,
        source_path,
        output_path,
        model_path,
        coarse_model_path,
        model,
        source_in_us,
        max_frames,
        width,
        height,
        analysis_width,
        analysis_height,
        duration_us,
        rate_numerator,
        rate_denominator,
        mask_options,
    } = plan;
    let rate = format!("{rate_numerator}/{rate_denominator}");
    let is_chroma_key = model == QiCutVisionVideoModel::ChromaKey;
    let source_pixel_format = if is_chroma_key { "rgba" } else { "rgb24" };
    let source_channels = if is_chroma_key { 4 } else { 3 };
    let model_path = model_path.map(Path::to_path_buf);
    let coarse_model_path = coarse_model_path.map(Path::to_path_buf);
    let person_segmenter = if model == QiCutVisionVideoModel::PersonFast {
        let model_path = model_path.clone().ok_or_else(|| {
            QiCutVisionError::ModelCache("MediaPipe segmenter model path is unavailable".to_owned())
        })?;
        Some(Arc::new(
            timeout(
                QICUT_MODEL_DOWNLOAD_TIMEOUT,
                tokio::task::spawn_blocking(move || {
                    qicut_mediapipe_vision::QiCutImageSegmenterWorker::start(model_path)
                }),
            )
            .await
            .map_err(|_| QiCutVisionError::Timeout)?
            .map_err(|error| QiCutVisionError::Worker(error.to_string()))?
            .map_err(QiCutVisionError::Inference)?,
        ))
    } else {
        None
    };
    let source_in = format!("{:.6}", source_in_us as f64 / 1_000_000.0);
    let mut decoder = Command::new(ffmpeg)
        .kill_on_drop(true)
        .args(["-v", "error", "-nostdin", "-ss"])
        .arg(&source_in)
        .arg("-i")
        .arg(source_path)
        .args(["-map", "0:v:0", "-vf"])
        .arg(format!(
            "fps={rate},scale={analysis_width}:{analysis_height}:flags=bicubic"
        ))
        .args(["-frames:v"])
        .arg(max_frames.saturating_add(1).to_string())
        .args(["-f", "rawvideo", "-pix_fmt", source_pixel_format, "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut decoder_stdout = decoder.stdout.take().ok_or_else(|| {
        QiCutVisionError::Worker("FFmpeg decoder did not expose its RGB stream".to_owned())
    })?;
    let decoder_stderr = decoder.stderr.take().ok_or_else(|| {
        QiCutVisionError::Worker("FFmpeg decoder did not expose diagnostics".to_owned())
    })?;
    let decoder_stderr_task = tokio::spawn(async move {
        let mut stderr = decoder_stderr;
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes).await;
        bytes
    });

    let (raw_pixel_format, filter) = if is_chroma_key {
        ("rgba", "[1:v]format=rgba[cutout]".to_owned())
    } else {
        (
            "gray",
            format!(
                "[0:v]fps={rate},format=rgba[c];[1:v]scale={width}:{height}:flags=bicubic,format=gray[m];[c][m]alphamerge[cutout]"
            ),
        )
    };
    let duration = format!("{:.6}", duration_us as f64 / 1_000_000.0);
    let mut encoder = Command::new(ffmpeg)
        .kill_on_drop(true)
        .args(["-v", "error", "-nostdin", "-ss"])
        .arg(&source_in)
        .arg("-i")
        .arg(source_path)
        .args([
            "-f",
            "rawvideo",
            "-pixel_format",
            raw_pixel_format,
            "-video_size",
            &format!("{analysis_width}x{analysis_height}"),
            "-framerate",
        ])
        .arg(&rate)
        .args(["-i", "pipe:0", "-filter_complex"])
        .arg(filter)
        .args([
            "-map",
            "[cutout]",
            "-map",
            "0:a?",
            "-t",
            &duration,
            "-c:v",
            "qtrle",
            "-pix_fmt",
            "argb",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
            "-y",
        ])
        .arg(output_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut mask_stdin = encoder.stdin.take().ok_or_else(|| {
        QiCutVisionError::Worker("FFmpeg encoder did not expose its mask input".to_owned())
    })?;

    let analysis_elements = usize::try_from(u64::from(analysis_width) * u64::from(analysis_height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    let frame_bytes = analysis_elements
        .checked_mul(source_channels)
        .ok_or_else(|| QiCutVisionError::InvalidInput("source frame size overflow".to_owned()))?;
    let mut frame = vec![0_u8; frame_bytes];
    let mut frame_count = 0_u64;
    let mut foreground_coverage = 0.0_f64;
    let mut previous_rgb: Option<Vec<u8>> = None;
    let mut previous_mask: Option<Vec<u8>> = None;
    loop {
        let read = decoder_stdout.read(&mut frame[..1]).await?;
        if read == 0 {
            break;
        }
        decoder_stdout
            .read_exact(&mut frame[1..])
            .await
            .map_err(|error| {
                QiCutVisionError::Process(format!("FFmpeg returned a truncated RGB frame: {error}"))
            })?;
        frame_count += 1;
        if frame_count > max_frames {
            return Err(QiCutVisionError::InvalidInput(format!(
                "decoded video exceeded the {max_frames}-frame cutout limit"
            )));
        }
        let model_path = model_path.clone();
        let coarse_model_path = coarse_model_path.clone();
        let person_segmenter = person_segmenter.clone();
        let rgb = if is_chroma_key {
            qicut_rgb24_from_rgba(&frame)?
        } else {
            frame.clone()
        };
        let (rgb, mut mask) = tokio::task::spawn_blocking(move || {
            let mut mask = match model {
                QiCutVisionVideoModel::PersonFast => qicut_run_person_segmenter(
                    person_segmenter.as_deref().ok_or_else(|| {
                        QiCutVisionError::Inference(
                            "MediaPipe segmenter worker is unavailable".to_owned(),
                        )
                    })?,
                    &rgb,
                    analysis_width,
                    analysis_height,
                )?,
                QiCutVisionVideoModel::Portrait => qicut_run_modnet(
                    model_path.as_deref().ok_or_else(|| {
                        QiCutVisionError::ModelCache("MODNet model path is unavailable".to_owned())
                    })?,
                    &rgb,
                    analysis_width,
                    analysis_height,
                )?,
                QiCutVisionVideoModel::Subject => qicut_run_birefnet(
                    model_path.as_deref().ok_or_else(|| {
                        QiCutVisionError::ModelCache(
                            "BiRefNet model path is unavailable".to_owned(),
                        )
                    })?,
                    &rgb,
                )?,
                QiCutVisionVideoModel::ChromaKey => qicut_run_chroma_key(
                    &rgb,
                    analysis_width,
                    analysis_height,
                    mask_options.chroma_key,
                )?,
                QiCutVisionVideoModel::VitMatte => qicut_run_vitmatte(
                    model_path.as_deref().ok_or_else(|| {
                        QiCutVisionError::ModelCache(
                            "ViTMatte model path is unavailable".to_owned(),
                        )
                    })?,
                    coarse_model_path.as_deref().ok_or_else(|| {
                        QiCutVisionError::ModelCache("MODNet model path is unavailable".to_owned())
                    })?,
                    &rgb,
                    analysis_width,
                    analysis_height,
                )?,
            };
            qicut_refine_vision_mask(
                &mut mask,
                &rgb,
                analysis_width,
                analysis_height,
                mask_options,
            )?;
            Ok::<_, QiCutVisionError>((rgb, mask))
        })
        .await
        .map_err(|error| QiCutVisionError::Worker(error.to_string()))??;
        if let (Some(previous_rgb), Some(previous_mask)) =
            (previous_rgb.as_deref(), previous_mask.as_deref())
        {
            qicut_stabilize_video_mask(
                &mut mask,
                &rgb,
                previous_rgb,
                previous_mask,
                mask_options.temporal_stability,
            )?;
        }
        if is_chroma_key {
            let rgba = qicut_chroma_key_rgba(&frame, &mask.bytes, mask_options.chroma_key)?;
            mask_stdin.write_all(&rgba).await?;
        } else {
            mask_stdin.write_all(&mask.bytes).await?;
        }
        foreground_coverage += mask.foreground_coverage;
        if mask_options.temporal_stability > 0.0 {
            previous_rgb = Some(rgb.clone());
            previous_mask = Some(mask.bytes);
        }
    }
    drop(mask_stdin);
    let decoder_status = decoder.wait().await?;
    let decoder_stderr = decoder_stderr_task
        .await
        .map_err(|error| QiCutVisionError::Worker(error.to_string()))?;
    if !decoder_status.success() {
        return Err(QiCutVisionError::Process(qicut_process_error(
            &decoder_stderr,
        )));
    }
    if frame_count == 0 {
        return Err(QiCutVisionError::InvalidInput(
            "FFmpeg decoded no video frames".to_owned(),
        ));
    }
    let output = timeout(QICUT_FFMPEG_ENCODE_TIMEOUT, encoder.wait_with_output())
        .await
        .map_err(|_| QiCutVisionError::Timeout)??;
    if !output.status.success() {
        return Err(QiCutVisionError::Process(qicut_process_error(
            &output.stderr,
        )));
    }
    Ok(QiCutVideoMaskSummary {
        frame_count,
        foreground_coverage: foreground_coverage / frame_count as f64,
    })
}

/// Return the verified local model path, downloading it on first use from the fixed QiCut library origin.
pub fn qicut_ensure_birefnet_model() -> Result<PathBuf, QiCutVisionError> {
    let model_path = qicut_birefnet_model_path()?;
    if qicut_model_file_is_valid(
        &model_path,
        QICUT_BIREFNET_MODEL_BYTES as u64,
        QICUT_BIREFNET_MODEL_SHA256,
    )? {
        return Ok(model_path);
    }

    let model = qicut_fetch_openfilm_library_file(
        QICUT_BIREFNET_MODEL_LIBRARY_PATH,
        QICUT_MODEL_RESPONSE_LIMIT,
    )?;
    if model.bytes.len() != QICUT_BIREFNET_MODEL_BYTES
        || qicut_sha256(&model.bytes) != QICUT_BIREFNET_MODEL_SHA256
    {
        return Err(QiCutVisionError::ModelCache(
            "the downloaded model did not match its pinned byte length and SHA-256".to_owned(),
        ));
    }

    qicut_store_pinned_model(
        &model_path,
        &model.bytes,
        QICUT_BIREFNET_MODEL_BYTES as u64,
        QICUT_BIREFNET_MODEL_SHA256,
    )?;
    Ok(model_path)
}

/// Return the pinned ViTMatte path, downloading and verifying the model on first use.
pub fn qicut_ensure_vitmatte_model() -> Result<PathBuf, QiCutVisionError> {
    let model_path = qicut_vitmatte_model_path()?;
    if qicut_model_file_is_valid(
        &model_path,
        QICUT_VITMATTE_MODEL_BYTES as u64,
        QICUT_VITMATTE_MODEL_SHA256,
    )? {
        return Ok(model_path);
    }

    let model = qicut_fetch_openfilm_vitmatte_model(QICUT_MODEL_RESPONSE_LIMIT)?;
    if model.bytes.len() != QICUT_VITMATTE_MODEL_BYTES
        || qicut_sha256(&model.bytes) != QICUT_VITMATTE_MODEL_SHA256
    {
        return Err(QiCutVisionError::ModelCache(
            "the downloaded ViTMatte model did not match its pinned byte length and SHA-256"
                .to_owned(),
        ));
    }
    qicut_store_pinned_model(
        &model_path,
        &model.bytes,
        QICUT_VITMATTE_MODEL_BYTES as u64,
        QICUT_VITMATTE_MODEL_SHA256,
    )?;
    Ok(model_path)
}

/// Return the locally cached OpenFilm BiSeNet face parser, downloading and verifying it once.
pub(crate) fn qicut_ensure_face_parser_model() -> Result<PathBuf, QiCutVisionError> {
    let model_path_lock = QICUT_FACE_PARSER_MODEL_PATH.get_or_init(|| Mutex::new(None));
    let mut cached_path = model_path_lock.lock().map_err(|_| {
        QiCutVisionError::ModelCache("the face-parser model lock was poisoned".to_owned())
    })?;
    if let Some(path) = &*cached_path {
        return Ok(path.clone());
    }

    let directory = qicut_birefnet_model_path()?
        .parent()
        .ok_or_else(|| {
            QiCutVisionError::ModelCache(
                "the vision-model cache has no parent directory".to_owned(),
            )
        })?
        .to_path_buf();
    let model_path = directory.join(QICUT_FACE_PARSER_MODEL_FILE_NAME);
    if !qicut_model_file_is_valid(
        &model_path,
        QICUT_FACE_PARSER_MODEL_BYTES,
        QICUT_FACE_PARSER_MODEL_SHA256,
    )? {
        let model = qicut_fetch_openfilm_face_parser_model(QICUT_MODEL_RESPONSE_LIMIT)?;
        if model.bytes.len() as u64 != QICUT_FACE_PARSER_MODEL_BYTES
            || qicut_sha256(&model.bytes) != QICUT_FACE_PARSER_MODEL_SHA256
        {
            return Err(QiCutVisionError::ModelCache(
                "the downloaded face parser did not match its pinned byte length and SHA-256"
                    .to_owned(),
            ));
        }
        qicut_store_pinned_model(
            &model_path,
            &model.bytes,
            QICUT_FACE_PARSER_MODEL_BYTES,
            QICUT_FACE_PARSER_MODEL_SHA256,
        )?;
    }
    *cached_path = Some(model_path.clone());
    Ok(model_path)
}

fn qicut_birefnet_model_path() -> Result<PathBuf, QiCutVisionError> {
    let root = if let Some(override_path) = env::var_os("QICUT_VISION_CACHE_DIR") {
        PathBuf::from(override_path)
    } else if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("QiCut")
    } else if let Some(app_data) = env::var_os("APPDATA") {
        PathBuf::from(app_data).join("QiCut")
    } else if let Some(user_profile) = env::var_os("USERPROFILE") {
        PathBuf::from(user_profile).join("AppData/Local/QiCut")
    } else if let Some(home) = env::var_os("HOME") {
        PathBuf::from(home).join(".local/share/qicut")
    } else {
        return Err(QiCutVisionError::ModelCache(
            "no QiCut vision cache directory is available for the current user".to_owned(),
        ));
    };
    if !root.is_absolute() {
        return Err(QiCutVisionError::ModelCache(
            "QICUT_VISION_CACHE_DIR must be an absolute path".to_owned(),
        ));
    }
    Ok(root
        .join("models/vision/v1")
        .join(QICUT_BIREFNET_MODEL_FILE_NAME))
}

fn qicut_vitmatte_model_path() -> Result<PathBuf, QiCutVisionError> {
    Ok(qicut_birefnet_model_path()?
        .parent()
        .ok_or_else(|| {
            QiCutVisionError::ModelCache("the model cache path has no parent directory".to_owned())
        })?
        .join(QICUT_VITMATTE_MODEL_FILE_NAME))
}

fn qicut_modnet_model_path() -> Result<PathBuf, QiCutVisionError> {
    let model_path = if let Some(override_path) = env::var_os("QICUT_MODNET_MODEL_PATH") {
        let path = PathBuf::from(override_path);
        if !path.is_absolute() {
            return Err(QiCutVisionError::ModelCache(
                "QICUT_MODNET_MODEL_PATH must be an absolute file path".to_owned(),
            ));
        }
        path
    } else {
        env::current_exe()
            .map_err(|error| QiCutVisionError::ModelCache(error.to_string()))?
            .parent()
            .ok_or_else(|| {
                QiCutVisionError::ModelCache(
                    "the QiCut executable has no parent directory for its MODNet model".to_owned(),
                )
            })?
            .join(QICUT_MODNET_MODEL_FILE_NAME)
    };
    let metadata = fs::symlink_metadata(&model_path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(QiCutVisionError::ModelCache(
            "the bundled MODNet model must be a regular non-symlink file".to_owned(),
        ));
    }
    if metadata.len() != QICUT_MODNET_MODEL_BYTES
        || qicut_sha256(&fs::read(&model_path)?) != QICUT_MODNET_MODEL_SHA256
    {
        return Err(QiCutVisionError::ModelCache(
            "the bundled MODNet model failed its pinned size or SHA-256 check".to_owned(),
        ));
    }
    Ok(model_path)
}

fn qicut_person_segmenter_model_path() -> Result<PathBuf, QiCutVisionError> {
    let model_path = if let Some(override_path) = env::var_os("QICUT_PERSON_SEGMENTER_MODEL_PATH") {
        let path = PathBuf::from(override_path);
        if !path.is_absolute() {
            return Err(QiCutVisionError::ModelCache(
                "QICUT_PERSON_SEGMENTER_MODEL_PATH must be an absolute file path".to_owned(),
            ));
        }
        path
    } else {
        env::current_exe()
            .map_err(|error| QiCutVisionError::ModelCache(error.to_string()))?
            .parent()
            .ok_or_else(|| {
                QiCutVisionError::ModelCache(
                    "the QiCut executable has no parent directory for its person segmenter model"
                        .to_owned(),
                )
            })?
            .join(QICUT_PERSON_SEGMENTER_MODEL_FILE_NAME)
    };
    let metadata = fs::symlink_metadata(&model_path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(QiCutVisionError::ModelCache(
            "the bundled person segmenter model must be a regular non-symlink file".to_owned(),
        ));
    }
    if metadata.len() != QICUT_PERSON_SEGMENTER_MODEL_BYTES
        || qicut_sha256(&fs::read(&model_path)?) != QICUT_PERSON_SEGMENTER_MODEL_SHA256
    {
        return Err(QiCutVisionError::ModelCache(
            "the bundled person segmenter model failed its pinned size or SHA-256 check".to_owned(),
        ));
    }
    Ok(model_path)
}

fn qicut_model_file_is_valid(
    path: &Path,
    expected_bytes: u64,
    expected_sha256: &str,
) -> Result<bool, QiCutVisionError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() {
        return Err(QiCutVisionError::ModelCache(
            "the cached model path cannot be a symbolic link".to_owned(),
        ));
    }
    if !metadata.is_file() || metadata.len() != expected_bytes {
        return Ok(false);
    }
    let bytes = fs::read(path)?;
    Ok(qicut_sha256(&bytes) == expected_sha256)
}

fn qicut_store_pinned_model(
    model_path: &Path,
    model_bytes: &[u8],
    expected_bytes: u64,
    expected_sha256: &str,
) -> Result<(), QiCutVisionError> {
    if model_bytes.len() as u64 != expected_bytes || qicut_sha256(model_bytes) != expected_sha256 {
        return Err(QiCutVisionError::ModelCache(
            "model bytes failed their pinned length or SHA-256 check".to_owned(),
        ));
    }
    let parent = model_path.parent().ok_or_else(|| {
        QiCutVisionError::ModelCache("the model cache path has no parent directory".to_owned())
    })?;
    fs::create_dir_all(parent)?;
    let mut temp = Builder::new()
        .prefix(".QiCut-Vision-Model-")
        .suffix(".part")
        .tempfile_in(parent)?;
    temp.write_all(model_bytes)?;
    temp.as_file().sync_all()?;
    if model_path.exists() {
        fs::remove_file(model_path)?;
    }
    temp.persist(model_path).map_err(|error| error.error)?;
    Ok(())
}

fn qicut_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn qicut_validate_cutout_paths(
    source_path: &Path,
    output_path: &Path,
) -> Result<(), QiCutVisionError> {
    qicut_validate_cutout_paths_with_extension(source_path, output_path, "png")
}

fn qicut_validate_video_cutout_paths(
    source_path: &Path,
    output_path: &Path,
) -> Result<(), QiCutVisionError> {
    qicut_validate_cutout_paths_with_extension(source_path, output_path, "mov")
}

fn qicut_validate_cutout_paths_with_extension(
    source_path: &Path,
    output_path: &Path,
    expected_extension: &str,
) -> Result<(), QiCutVisionError> {
    if !source_path.is_file() {
        return Err(QiCutVisionError::InvalidInput(
            "the source must be an existing media file".to_owned(),
        ));
    }
    if !output_path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected_extension))
    {
        return Err(QiCutVisionError::InvalidInput(format!(
            "the output path must use the .{expected_extension} extension"
        )));
    }
    let parent = qicut_output_parent(output_path);
    if !parent.is_dir() {
        return Err(QiCutVisionError::InvalidInput(
            "the output directory must already exist".to_owned(),
        ));
    }
    if output_path.exists() {
        return Err(QiCutVisionError::InvalidInput(
            "the output file already exists".to_owned(),
        ));
    }
    let source = fs::canonicalize(source_path)?;
    let output = fs::canonicalize(parent)?.join(output_path.file_name().ok_or_else(|| {
        QiCutVisionError::InvalidInput("the output path has no file name".to_owned())
    })?);
    if source == output {
        return Err(QiCutVisionError::InvalidInput(
            "the source and output paths must be different".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_image_dimensions(
    video: &QiCutVideoStream,
) -> Result<(u32, u32), QiCutVisionError> {
    let width = video
        .width
        .filter(|width| *width > 0 && *width <= 16_384)
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput("the image width is missing or out of range".to_owned())
        })?;
    let height = video
        .height
        .filter(|height| *height > 0 && *height <= 16_384)
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput("the image height is missing or out of range".to_owned())
        })?;
    if u64::from(width) * u64::from(height) > QICUT_IMAGE_PIXEL_LIMIT {
        return Err(QiCutVisionError::InvalidInput(
            "the image exceeds the 128-megapixel processing limit".to_owned(),
        ));
    }
    Ok((width, height))
}

fn qicut_modnet_analysis_dimensions(width: u32, height: u32) -> (u32, u32) {
    let shortest = width.min(height);
    let longest = width.max(height);
    let (scale_numerator, scale_denominator, maximum_side) =
        if u64::from(longest) <= u64::from(shortest) * 2 {
            (
                u64::from(QICUT_MODNET_INPUT_SHORT_SIDE),
                u64::from(shortest),
                QICUT_MODNET_INPUT_SHORT_SIDE * 2,
            )
        } else {
            (
                u64::from(QICUT_MODNET_INPUT_LONG_SIDE_MAX),
                u64::from(longest),
                QICUT_MODNET_INPUT_LONG_SIDE_MAX,
            )
        };
    let aligned_dimension = |dimension: u32| {
        let scaled = u64::from(dimension) * scale_numerator / scale_denominator;
        let multiple_of_32 = ((scaled + 16) / 32 * 32).clamp(32, u64::from(maximum_side));
        u32::try_from(multiple_of_32).unwrap_or(maximum_side)
    };
    (aligned_dimension(width), aligned_dimension(height))
}

fn qicut_vitmatte_analysis_dimensions(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    let scale = if longest > QICUT_VITMATTE_INPUT_LONG_SIDE_MAX {
        f64::from(QICUT_VITMATTE_INPUT_LONG_SIDE_MAX) / f64::from(longest)
    } else {
        1.0
    };
    let scaled = |dimension: u32| {
        (f64::from(dimension) * scale)
            .round()
            .clamp(1.0, f64::from(QICUT_VITMATTE_INPUT_LONG_SIDE_MAX)) as u32
    };
    (scaled(width), scaled(height))
}

async fn qicut_decode_model_input(
    ffmpeg: &Path,
    source_path: &Path,
) -> Result<Vec<u8>, QiCutVisionError> {
    let output = timeout(
        QICUT_FFMPEG_DECODE_TIMEOUT,
        Command::new(ffmpeg)
            .kill_on_drop(true)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(source_path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale=512:512:flags=bicubic",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-",
            ])
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)??;
    if !output.status.success() {
        return Err(QiCutVisionError::Process(qicut_process_error(
            &output.stderr,
        )));
    }
    if output.stdout.len() != QICUT_BIREFNET_INPUT_ELEMENTS * 3 {
        return Err(QiCutVisionError::Process(format!(
            "FFmpeg decoded {} bytes instead of the expected {}",
            output.stdout.len(),
            QICUT_BIREFNET_INPUT_ELEMENTS * 3
        )));
    }
    Ok(output.stdout)
}

struct QiCutVisionMask {
    bytes: Vec<u8>,
    foreground_coverage: f64,
}

fn qicut_run_birefnet(model_path: &Path, rgb: &[u8]) -> Result<QiCutVisionMask, QiCutVisionError> {
    if rgb.len() != QICUT_BIREFNET_INPUT_ELEMENTS * 3 {
        return Err(QiCutVisionError::InvalidInput(
            "the decoded RGB frame does not match the BiRefNet input size".to_owned(),
        ));
    }
    let session = qicut_vision_session(&QICUT_BIREFNET_SESSION, model_path)?;
    let mut session = session.lock().map_err(|_| {
        QiCutVisionError::Inference("the model session lock was poisoned".to_owned())
    })?;

    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    let mut input = vec![0.0_f32; QICUT_BIREFNET_INPUT_ELEMENTS * 3];
    for pixel in 0..QICUT_BIREFNET_INPUT_ELEMENTS {
        for channel in 0..3 {
            input[channel * QICUT_BIREFNET_INPUT_ELEMENTS + pixel] =
                (f32::from(rgb[pixel * 3 + channel]) / 255.0 - MEAN[channel]) / STD[channel];
        }
    }
    let input_tensor = Tensor::from_array((
        [
            1_usize,
            3,
            QICUT_BIREFNET_INPUT_SIDE as usize,
            QICUT_BIREFNET_INPUT_SIDE as usize,
        ],
        input,
    ))
    .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let output_name = session
        .outputs()
        .first()
        .map(|output| output.name().to_owned())
        .ok_or_else(|| {
            QiCutVisionError::Inference("the model declares no output tensor".to_owned())
        })?;
    let outputs = session
        .run(ort::inputs![input_tensor])
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let logits = outputs
        .get(&output_name)
        .ok_or_else(|| {
            QiCutVisionError::Inference("the model returned no output tensor".to_owned())
        })?
        .try_extract_tensor::<f32>()
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?
        .1;
    if logits.len() != QICUT_BIREFNET_INPUT_ELEMENTS {
        return Err(QiCutVisionError::Inference(format!(
            "the model returned {} values; expected {}",
            logits.len(),
            QICUT_BIREFNET_INPUT_ELEMENTS
        )));
    }

    let mut bytes = Vec::with_capacity(QICUT_BIREFNET_INPUT_ELEMENTS);
    let mut foreground = 0.0_f64;
    for logit in logits {
        if !logit.is_finite() {
            return Err(QiCutVisionError::Inference(
                "the model returned a non-finite mask value".to_owned(),
            ));
        }
        let alpha = 1.0 / (1.0 + (-logit).exp());
        bytes.push((alpha * 255.0).round().clamp(0.0, 255.0) as u8);
        foreground += f64::from(alpha);
    }
    Ok(QiCutVisionMask {
        bytes,
        foreground_coverage: foreground / QICUT_BIREFNET_INPUT_ELEMENTS as f64,
    })
}

fn qicut_run_modnet(
    model_path: &Path,
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<QiCutVisionMask, QiCutVisionError> {
    if width == 0 || height == 0 || !width.is_multiple_of(32) || !height.is_multiple_of(32) {
        return Err(QiCutVisionError::InvalidInput(
            "MODNet dimensions must be positive multiples of 32".to_owned(),
        ));
    }
    let elements = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if rgb.len() != elements * 3 {
        return Err(QiCutVisionError::InvalidInput(
            "the decoded RGB frame does not match the MODNet input dimensions".to_owned(),
        ));
    }
    let session = qicut_vision_session(&QICUT_MODNET_SESSION, model_path)?;
    let mut session = session.lock().map_err(|_| {
        QiCutVisionError::Inference("the MODNet session lock was poisoned".to_owned())
    })?;
    let mut input = vec![0.0_f32; elements * 3];
    for pixel in 0..elements {
        for channel in 0..3 {
            input[channel * elements + pixel] = f32::from(rgb[pixel * 3 + channel]) / 127.5 - 1.0;
        }
    }
    let input_tensor = Tensor::from_array(([1_usize, 3, height as usize, width as usize], input))
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let output_name = session
        .outputs()
        .last()
        .map(|output| output.name().to_owned())
        .ok_or_else(|| {
            QiCutVisionError::Inference("MODNet declares no output tensor".to_owned())
        })?;
    let outputs = session
        .run(ort::inputs![input_tensor])
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let alpha = outputs
        .get(&output_name)
        .ok_or_else(|| QiCutVisionError::Inference("MODNet returned no alpha tensor".to_owned()))?
        .try_extract_tensor::<f32>()
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?
        .1;
    if alpha.len() != elements {
        return Err(QiCutVisionError::Inference(format!(
            "MODNet returned {} alpha values; expected {elements}",
            alpha.len()
        )));
    }
    let mut bytes = Vec::with_capacity(elements);
    let mut foreground = 0.0_f64;
    for value in alpha {
        if !value.is_finite() {
            return Err(QiCutVisionError::Inference(
                "MODNet returned a non-finite alpha value".to_owned(),
            ));
        }
        let alpha = value.clamp(0.0, 1.0);
        bytes.push((alpha * 255.0).round() as u8);
        foreground += f64::from(alpha);
    }
    Ok(QiCutVisionMask {
        bytes,
        foreground_coverage: foreground / elements as f64,
    })
}

fn qicut_run_person_segmenter(
    segmenter: &qicut_mediapipe_vision::QiCutImageSegmenterWorker,
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<QiCutVisionMask, QiCutVisionError> {
    let inferred = segmenter
        .segment(width, height, rgb.to_vec())
        .map_err(QiCutVisionError::Inference)?;
    let expected = usize::try_from(u64::from(inferred.width) * u64::from(inferred.height))
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    if inferred.width == 0 || inferred.height == 0 || inferred.confidence.len() != expected {
        return Err(QiCutVisionError::Inference(
            "MediaPipe returned a confidence mask with inconsistent dimensions".to_owned(),
        ));
    }
    let mut bytes = Vec::with_capacity(expected);
    let mut foreground = 0.0_f64;
    for value in inferred.confidence {
        if !value.is_finite() {
            return Err(QiCutVisionError::Inference(
                "MediaPipe returned a non-finite confidence value".to_owned(),
            ));
        }
        let alpha = value.clamp(0.0, 1.0);
        bytes.push((alpha * 255.0).round() as u8);
        foreground += f64::from(alpha);
    }
    let mut mask = QiCutVisionMask {
        bytes,
        foreground_coverage: foreground / expected as f64,
    };
    if inferred.width != width || inferred.height != height {
        mask.bytes = qicut_resize_gray_bilinear(
            &mask.bytes,
            inferred.width,
            inferred.height,
            width,
            height,
        )?;
        mask.foreground_coverage = mask
            .bytes
            .iter()
            .map(|value| f64::from(*value) / 255.0)
            .sum::<f64>()
            / mask.bytes.len() as f64;
    }
    Ok(mask)
}

fn qicut_run_vitmatte(
    model_path: &Path,
    coarse_model_path: &Path,
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<QiCutVisionMask, QiCutVisionError> {
    let elements = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if width == 0
        || height == 0
        || width > QICUT_VITMATTE_INPUT_LONG_SIDE_MAX
        || height > QICUT_VITMATTE_INPUT_LONG_SIDE_MAX
        || rgb.len() != elements.saturating_mul(3)
    {
        return Err(QiCutVisionError::InvalidInput(
            "ViTMatte input dimensions or RGB data are outside the supported bounds".to_owned(),
        ));
    }

    let (coarse_width, coarse_height) = qicut_modnet_analysis_dimensions(width, height);
    let coarse_rgb = qicut_resize_rgb_bilinear(rgb, width, height, coarse_width, coarse_height)?;
    let coarse = qicut_run_modnet(coarse_model_path, &coarse_rgb, coarse_width, coarse_height)?;
    let faces = qicut_vision_face_protection::qicut_detect_face_landmarks(rgb, width, height)?;
    let mut coarse = qicut_person_components(
        coarse,
        coarse_width as usize,
        coarse_height as usize,
        &faces,
    )?;
    qicut_vision_face_protection::qicut_protect_face_interior(
        &mut coarse.bytes,
        coarse_width as usize,
        coarse_height as usize,
        &faces,
    )?;
    coarse.foreground_coverage = coarse
        .bytes
        .iter()
        .map(|value| f64::from(*value) / 255.0)
        .sum::<f64>()
        / coarse.bytes.len() as f64;

    let padded_width = width.div_ceil(32) * 32;
    let padded_height = height.div_ceil(32) * 32;
    let padded_elements = usize::try_from(u64::from(padded_width) * u64::from(padded_height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    let mut coarse_alpha = vec![0_u8; padded_elements];
    let resized_coarse =
        qicut_resize_gray_bilinear(&coarse.bytes, coarse_width, coarse_height, width, height)?;
    for y in 0..height as usize {
        let source = y * width as usize;
        let destination = y * padded_width as usize;
        coarse_alpha[destination..destination + width as usize]
            .copy_from_slice(&resized_coarse[source..source + width as usize]);
    }

    let radius = ((width.max(height) as usize + 32) / 64).max(4);
    let eroded = qicut_morphology_extreme(
        &coarse_alpha,
        padded_width as usize,
        padded_height as usize,
        radius,
        false,
    );
    let dilated = qicut_morphology_extreme(
        &coarse_alpha,
        padded_width as usize,
        padded_height as usize,
        radius,
        true,
    );
    let trimap: Vec<u8> = eroded
        .iter()
        .zip(&dilated)
        .map(|(minimum, maximum)| {
            if *minimum >= 245 {
                255
            } else if *maximum <= 10 {
                0
            } else {
                128
            }
        })
        .collect();

    let session = qicut_vision_session(&QICUT_VITMATTE_SESSION, model_path)?;
    let mut session = session.lock().map_err(|_| {
        QiCutVisionError::Inference("the ViTMatte session lock was poisoned".to_owned())
    })?;
    let mut input = vec![0.0_f32; padded_elements * 4];
    for y in 0..padded_height as usize {
        for x in 0..padded_width as usize {
            let index = y * padded_width as usize + x;
            if x < width as usize && y < height as usize {
                let source = (y * width as usize + x) * 3;
                for channel in 0..3 {
                    input[channel * padded_elements + index] =
                        f32::from(rgb[source + channel]) / 127.5 - 1.0;
                }
            } else {
                input[index] = -1.0;
                input[padded_elements + index] = -1.0;
                input[padded_elements * 2 + index] = -1.0;
            }
            input[padded_elements * 3 + index] = f32::from(trimap[index]) / 255.0;
        }
    }
    let input_tensor = Tensor::from_array((
        [1_usize, 4, padded_height as usize, padded_width as usize],
        input,
    ))
    .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let output_name = session
        .outputs()
        .first()
        .map(|output| output.name().to_owned())
        .ok_or_else(|| {
            QiCutVisionError::Inference("ViTMatte declares no alpha output".to_owned())
        })?;
    let outputs = session
        .run(ort::inputs![input_tensor])
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let alpha = outputs
        .get(&output_name)
        .ok_or_else(|| QiCutVisionError::Inference("ViTMatte returned no alpha output".to_owned()))?
        .try_extract_tensor::<f32>()
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?
        .1;
    if alpha.len() != padded_elements {
        return Err(QiCutVisionError::Inference(format!(
            "ViTMatte returned {} alpha values; expected {padded_elements}",
            alpha.len()
        )));
    }

    let mut bytes = Vec::with_capacity(elements);
    let mut foreground = 0.0_f64;
    for y in 0..height as usize {
        for x in 0..width as usize {
            let index = y * padded_width as usize + x;
            let alpha_value = if trimap[index] == 128 {
                let value = alpha[index];
                if !value.is_finite() {
                    return Err(QiCutVisionError::Inference(
                        "ViTMatte returned a non-finite alpha value".to_owned(),
                    ));
                }
                (value.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                trimap[index]
            };
            foreground += f64::from(alpha_value) / 255.0;
            bytes.push(alpha_value);
        }
    }
    Ok(QiCutVisionMask {
        bytes,
        foreground_coverage: foreground / elements as f64,
    })
}

fn qicut_resize_rgb_bilinear(
    input: &[u8],
    input_width: u32,
    input_height: u32,
    output_width: u32,
    output_height: u32,
) -> Result<Vec<u8>, QiCutVisionError> {
    let input_pixels = usize::try_from(u64::from(input_width) * u64::from(input_height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    let output_pixels = usize::try_from(u64::from(output_width) * u64::from(output_height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if input_width == 0
        || input_height == 0
        || output_width == 0
        || output_height == 0
        || input.len() != input_pixels.saturating_mul(3)
    {
        return Err(QiCutVisionError::InvalidInput(
            "RGB resize dimensions do not match the input buffer".to_owned(),
        ));
    }
    let mut output = vec![0_u8; output_pixels.saturating_mul(3)];
    for y in 0..output_height as usize {
        let source_y = (((y as f64 + 0.5) * f64::from(input_height) / f64::from(output_height))
            - 0.5)
            .clamp(0.0, f64::from(input_height - 1));
        let y0 = source_y.floor() as usize;
        let y1 = (y0 + 1).min(input_height as usize - 1);
        let fy = (source_y - y0 as f64) as f32;
        for x in 0..output_width as usize {
            let source_x = (((x as f64 + 0.5) * f64::from(input_width) / f64::from(output_width))
                - 0.5)
                .clamp(0.0, f64::from(input_width - 1));
            let x0 = source_x.floor() as usize;
            let x1 = (x0 + 1).min(input_width as usize - 1);
            let fx = (source_x - x0 as f64) as f32;
            let source_indices = [
                (y0 * input_width as usize + x0) * 3,
                (y0 * input_width as usize + x1) * 3,
                (y1 * input_width as usize + x0) * 3,
                (y1 * input_width as usize + x1) * 3,
            ];
            let weights = [
                (1.0 - fx) * (1.0 - fy),
                fx * (1.0 - fy),
                (1.0 - fx) * fy,
                fx * fy,
            ];
            let destination = (y * output_width as usize + x) * 3;
            for channel in 0..3 {
                let value = source_indices
                    .iter()
                    .zip(weights)
                    .map(|(index, weight)| f32::from(input[index + channel]) * weight)
                    .sum::<f32>();
                output[destination + channel] = value.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Ok(output)
}

fn qicut_resize_gray_bilinear(
    input: &[u8],
    input_width: u32,
    input_height: u32,
    output_width: u32,
    output_height: u32,
) -> Result<Vec<u8>, QiCutVisionError> {
    let input_pixels = usize::try_from(u64::from(input_width) * u64::from(input_height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    let output_pixels = usize::try_from(u64::from(output_width) * u64::from(output_height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if input_width == 0
        || input_height == 0
        || output_width == 0
        || output_height == 0
        || input.len() != input_pixels
    {
        return Err(QiCutVisionError::InvalidInput(
            "alpha-mask resize dimensions do not match the input buffer".to_owned(),
        ));
    }
    let mut output = vec![0_u8; output_pixels];
    for y in 0..output_height as usize {
        let source_y = (((y as f64 + 0.5) * f64::from(input_height) / f64::from(output_height))
            - 0.5)
            .clamp(0.0, f64::from(input_height - 1));
        let y0 = source_y.floor() as usize;
        let y1 = (y0 + 1).min(input_height as usize - 1);
        let fy = (source_y - y0 as f64) as f32;
        for x in 0..output_width as usize {
            let source_x = (((x as f64 + 0.5) * f64::from(input_width) / f64::from(output_width))
                - 0.5)
                .clamp(0.0, f64::from(input_width - 1));
            let x0 = source_x.floor() as usize;
            let x1 = (x0 + 1).min(input_width as usize - 1);
            let fx = (source_x - x0 as f64) as f32;
            let top = f32::from(input[y0 * input_width as usize + x0]) * (1.0 - fx)
                + f32::from(input[y0 * input_width as usize + x1]) * fx;
            let bottom = f32::from(input[y1 * input_width as usize + x0]) * (1.0 - fx)
                + f32::from(input[y1 * input_width as usize + x1]) * fx;
            output[y * output_width as usize + x] =
                (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok(output)
}

fn qicut_person_components(
    mut mask: QiCutVisionMask,
    width: usize,
    height: usize,
    faces: &[Vec<[f32; 2]>],
) -> Result<QiCutVisionMask, QiCutVisionError> {
    let elements = width
        .checked_mul(height)
        .ok_or_else(|| QiCutVisionError::InvalidInput("mask dimensions overflow".to_owned()))?;
    if width == 0 || height == 0 || mask.bytes.len() != elements {
        return Err(QiCutVisionError::InvalidInput(
            "person-component dimensions do not match the coarse matte".to_owned(),
        ));
    }

    let mut labels = vec![0_u32; elements];
    let mut queue = vec![0_usize; elements];
    let mut component_sizes = vec![0_usize];
    for start in 0..elements {
        if mask.bytes[start] < 32 || labels[start] != 0 {
            continue;
        }
        let component = u32::try_from(component_sizes.len()).map_err(|error| {
            QiCutVisionError::InvalidInput(format!(
                "person-component count exceeds the supported label range: {error}"
            ))
        })?;
        let mut head = 0_usize;
        let mut tail = 1_usize;
        queue[0] = start;
        labels[start] = component;
        while head < tail {
            let index = queue[head];
            head += 1;
            let x = index % width;
            let neighbors = [
                (x > 0).then_some(index.wrapping_sub(1)),
                (x + 1 < width).then_some(index + 1),
                (index >= width).then_some(index.wrapping_sub(width)),
                (index + width < elements).then_some(index + width),
            ];
            for neighbor in neighbors.into_iter().flatten() {
                if mask.bytes[neighbor] < 32 || labels[neighbor] != 0 {
                    continue;
                }
                labels[neighbor] = component;
                queue[tail] = neighbor;
                tail += 1;
            }
        }
        component_sizes.push(tail);
    }

    let mut face_seeded = vec![false; component_sizes.len()];
    for face in faces {
        for landmark in [1_usize, 4, 33, 263, 152] {
            let Some([x, y]) = face.get(landmark).copied() else {
                continue;
            };
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            let x = (x.clamp(0.0, 1.0) * (width - 1) as f32).round() as usize;
            let y = (y.clamp(0.0, 1.0) * (height - 1) as f32).round() as usize;
            let component = usize::try_from(labels[y * width + x]).unwrap_or(0);
            if let Some(seeded) = face_seeded.get_mut(component) {
                *seeded = component != 0;
            }
        }
    }
    let has_face_seed = face_seeded.iter().any(|seeded| *seeded);
    let largest = component_sizes.iter().copied().max().unwrap_or(0);
    let keep: Vec<bool> = component_sizes
        .iter()
        .enumerate()
        .map(|(component, size)| {
            *size > 0
                && if has_face_seed {
                    face_seeded[component]
                } else {
                    *size as f64 >= largest as f64 * 0.12
                }
        })
        .collect();
    let mut foreground = 0.0_f64;
    for (index, mask_byte) in mask.bytes.iter_mut().enumerate() {
        let x = index % width;
        let neighbors = [
            Some(index),
            (x > 0).then_some(index.wrapping_sub(1)),
            (x + 1 < width).then_some(index + 1),
            (index >= width).then_some(index.wrapping_sub(width)),
            (index + width < elements).then_some(index + width),
        ];
        let belongs_to_kept_component = neighbors.into_iter().flatten().any(|neighbor| {
            let component = usize::try_from(labels[neighbor]).unwrap_or(0);
            keep.get(component).copied().unwrap_or(false)
        });
        if !belongs_to_kept_component {
            *mask_byte = 0;
        }
        foreground += f64::from(*mask_byte) / 255.0;
    }
    mask.foreground_coverage = foreground / elements as f64;
    Ok(mask)
}

fn qicut_morphology_extreme(
    input: &[u8],
    width: usize,
    height: usize,
    radius: usize,
    maximum: bool,
) -> Vec<u8> {
    use std::collections::VecDeque;

    fn filter_axis(
        input: &[u8],
        width: usize,
        height: usize,
        radius: usize,
        maximum: bool,
        vertical: bool,
    ) -> Vec<u8> {
        let length = if vertical { height } else { width };
        let lines = if vertical { width } else { height };
        let mut output = vec![0_u8; input.len()];
        let mut candidates = VecDeque::with_capacity(length);
        for line in 0..lines {
            candidates.clear();
            let mut next = 0_usize;
            for position in 0..length {
                let upper = position.saturating_add(radius).min(length - 1);
                while next <= upper {
                    let index = if vertical {
                        next * width + line
                    } else {
                        line * width + next
                    };
                    let value = input[index];
                    while candidates.back().is_some_and(|candidate| {
                        let candidate_index = if vertical {
                            *candidate * width + line
                        } else {
                            line * width + *candidate
                        };
                        if maximum {
                            input[candidate_index] <= value
                        } else {
                            input[candidate_index] >= value
                        }
                    }) {
                        candidates.pop_back();
                    }
                    candidates.push_back(next);
                    next += 1;
                }
                let lower = position.saturating_sub(radius);
                while candidates
                    .front()
                    .is_some_and(|candidate| *candidate < lower)
                {
                    candidates.pop_front();
                }
                let selected = candidates.front().copied().unwrap_or(position);
                let source = if vertical {
                    selected * width + line
                } else {
                    line * width + selected
                };
                let destination = if vertical {
                    position * width + line
                } else {
                    line * width + position
                };
                output[destination] = input[source];
            }
        }
        output
    }

    let horizontal = filter_axis(input, width, height, radius, maximum, false);
    filter_axis(&horizontal, width, height, radius, maximum, true)
}

fn qicut_vision_session(
    cache: &'static OnceLock<QiCutVisionSessionResult>,
    model_path: &Path,
) -> Result<&'static Mutex<Session>, QiCutVisionError> {
    let result = cache.get_or_init(|| {
        let session = (|| {
            qicut_initialize_ort_runtime()?;
            let threads = std::thread::available_parallelism()
                .map(|count| count.get().clamp(1, 8))
                .unwrap_or(1);
            Session::builder()
                .map_err(|error| error.to_string())?
                .with_intra_threads(threads)
                .map_err(|error| error.to_string())?
                .commit_from_file(model_path)
                .map_err(|error| error.to_string())
        })();
        session.map(Mutex::new)
    });
    result
        .as_ref()
        .map_err(|error| QiCutVisionError::Inference(error.clone()))
}

fn qicut_initialize_ort_runtime() -> Result<(), String> {
    QICUT_ONNX_RUNTIME_INITIALIZED
        .get_or_init(|| {
            let runtime_path = qicut_onnxruntime_path()?;
            ort::init_from(&runtime_path)
                .map_err(|error| error.to_string())?
                .with_name("QiCut Vision")
                .commit();
            Ok(())
        })
        .as_ref()
        .map_err(Clone::clone)
        .copied()
}

fn qicut_stabilize_video_mask(
    mask: &mut QiCutVisionMask,
    current_rgb: &[u8],
    previous_rgb: &[u8],
    previous_mask: &[u8],
    stability: f32,
) -> Result<bool, QiCutVisionError> {
    let elements = mask.bytes.len();
    let rgb_bytes = elements
        .checked_mul(3)
        .ok_or_else(|| QiCutVisionError::InvalidInput("mask dimensions overflow".to_owned()))?;
    if elements == 0
        || current_rgb.len() != rgb_bytes
        || previous_rgb.len() != rgb_bytes
        || previous_mask.len() != elements
    {
        return Err(QiCutVisionError::InvalidInput(
            "adjacent frame colors and segmentation masks must have matching dimensions".to_owned(),
        ));
    }
    if !stability.is_finite() || !(0.0..=1.0).contains(&stability) {
        return Err(QiCutVisionError::InvalidInput(
            "temporal mask stability must be finite and within 0..=1".to_owned(),
        ));
    }
    if stability == 0.0 {
        return Ok(false);
    }

    let mean_rgb_delta = current_rgb
        .as_chunks::<3>()
        .0
        .iter()
        .zip(previous_rgb.as_chunks::<3>().0.iter())
        .map(|(current, previous)| {
            u64::from(
                current[0]
                    .abs_diff(previous[0])
                    .max(current[1].abs_diff(previous[1]))
                    .max(current[2].abs_diff(previous[2])),
            )
        })
        .sum::<u64>() as f64
        / elements as f64;
    if mean_rgb_delta >= QICUT_VIDEO_TEMPORAL_SCENE_CUT_MEAN_DELTA {
        return Ok(false);
    }

    let mut alpha_sum = 0.0_f64;
    for (index, current_alpha) in mask.bytes.iter_mut().enumerate() {
        let rgb_index = index * 3;
        let color_delta = current_rgb[rgb_index]
            .abs_diff(previous_rgb[rgb_index])
            .max(current_rgb[rgb_index + 1].abs_diff(previous_rgb[rgb_index + 1]))
            .max(current_rgb[rgb_index + 2].abs_diff(previous_rgb[rgb_index + 2]));
        let color_confidence =
            (1.0 - f32::from(color_delta) / QICUT_VIDEO_TEMPORAL_PIXEL_DELTA_MAX).clamp(0.0, 1.0);
        let history_weight = stability * color_confidence;
        let current = f32::from(*current_alpha) / 255.0;
        let previous = f32::from(previous_mask[index]) / 255.0;
        let stabilized = current + (previous - current) * history_weight;
        let byte = (stabilized.clamp(0.0, 1.0) * 255.0).round() as u8;
        *current_alpha = byte;
        alpha_sum += f64::from(byte) / 255.0;
    }
    mask.foreground_coverage = alpha_sum / elements as f64;
    Ok(true)
}

fn qicut_rgb24_from_rgba(rgba: &[u8]) -> Result<Vec<u8>, QiCutVisionError> {
    if rgba.is_empty() || !rgba.len().is_multiple_of(4) {
        return Err(QiCutVisionError::InvalidInput(
            "the decoded RGBA frame has an invalid channel count".to_owned(),
        ));
    }
    let capacity = rgba
        .len()
        .checked_div(4)
        .and_then(|pixels| pixels.checked_mul(3))
        .ok_or_else(|| QiCutVisionError::InvalidInput("RGB frame size overflow".to_owned()))?;
    let mut rgb = Vec::with_capacity(capacity);
    for pixel in rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&pixel[..3]);
    }
    Ok(rgb)
}

fn qicut_run_chroma_key(
    rgb: &[u8],
    width: u32,
    height: u32,
    settings: QiCutVisionChromaKeySettings,
) -> Result<QiCutVisionMask, QiCutVisionError> {
    let elements = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if elements == 0 || rgb.len() != elements.saturating_mul(3) {
        return Err(QiCutVisionError::InvalidInput(
            "the decoded RGB frame does not match the chroma-key dimensions".to_owned(),
        ));
    }
    let key = settings
        .key_color_rgb
        .map(|channel| f32::from(channel) / 255.0);
    let key_luminance = qicut_chroma_luminance(key);
    let key_blue_difference = key[2] - key_luminance;
    let key_red_difference = key[0] - key_luminance;
    let lower = settings.tolerance * 0.9;
    let upper = lower + 0.005 + settings.softness * 0.45;
    let mut bytes = Vec::with_capacity(elements);
    let mut foreground = 0.0_f64;
    for pixel in rgb.as_chunks::<3>().0 {
        let red = f32::from(pixel[0]) / 255.0;
        let green = f32::from(pixel[1]) / 255.0;
        let blue = f32::from(pixel[2]) / 255.0;
        let luminance = qicut_chroma_luminance([red, green, blue]);
        let blue_difference = blue - luminance;
        let red_difference = red - luminance;
        let distance = ((blue_difference - key_blue_difference).powi(2)
            + (red_difference - key_red_difference).powi(2))
        .sqrt();
        let normalized = ((distance - lower) / (upper - lower).max(f32::EPSILON)).clamp(0.0, 1.0);
        let alpha = normalized * normalized * (3.0 - 2.0 * normalized);
        let alpha_byte = (alpha * 255.0).round() as u8;
        foreground += f64::from(alpha_byte) / 255.0;
        bytes.push(alpha_byte);
    }
    Ok(QiCutVisionMask {
        bytes,
        foreground_coverage: foreground / elements as f64,
    })
}

fn qicut_chroma_luminance(rgb: [f32; 3]) -> f32 {
    rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722
}

fn qicut_chroma_key_rgba(
    source_rgba: &[u8],
    alpha: &[u8],
    settings: QiCutVisionChromaKeySettings,
) -> Result<Vec<u8>, QiCutVisionError> {
    if source_rgba.len() != alpha.len().saturating_mul(4) {
        return Err(QiCutVisionError::InvalidInput(
            "the chroma-key RGBA frame and alpha mask lengths differ".to_owned(),
        ));
    }
    let output_length = alpha
        .len()
        .checked_mul(4)
        .ok_or_else(|| QiCutVisionError::InvalidInput("RGBA frame size overflow".to_owned()))?;
    let key_green = f32::from(settings.key_color_rgb[1]) / 255.0;
    let key_red = f32::from(settings.key_color_rgb[0]) / 255.0;
    let key_blue = f32::from(settings.key_color_rgb[2]) / 255.0;
    let despill_key_channel = (key_green - key_red.max(key_blue)).max(0.0);
    let mut output = Vec::with_capacity(output_length);
    for (pixel, alpha) in source_rgba.as_chunks::<4>().0.iter().zip(alpha) {
        let red = f32::from(pixel[0]) / 255.0;
        let green = f32::from(pixel[1]) / 255.0;
        let blue = f32::from(pixel[2]) / 255.0;
        let green_excess = (green - red.max(blue)).max(0.0);
        let despilled_green = if despill_key_channel >= 0.1 {
            (green - green_excess * settings.despill).clamp(0.0, 1.0)
        } else {
            green
        };
        let output_alpha = ((u16::from(pixel[3]) * u16::from(*alpha) + 127) / 255) as u8;
        output.extend_from_slice(&[
            pixel[0],
            (despilled_green * 255.0).round() as u8,
            pixel[2],
            output_alpha,
        ]);
    }
    Ok(output)
}

fn qicut_refine_vision_mask(
    mask: &mut QiCutVisionMask,
    rgb: &[u8],
    width: u32,
    height: u32,
    options: QiCutVisionMaskOptions,
) -> Result<(), QiCutVisionError> {
    let side = usize::try_from(width)
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    let rows = usize::try_from(height)
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    let elements = side
        .checked_mul(rows)
        .ok_or_else(|| QiCutVisionError::InvalidInput("mask dimensions overflow".to_owned()))?;
    if mask.bytes.len() != elements || rgb.len() != elements * 3 {
        return Err(QiCutVisionError::InvalidInput(
            "the source frame and segmentation mask dimensions do not match".to_owned(),
        ));
    }
    if options.edge == 0.0 && options.shrink == 0.0 {
        return Ok(());
    }
    let source_mask = mask.bytes.clone();
    let mut coverage = 0.0_f64;
    for y in 0..rows {
        for x in 0..side {
            let index = y * side + x;
            let alpha = f32::from(source_mask[index]) / 255.0;
            let mut weighted_alpha = alpha;
            let mut total_weight = 1.0_f32;
            let mut minimum = alpha;
            let mut maximum = alpha;
            let source_index = index * 3;
            let source_rgb = [
                f32::from(rgb[source_index]) / 255.0,
                f32::from(rgb[source_index + 1]) / 255.0,
                f32::from(rgb[source_index + 2]) / 255.0,
            ];
            for offset_y in -1_i32..=1 {
                for offset_x in -1_i32..=1 {
                    if offset_x == 0 && offset_y == 0 {
                        continue;
                    }
                    let sample_x = (x as i32 + offset_x).clamp(0, side as i32 - 1) as usize;
                    let sample_y = (y as i32 + offset_y).clamp(0, rows as i32 - 1) as usize;
                    let sample_index = sample_y * side + sample_x;
                    let sample_alpha = f32::from(source_mask[sample_index]) / 255.0;
                    minimum = minimum.min(sample_alpha);
                    maximum = maximum.max(sample_alpha);
                    if options.edge > 0.0 {
                        let color_index = sample_index * 3;
                        let red = source_rgb[0] - f32::from(rgb[color_index]) / 255.0;
                        let green = source_rgb[1] - f32::from(rgb[color_index + 1]) / 255.0;
                        let blue = source_rgb[2] - f32::from(rgb[color_index + 2]) / 255.0;
                        let distance = (offset_x * offset_x + offset_y * offset_y) as f32;
                        let weight = (-(red * red + green * green + blue * blue) * 55.0
                            - distance * 0.35)
                            .exp();
                        weighted_alpha += sample_alpha * weight;
                        total_weight += weight;
                    }
                }
            }
            let smoothed = alpha + (weighted_alpha / total_weight - alpha) * options.edge;
            let morphology = if options.shrink > 0.0 {
                minimum
            } else {
                maximum
            };
            let refined =
                (smoothed + (morphology - smoothed) * options.shrink.abs()).clamp(0.0, 1.0);
            let byte = (refined * 255.0).round() as u8;
            mask.bytes[index] = byte;
            coverage += f64::from(byte) / 255.0;
        }
    }
    mask.foreground_coverage = coverage / elements as f64;
    Ok(())
}

fn qicut_onnxruntime_path() -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("QICUT_ONNXRUNTIME_PATH") {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err("QICUT_ONNXRUNTIME_PATH must be an absolute DLL path".to_owned());
        }
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "ONNX Runtime DLL was not found at {}",
            path.display()
        ));
    }
    let executable = env::current_exe().map_err(|error| error.to_string())?;
    let directory = executable
        .parent()
        .ok_or_else(|| "the QiCut executable has no parent directory".to_owned())?;
    let runtime = directory.join("onnxruntime.dll");
    if runtime.is_file() {
        Ok(runtime)
    } else {
        Err(format!(
            "the bundled ONNX Runtime DLL was not found beside the QiCut executable: {}",
            runtime.display()
        ))
    }
}

async fn qicut_encode_cutout(
    ffmpeg: &Path,
    source_path: &Path,
    mask_path: &Path,
    output_path: &Path,
    width: u32,
    height: u32,
) -> Result<(), QiCutVisionError> {
    let filter = format!(
        "[1:v]scale={width}:{height}:flags=bicubic[m];[0:v]format=rgba[c];[c][m]alphamerge[cutout]"
    );
    let output = timeout(
        QICUT_FFMPEG_ENCODE_TIMEOUT,
        Command::new(ffmpeg)
            .kill_on_drop(true)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(source_path)
            .args([
                "-f",
                "rawvideo",
                "-pix_fmt",
                "gray",
                "-video_size",
                "512x512",
                "-i",
            ])
            .arg(mask_path)
            .args([
                "-filter_complex",
                &filter,
                "-map",
                "[cutout]",
                "-frames:v",
                "1",
                "-y",
            ])
            .arg(output_path)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)??;
    if !output.status.success() {
        return Err(QiCutVisionError::Process(qicut_process_error(
            &output.stderr,
        )));
    }
    Ok(())
}

fn qicut_temp_path(parent: &Path, suffix: &str) -> Result<TempPath, QiCutVisionError> {
    let temp: NamedTempFile = Builder::new()
        .prefix(".QiCut-Cutout-")
        .suffix(suffix)
        .tempfile_in(parent)?;
    Ok(temp.into_temp_path())
}

fn qicut_output_parent(output_path: &Path) -> &Path {
    output_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn qicut_process_error(stderr: &[u8]) -> String {
    let message = String::from_utf8_lossy(stderr);
    let message = message.trim();
    if message.is_empty() {
        "the media process returned a failure status".to_owned()
    } else {
        message.chars().take(2000).collect()
    }
}
