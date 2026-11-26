//! QiCut deterministic timeline render plan shared by frame previews and exports.

mod qicut_blend;

use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use qicut_blend::qicut_hsl_blend_component_expression;
use qicut_core::{QiCutCoreError, QiCutProjectStore};
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe};
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAssetKind, QiCutBezierCurve, QiCutBlendMode,
    QiCutCaptionCue, QiCutClip, QiCutClipSource, QiCutColorAdjust, QiCutComposition, QiCutCrop,
    QiCutEffect, QiCutLayer, QiCutLayerContent, QiCutObjectFit, QiCutProject, QiCutRational,
    QiCutSequence, QiCutShape, QiCutTrack, QiCutTrackKind, QiCutTransformAnchor, QiCutValue,
    qicut_format_webvtt, qicut_parse_cube_lut,
};
use serde::{Deserialize, Serialize};
use tempfile::{Builder, NamedTempFile, TempDir};
use thiserror::Error;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    sync::Semaphore,
    time::timeout,
};

const QICUT_RENDER_TIMEOUT: Duration = Duration::from_secs(7_200);
const QICUT_THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(60);
const QICUT_THUMBNAIL_MAX_DIMENSION: u32 = 4096;
const QICUT_THUMBNAIL_MAX_SOURCE_PIXELS: u64 = 100_000_000;
const QICUT_THUMBNAIL_MAX_BYTES: u64 = 16 * 1024 * 1024;
const QICUT_THUMBNAIL_CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;
const QICUT_THUMBNAIL_MAX_ALLOCATION_BYTES: &str = "536870912";
const QICUT_THUMBNAIL_RECORD_MAX_BYTES: u64 = 64 * 1024;
const QICUT_MEDIA_ANALYSIS_ACTIVE_LIMIT: usize = 2;
const QICUT_WAVEFORM_MAX_DURATION_US: u64 = 300_000_000;
const QICUT_WAVEFORM_MIN_BINS_PER_SECOND: u32 = 1;
const QICUT_WAVEFORM_MAX_BINS_PER_SECOND: u32 = 60;
const QICUT_WAVEFORM_SAMPLES_PER_BIN: u32 = 200;
const QICUT_WAVEFORM_MAX_PCM_BYTES: usize = 32 * 1024 * 1024;
const QICUT_WAVEFORM_MAX_CACHE_RECORD_BYTES: u64 = 8 * 1024 * 1024;
const QICUT_WAVEFORM_CACHE_MAX_BYTES: u64 = 256 * 1024 * 1024;
const QICUT_WAVEFORM_TIMEOUT: Duration = Duration::from_secs(120);
const QICUT_CAPTION_FILE_TOKEN: &str = "QICUT_CAPTION_FILE";
const QICUT_RENDER_MAX_LAYER_DIMENSION: f64 = 16_384.0;
const QICUT_RENDER_MAX_OUTPUT_DIMENSION: u32 = 16_384;
const QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS: u128 = 1_000_000;
static QICUT_MEDIA_ANALYSIS_SEMAPHORE: OnceLock<Semaphore> = OnceLock::new();
static QICUT_MEDIA_CACHE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

#[derive(Clone, Debug)]
pub struct QiCutRenderEngine {
    ffmpeg_executable: PathBuf,
    media_probe: QiCutMediaProbe,
    timeout: Duration,
}

/// Output options applied by the shared preview/export render engine.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct QiCutRenderOptions {
    /// Preserve a transparent sequence background in a lossless alpha-capable MOV.
    pub alpha: bool,
    /// Scale the output while preserving its aspect ratio. Valid values are 0.1 through 8.
    pub scale: Option<f64>,
    /// Scale output width to 3840 pixels. An explicit `scale` takes precedence.
    pub four_k: bool,
    /// Optional timeline range as `[from_us, to_us)`; both endpoints must be supplied.
    pub from_us: Option<u64>,
    pub to_us: Option<u64>,
    /// Apply temporal supersampling to video output.
    pub motion_blur: bool,
    /// Temporal samples per output frame, from 1 through 64. Defaults to 8 when motion_blur is true.
    pub samples: Option<u32>,
    /// Exposure as a fraction of one frame, from 0 through 1. Defaults to 0.5.
    pub shutter: Option<f64>,
}

/// Render configuration and progress channel for one asynchronous export job.
#[derive(Clone, Debug)]
pub struct QiCutRenderJobOptions {
    pub render: QiCutRenderOptions,
    pub progress: Arc<AtomicU8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutRenderResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub output_relative_path: String,
    pub start_us: u64,
    pub duration_us: u64,
    pub motion_blur_samples: u32,
    pub shutter: f64,
    pub width: u32,
    pub height: u32,
    pub frame_rate: QiCutRational,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutThumbnailResult {
    pub project_id: String,
    pub project_revision: u64,
    pub asset_id: String,
    pub source_relative_path: String,
    pub cache_relative_path: String,
    pub time_us: u64,
    pub max_width: u32,
    pub max_height: u32,
    pub cache_hit: bool,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct QiCutWaveformPoint {
    pub start_us: u64,
    pub end_us: u64,
    pub min_amplitude: f32,
    pub max_amplitude: f32,
    pub rms_amplitude: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutWaveformResult {
    pub project_id: String,
    pub project_revision: u64,
    pub asset_id: String,
    pub source_relative_path: String,
    pub start_us: u64,
    pub end_us: u64,
    pub bins_per_second: u32,
    pub sample_rate_hz: u32,
    pub cache_relative_path: String,
    pub cache_hit: bool,
    pub points: Vec<QiCutWaveformPoint>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct QiCutThumbnailCacheRecord {
    schema_version: u32,
    asset_id: String,
    source_relative_path: String,
    source_size_bytes: u64,
    source_modified_unix_ns: u128,
    time_us: u64,
    max_width: u32,
    max_height: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct QiCutWaveformCacheIdentity {
    schema_version: u32,
    asset_id: String,
    source_relative_path: String,
    source_size_bytes: u64,
    source_modified_unix_ns: u128,
    start_us: u64,
    end_us: u64,
    bins_per_second: u32,
    sample_rate_hz: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct QiCutWaveformCacheRecord {
    identity: QiCutWaveformCacheIdentity,
    points: Vec<QiCutWaveformPoint>,
}

#[derive(Debug, Error)]
pub enum QiCutRenderError {
    #[error(transparent)]
    Project(#[from] QiCutCoreError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("thumbnail metadata serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("media inspection failed: {0}")]
    Media(String),
    #[error("sequence was not found: {0}")]
    SequenceNotFound(String),
    #[error("sequence has no renderable clips")]
    EmptySequence,
    #[error("sequence has invalid frame rate")]
    InvalidFrameRate,
    #[error("clip {0} references an unknown asset")]
    AssetNotFound(String),
    #[error("clip references an unavailable composition: {0}")]
    CompositionNotSupported(String),
    #[error("composition nesting contains a cycle at {0}")]
    CompositionCycle(String),
    #[error(
        "layer {layer_id} animated transform exceeds the supported render bounds ({width}x{height})"
    )]
    LayerTransformOutOfBounds {
        layer_id: String,
        width: u32,
        height: u32,
    },
    #[error("composition layer {0} has no video stream")]
    LayerVideoStreamMissing(String),
    #[error("composition layer {0} references an audio-only asset")]
    LayerAssetNotVisual(String),
    #[error("composition source clips can only be placed on video or overlay tracks: {0}")]
    CompositionOnAudioTrack(String),
    #[error("clip {0} has no video stream for its visual track")]
    VideoStreamMissing(String),
    #[error("clip {0} video stream does not report usable dimensions")]
    VideoDimensionsMissing(String),
    #[error("clip {clip_id} has an invalid visual effect: {message}")]
    InvalidEffect { clip_id: String, message: String },
    #[error("the {0:?} blend mode cannot use the separable channel-wise compositor")]
    UnsupportedBlendMode(QiCutBlendMode),
    #[error("clip {0} has no audio stream for its audio track")]
    AudioStreamMissing(String),
    #[error("output already exists: {0}")]
    OutputExists(String),
    #[error("video export requires .mp4 for standard output or .mov for alpha output")]
    InvalidVideoOutput,
    #[error("render range requires both from_us and to_us, with from_us less than to_us")]
    InvalidRenderRange,
    #[error("render range end {end_us} us exceeds sequence duration {duration_us} us")]
    RenderRangeOutOfBounds { end_us: u64, duration_us: u64 },
    #[error("render scale must be a finite number between 0.1 and 8")]
    InvalidRenderScale,
    #[error("motion blur requires 1–64 samples and a finite shutter from 0 through 1")]
    InvalidMotionBlur,
    #[error(
        "render output dimensions are outside the supported 1..=16384 pixel bounds ({width}x{height})"
    )]
    RenderOutputOutOfBounds { width: u32, height: u32 },
    #[error("frame preview requires a .png output path")]
    InvalidPreviewOutput,
    #[error("thumbnail dimensions must each be between 1 and 4096 pixels")]
    InvalidThumbnailDimensions,
    #[error("asset {0} does not contain a video or image stream")]
    ThumbnailStreamMissing(String),
    #[error("asset {0} does not report usable thumbnail dimensions")]
    ThumbnailDimensionsUnavailable(String),
    #[error("asset {asset_id} exceeds the thumbnail source pixel limit ({width}x{height})")]
    ThumbnailSourceTooLarge {
        asset_id: String,
        width: u32,
        height: u32,
    },
    #[error("image asset thumbnails only support time zero")]
    ImageThumbnailTime,
    #[error("thumbnail time {requested_us} us is outside the media duration {duration_us} us")]
    ThumbnailOutOfRange { requested_us: u64, duration_us: u64 },
    #[error("thumbnail cache key collision for asset {0}")]
    ThumbnailCacheCollision(String),
    #[error("thumbnail service could not acquire a rendering slot")]
    ThumbnailServiceUnavailable,
    #[error("generated thumbnail exceeds the 16 MiB inline image limit")]
    ThumbnailTooLarge,
    #[error("waveform start time must precede its end time")]
    WaveformRangeInvalid,
    #[error(
        "waveform range {requested_start_us}–{requested_end_us} us exceeds media duration {duration_us} us"
    )]
    WaveformOutOfRange {
        requested_start_us: u64,
        requested_end_us: u64,
        duration_us: u64,
    },
    #[error("waveform range exceeds the 300-second request limit")]
    WaveformRangeTooLong,
    #[error("waveform range is shorter than one sample at the requested resolution")]
    WaveformRangeTooShort,
    #[error("waveform bins per second must be between 1 and 60")]
    InvalidWaveformResolution,
    #[error("asset {0} does not contain an audio stream")]
    WaveformAudioStreamMissing(String),
    #[error("waveform request exceeds the bounded PCM decode size")]
    WaveformTooLarge,
    #[error("waveform cache key collision for asset {0}")]
    WaveformCacheCollision(String),
    #[error("FFmpeg returned invalid waveform PCM data")]
    WaveformPcmInvalid,
    #[error("preview time {requested_us} us is outside the sequence duration {duration_us} us")]
    PreviewOutOfRange { requested_us: u64, duration_us: u64 },
    #[error("FFmpeg timed out after {timeout_ms} ms")]
    Timeout { timeout_ms: u64 },
    #[error("FFmpeg exited with status {status}: {stderr}")]
    ProcessFailed { status: String, stderr: String },
}

impl QiCutRenderError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Project(error) => error.code(),
            Self::Io(_) => "IO_ERROR",
            Self::Json(_) => "INTERNAL",
            Self::Media(_) => "MEDIA_ERROR",
            Self::SequenceNotFound(_) | Self::AssetNotFound(_) => "NOT_FOUND",
            Self::EmptySequence => "EMPTY_SEQUENCE",
            Self::InvalidFrameRate => "INVALID_FRAME_RATE",
            Self::CompositionNotSupported(_) => "UNSUPPORTED_COMPOSITION",
            Self::CompositionCycle(_) => "COMPOSITION_CYCLE",
            Self::LayerTransformOutOfBounds { .. } => "RENDER_BOUNDS",
            Self::LayerVideoStreamMissing(_)
            | Self::LayerAssetNotVisual(_)
            | Self::VideoStreamMissing(_)
            | Self::AudioStreamMissing(_)
            | Self::ThumbnailStreamMissing(_)
            | Self::ThumbnailDimensionsUnavailable(_) => "UNSUPPORTED_MEDIA",
            Self::CompositionOnAudioTrack(_) => "UNSUPPORTED_TRACK",
            Self::VideoDimensionsMissing(_) => "MEDIA_METADATA_ERROR",
            Self::InvalidEffect { .. } => "INVALID_EFFECT",
            Self::UnsupportedBlendMode(_) => "UNSUPPORTED_BLEND_MODE",
            Self::OutputExists(_) => "OUTPUT_EXISTS",
            Self::InvalidVideoOutput => "INVALID_VIDEO_OUTPUT",
            Self::InvalidRenderRange => "INVALID_TIME_RANGE",
            Self::RenderRangeOutOfBounds { .. } => "TIME_OUT_OF_RANGE",
            Self::InvalidRenderScale => "INVALID_RENDER_SCALE",
            Self::InvalidMotionBlur => "INVALID_MOTION_BLUR",
            Self::RenderOutputOutOfBounds { .. } => "RENDER_BOUNDS",
            Self::InvalidPreviewOutput => "INVALID_PREVIEW_OUTPUT",
            Self::InvalidThumbnailDimensions => "INVALID_THUMBNAIL_DIMENSIONS",
            Self::ImageThumbnailTime => "INVALID_TIME",
            Self::ThumbnailOutOfRange { .. } | Self::PreviewOutOfRange { .. } => {
                "TIME_OUT_OF_RANGE"
            }
            Self::ThumbnailSourceTooLarge { .. } => "MEDIA_TOO_LARGE",
            Self::ThumbnailCacheCollision(_) => "CACHE_INTEGRITY_ERROR",
            Self::ThumbnailServiceUnavailable => "SERVICE_UNAVAILABLE",
            Self::WaveformRangeInvalid => "INVALID_TIME_RANGE",
            Self::WaveformOutOfRange { .. } => "TIME_OUT_OF_RANGE",
            Self::WaveformRangeTooLong => "RANGE_TOO_LARGE",
            Self::WaveformRangeTooShort => "RANGE_TOO_SHORT",
            Self::InvalidWaveformResolution => "INVALID_WAVEFORM_RESOLUTION",
            Self::WaveformAudioStreamMissing(_) => "UNSUPPORTED_MEDIA",
            Self::WaveformTooLarge => "WAVEFORM_TOO_LARGE",
            Self::WaveformCacheCollision(_) => "CACHE_INTEGRITY_ERROR",
            Self::WaveformPcmInvalid => "MEDIA_DECODE_ERROR",
            Self::ThumbnailTooLarge => "THUMBNAIL_TOO_LARGE",
            Self::Timeout { .. } => "PROCESS_TIMEOUT",
            Self::ProcessFailed { .. } => "PROCESS_FAILED",
        }
    }
}

struct QiCutRenderPlan {
    input_args: Vec<OsString>,
    filter_graph: String,
    caption_vtt: Option<String>,
    duration_us: u64,
    render_start_us: u64,
    render_duration_us: u64,
    motion_blur_samples: u32,
    shutter: f64,
    alpha_export: bool,
    output_width: u32,
    output_height: u32,
    sequence: QiCutSequence,
    _composition_temp_dir: Option<TempDir>,
    _lut_temp_dir: Option<TempDir>,
}

/// Immutable render inputs prepared once for a sequence preview session.
/// Reusing this session avoids rebuilding media probes and composition intermediates per frame.
pub struct QiCutRenderSession {
    project: QiCutProject,
    plan: QiCutRenderPlan,
}

struct QiCutClipSchedule<'a> {
    track_index: usize,
    track: &'a QiCutTrack,
    clip: &'a QiCutClip,
    timeline_duration_us: u64,
    asset_kind: QiCutAssetKind,
    media: QiCutMediaInfo,
    path: PathBuf,
}

struct QiCutRenderVideoLayer {
    clip_index: usize,
    filter: String,
    x: String,
    y: String,
    blend_mode: QiCutBlendMode,
}

struct QiCutVisualGeometry {
    filters: Vec<QiCutVisualFilter>,
    overlay_x: String,
    overlay_y: String,
}

#[derive(Clone, Copy)]
struct QiCutAnimatedFilterTiming {
    duration_us: u64,
    frame_rate: QiCutRational,
    graph_multiplicity: u32,
}

enum QiCutVisualFilter {
    Chain(String),
    AnimatedGaussianBlur {
        sigma_px: f64,
        commands: Vec<(String, f64)>,
    },
    CssGlow {
        sigma_px: f64,
        commands: Vec<(String, f64)>,
        width: u32,
        height: u32,
    },
}

struct QiCutBlendComposite<'a> {
    backdrop: &'a str,
    source: &'a str,
    mode: QiCutBlendMode,
    x: &'a str,
    y: &'a str,
    width: u32,
    height: u32,
    frame_rate: &'a str,
    duration: &'a str,
    id: &'a str,
    output: &'a str,
}

struct QiCutAudioSchedule {
    timeline_duration_us: u64,
    timeline_start_us: u64,
    playback_rate: QiCutRational,
    sample_rate_hz: u32,
}

impl QiCutRenderEngine {
    pub fn from_environment() -> Self {
        let ffmpeg_executable = std::env::var_os("QICUT_FFMPEG")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("ffmpeg"));
        Self {
            ffmpeg_executable,
            media_probe: QiCutMediaProbe::from_environment(),
            timeout: QICUT_RENDER_TIMEOUT,
        }
    }

    pub fn new(
        ffmpeg_executable: impl Into<PathBuf>,
        media_probe: QiCutMediaProbe,
        timeout: Duration,
    ) -> Self {
        Self {
            ffmpeg_executable: ffmpeg_executable.into(),
            media_probe,
            timeout,
        }
    }

    /// Generate or reuse a bounded PNG thumbnail for a registered project asset. Cache identity
    /// includes the source path and metadata signature, requested time, and requested dimensions.
    pub async fn render_asset_thumbnail(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        asset_id: &str,
        time_us: u64,
        max_width: u32,
        max_height: u32,
    ) -> Result<QiCutThumbnailResult, QiCutRenderError> {
        let _permit = QICUT_MEDIA_ANALYSIS_SEMAPHORE
            .get_or_init(|| Semaphore::new(QICUT_MEDIA_ANALYSIS_ACTIVE_LIMIT))
            .acquire()
            .await
            .map_err(|_| QiCutRenderError::ThumbnailServiceUnavailable)?;
        if !(1..=QICUT_THUMBNAIL_MAX_DIMENSION).contains(&max_width)
            || !(1..=QICUT_THUMBNAIL_MAX_DIMENSION).contains(&max_height)
        {
            return Err(QiCutRenderError::InvalidThumbnailDimensions);
        }
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| QiCutRenderError::AssetNotFound(asset_id.to_owned()))?;
        if asset.kind == QiCutAssetKind::Image && time_us != 0 {
            return Err(QiCutRenderError::ImageThumbnailTime);
        }
        if asset.kind == QiCutAssetKind::Audio {
            return Err(QiCutRenderError::ThumbnailStreamMissing(
                asset_id.to_owned(),
            ));
        }

        let source_path = store.resolve_asset_path(&asset.relative_path)?;
        let (source_size_bytes, source_modified_unix_ns) =
            qicut_media_file_signature(&source_path)?;
        let media_info = self
            .media_probe
            .probe_file(&source_path)
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        if media_info.video_streams.is_empty() {
            return Err(QiCutRenderError::ThumbnailStreamMissing(
                asset_id.to_owned(),
            ));
        }
        let stream = media_info
            .video_streams
            .first()
            .ok_or_else(|| QiCutRenderError::ThumbnailStreamMissing(asset_id.to_owned()))?;
        let (width, height) = match (stream.width, stream.height) {
            (Some(width), Some(height)) if width > 0 && height > 0 => (width, height),
            _ => {
                return Err(QiCutRenderError::ThumbnailDimensionsUnavailable(
                    asset_id.to_owned(),
                ));
            }
        };
        if u64::from(width) * u64::from(height) > QICUT_THUMBNAIL_MAX_SOURCE_PIXELS {
            return Err(QiCutRenderError::ThumbnailSourceTooLarge {
                asset_id: asset_id.to_owned(),
                width,
                height,
            });
        }
        if let Some(duration_us) = media_info.duration_us.filter(|duration| *duration > 0)
            && time_us >= duration_us
        {
            return Err(QiCutRenderError::ThumbnailOutOfRange {
                requested_us: time_us,
                duration_us,
            });
        }
        if qicut_media_file_signature(&source_path)? != (source_size_bytes, source_modified_unix_ns)
        {
            return Err(QiCutRenderError::Media(
                "source media changed during thumbnail inspection; retry the request".to_owned(),
            ));
        }

        let record = QiCutThumbnailCacheRecord {
            schema_version: 1,
            asset_id: asset_id.to_owned(),
            source_relative_path: asset.relative_path.clone(),
            source_size_bytes,
            source_modified_unix_ns,
            time_us,
            max_width,
            max_height,
        };
        let record_bytes = serde_json::to_vec(&record)?;
        let cache_key = qicut_cache_digest(&record_bytes);
        let cache_stem = format!("QiCut-Thumbnail-{cache_key:016x}");
        let image_name = format!("{cache_stem}.png");
        let record_name = format!("{cache_stem}.json");
        let image_path = store.resolve_thumbnail_cache_path(&image_name)?;
        let record_path = store.resolve_thumbnail_cache_path(&record_name)?;
        let cache_relative_path = format!("cache/thumbnails/{image_name}");
        let cache_directory = image_path.parent().ok_or_else(|| {
            QiCutRenderError::Media("thumbnail cache path has no parent directory".to_owned())
        })?;

        let cache_guard = QICUT_MEDIA_CACHE_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;
        if let Some(bytes) = qicut_read_thumbnail_record(&record_path).await? {
            match serde_json::from_slice::<QiCutThumbnailCacheRecord>(&bytes) {
                Ok(stored) if stored == record => {
                    if let Some(size_bytes) = qicut_valid_cached_png(&image_path).await? {
                        if qicut_media_file_signature(&source_path)?
                            != (source_size_bytes, source_modified_unix_ns)
                        {
                            return Err(QiCutRenderError::Media(
                                "source media changed during thumbnail lookup; retry the request"
                                    .to_owned(),
                            ));
                        }
                        qicut_touch_cache_file(&image_path);
                        qicut_touch_cache_file(&record_path);
                        qicut_prune_thumbnail_cache(cache_directory, &cache_stem);
                        return Ok(QiCutThumbnailResult {
                            project_id: project.project_id.clone(),
                            project_revision: project.revision,
                            asset_id: asset_id.to_owned(),
                            source_relative_path: asset.relative_path.clone(),
                            cache_relative_path,
                            time_us,
                            max_width,
                            max_height,
                            cache_hit: true,
                            size_bytes,
                        });
                    }
                }
                Ok(_) => {
                    return Err(QiCutRenderError::ThumbnailCacheCollision(
                        asset_id.to_owned(),
                    ));
                }
                Err(_) => {}
            }
        }
        drop(cache_guard);

        let mut output_temp = Builder::new()
            .prefix("QiCut-Thumbnail-")
            .suffix(".png")
            .tempfile_in(cache_directory)?;
        let scale_filter = format!(
            "scale=w='min({max_width},iw)':h='min({max_height},ih)':force_original_aspect_ratio=decrease"
        );
        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-y",
                "-threads",
                "1",
                "-max_alloc",
                QICUT_THUMBNAIL_MAX_ALLOCATION_BYTES,
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(&source_path)
            .arg("-ss")
            .arg(qicut_seconds(time_us))
            .args(["-map", "0:v:0", "-frames:v", "1", "-vf"])
            .arg(scale_filter)
            .args(["-threads", "1", "-c:v", "png", "-f", "image2"])
            .arg(output_temp.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let output = timeout(QICUT_THUMBNAIL_TIMEOUT, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: QICUT_THUMBNAIL_TIMEOUT
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX),
            })??;
        if !output.status.success() {
            return Err(qicut_process_error(output.status, &output.stderr));
        }
        if qicut_media_file_signature(&source_path)? != (source_size_bytes, source_modified_unix_ns)
        {
            return Err(QiCutRenderError::Media(
                "source media changed during thumbnail generation; retry the request".to_owned(),
            ));
        }
        let size_bytes = output_temp.as_file().metadata()?.len();
        if size_bytes > QICUT_THUMBNAIL_MAX_BYTES {
            return Err(QiCutRenderError::ThumbnailTooLarge);
        }
        qicut_verify_png_signature(output_temp.as_file_mut())?;
        let _cache_guard = QICUT_MEDIA_CACHE_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;
        output_temp
            .persist(&image_path)
            .map_err(|error| QiCutRenderError::Io(error.error))?;

        let mut record_temp = Builder::new()
            .prefix("QiCut-Thumbnail-")
            .suffix(".json")
            .tempfile_in(cache_directory)?;
        serde_json::to_writer_pretty(record_temp.as_file_mut(), &record)?;
        record_temp.as_file_mut().write_all(b"\n")?;
        record_temp.as_file().sync_all()?;
        record_temp
            .persist(&record_path)
            .map_err(|error| QiCutRenderError::Io(error.error))?;
        qicut_prune_thumbnail_cache(cache_directory, &cache_stem);

        Ok(QiCutThumbnailResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            asset_id: asset_id.to_owned(),
            source_relative_path: asset.relative_path.clone(),
            cache_relative_path,
            time_us,
            max_width,
            max_height,
            cache_hit: false,
            size_bytes,
        })
    }

    /// Analyze a bounded portion of a registered asset's audio stream into normalized peak/RMS
    /// windows. PCM is decoded at a bounded sample rate and cached as compact project data.
    pub async fn analyze_asset_waveform(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        asset_id: &str,
        start_us: u64,
        end_us: u64,
        bins_per_second: u32,
    ) -> Result<QiCutWaveformResult, QiCutRenderError> {
        let _permit = QICUT_MEDIA_ANALYSIS_SEMAPHORE
            .get_or_init(|| Semaphore::new(QICUT_MEDIA_ANALYSIS_ACTIVE_LIMIT))
            .acquire()
            .await
            .map_err(|_| QiCutRenderError::ThumbnailServiceUnavailable)?;
        if !(QICUT_WAVEFORM_MIN_BINS_PER_SECOND..=QICUT_WAVEFORM_MAX_BINS_PER_SECOND)
            .contains(&bins_per_second)
        {
            return Err(QiCutRenderError::InvalidWaveformResolution);
        }
        if start_us >= end_us {
            return Err(QiCutRenderError::WaveformRangeInvalid);
        }
        let duration_us = end_us - start_us;
        if duration_us > QICUT_WAVEFORM_MAX_DURATION_US {
            return Err(QiCutRenderError::WaveformRangeTooLong);
        }
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| QiCutRenderError::AssetNotFound(asset_id.to_owned()))?;
        if asset.kind == QiCutAssetKind::Image {
            return Err(QiCutRenderError::WaveformAudioStreamMissing(
                asset_id.to_owned(),
            ));
        }

        let source_path = store.resolve_asset_path(&asset.relative_path)?;
        let (source_size_bytes, source_modified_unix_ns) =
            qicut_media_file_signature(&source_path)?;
        let media_info = self
            .media_probe
            .probe_file(&source_path)
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        if media_info.audio_streams.is_empty() {
            return Err(QiCutRenderError::WaveformAudioStreamMissing(
                asset_id.to_owned(),
            ));
        }
        if let Some(media_duration_us) = media_info.duration_us.filter(|duration| *duration > 0)
            && (start_us >= media_duration_us || end_us > media_duration_us)
        {
            return Err(QiCutRenderError::WaveformOutOfRange {
                requested_start_us: start_us,
                requested_end_us: end_us,
                duration_us: media_duration_us,
            });
        }
        let sample_rate_hz = bins_per_second * QICUT_WAVEFORM_SAMPLES_PER_BIN;
        if duration_us < 1_000_000_u64.div_ceil(u64::from(sample_rate_hz)) {
            return Err(QiCutRenderError::WaveformRangeTooShort);
        }
        if qicut_media_file_signature(&source_path)? != (source_size_bytes, source_modified_unix_ns)
        {
            return Err(QiCutRenderError::Media(
                "source media changed during waveform inspection; retry the request".to_owned(),
            ));
        }

        let identity = QiCutWaveformCacheIdentity {
            schema_version: 1,
            asset_id: asset_id.to_owned(),
            source_relative_path: asset.relative_path.clone(),
            source_size_bytes,
            source_modified_unix_ns,
            start_us,
            end_us,
            bins_per_second,
            sample_rate_hz,
        };
        let identity_bytes = serde_json::to_vec(&identity)?;
        let cache_stem = format!(
            "QiCut-Waveform-{:016x}",
            qicut_cache_digest(&identity_bytes)
        );
        let cache_name = format!("{cache_stem}.json");
        let cache_path = store.resolve_waveform_cache_path(&cache_name)?;
        let cache_relative_path = format!("cache/waveforms/{cache_name}");
        let cache_directory = cache_path.parent().ok_or_else(|| {
            QiCutRenderError::Media("waveform cache path has no parent directory".to_owned())
        })?;

        let cache_guard = QICUT_MEDIA_CACHE_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;
        if let Some(bytes) =
            qicut_read_bounded_cache_file(&cache_path, QICUT_WAVEFORM_MAX_CACHE_RECORD_BYTES)
                .await?
            && let Ok(record) = serde_json::from_slice::<QiCutWaveformCacheRecord>(&bytes)
        {
            if record.identity != identity {
                return Err(QiCutRenderError::WaveformCacheCollision(
                    asset_id.to_owned(),
                ));
            }
            let expected_points = qicut_waveform_point_count(duration_us, bins_per_second);
            if record.points.len() == expected_points
                && qicut_waveform_points_are_valid(&record.points, start_us, end_us)
            {
                if qicut_media_file_signature(&source_path)?
                    != (source_size_bytes, source_modified_unix_ns)
                {
                    return Err(QiCutRenderError::Media(
                        "source media changed during waveform lookup; retry the request".to_owned(),
                    ));
                }
                qicut_touch_cache_file(&cache_path);
                qicut_prune_waveform_cache(cache_directory, &cache_name);
                return Ok(QiCutWaveformResult {
                    project_id: project.project_id.clone(),
                    project_revision: project.revision,
                    asset_id: asset_id.to_owned(),
                    source_relative_path: asset.relative_path.clone(),
                    start_us,
                    end_us,
                    bins_per_second,
                    sample_rate_hz,
                    cache_relative_path,
                    cache_hit: true,
                    points: record.points,
                });
            }
        }
        drop(cache_guard);

        let expected_pcm_bytes =
            (u128::from(duration_us) * u128::from(sample_rate_hz) * 2).div_ceil(1_000_000) as usize;
        if expected_pcm_bytes > QICUT_WAVEFORM_MAX_PCM_BYTES {
            return Err(QiCutRenderError::WaveformTooLarge);
        }
        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostdin",
                "-threads",
                "1",
                "-max_alloc",
                QICUT_THUMBNAIL_MAX_ALLOCATION_BYTES,
                "-protocol_whitelist",
                "file,pipe",
                "-ss",
            ])
            .arg(qicut_seconds(start_us))
            .arg("-i")
            .arg(&source_path)
            .arg("-t")
            .arg(qicut_seconds(duration_us))
            .args(["-map", "0:a:0", "-vn", "-ac", "1", "-ar"])
            .arg(sample_rate_hz.to_string())
            .args(["-c:a", "pcm_s16le", "-f", "s16le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let output = timeout(QICUT_WAVEFORM_TIMEOUT, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: QICUT_WAVEFORM_TIMEOUT
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX),
            })??;
        if !output.status.success() {
            return Err(qicut_process_error(output.status, &output.stderr));
        }
        if output.stdout.len() > QICUT_WAVEFORM_MAX_PCM_BYTES {
            return Err(QiCutRenderError::WaveformTooLarge);
        }
        if output.stdout.len() % 2 != 0 {
            return Err(QiCutRenderError::WaveformPcmInvalid);
        }
        if qicut_media_file_signature(&source_path)? != (source_size_bytes, source_modified_unix_ns)
        {
            return Err(QiCutRenderError::Media(
                "source media changed during waveform decoding; retry the request".to_owned(),
            ));
        }

        let points = qicut_waveform_points_from_pcm(
            &output.stdout,
            start_us,
            end_us,
            bins_per_second,
            sample_rate_hz,
        )?;
        let record = QiCutWaveformCacheRecord {
            identity,
            points: points.clone(),
        };
        let mut cache_temp = Builder::new()
            .prefix("QiCut-Waveform-")
            .suffix(".json")
            .tempfile_in(cache_directory)?;
        serde_json::to_writer(cache_temp.as_file_mut(), &record)?;
        cache_temp.as_file().sync_all()?;

        let _cache_guard = QICUT_MEDIA_CACHE_LOCK
            .get_or_init(|| tokio::sync::Mutex::new(()))
            .lock()
            .await;
        cache_temp
            .persist(&cache_path)
            .map_err(|error| QiCutRenderError::Io(error.error))?;
        qicut_prune_waveform_cache(cache_directory, &cache_name);

        Ok(QiCutWaveformResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            asset_id: asset_id.to_owned(),
            source_relative_path: asset.relative_path.clone(),
            start_us,
            end_us,
            bins_per_second,
            sample_rate_hz,
            cache_relative_path,
            cache_hit: false,
            points,
        })
    }

    pub async fn render_frame(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        time_us: u64,
        output_relative_path: &str,
        overwrite: bool,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        let session = self
            .prepare_render_session(store, project, sequence_id)
            .await?;
        self.render_session_frame(store, &session, time_us, output_relative_path, overwrite)
            .await
    }

    /// Prepare validated media and composition inputs once for repeated timeline frame sampling.
    pub async fn prepare_render_session(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
    ) -> Result<QiCutRenderSession, QiCutRenderError> {
        let plan = self
            .qicut_build_plan(store, project, sequence_id, QiCutRenderOptions::default())
            .await?;
        Ok(QiCutRenderSession {
            project: project.clone(),
            plan,
        })
    }

    /// Render one frame from an immutable prepared sequence session.
    pub async fn render_session_frame(
        &self,
        store: &QiCutProjectStore,
        session: &QiCutRenderSession,
        time_us: u64,
        output_relative_path: &str,
        overwrite: bool,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        if !output_relative_path.to_ascii_lowercase().ends_with(".png") {
            return Err(QiCutRenderError::InvalidPreviewOutput);
        }
        if time_us >= session.plan.duration_us {
            return Err(QiCutRenderError::PreviewOutOfRange {
                requested_us: time_us,
                duration_us: session.plan.duration_us,
            });
        }
        let output = store.resolve_export_path(output_relative_path)?;
        self.qicut_run(&session.plan, &output, overwrite, Some(time_us), None)
            .await?;
        Ok(self.qicut_result(&session.project, &session.plan, output_relative_path))
    }

    pub async fn export_sequence(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_relative_path: &str,
        overwrite: bool,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        self.export_sequence_with_options(
            store,
            project,
            sequence_id,
            output_relative_path,
            overwrite,
            QiCutRenderOptions::default(),
        )
        .await
    }

    pub async fn export_sequence_with_options(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_relative_path: &str,
        overwrite: bool,
        options: QiCutRenderOptions,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        if !qicut_valid_video_output(output_relative_path, options.alpha) {
            return Err(QiCutRenderError::InvalidVideoOutput);
        }
        let plan = self
            .qicut_build_plan(store, project, sequence_id, options)
            .await?;
        let output = store.resolve_export_path(output_relative_path)?;
        self.qicut_run(&plan, &output, overwrite, None, None)
            .await?;
        Ok(self.qicut_result(project, &plan, output_relative_path))
    }

    pub async fn export_sequence_with_progress(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_relative_path: &str,
        overwrite: bool,
        progress: Arc<AtomicU8>,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        self.export_sequence_with_options_and_progress(
            store,
            project,
            sequence_id,
            output_relative_path,
            overwrite,
            QiCutRenderJobOptions {
                render: QiCutRenderOptions::default(),
                progress,
            },
        )
        .await
    }

    pub async fn export_sequence_with_options_and_progress(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_relative_path: &str,
        overwrite: bool,
        job_options: QiCutRenderJobOptions,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        if !qicut_valid_video_output(output_relative_path, job_options.render.alpha) {
            return Err(QiCutRenderError::InvalidVideoOutput);
        }
        job_options.progress.store(0, Ordering::Release);
        let plan = self
            .qicut_build_plan(store, project, sequence_id, job_options.render)
            .await?;
        let output = store.resolve_export_path(output_relative_path)?;
        self.qicut_run(&plan, &output, overwrite, None, Some(job_options.progress))
            .await?;
        Ok(self.qicut_result(project, &plan, output_relative_path))
    }

    async fn qicut_build_plan(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        options: QiCutRenderOptions,
    ) -> Result<QiCutRenderPlan, QiCutRenderError> {
        let diagnostics = project.diagnostics();
        if !diagnostics.is_empty() {
            return Err(QiCutRenderError::Media(format!(
                "project validation failed: {diagnostics:?}"
            )));
        }
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .cloned()
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        if !sequence.frame_rate.is_valid() {
            return Err(QiCutRenderError::InvalidFrameRate);
        }
        let (output_width, output_height) =
            qicut_render_output_dimensions(&sequence, options.scale, options.four_k)?;
        let (motion_blur_samples, sampling_frame_rate, sample_offsets, shutter) =
            qicut_resolve_motion_blur(sequence.frame_rate, options)?;

        let mut composition_roots = Vec::new();
        for track in &sequence.tracks {
            for clip in &track.clips {
                if !clip.enabled || !track.enabled {
                    continue;
                }
                if track.kind == QiCutTrackKind::Audio && track.muted {
                    continue;
                }
                if let QiCutClipSource::Composition { composition_id } = &clip.source {
                    if track.kind == QiCutTrackKind::Audio {
                        return Err(QiCutRenderError::CompositionOnAudioTrack(clip.id.clone()));
                    }
                    composition_roots.push(composition_id.clone());
                }
            }
        }
        let (composition_temp_dir, composition_paths) = if composition_roots.is_empty() {
            (None, HashMap::new())
        } else {
            let (directory, paths) = self
                .qicut_prepare_compositions(store, project, &composition_roots, sampling_frame_rate)
                .await?;
            (Some(directory), paths)
        };

        let mut media_cache = HashMap::<PathBuf, QiCutMediaInfo>::new();
        let mut schedule = Vec::new();
        let mut caption_cues = Vec::<QiCutCaptionCue>::new();
        let mut duration_us = 0_u64;
        for (track_index, track) in sequence.tracks.iter().enumerate() {
            if track.kind == QiCutTrackKind::Captions && track.enabled && !track.muted {
                for cue in &track.captions {
                    duration_us = duration_us.max(cue.end_us);
                    caption_cues.push(cue.clone());
                }
            }
            for clip in &track.clips {
                let clip_duration = clip.timeline_duration_us().ok_or_else(|| {
                    QiCutRenderError::Media(format!("clip {} has an invalid range", clip.id))
                })?;
                let clip_end = clip.start_us.checked_add(clip_duration).ok_or_else(|| {
                    QiCutRenderError::Media(format!("clip {} exceeds the time range", clip.id))
                })?;
                duration_us = duration_us.max(clip_end);
                if !clip.enabled
                    || !track.enabled
                    || (track.kind == QiCutTrackKind::Audio && track.muted)
                {
                    continue;
                }

                let (asset_kind, path) = match &clip.source {
                    QiCutClipSource::Asset { asset_id } => {
                        let asset = project
                            .assets
                            .iter()
                            .find(|asset| asset.id == *asset_id)
                            .ok_or_else(|| QiCutRenderError::AssetNotFound(asset_id.clone()))?;
                        (asset.kind, store.resolve_asset_path(&asset.relative_path)?)
                    }
                    QiCutClipSource::Composition { composition_id } => (
                        QiCutAssetKind::Video,
                        composition_paths
                            .get(composition_id)
                            .cloned()
                            .ok_or_else(|| {
                                QiCutRenderError::CompositionNotSupported(composition_id.clone())
                            })?,
                    ),
                };
                if !media_cache.contains_key(&path) {
                    let media = self
                        .media_probe
                        .probe_file(&path)
                        .await
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    media_cache.insert(path.clone(), media);
                }
                let media = media_cache
                    .get(&path)
                    .cloned()
                    .ok_or_else(|| QiCutRenderError::Media("media cache miss".to_owned()))?;
                schedule.push(QiCutClipSchedule {
                    track_index,
                    track,
                    clip,
                    timeline_duration_us: clip_duration,
                    asset_kind,
                    media,
                    path,
                });
            }
        }
        if duration_us == 0 || (schedule.is_empty() && caption_cues.is_empty()) {
            return Err(QiCutRenderError::EmptySequence);
        }
        let (render_start_us, render_duration_us) =
            qicut_resolve_render_range(options.from_us, options.to_us, duration_us)?;
        let render_end_us = render_start_us + render_duration_us;
        let has_render_range = render_start_us > 0 || render_duration_us < duration_us;

        let mut lut_temp_dir = None;
        let mut lut_paths = HashMap::<String, PathBuf>::new();
        for item in &schedule {
            for effect in &item.clip.visual.effects {
                let QiCutEffect::Lut3d { lut_id } = effect else {
                    continue;
                };
                if lut_paths.contains_key(lut_id) {
                    continue;
                }
                let lut = project
                    .luts
                    .iter()
                    .find(|lut| lut.id == *lut_id)
                    .ok_or_else(|| QiCutRenderError::AssetNotFound(lut_id.clone()))?;
                let source_path = store.resolve_asset_path(&lut.relative_path)?;
                let cube_text = tokio::fs::read_to_string(&source_path)
                    .await
                    .map_err(QiCutRenderError::Io)?;
                let metadata = qicut_parse_cube_lut(&cube_text).map_err(QiCutRenderError::Media)?;
                if metadata.size != lut.size {
                    return Err(QiCutRenderError::Media(format!(
                        "3D LUT {} changed after it was imported",
                        lut.id
                    )));
                }
                if lut_temp_dir.is_none() {
                    lut_temp_dir = Some(Builder::new().prefix("QiCut-luts-").tempdir()?);
                }
                let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                    QiCutRenderError::Media("3D LUT temporary directory is unavailable".to_owned())
                })?;
                let cached_path = directory.path().join(format!("{}.cube", lut.id));
                tokio::fs::write(&cached_path, cube_text.as_bytes())
                    .await
                    .map_err(QiCutRenderError::Io)?;
                lut_paths.insert(lut.id.clone(), cached_path);
            }
        }

        let rate = qicut_rate(sequence.frame_rate);
        let sampling_rate = qicut_rate(sampling_frame_rate);
        let mut input_args = Vec::new();
        let mut video_source_splits = Vec::new();
        let mut video_filters = (0..motion_blur_samples)
            .map(|_| Vec::<QiCutRenderVideoLayer>::new())
            .collect::<Vec<_>>();
        let mut audio_filters = Vec::new();
        let mut audio_index = 0_usize;

        let mut ordered_schedule = schedule;
        ordered_schedule
            .sort_by_key(|clip| (std::cmp::Reverse(clip.track_index), clip.clip.start_us));

        for (input_index, item) in ordered_schedule.into_iter().enumerate() {
            let path = &item.path;
            if item.asset_kind == QiCutAssetKind::Image {
                input_args.push(OsString::from("-loop"));
                input_args.push(OsString::from("1"));
                input_args.push(OsString::from("-framerate"));
                input_args.push(OsString::from(&sampling_rate));
            }
            input_args.push(OsString::from("-i"));
            input_args.push(path.as_os_str().to_owned());

            let visual_track = matches!(
                item.track.kind,
                QiCutTrackKind::Video | QiCutTrackKind::Overlay
            );
            let audio_track = item.track.kind == QiCutTrackKind::Audio;
            if visual_track {
                let video =
                    item.media.video_streams.first().ok_or_else(|| {
                        QiCutRenderError::VideoStreamMissing(item.clip.id.clone())
                    })?;
                let source_width =
                    video
                        .width
                        .filter(|dimension| *dimension > 0)
                        .ok_or_else(|| {
                            QiCutRenderError::VideoDimensionsMissing(item.clip.id.clone())
                        })?;
                let source_height =
                    video
                        .height
                        .filter(|dimension| *dimension > 0)
                        .ok_or_else(|| {
                            QiCutRenderError::VideoDimensionsMissing(item.clip.id.clone())
                        })?;
                let source_labels = if motion_blur_samples == 1 {
                    vec![format!("[{input_index}:{}]", video.index)]
                } else {
                    let labels = (0..motion_blur_samples)
                        .map(|sample_index| {
                            format!("[qicut_video_source_{input_index}_{sample_index}]")
                        })
                        .collect::<Vec<_>>();
                    video_source_splits.push(format!(
                        "[{input_index}:{}]split={motion_blur_samples}{}",
                        video.index,
                        labels.join("")
                    ));
                    labels
                };
                let clip_end_us = item.clip.start_us.saturating_add(item.timeline_duration_us);
                for (sample_index, (source_label, sample_offset)) in
                    source_labels.iter().zip(&sample_offsets).enumerate()
                {
                    let geometry = qicut_visual_geometry(
                        item.clip,
                        &sequence,
                        source_width,
                        source_height,
                        &lut_paths,
                        *sample_offset,
                        QiCutAnimatedFilterTiming {
                            duration_us: item.timeline_duration_us,
                            frame_rate: sampling_frame_rate,
                            graph_multiplicity: motion_blur_samples,
                        },
                    )?;
                    let tail_hold = if clip_end_us == duration_us && *sample_offset > 0.0 {
                        format!(
                            ",tpad=stop_mode=clone:stop_duration={}",
                            qicut_signed_seconds(*sample_offset)
                        )
                    } else {
                        String::new()
                    };
                    let input_chain = format!(
                        "trim=start={source_in}:end={source_out},setpts=(PTS-STARTPTS)*{denominator}/{numerator},fps={sampling_rate}",
                        source_in = qicut_seconds(item.clip.source_in_us),
                        source_out = qicut_seconds(item.clip.source_out_us),
                        denominator = item.clip.playback_rate.denominator,
                        numerator = item.clip.playback_rate.numerator,
                    );
                    let output_chain = format!(
                        "setsar=1,format=rgba{tail_hold},setpts=PTS+({start}-({sample_offset}))/TB",
                        start = qicut_seconds(item.clip.start_us),
                        sample_offset = qicut_signed_seconds(*sample_offset),
                    );
                    let output_label = format!("v{input_index}_{sample_index}");
                    let graph_id = format!("clip_{input_index}_{sample_index}");
                    let clip_filter = qicut_visual_filter_graph(
                        source_label,
                        &input_chain,
                        &geometry.filters,
                        &output_chain,
                        &output_label,
                        &graph_id,
                        &sampling_rate,
                    );
                    video_filters[sample_index].push(QiCutRenderVideoLayer {
                        clip_index: input_index,
                        filter: clip_filter,
                        x: geometry.overlay_x,
                        y: geometry.overlay_y,
                        blend_mode: item.clip.visual.blend_mode,
                    });
                }
                if item.asset_kind == QiCutAssetKind::Video
                    && !item.track.muted
                    && let Some(audio) = item.media.audio_streams.first()
                {
                    audio_filters.push(qicut_audio_filter(
                        input_index,
                        audio.index,
                        item.clip,
                        audio_index,
                        QiCutAudioSchedule {
                            timeline_duration_us: item.timeline_duration_us,
                            timeline_start_us: item.clip.start_us,
                            playback_rate: item.clip.playback_rate,
                            sample_rate_hz: audio
                                .sample_rate_hz
                                .unwrap_or(sequence.audio_sample_rate),
                        },
                    ));
                    audio_index += 1;
                }
            } else if audio_track {
                let audio =
                    item.media.audio_streams.first().ok_or_else(|| {
                        QiCutRenderError::AudioStreamMissing(item.clip.id.clone())
                    })?;
                audio_filters.push(qicut_audio_filter(
                    input_index,
                    audio.index,
                    item.clip,
                    audio_index,
                    QiCutAudioSchedule {
                        timeline_duration_us: item.timeline_duration_us,
                        timeline_start_us: item.clip.start_us,
                        playback_rate: item.clip.playback_rate,
                        sample_rate_hz: audio.sample_rate_hz.unwrap_or(sequence.audio_sample_rate),
                    },
                ));
                audio_index += 1;
            }
        }

        let duration = qicut_seconds(duration_us);
        let background_color = if options.alpha { "black@0" } else { "black" };
        let caption_vtt = (!caption_cues.is_empty()).then(|| qicut_format_webvtt(&caption_cues));
        let mut filter_graph = String::new();
        for split in &video_source_splits {
            filter_graph.push_str(split);
            filter_graph.push(';');
        }
        let mut temporal_sample_labels = Vec::with_capacity(motion_blur_samples as usize);
        for (sample_index, sample_offset) in sample_offsets.iter().enumerate() {
            let sample_offset = qicut_signed_seconds(*sample_offset);
            let base = format!("qicut_base_{sample_index}");
            filter_graph.push_str(&format!(
                "color=c={background_color}:s={}x{}:r={sampling_rate}:d={duration},format=rgba[{base}];",
                sequence.width, sequence.height,
            ));
            let mut previous_video_label = base;
            for layer in &video_filters[sample_index] {
                filter_graph.push_str(&layer.filter);
                let next = format!("qicut_composite_{}_{}", layer.clip_index, sample_index);
                qicut_append_blend_composite(
                    &mut filter_graph,
                    QiCutBlendComposite {
                        backdrop: &previous_video_label,
                        source: &format!("v{}_{}", layer.clip_index, sample_index),
                        mode: layer.blend_mode,
                        x: &layer.x,
                        y: &layer.y,
                        width: sequence.width,
                        height: sequence.height,
                        frame_rate: &sampling_rate,
                        duration: &duration,
                        id: &format!("qicut_video_blend_{}_{}", layer.clip_index, sample_index),
                        output: &next,
                    },
                )?;
                previous_video_label = next;
            }
            let video_before_caption = format!("qicut_video_before_caption_{sample_index}");
            if caption_vtt.is_some() {
                filter_graph.push_str(&format!(
                    "[{previous_video_label}]setpts=PTS+({sample_offset})/TB,subtitles=filename='{QICUT_CAPTION_FILE_TOKEN}':force_style='FontSize=30,Outline=2,Shadow=0',setpts=PTS-({sample_offset})/TB[{video_before_caption}];"
                ));
            } else {
                filter_graph.push_str(&format!(
                    "[{previous_video_label}]null[{video_before_caption}];"
                ));
            }
            let sampled = format!("qicut_temporal_sample_{sample_index}");
            if motion_blur_samples > 1 {
                filter_graph.push_str(&format!(
                    "[{video_before_caption}]select='eq(mod(n\\,{motion_blur_samples})\\,0)',setpts=N/({rate}*TB)[{sampled}];"
                ));
            } else {
                filter_graph.push_str(&format!("[{video_before_caption}]null[{sampled}];"));
            }
            temporal_sample_labels.push(sampled);
        }
        let video_before_scale = if motion_blur_samples > 1 {
            let pixel_format = if options.alpha {
                "gbrap16le"
            } else {
                "gbrp16le"
            };
            for (sample_index, sample_label) in temporal_sample_labels.iter().enumerate() {
                let prepared = format!("qicut_blur_sample_{sample_index}");
                if options.alpha {
                    filter_graph.push_str(&format!(
                        "[{sample_label}]format={pixel_format},premultiply=inplace=1[{prepared}];"
                    ));
                } else {
                    filter_graph.push_str(&format!(
                        "[{sample_label}]format={pixel_format}[{prepared}];"
                    ));
                }
            }
            let mut previous = "qicut_blur_sample_0".to_owned();
            for sample_index in 1..motion_blur_samples as usize {
                let next = format!("qicut_blur_mix_{sample_index}");
                let new_weight = 1.0 / (sample_index as f64 + 1.0);
                let accumulated_weight = 1.0 - new_weight;
                filter_graph.push_str(&format!(
                    "[{previous}][qicut_blur_sample_{sample_index}]blend=all_expr='A*{}+B*{}':shortest=1[{next}];",
                    qicut_signed_seconds(accumulated_weight),
                    qicut_signed_seconds(new_weight),
                ));
                previous = next;
            }
            if options.alpha {
                filter_graph.push_str(&format!(
                    "[{previous}]unpremultiply=inplace=1,format=rgba[qicut_video_before_scale];"
                ));
            } else {
                filter_graph.push_str(&format!(
                    "[{previous}]format=rgba[qicut_video_before_scale];"
                ));
            }
            "qicut_video_before_scale"
        } else {
            "qicut_temporal_sample_0"
        };
        if output_width != sequence.width || output_height != sequence.height {
            if options.alpha {
                filter_graph.push_str(&format!(
                    "[{video_before_scale}]format=gbrap16le,premultiply=inplace=1,scale={output_width}:{output_height}:flags=lanczos,unpremultiply=inplace=1,format=rgba,setsar=1[qicut_video_scaled];"
                ));
            } else {
                filter_graph.push_str(&format!(
                    "[{video_before_scale}]scale={output_width}:{output_height}:flags=lanczos,setsar=1[qicut_video_scaled];"
                ));
            }
        } else {
            filter_graph.push_str(&format!("[{video_before_scale}]null[qicut_video_scaled];"));
        }
        if has_render_range {
            filter_graph.push_str(&format!(
                "[qicut_video_scaled]trim=start={}:end={},setpts=PTS-STARTPTS[vout];",
                qicut_seconds(render_start_us),
                qicut_seconds(render_end_us),
            ));
        } else {
            filter_graph.push_str("[qicut_video_scaled]null[vout];");
        }

        if audio_filters.is_empty() {
            filter_graph.push_str(&format!(
                "anullsrc=r={}:cl=stereo,atrim=duration={},asetpts=PTS-STARTPTS[qicut_audio_full];",
                sequence.audio_sample_rate, duration
            ));
        } else {
            for filter in &audio_filters {
                filter_graph.push_str(filter);
                filter_graph.push(';');
            }
            let labels = (0..audio_filters.len())
                .map(|index| format!("[a{index}]"))
                .collect::<String>();
            filter_graph.push_str(&format!(
                "{labels}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0,atrim=duration={},asetpts=PTS-STARTPTS[qicut_audio_full];",
                audio_filters.len(), duration
            ));
        }
        if has_render_range {
            filter_graph.push_str(&format!(
                "[qicut_audio_full]atrim=start={}:end={},asetpts=PTS-STARTPTS[aout]",
                qicut_seconds(render_start_us),
                qicut_seconds(render_end_us),
            ));
        } else {
            filter_graph.push_str("[qicut_audio_full]anull[aout]");
        }

        Ok(QiCutRenderPlan {
            input_args,
            filter_graph,
            caption_vtt,
            duration_us,
            render_start_us,
            render_duration_us,
            motion_blur_samples,
            shutter,
            alpha_export: options.alpha,
            output_width,
            output_height,
            sequence,
            _composition_temp_dir: composition_temp_dir,
            _lut_temp_dir: lut_temp_dir,
        })
    }

    async fn qicut_prepare_compositions(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        roots: &[String],
        frame_rate: QiCutRational,
    ) -> Result<(TempDir, HashMap<String, PathBuf>), QiCutRenderError> {
        let order = qicut_composition_order(project, roots)?;
        let directory = Builder::new().prefix("QiCut-compositions-").tempdir()?;
        let mut paths = HashMap::new();
        for (index, composition_id) in order.iter().enumerate() {
            let composition = project
                .compositions
                .iter()
                .find(|composition| composition.id == *composition_id)
                .ok_or_else(|| QiCutRenderError::CompositionNotSupported(composition_id.clone()))?;
            let output = directory
                .path()
                .join(format!("QiCut-composition-{index:04}.mov"));
            self.qicut_render_composition(store, project, composition, frame_rate, &paths, &output)
                .await?;
            paths.insert(composition_id.clone(), output);
        }
        Ok((directory, paths))
    }

    async fn qicut_render_composition(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        composition: &QiCutComposition,
        frame_rate: QiCutRational,
        rendered_compositions: &HashMap<String, PathBuf>,
        output: &std::path::Path,
    ) -> Result<(), QiCutRenderError> {
        let workspace = output.parent().ok_or_else(|| {
            QiCutRenderError::Media("composition output has no parent directory".to_owned())
        })?;
        let rate = qicut_rate(frame_rate);
        let duration = qicut_seconds(composition.duration_us);
        let mut input_args = Vec::new();
        let mut filter_graph = format!(
            "color=c=black@0:s={}x{}:r={}:d={},format=rgba[qicut_comp_base];",
            composition.width, composition.height, rate, duration
        );
        let mut previous = "qicut_comp_base".to_owned();
        let mut text_files = Vec::<NamedTempFile>::new();
        let mut next_input_index = 0_usize;
        let animated_filter_stage_count = composition
            .layers
            .iter()
            .map(|layer| {
                [
                    QiCutAnimatedProperty::FilterBlurPx,
                    QiCutAnimatedProperty::FilterGlowPx,
                ]
                .into_iter()
                .filter(|property| {
                    qicut_animated_filter_track(&layer.animations, *property)
                        .is_some_and(|track| qicut_scalar_track_max(track) > 0.0)
                })
                .count()
            })
            .sum::<usize>()
            .max(1) as u128;

        for (index, layer) in composition.layers.iter().enumerate() {
            let (source_width, source_height, source_filter) = match &layer.content {
                QiCutLayerContent::Asset { asset_id } => {
                    let asset = project
                        .assets
                        .iter()
                        .find(|asset| asset.id == *asset_id)
                        .ok_or_else(|| QiCutRenderError::AssetNotFound(asset_id.clone()))?;
                    if asset.kind == QiCutAssetKind::Audio {
                        return Err(QiCutRenderError::LayerAssetNotVisual(layer.id.clone()));
                    }
                    let path = store.resolve_asset_path(&asset.relative_path)?;
                    let media = self
                        .media_probe
                        .probe_file(&path)
                        .await
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    let video = media.video_streams.first().ok_or_else(|| {
                        QiCutRenderError::LayerVideoStreamMissing(layer.id.clone())
                    })?;
                    let width = video.width.filter(|value| *value > 0).ok_or_else(|| {
                        QiCutRenderError::VideoDimensionsMissing(layer.id.clone())
                    })?;
                    let height = video.height.filter(|value| *value > 0).ok_or_else(|| {
                        QiCutRenderError::VideoDimensionsMissing(layer.id.clone())
                    })?;
                    let input_index = next_input_index;
                    next_input_index += 1;
                    if asset.kind == QiCutAssetKind::Image {
                        input_args.extend([
                            OsString::from("-loop"),
                            OsString::from("1"),
                            OsString::from("-framerate"),
                            OsString::from(&rate),
                        ]);
                    }
                    input_args.push(OsString::from("-i"));
                    input_args.push(path.as_os_str().to_owned());
                    let (width_px, height_px) = qicut_layer_dimensions(
                        &layer.visual,
                        composition.width,
                        composition.height,
                        width,
                        height,
                    );
                    let fit = qicut_layer_fit_filter(layer.visual.fit, width_px, height_px);
                    (
                        width_px,
                        height_px,
                        format!(
                            "[{input_index}:{}]trim=duration={duration},setpts=PTS-STARTPTS,fps={rate},{fit},setsar=1,format=rgba[qicut_layer_source_{index}]",
                            video.index
                        ),
                    )
                }
                QiCutLayerContent::Composition { composition_id } => {
                    let path = rendered_compositions.get(composition_id).ok_or_else(|| {
                        QiCutRenderError::CompositionNotSupported(composition_id.clone())
                    })?;
                    let media = self
                        .media_probe
                        .probe_file(path)
                        .await
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    let video = media.video_streams.first().ok_or_else(|| {
                        QiCutRenderError::LayerVideoStreamMissing(layer.id.clone())
                    })?;
                    let width = video.width.filter(|value| *value > 0).ok_or_else(|| {
                        QiCutRenderError::VideoDimensionsMissing(layer.id.clone())
                    })?;
                    let height = video.height.filter(|value| *value > 0).ok_or_else(|| {
                        QiCutRenderError::VideoDimensionsMissing(layer.id.clone())
                    })?;
                    let input_index = next_input_index;
                    next_input_index += 1;
                    input_args.push(OsString::from("-i"));
                    input_args.push(path.as_os_str().to_owned());
                    let (width_px, height_px) = qicut_layer_dimensions(
                        &layer.visual,
                        composition.width,
                        composition.height,
                        width,
                        height,
                    );
                    let fit = qicut_layer_fit_filter(layer.visual.fit, width_px, height_px);
                    (
                        width_px,
                        height_px,
                        format!(
                            "[{input_index}:{}]trim=duration={duration},setpts=PTS-STARTPTS,fps={rate},{fit},setsar=1,format=rgba[qicut_layer_source_{index}]",
                            video.index
                        ),
                    )
                }
                QiCutLayerContent::Text { .. } => (
                    layer.visual.width_px.unwrap_or(composition.width),
                    layer.visual.height_px.unwrap_or(composition.height),
                    qicut_text_layer_filter(
                        layer,
                        (composition.width, composition.height),
                        composition.duration_us,
                        frame_rate,
                        workspace,
                        &mut text_files,
                        index,
                    )?,
                ),
                QiCutLayerContent::Shape { shape, fill } => (
                    layer.visual.width_px.unwrap_or(composition.width),
                    layer.visual.height_px.unwrap_or(composition.height),
                    qicut_shape_layer_filter(
                        *shape,
                        fill,
                        layer.visual.width_px.unwrap_or(composition.width),
                        layer.visual.height_px.unwrap_or(composition.height),
                        &rate,
                        composition.duration_us,
                        index,
                    ),
                ),
            };

            let source_dimensions = (source_width, source_height);
            let layer_geometry = qicut_layer_visual_geometry(
                layer,
                source_dimensions.0,
                source_dimensions.1,
                composition.duration_us,
                frame_rate,
                animated_filter_stage_count,
            )?;
            filter_graph.push_str(&source_filter);
            filter_graph.push(';');
            filter_graph.push_str(&qicut_visual_filter_graph(
                &format!("[qicut_layer_source_{index}]"),
                "",
                &layer_geometry.filters,
                "null",
                &format!("qicut_layer_ready_{index}"),
                &format!("layer_{index}"),
                &rate,
            ));
            let composite = format!("qicut_comp_{index}");
            qicut_append_blend_composite(
                &mut filter_graph,
                QiCutBlendComposite {
                    backdrop: &previous,
                    source: &format!("qicut_layer_ready_{index}"),
                    mode: layer.visual.blend_mode,
                    x: &layer_geometry.overlay_x,
                    y: &layer_geometry.overlay_y,
                    width: composition.width,
                    height: composition.height,
                    frame_rate: &rate,
                    duration: &duration,
                    id: &format!("qicut_comp_blend_{index}"),
                    output: &composite,
                },
            )?;
            previous = composite;
        }
        filter_graph.push_str(&format!("[{previous}]format=argb[qicut_comp_out]"));

        let mut filter_file = NamedTempFile::new_in(workspace)?;
        filter_file.write_all(filter_graph.as_bytes())?;
        filter_file.as_file().sync_all()?;
        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .args(["-map", "[qicut_comp_out]", "-an", "-t"])
            .arg(&duration)
            .args(["-r"])
            .arg(&rate)
            .args(["-c:v", "qtrle", "-pix_fmt", "argb"])
            .arg(output)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .current_dir(workspace)
            .kill_on_drop(true);
        let result = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        if !result.status.success() {
            return Err(qicut_process_error(result.status, &result.stderr));
        }
        Ok(())
    }

    async fn qicut_run(
        &self,
        plan: &QiCutRenderPlan,
        output_path: &PathBuf,
        overwrite: bool,
        preview_time_us: Option<u64>,
        progress: Option<Arc<AtomicU8>>,
    ) -> Result<(), QiCutRenderError> {
        if output_path.exists() && !overwrite {
            return Err(QiCutRenderError::OutputExists(
                output_path.display().to_string(),
            ));
        }
        let extension = output_path
            .extension()
            .and_then(|value| value.to_str())
            .ok_or(QiCutRenderError::InvalidVideoOutput)?;
        let output_temp = Builder::new()
            .prefix("QiCut-render-")
            .suffix(&format!(".{extension}"))
            .tempfile_in(
                output_path
                    .parent()
                    .ok_or(QiCutRenderError::InvalidVideoOutput)?,
            )?;
        let output_temp_path = output_temp.into_temp_path();
        let caption_file = if let Some(vtt) = &plan.caption_vtt {
            let mut file = Builder::new()
                .prefix("QiCut-caption-")
                .suffix(".vtt")
                .tempfile()?;
            file.write_all(vtt.as_bytes())?;
            file.as_file().sync_all()?;
            Some(file)
        } else {
            None
        };
        let filter_graph = if let Some(caption_file) = &caption_file {
            let filename = caption_file
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    QiCutRenderError::Media(
                        "temporary caption filename is not valid UTF-8".to_owned(),
                    )
                })?;
            plan.filter_graph
                .replace(QICUT_CAPTION_FILE_TOKEN, filename)
        } else {
            plan.filter_graph.clone()
        };
        let mut filter_file = NamedTempFile::new_in(
            output_path
                .parent()
                .ok_or(QiCutRenderError::InvalidVideoOutput)?,
        )?;
        filter_file.write_all(filter_graph.as_bytes())?;
        filter_file.as_file().sync_all()?;

        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&plan.input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .arg("-map")
            .arg("[vout]");
        if caption_file.is_some() {
            // All project inputs and outputs are absolute paths. A plain temporary basename
            // avoids the extra FFmpeg filter-graph escaping required by Windows drive paths.
            command.current_dir(std::env::temp_dir());
        }

        if let Some(time_us) = preview_time_us {
            command.arg("-ss").arg(qicut_seconds(time_us)).args([
                "-frames:v",
                "1",
                "-an",
                "-c:v",
                "png",
            ]);
        } else {
            command
                .arg("-map")
                .arg("[aout]")
                .arg("-t")
                .arg(qicut_seconds(plan.render_duration_us))
                .args(["-r"])
                .arg(qicut_rate(plan.sequence.frame_rate));
            if plan.alpha_export {
                command
                    .args([
                        "-c:v", "qtrle", "-pix_fmt", "argb", "-c:a", "aac", "-b:a", "192k", "-ar",
                    ])
                    .arg(plan.sequence.audio_sample_rate.to_string())
                    .args(["-movflags", "+faststart"]);
            } else {
                command
                    .args([
                        "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt",
                        "yuv420p", "-c:a", "aac", "-b:a", "192k", "-ar",
                    ])
                    .arg(plan.sequence.audio_sample_rate.to_string())
                    .args(["-movflags", "+faststart"]);
            }
        }
        command
            .arg("-progress")
            .arg("pipe:1")
            .arg("-nostats")
            .arg(&output_temp_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = command.spawn()?;
        let stdout = child.stdout.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg progress pipe was not available".to_owned())
        })?;
        let mut stderr = child.stderr.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg diagnostic pipe was not available".to_owned())
        })?;
        let render_duration_us = plan.render_duration_us;
        let progress_reader_state = progress.clone();
        let progress_reader = tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Some(line) = lines.next_line().await? {
                if let (Some(progress), Some(value)) = (
                    progress_reader_state.as_ref(),
                    line.strip_prefix("out_time_us=")
                        .and_then(|value| value.parse::<u64>().ok()),
                ) {
                    let percent = (u128::from(value) * 99 / u128::from(render_duration_us.max(1)))
                        .min(99) as u8;
                    progress.store(percent, Ordering::Release);
                }
            }
            Ok::<(), std::io::Error>(())
        });
        let stderr_reader = tokio::spawn(async move {
            let mut bytes = Vec::new();
            stderr.read_to_end(&mut bytes).await.map(|_| bytes)
        });
        let status = timeout(self.timeout, child.wait()).await.map_err(|_| {
            QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            }
        })??;
        let stderr = stderr_reader
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))??;
        progress_reader
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))??;
        if !status.success() {
            return Err(qicut_process_error(status, &stderr));
        }

        if overwrite {
            output_temp_path
                .persist(output_path)
                .map_err(|error| QiCutRenderError::Io(error.error))?;
        } else {
            output_temp_path
                .persist_noclobber(output_path)
                .map_err(|error| {
                    if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                        QiCutRenderError::OutputExists(output_path.display().to_string())
                    } else {
                        QiCutRenderError::Io(error.error)
                    }
                })?;
        }
        if let Some(progress) = progress {
            progress.store(100, Ordering::Release);
        }
        Ok(())
    }

    fn qicut_result(
        &self,
        project: &QiCutProject,
        plan: &QiCutRenderPlan,
        output_relative_path: &str,
    ) -> QiCutRenderResult {
        QiCutRenderResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: plan.sequence.id.clone(),
            output_relative_path: output_relative_path.to_owned(),
            start_us: plan.render_start_us,
            duration_us: plan.render_duration_us,
            motion_blur_samples: plan.motion_blur_samples,
            shutter: plan.shutter,
            width: plan.output_width,
            height: plan.output_height,
            frame_rate: plan.sequence.frame_rate,
        }
    }
}

fn qicut_composition_order(
    project: &QiCutProject,
    roots: &[String],
) -> Result<Vec<String>, QiCutRenderError> {
    fn visit(
        project: &QiCutProject,
        composition_id: &str,
        visiting: &mut HashSet<String>,
        visited: &mut HashSet<String>,
        order: &mut Vec<String>,
    ) -> Result<(), QiCutRenderError> {
        if visited.contains(composition_id) {
            return Ok(());
        }
        if !visiting.insert(composition_id.to_owned()) {
            return Err(QiCutRenderError::CompositionCycle(
                composition_id.to_owned(),
            ));
        }
        let composition = project
            .compositions
            .iter()
            .find(|composition| composition.id == composition_id)
            .ok_or_else(|| QiCutRenderError::CompositionNotSupported(composition_id.to_owned()))?;
        for layer in &composition.layers {
            if let QiCutLayerContent::Composition { composition_id } = &layer.content {
                visit(project, composition_id, visiting, visited, order)?;
            }
        }
        visiting.remove(composition_id);
        visited.insert(composition_id.to_owned());
        order.push(composition_id.to_owned());
        Ok(())
    }

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    let mut order = Vec::new();
    for root in roots {
        visit(project, root, &mut visiting, &mut visited, &mut order)?;
    }
    Ok(order)
}

fn qicut_text_layer_filter(
    layer: &QiCutLayer,
    composition_size: (u32, u32),
    duration_us: u64,
    frame_rate: QiCutRational,
    workspace: &std::path::Path,
    text_files: &mut Vec<NamedTempFile>,
    index: usize,
) -> Result<String, QiCutRenderError> {
    let QiCutLayerContent::Text {
        text,
        font_family,
        font_size_px,
        color,
    } = &layer.content
    else {
        unreachable!("QiCut text filter received a non-text layer")
    };
    let width = layer.visual.width_px.unwrap_or(composition_size.0);
    let height = layer.visual.height_px.unwrap_or(composition_size.1);
    let mut filter = format!(
        "color=c=black@0:s={width}x{height}:r={}:d={},format=rgba",
        qicut_rate(frame_rate),
        qicut_seconds(duration_us)
    );
    let text_track = layer
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::Text);
    let mut boundaries = vec![0, duration_us];
    if let Some(animation) = &layer.text_animation {
        let unit_count = animation.unit_count(text);
        for unit_index in 0..unit_count {
            let Some(event_us) = (unit_index as u64)
                .checked_mul(animation.stagger_us)
                .and_then(|offset| animation.start_us.checked_add(offset))
            else {
                continue;
            };
            if event_us < duration_us {
                boundaries.push(event_us);
            }
        }
    } else if let Some(track) = text_track {
        boundaries.extend(
            track
                .keyframes
                .iter()
                .map(|keyframe| keyframe.at_us.min(duration_us)),
        );
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    for (segment_index, pair) in boundaries.windows(2).enumerate() {
        let start_us = pair[0];
        let end_us = pair[1];
        if end_us <= start_us {
            continue;
        }
        let segment_text = layer.text_animation.as_ref().map_or_else(
            || {
                text_track
                    .and_then(|track| track.sample(start_us))
                    .and_then(|value| match value {
                        QiCutValue::Text { value } => Some(value),
                        _ => None,
                    })
                    .unwrap_or_else(|| text.clone())
            },
            |animation| animation.sample(text, &layer.id, start_us),
        );
        if segment_text.is_empty() {
            continue;
        }
        let mut text_file = Builder::new()
            .prefix(&format!("QiCut-text-{index}-{segment_index}-"))
            .suffix(".txt")
            .tempfile_in(workspace)?;
        text_file.write_all(segment_text.as_bytes())?;
        text_file.as_file().sync_all()?;
        let file_name = text_file
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                QiCutRenderError::Media("temporary text filename is not valid UTF-8".to_owned())
            })?;
        let enable = format!(
            ":enable='gte(t,{})*lt(t,{})'",
            qicut_seconds(start_us),
            qicut_seconds(end_us)
        );
        filter.push_str(&format!(
            ",drawtext=font='{}':textfile='{}':fontsize={}:fontcolor='{}':x=0:y=0:fix_bounds=1{}",
            qicut_escape_filter_option(font_family),
            file_name,
            qicut_decimal(*font_size_px),
            qicut_escape_filter_option(color),
            enable
        ));
        text_files.push(text_file);
    }
    filter.push_str(&format!("[qicut_layer_source_{index}]"));
    Ok(filter)
}

fn qicut_shape_layer_filter(
    shape: QiCutShape,
    fill: &str,
    width: u32,
    height: u32,
    frame_rate: &str,
    duration_us: u64,
    index: usize,
) -> String {
    let duration = qicut_seconds(duration_us);
    let color = qicut_escape_filter_option(fill);
    let source = match shape {
        QiCutShape::Rectangle => format!(
            "color=c=black@0:s={width}x{height}:r={frame_rate}:d={duration},format=rgba,drawbox=x=0:y=0:w=iw:h=ih:color='{color}':t=fill"
        ),
        QiCutShape::Line => format!(
            "color=c=black@0:s={width}x{height}:r={frame_rate}:d={duration},format=rgba,drawbox=x=0:y='(ih-max(2,ih*0.02))/2':w=iw:h='max(2,ih*0.02)':color='{color}':t=fill"
        ),
        QiCutShape::Ellipse => format!(
            "color=c='{color}':s={width}x{height}:r={frame_rate}:d={duration},format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='if(lt(pow((X-W/2)/max(W/2,1),2)+pow((Y-H/2)/max(H/2,1),2),1),alpha(X,Y),0)'"
        ),
    };
    format!("{source}[qicut_layer_source_{index}]")
}

fn qicut_layer_dimensions(
    visual: &qicut_project::QiCutLayerVisual,
    composition_width: u32,
    composition_height: u32,
    source_width: u32,
    source_height: u32,
) -> (u32, u32) {
    match (visual.width_px, visual.height_px) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (
            width,
            qicut_bounded_dimension(
                f64::from(width) * f64::from(source_height) / f64::from(source_width),
            ),
        ),
        (None, Some(height)) => (
            qicut_bounded_dimension(
                f64::from(height) * f64::from(source_width) / f64::from(source_height),
            ),
            height,
        ),
        (None, None) => (composition_width, composition_height),
    }
}

fn qicut_color_adjust_filters(adjust: &QiCutColorAdjust) -> Vec<String> {
    let mut filters = Vec::with_capacity(5);
    if adjust.temperature != 0.0 || adjust.tint != 0.0 {
        // FFmpeg's SDR colorbalance offsets approximate OpenFilm's ACEScct white-balance controls.
        let warm = adjust.temperature / 100.0 * 0.12;
        let green = -adjust.tint / 100.0 * 0.10;
        let cool = -warm;
        filters.push(format!(
            "colorbalance=rs={warm:.3}:gs={green:.3}:bs={cool:.3}:rm={warm:.3}:gm={green:.3}:bm={cool:.3}:rh={warm:.3}:gh={green:.3}:bh={cool:.3}"
        ));
    }
    if adjust.exposure != 0.0 {
        filters.push(format!(
            "exposure=exposure={}",
            qicut_decimal(adjust.exposure)
        ));
    }
    if adjust.highlights != 0.0 || adjust.shadows != 0.0 {
        let shadow_strength = adjust.shadows / 100.0 * 0.20;
        let highlight_strength = adjust.highlights / 100.0 * 0.20;
        let points = [0.0_f64, 0.25, 0.5, 0.75, 1.0]
            .into_iter()
            .map(|x| {
                let shadow_weight = 4.0 * x * (1.0 - x).powi(2);
                let highlight_weight = 4.0 * x.powi(2) * (1.0 - x);
                let y =
                    (x + shadow_strength * shadow_weight + highlight_strength * highlight_weight)
                        .clamp(0.0, 1.0);
                format!("{}/{y:.4}", qicut_decimal(x))
            })
            .collect::<Vec<_>>()
            .join(" ");
        filters.push(format!("curves=all='{points}'"));
    }
    if adjust.contrast != 0.0 {
        let contrast = 2.0_f64.powf(adjust.contrast / 100.0 * 0.6);
        filters.push(format!("eq=contrast={}", qicut_decimal(contrast)));
    }
    if adjust.saturation != 0.0 {
        filters.push(format!(
            "eq=saturation={}",
            qicut_decimal(1.0 + adjust.saturation / 100.0)
        ));
    }
    filters
}

fn qicut_layer_fit_filter(fit: QiCutObjectFit, width: u32, height: u32) -> String {
    match fit {
        QiCutObjectFit::Contain => format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black@0"
        ),
        QiCutObjectFit::Cover => format!(
            "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}"
        ),
        QiCutObjectFit::Fill => format!("scale={width}:{height}"),
    }
}

fn qicut_blend_expression(mode: QiCutBlendMode) -> Result<&'static str, QiCutRenderError> {
    if !mode.is_separable() {
        return Err(QiCutRenderError::UnsupportedBlendMode(mode));
    }
    Ok(match mode {
        QiCutBlendMode::Normal => "B",
        QiCutBlendMode::Multiply => "A*B/255",
        QiCutBlendMode::Screen => "255-(255-A)*(255-B)/255",
        QiCutBlendMode::Overlay => "if(lt(A,127.5),2*A*B/255,255-2*(255-A)*(255-B)/255)",
        QiCutBlendMode::Darken => "min(A,B)",
        QiCutBlendMode::Lighten => "max(A,B)",
        QiCutBlendMode::PlusLighter => "min(255,A+B)",
        QiCutBlendMode::ColorDodge => "if(gte(B,255),255,min(255,A*255/(255-B)))",
        QiCutBlendMode::ColorBurn => "if(lte(B,0),0,255-min(255,(255-A)*255/B))",
        QiCutBlendMode::SoftLight => {
            "if(lt(B,127.5),A-(255-2*B)*A*(255-A)/65025,A+(2*B-255)*(if(lte(A,63.75),((16*A/255-12)*A/255+4)*A/255,sqrt(A/255))-A/255))"
        }
        QiCutBlendMode::HardLight => "if(lt(B,127.5),2*A*B/255,255-2*(255-A)*(255-B)/255)",
        QiCutBlendMode::Difference => "abs(A-B)",
        QiCutBlendMode::Exclusion => "A+B-2*A*B/255",
        QiCutBlendMode::Hue
        | QiCutBlendMode::Saturation
        | QiCutBlendMode::Color
        | QiCutBlendMode::Luminosity => return Err(QiCutRenderError::UnsupportedBlendMode(mode)),
    })
}

fn qicut_append_blend_composite(
    filter_graph: &mut String,
    composite: QiCutBlendComposite<'_>,
) -> Result<(), QiCutRenderError> {
    let QiCutBlendComposite {
        backdrop,
        source,
        mode,
        x,
        y,
        width,
        height,
        frame_rate,
        duration,
        id,
        output,
    } = composite;
    if mode == QiCutBlendMode::Normal {
        filter_graph.push_str(&format!(
            "[{backdrop}][{source}]overlay=x={x}:y={y}:eof_action=pass:shortest=0:repeatlast=0:format=auto[{output}];"
        ));
        return Ok(());
    }

    filter_graph.push_str(&format!(
        "color=c=black@0:s={width}x{height}:r={frame_rate}:d={duration},format=rgba[{id}_canvas];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_canvas][{source}]overlay=x={x}:y={y}:eof_action=pass:shortest=0:repeatlast=0:format=auto[{id}_layer];"
    ));
    if mode == QiCutBlendMode::PlusLighter {
        filter_graph.push_str(&format!(
            "[{backdrop}]format=rgba,premultiply=inplace=1[{id}_back_premultiplied];[{id}_layer]format=rgba,premultiply=inplace=1[{id}_source_premultiplied];"
        ));
        filter_graph.push_str(&format!(
            "[{id}_back_premultiplied][{id}_source_premultiplied]blend=all_expr='min(255,A+B)':shortest=1[{id}_additive_premultiplied];"
        ));
        filter_graph.push_str(&format!(
            "[{id}_additive_premultiplied]unpremultiply=inplace=1,format=rgba[{output}];"
        ));
        return Ok(());
    }
    filter_graph.push_str(&format!(
        "[{backdrop}]format=rgba,split=2[{id}_back_rgb_input][{id}_back_alpha_input];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_back_rgb_input]format=rgb24[{id}_back_rgb];[{id}_back_alpha_input]alphaextract,format=gray[{id}_back_alpha];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_layer]format=rgba,split=2[{id}_source_rgb_input][{id}_source_alpha_input];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_source_rgb_input]format=rgb24[{id}_source_rgb];[{id}_source_alpha_input]alphaextract,format=gray[{id}_source_alpha];"
    ));
    if mode.is_separable() {
        let blend_expression = qicut_blend_expression(mode)?;
        filter_graph.push_str(&format!(
            "[{id}_back_rgb][{id}_source_rgb]blend=all_expr='{blend_expression}':shortest=1[{id}_mode_rgb];"
        ));
    } else {
        let red_expression = qicut_hsl_blend_component_expression(mode, 0)?;
        let green_expression = qicut_hsl_blend_component_expression(mode, 1)?;
        let blue_expression = qicut_hsl_blend_component_expression(mode, 2)?;
        filter_graph.push_str(&format!(
            "[{id}_back_rgb][{id}_source_rgb]hstack=inputs=2:shortest=1[{id}_hsl_pair];[{id}_hsl_pair]format=gbrp,geq=r='{red_expression}':g='{green_expression}':b='{blue_expression}',crop=w={width}:h={height}:x=0:y=0,format=rgb24[{id}_mode_rgb];"
        ));
    }
    filter_graph.push_str(&format!(
        "[{id}_source_rgb][{id}_mode_rgb][{id}_back_alpha]maskedmerge=planes=7[{id}_effective_rgb];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_effective_rgb][{id}_source_alpha]alphamerge,format=rgba[{id}_effective_rgba];"
    ));
    filter_graph.push_str(&format!(
        "[{backdrop}][{id}_effective_rgba]overlay=x=0:y=0:eof_action=pass:shortest=0:repeatlast=0:format=auto[{output}];"
    ));
    Ok(())
}

fn qicut_layer_visual_geometry(
    layer: &QiCutLayer,
    width: u32,
    height: u32,
    duration_us: u64,
    frame_rate: QiCutRational,
    filter_stage_count: u128,
) -> Result<QiCutVisualGeometry, QiCutRenderError> {
    let visual = &layer.visual;
    let time = "t";
    let mut filters = Vec::<QiCutVisualFilter>::new();
    if [
        visual.crop.top_percent,
        visual.crop.right_percent,
        visual.crop.bottom_percent,
        visual.crop.left_percent,
    ]
    .into_iter()
    .any(|percent| percent != 0.0)
    {
        filters.push(QiCutVisualFilter::Chain(qicut_clip_crop_filter(
            visual.crop,
            width,
            height,
        )));
    }
    let blur_track =
        qicut_animated_filter_track(&layer.animations, QiCutAnimatedProperty::FilterBlurPx);
    let glow_track =
        qicut_animated_filter_track(&layer.animations, QiCutAnimatedProperty::FilterGlowPx);
    let glow_max = glow_track.map(qicut_scalar_track_max).unwrap_or(0.0);
    let glow_padding = (glow_max * 4.0).ceil() as u32;
    let render_width = width
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= QICUT_RENDER_MAX_OUTPUT_DIMENSION)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: layer.id.clone(),
            message: "animated CSS glow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;
    let render_height = height
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= QICUT_RENDER_MAX_OUTPUT_DIMENSION)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: layer.id.clone(),
            message: "animated CSS glow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;
    let filter_command_budget =
        QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS / filter_stage_count.max(1);
    if let Some(blur_track) = blur_track.filter(|track| qicut_scalar_track_max(track) > 0.0) {
        filters.push(QiCutVisualFilter::AnimatedGaussianBlur {
            sigma_px: qicut_scalar_track_initial(blur_track, 0),
            commands: qicut_filter_animation_commands(
                blur_track,
                0,
                duration_us,
                frame_rate,
                &layer.id,
                filter_command_budget,
            )?,
        });
    }
    if let Some(glow_track) = glow_track.filter(|track| qicut_scalar_track_max(track) > 0.0) {
        filters.push(QiCutVisualFilter::Chain(format!(
            "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
        )));
        filters.push(QiCutVisualFilter::CssGlow {
            sigma_px: qicut_scalar_track_initial(glow_track, 0),
            commands: qicut_filter_animation_commands(
                glow_track,
                0,
                duration_us,
                frame_rate,
                &layer.id,
                filter_command_budget,
            )?,
            width: render_width,
            height: render_height,
        });
    }
    filters.extend(
        qicut_animated_filter_tracks(&layer.animations, "t", &[])
            .into_iter()
            .map(QiCutVisualFilter::Chain),
    );
    let (transform_filters, offset_x, offset_y) = if let Some((filters, offset_x, offset_y)) =
        qicut_animated_visual_transform(
            &layer.id,
            &layer.animations,
            visual.rotation_deg,
            render_width,
            render_height,
            time,
        )? {
        (filters, offset_x, offset_y)
    } else {
        let mut filters = Vec::new();
        let angle = visual.rotation_deg.to_radians();
        let rotated_width = (f64::from(render_width) * angle.cos().abs()
            + f64::from(render_height) * angle.sin().abs())
        .ceil()
        .max(1.0);
        let rotated_height = (f64::from(render_width) * angle.sin().abs()
            + f64::from(render_height) * angle.cos().abs())
        .ceil()
        .max(1.0);
        if visual.rotation_deg.rem_euclid(360.0) != 0.0 {
            filters.push(format!(
                "rotate={angle:.12}:ow={rotated_width:.0}:oh={rotated_height:.0}:c=black@0"
            ));
            (
                filters,
                -(rotated_width - f64::from(render_width)) / 2.0,
                -(rotated_height - f64::from(render_height)) / 2.0,
            )
        } else {
            (filters, 0.0, 0.0)
        }
    };
    filters.extend(transform_filters.into_iter().map(QiCutVisualFilter::Chain));
    let position = layer
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::Position);
    let anchor_offset = qicut_anchor_offset_expressions(
        visual.anchor,
        &layer.animations,
        visual.rotation_deg,
        time,
    );
    let position_x = position
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::X));
    let position_y = position
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::Y));
    let position_x = position_x.map(|value| format!("({value})-{glow_padding}"));
    let position_y = position_y.map(|value| format!("({value})-{glow_padding}"));
    let x = qicut_overlay_coordinate(
        position_x.as_deref(),
        visual.x_px - f64::from(glow_padding),
        offset_x,
        anchor_offset.as_ref().map(|(x, _)| x.as_str()),
    );
    let y = qicut_overlay_coordinate(
        position_y.as_deref(),
        visual.y_px - f64::from(glow_padding),
        offset_y,
        anchor_offset.as_ref().map(|(_, y)| y.as_str()),
    );
    let opacity = layer
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::Opacity)
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::Scalar));
    if let Some(opacity) = opacity {
        filters.push(QiCutVisualFilter::Chain(qicut_escape_filter_expression(
            &format!("geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='alpha(X,Y)*({opacity})'",),
        )));
    } else if visual.opacity < 1.0 {
        filters.push(QiCutVisualFilter::Chain(format!(
            "colorchannelmixer=aa={:.6}",
            visual.opacity
        )));
    }
    if filters.is_empty() {
        filters.push(QiCutVisualFilter::Chain("null".to_owned()));
    }
    Ok(QiCutVisualGeometry {
        filters,
        overlay_x: x,
        overlay_y: y,
    })
}

fn qicut_animation_max_vector(
    track: &QiCutAnimationTrack,
    component: QiCutAnimationComponent,
) -> Option<f64> {
    track
        .keyframes
        .iter()
        .filter_map(|keyframe| match (&keyframe.value, component) {
            (QiCutValue::Vector2 { x, .. }, QiCutAnimationComponent::X) => Some(*x),
            (QiCutValue::Vector2 { y, .. }, QiCutAnimationComponent::Y) => Some(*y),
            _ => None,
        })
        .reduce(f64::max)
}

fn qicut_animated_visual_transform(
    layer_id: &str,
    animations: &[QiCutAnimationTrack],
    static_rotation_deg: f64,
    width: u32,
    height: u32,
    time: &str,
) -> Result<Option<(Vec<String>, f64, f64)>, QiCutRenderError> {
    let scale_track = animations.iter().find(|animation| {
        animation.property == QiCutAnimatedProperty::Scale && !animation.keyframes.is_empty()
    });
    let rotation_track = animations.iter().find(|animation| {
        animation.property == QiCutAnimatedProperty::RotationDeg && !animation.keyframes.is_empty()
    });
    if scale_track.is_none() && rotation_track.is_none() {
        return Ok(None);
    }

    let max_scale_x = scale_track
        .and_then(|track| qicut_animation_max_vector(track, QiCutAnimationComponent::X))
        .unwrap_or(1.0);
    let max_scale_y = scale_track
        .and_then(|track| qicut_animation_max_vector(track, QiCutAnimationComponent::Y))
        .unwrap_or(1.0);
    let scaled_width = f64::from(width) * max_scale_x;
    let scaled_height = f64::from(height) * max_scale_y;
    let has_rotation = rotation_track.is_some() || static_rotation_deg.rem_euclid(360.0) != 0.0;
    let (canvas_width, canvas_height) = if has_rotation {
        let diagonal = scaled_width.hypot(scaled_height).ceil();
        (diagonal, diagonal)
    } else {
        (scaled_width.ceil(), scaled_height.ceil())
    };
    if !canvas_width.is_finite()
        || !canvas_height.is_finite()
        || canvas_width > QICUT_RENDER_MAX_LAYER_DIMENSION
        || canvas_height > QICUT_RENDER_MAX_LAYER_DIMENSION
    {
        return Err(QiCutRenderError::LayerTransformOutOfBounds {
            layer_id: layer_id.to_owned(),
            width: canvas_width.min(u32::MAX as f64) as u32,
            height: canvas_height.min(u32::MAX as f64) as u32,
        });
    }
    let canvas_width = canvas_width.max(1.0) as u32;
    let canvas_height = canvas_height.max(1.0) as u32;
    let mut filters = Vec::new();
    if let Some(track) = scale_track {
        let scale_x = qicut_animation_expression(track, time, QiCutAnimationComponent::X)
            .unwrap_or_else(|| "1".to_owned());
        let scale_y = qicut_animation_expression(track, time, QiCutAnimationComponent::Y)
            .unwrap_or_else(|| "1".to_owned());
        filters.push(format!(
            "scale=w='max(1,iw*({scale_x}))':h='max(1,ih*({scale_y}))':eval=frame",
            scale_x = qicut_escape_filter_expression(&scale_x),
            scale_y = qicut_escape_filter_expression(&scale_y),
        ));
    }
    filters.push(format!(
        "pad={canvas_width}:{canvas_height}:(ow-iw)/2:(oh-ih)/2:color=black@0"
    ));
    if let Some(track) = rotation_track {
        if let Some(expression) =
            qicut_animation_expression(track, time, QiCutAnimationComponent::Scalar)
        {
            filters.push(format!(
                "rotate='({})*PI/180':ow={canvas_width}:oh={canvas_height}:c=black@0",
                qicut_escape_filter_expression(&expression)
            ));
        }
    } else if static_rotation_deg.rem_euclid(360.0) != 0.0 {
        filters.push(format!(
            "rotate={:.12}:ow={canvas_width}:oh={canvas_height}:c=black@0",
            static_rotation_deg.to_radians()
        ));
    }
    Ok(Some((
        filters,
        -(f64::from(canvas_width) - f64::from(width)) / 2.0,
        -(f64::from(canvas_height) - f64::from(height)) / 2.0,
    )))
}

fn qicut_escape_filter_option(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace(':', "\\:")
        .replace(',', "\\,")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

fn qicut_media_file_signature(path: &Path) -> Result<(u64, u128), QiCutRenderError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(QiCutRenderError::Media(
            "media source is not a regular file".to_owned(),
        ));
    }
    let modified_unix_ns = metadata
        .modified()
        .map_err(QiCutRenderError::Io)?
        .duration_since(UNIX_EPOCH)
        .map_err(|error| QiCutRenderError::Media(error.to_string()))?
        .as_nanos();
    Ok((metadata.len(), modified_unix_ns))
}

fn qicut_touch_cache_file(path: &Path) {
    if let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
        let times = fs::FileTimes::new().set_modified(SystemTime::now());
        let _ = file.set_times(times);
    }
}

fn qicut_prune_thumbnail_cache(cache_directory: &Path, protected_stem: &str) {
    let Ok(directory) = fs::read_dir(cache_directory) else {
        return;
    };
    let mut files_by_stem = HashMap::<String, Vec<(PathBuf, u64, SystemTime)>>::new();
    let mut cache_size = 0_u64;
    for entry in directory.flatten() {
        let path = entry.path();
        let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(stem) = file_name
            .strip_suffix(".png")
            .or_else(|| file_name.strip_suffix(".json"))
        else {
            continue;
        };
        if !qicut_is_thumbnail_cache_stem(stem) {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
        let size = metadata.len();
        cache_size = cache_size.saturating_add(size);
        files_by_stem
            .entry(stem.to_owned())
            .or_default()
            .push((path, size, modified));
    }

    let mut entries = files_by_stem
        .into_iter()
        .map(|(stem, files)| {
            let has_png = files
                .iter()
                .any(|(path, _, _)| path.extension().is_some_and(|ext| ext == "png"));
            let has_json = files
                .iter()
                .any(|(path, _, _)| path.extension().is_some_and(|ext| ext == "json"));
            let oldest = files
                .iter()
                .map(|(_, _, modified)| *modified)
                .min()
                .unwrap_or(UNIX_EPOCH);
            (stem, files, oldest, has_png && has_json)
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(|(_, _, oldest, _)| *oldest);

    for (stem, files, _, complete) in entries {
        if stem == protected_stem || (complete && cache_size <= QICUT_THUMBNAIL_CACHE_MAX_BYTES) {
            continue;
        }
        for (path, size, _) in files {
            if fs::remove_file(path).is_ok() {
                cache_size = cache_size.saturating_sub(size);
            }
        }
    }
}

fn qicut_is_thumbnail_cache_stem(stem: &str) -> bool {
    stem.strip_prefix("QiCut-Thumbnail-")
        .is_some_and(|key| key.len() == 16 && key.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn qicut_cache_digest(record: &[u8]) -> u64 {
    let mut digest = 0xcbf29ce484222325_u64;
    for byte in record {
        digest ^= u64::from(*byte);
        digest = digest.wrapping_mul(0x100000001b3);
    }
    digest
}

fn qicut_waveform_point_count(duration_us: u64, bins_per_second: u32) -> usize {
    (u128::from(duration_us) * u128::from(bins_per_second)).div_ceil(1_000_000) as usize
}

fn qicut_waveform_points_from_pcm(
    pcm: &[u8],
    start_us: u64,
    end_us: u64,
    bins_per_second: u32,
    sample_rate_hz: u32,
) -> Result<Vec<QiCutWaveformPoint>, QiCutRenderError> {
    if pcm.is_empty()
        || !pcm.len().is_multiple_of(2)
        || !sample_rate_hz.is_multiple_of(bins_per_second)
    {
        return Err(QiCutRenderError::WaveformPcmInvalid);
    }
    let sample_count = pcm.len() / 2;
    let samples_per_bin = (sample_rate_hz / bins_per_second) as usize;
    let requested_duration_us = end_us - start_us;
    let expected_points = qicut_waveform_point_count(requested_duration_us, bins_per_second);
    let available_points = sample_count.div_ceil(samples_per_bin);
    if available_points < expected_points {
        return Err(QiCutRenderError::WaveformPcmInvalid);
    }

    let mut points = Vec::with_capacity(expected_points);
    for index in 0..expected_points {
        let first_sample = index * samples_per_bin;
        let last_sample = ((index + 1) * samples_per_bin).min(sample_count);
        let mut minimum = 1.0_f32;
        let mut maximum = -1.0_f32;
        let mut square_sum = 0.0_f64;
        let mut count = 0_usize;
        for sample_index in first_sample..last_sample {
            let byte_index = sample_index * 2;
            let sample =
                i16::from_le_bytes([pcm[byte_index], pcm[byte_index + 1]]) as f32 / 32_768.0;
            minimum = minimum.min(sample);
            maximum = maximum.max(sample);
            square_sum += f64::from(sample) * f64::from(sample);
            count += 1;
        }
        if count == 0 {
            return Err(QiCutRenderError::WaveformPcmInvalid);
        }
        let bin_start_offset =
            (u128::from(index as u64) * 1_000_000 / u128::from(bins_per_second)) as u64;
        let bin_end_offset =
            (u128::from(index as u64 + 1) * 1_000_000 / u128::from(bins_per_second)) as u64;
        let point_start_us = start_us.saturating_add(bin_start_offset);
        let point_end_us = end_us.min(start_us.saturating_add(bin_end_offset));
        points.push(QiCutWaveformPoint {
            start_us: point_start_us,
            end_us: point_end_us,
            min_amplitude: minimum,
            max_amplitude: maximum,
            rms_amplitude: (square_sum / count as f64).sqrt() as f32,
        });
    }
    Ok(points)
}

fn qicut_waveform_points_are_valid(
    points: &[QiCutWaveformPoint],
    start_us: u64,
    end_us: u64,
) -> bool {
    if points
        .first()
        .is_none_or(|point| point.start_us != start_us)
        || points.last().is_none_or(|point| point.end_us != end_us)
        || points
            .windows(2)
            .any(|window| window[0].end_us != window[1].start_us)
    {
        return false;
    }
    let mut previous_end_us = start_us;
    points.iter().all(|point| {
        let valid = point.start_us >= previous_end_us
            && point.end_us > point.start_us
            && point.end_us <= end_us
            && point.min_amplitude.is_finite()
            && point.max_amplitude.is_finite()
            && point.rms_amplitude.is_finite()
            && (-1.0..=1.0).contains(&point.min_amplitude)
            && (-1.0..=1.0).contains(&point.max_amplitude)
            && (0.0..=1.0).contains(&point.rms_amplitude)
            && point.min_amplitude <= point.max_amplitude;
        previous_end_us = point.end_us;
        valid
    })
}

fn qicut_waveform_cache_name_is_valid(name: &str) -> bool {
    name.strip_prefix("QiCut-Waveform-")
        .and_then(|stem| stem.strip_suffix(".json"))
        .is_some_and(|key| key.len() == 16 && key.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn qicut_prune_waveform_cache(cache_directory: &Path, protected_file_name: &str) {
    let Ok(directory) = fs::read_dir(cache_directory) else {
        return;
    };
    let mut cache_files = Vec::<(PathBuf, String, u64, SystemTime)>::new();
    let mut cache_size = 0_u64;
    for entry in directory.flatten() {
        let path = entry.path();
        let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !qicut_waveform_cache_name_is_valid(&file_name) {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            continue;
        }
        cache_size = cache_size.saturating_add(metadata.len());
        cache_files.push((
            path,
            file_name,
            metadata.len(),
            metadata.modified().unwrap_or(UNIX_EPOCH),
        ));
    }
    cache_files.sort_by_key(|(_, _, _, modified)| *modified);
    for (path, file_name, size, _) in cache_files {
        if file_name == protected_file_name || cache_size <= QICUT_WAVEFORM_CACHE_MAX_BYTES {
            continue;
        }
        if fs::remove_file(path).is_ok() {
            cache_size = cache_size.saturating_sub(size);
        }
    }
}

fn qicut_verify_png_signature(file: &mut fs::File) -> Result<(), QiCutRenderError> {
    file.seek(SeekFrom::Start(0))?;
    let mut signature = [0_u8; 8];
    file.read_exact(&mut signature)?;
    if signature != [137, 80, 78, 71, 13, 10, 26, 10] {
        return Err(QiCutRenderError::Media(
            "FFmpeg thumbnail output did not have a PNG signature".to_owned(),
        ));
    }
    Ok(())
}

async fn qicut_valid_cached_png(path: &Path) -> Result<Option<u64>, QiCutRenderError> {
    let metadata = match tokio::fs::symlink_metadata(path).await {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => metadata,
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(QiCutRenderError::Io(error)),
    };
    if !(8..=QICUT_THUMBNAIL_MAX_BYTES).contains(&metadata.len()) {
        return Ok(None);
    }
    let mut file = tokio::fs::File::open(path).await?;
    let mut signature = [0_u8; 8];
    match file.read_exact(&mut signature).await {
        Ok(_) if signature == [137, 80, 78, 71, 13, 10, 26, 10] => Ok(Some(metadata.len())),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(None),
        Err(error) => Err(QiCutRenderError::Io(error)),
    }
}

async fn qicut_read_thumbnail_record(path: &Path) -> Result<Option<Vec<u8>>, QiCutRenderError> {
    qicut_read_bounded_cache_file(path, QICUT_THUMBNAIL_RECORD_MAX_BYTES).await
}

async fn qicut_read_bounded_cache_file(
    path: &Path,
    max_bytes: u64,
) -> Result<Option<Vec<u8>>, QiCutRenderError> {
    let metadata = match tokio::fs::symlink_metadata(path).await {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => metadata,
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(QiCutRenderError::Io(error)),
    };
    if metadata.len() > max_bytes {
        return Ok(None);
    }
    let file = tokio::fs::File::open(path).await?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(max_bytes + 1).read_to_end(&mut bytes).await?;
    if bytes.len() as u64 > max_bytes {
        return Ok(None);
    }
    Ok(Some(bytes))
}

fn qicut_process_error(status: std::process::ExitStatus, stderr: &[u8]) -> QiCutRenderError {
    let stderr = String::from_utf8_lossy(stderr);
    let stderr_tail = stderr
        .lines()
        .rev()
        .take(20)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");
    QiCutRenderError::ProcessFailed {
        status: status.code().map_or_else(
            || "terminated by signal".to_owned(),
            |code| code.to_string(),
        ),
        stderr: stderr_tail,
    }
}

fn qicut_audio_filter(
    input: usize,
    stream: u32,
    clip: &QiCutClip,
    audio_index: usize,
    schedule: QiCutAudioSchedule,
) -> String {
    let mut filter = format!(
        "[{input}:{stream}]atrim=start={source_in}:end={source_out},asetpts=PTS-STARTPTS",
        source_in = qicut_seconds(clip.source_in_us),
        source_out = qicut_seconds(clip.source_out_us),
    );
    for factor in qicut_atempo_factors(schedule.playback_rate) {
        filter.push_str(&format!(",atempo={factor:.8}"));
    }
    if clip.audio_fade_in_us > 0 || clip.audio_fade_out_us > 0 {
        let origin_duration_us = if clip.audio_fade_origin_duration_us == 0 {
            schedule.timeline_duration_us
        } else {
            clip.audio_fade_origin_duration_us
        };
        let local_time = format!("(t+{})", qicut_seconds(clip.audio_fade_offset_us));
        let mut envelope = Vec::new();
        if clip.audio_fade_in_us > 0 {
            let fade_in = qicut_seconds(clip.audio_fade_in_us);
            envelope.push(format!(
                "if(lt({local_time},{fade_in}),max(0,{local_time}/{fade_in}),1)"
            ));
        }
        if clip.audio_fade_out_us > 0 {
            let fade_out = qicut_seconds(clip.audio_fade_out_us);
            let fade_start = qicut_seconds(origin_duration_us - clip.audio_fade_out_us);
            let origin_duration = qicut_seconds(origin_duration_us);
            envelope.push(format!(
                "if(gt({local_time},{fade_start}),max(0,({origin_duration}-{local_time})/{fade_out}),1)"
            ));
        }
        let expression = format!("{}*{}", clip.audio_gain, envelope.join("*"));
        filter.push_str(&format!(
            ",volume='{}':eval=frame",
            qicut_escape_filter_expression(&expression)
        ));
    } else {
        filter.push_str(&format!(",volume={:.6}", clip.audio_gain));
    }
    let delay_samples =
        u128::from(schedule.timeline_start_us) * u128::from(schedule.sample_rate_hz) / 1_000_000;
    filter.push_str(&format!(
        ",adelay=delays={delay_samples}S:all=1[a{audio_index}]"
    ));
    filter
}

fn qicut_visual_geometry(
    clip: &QiCutClip,
    sequence: &QiCutSequence,
    source_width: u32,
    source_height: u32,
    lut_paths: &HashMap<String, PathBuf>,
    sample_offset_seconds: f64,
    filter_timing: QiCutAnimatedFilterTiming,
) -> Result<QiCutVisualGeometry, QiCutRenderError> {
    let visual = &clip.visual;
    let (width, height) = match (visual.width_px, visual.height_px) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (
            width,
            qicut_bounded_dimension(
                f64::from(width) * f64::from(source_height) / f64::from(source_width),
            ),
        ),
        (None, Some(height)) => (
            qicut_bounded_dimension(
                f64::from(height) * f64::from(source_width) / f64::from(source_height),
            ),
            height,
        ),
        (None, None) => (sequence.width, sequence.height),
    };

    let blur_track =
        qicut_animated_filter_track(&clip.animations, QiCutAnimatedProperty::FilterBlurPx);
    let glow_track =
        qicut_animated_filter_track(&clip.animations, QiCutAnimatedProperty::FilterGlowPx);
    let static_glow_max = visual
        .effects
        .iter()
        .filter_map(|effect| match effect {
            QiCutEffect::CssGlow { sigma_px } if *sigma_px > 0.0 => {
                Some((sigma_px * 4.0).ceil() as u32)
            }
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let glow_radius_max = glow_track
        .map(qicut_scalar_track_max)
        .unwrap_or(static_glow_max as f64 / 4.0);
    let glow_padding = (glow_radius_max * 4.0).ceil() as u32;
    let render_width = width
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= 16_384)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "CSS glow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;
    let render_height = height
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= 16_384)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "CSS glow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;

    let fit_filter = match visual.fit {
        QiCutObjectFit::Contain => format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black@0"
        ),
        QiCutObjectFit::Cover => format!(
            "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}"
        ),
        QiCutObjectFit::Fill => format!("scale={width}:{height}"),
    };

    let mut filters = vec![QiCutVisualFilter::Chain(fit_filter)];
    filters.extend(
        qicut_color_adjust_filters(&visual.color_adjust)
            .into_iter()
            .map(QiCutVisualFilter::Chain),
    );
    let mut glow_padding_inserted = false;
    let mut glow_effect_seen = false;
    let mut blur_effect_seen = false;
    let effect_time = format!("(t+{})", qicut_seconds(clip.animation_offset_us));
    let blur_effect_count = visual
        .effects
        .iter()
        .filter(|effect| matches!(effect, QiCutEffect::GaussianBlur { .. }))
        .count()
        .max(1) as u128;
    let glow_effect_count = visual
        .effects
        .iter()
        .filter(|effect| matches!(effect, QiCutEffect::CssGlow { .. }))
        .count()
        .max(1) as u128;
    let blur_stage_count = blur_track
        .filter(|track| qicut_scalar_track_max(track) > 0.0)
        .map_or(0, |_| blur_effect_count);
    let glow_stage_count = glow_track
        .filter(|track| qicut_scalar_track_max(track) > 0.0)
        .map_or(0, |_| glow_effect_count);
    let filter_stage_count = (blur_stage_count + glow_stage_count).max(1);
    let filter_command_budget = QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS
        / u128::from(filter_timing.graph_multiplicity.max(1))
        / filter_stage_count;
    for effect in &visual.effects {
        if let QiCutEffect::GaussianBlur { sigma_px } = effect {
            blur_effect_seen = true;
            if let Some(track) = blur_track.filter(|track| qicut_scalar_track_max(track) > 0.0) {
                filters.push(QiCutVisualFilter::AnimatedGaussianBlur {
                    sigma_px: qicut_scalar_track_initial(track, clip.animation_offset_us),
                    commands: qicut_filter_animation_commands(
                        track,
                        clip.animation_offset_us,
                        filter_timing.duration_us,
                        filter_timing.frame_rate,
                        &clip.id,
                        filter_command_budget,
                    )?,
                });
            } else if blur_track.is_none() && *sigma_px > 0.0 {
                filters.push(QiCutVisualFilter::Chain(format!(
                    "gblur=sigma={}",
                    qicut_decimal(*sigma_px)
                )));
            }
            continue;
        }
        if let QiCutEffect::CssGlow { sigma_px } = effect {
            glow_effect_seen = true;
            let animated_max = glow_track.map(qicut_scalar_track_max);
            if animated_max.unwrap_or(*sigma_px) > 0.0 {
                if !glow_padding_inserted {
                    filters.push(QiCutVisualFilter::Chain(format!(
                        "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
                    )));
                    glow_padding_inserted = true;
                }
                filters.push(QiCutVisualFilter::CssGlow {
                    sigma_px: glow_track
                        .map(|track| qicut_scalar_track_initial(track, clip.animation_offset_us))
                        .unwrap_or(*sigma_px),
                    commands: match glow_track {
                        Some(track) => qicut_filter_animation_commands(
                            track,
                            clip.animation_offset_us,
                            filter_timing.duration_us,
                            filter_timing.frame_rate,
                            &clip.id,
                            filter_command_budget,
                        )?,
                        None => Vec::new(),
                    },
                    width: render_width,
                    height: render_height,
                });
            }
            continue;
        }
        if let QiCutEffect::BoxBlur { radius_px } = effect {
            let maximum_radius = f64::from(width.min(height)) / 4.0;
            if *radius_px > maximum_radius {
                return Err(QiCutRenderError::InvalidEffect {
                    clip_id: clip.id.clone(),
                    message: format!(
                        "box blur radius {radius_px} exceeds {maximum_radius:.2} px for the fitted clip size {width}x{height}"
                    ),
                });
            }
        }
        let filter = if let Some(animated) =
            qicut_animated_filter_for_effect(effect, &clip.animations, &effect_time)
        {
            Some(animated)
        } else {
            match effect {
                QiCutEffect::Brightness { value } => {
                    Some(format!("eq=brightness={}", qicut_decimal(*value)))
                }
                QiCutEffect::Contrast { value } => {
                    Some(format!("eq=contrast={}", qicut_decimal(*value)))
                }
                QiCutEffect::Saturation { value } => {
                    Some(format!("eq=saturation={}", qicut_decimal(*value)))
                }
                QiCutEffect::Gamma { value } => Some(format!("eq=gamma={}", qicut_decimal(*value))),
                QiCutEffect::Hue { degrees } => Some(format!("hue=h={}", qicut_decimal(*degrees))),
                QiCutEffect::BoxBlur { radius_px } if *radius_px == 0.0 => None,
                QiCutEffect::BoxBlur { radius_px } => Some(format!(
                    "boxblur=luma_radius={radius}:luma_power=1:chroma_radius={radius}:chroma_power=1:alpha_radius={radius}:alpha_power=1",
                    radius = qicut_decimal(*radius_px)
                )),
                QiCutEffect::GaussianBlur { .. } => None,
                QiCutEffect::FilterBrightness { factor } => Some(qicut_filter_animation(
                    QiCutAnimatedProperty::FilterBrightness,
                    &qicut_decimal(*factor),
                )),
                QiCutEffect::FilterContrast { factor } => Some(qicut_filter_animation(
                    QiCutAnimatedProperty::FilterContrast,
                    &qicut_decimal(*factor),
                )),
                QiCutEffect::FilterSaturation { factor } => Some(qicut_filter_animation(
                    QiCutAnimatedProperty::FilterSaturation,
                    &qicut_decimal(*factor),
                )),
                QiCutEffect::FilterGrayscale { amount } => Some(qicut_filter_animation(
                    QiCutAnimatedProperty::FilterGrayscale,
                    &qicut_decimal(*amount),
                )),
                QiCutEffect::FilterInvert { amount } => Some(qicut_filter_animation(
                    QiCutAnimatedProperty::FilterInvert,
                    &qicut_decimal(*amount),
                )),
                QiCutEffect::CssGlow { .. } => None,
                QiCutEffect::Lut3d { lut_id } => {
                    let path =
                        lut_paths
                            .get(lut_id)
                            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                                clip_id: clip.id.clone(),
                                message: format!("3D LUT {lut_id} was not prepared for rendering"),
                            })?;
                    Some(format!(
                        "lut3d=file='{}':interp=tetrahedral",
                        qicut_escape_filter_option(&path.to_string_lossy())
                    ))
                }
            }
        };
        if let Some(filter) = filter {
            filters.push(QiCutVisualFilter::Chain(filter));
        }
    }
    if !blur_effect_seen
        && let Some(track) = blur_track.filter(|track| qicut_scalar_track_max(track) > 0.0)
    {
        filters.push(QiCutVisualFilter::AnimatedGaussianBlur {
            sigma_px: qicut_scalar_track_initial(track, clip.animation_offset_us),
            commands: qicut_filter_animation_commands(
                track,
                clip.animation_offset_us,
                filter_timing.duration_us,
                filter_timing.frame_rate,
                &clip.id,
                filter_command_budget,
            )?,
        });
    }
    if !glow_effect_seen
        && let Some(track) = glow_track.filter(|track| qicut_scalar_track_max(track) > 0.0)
    {
        if !glow_padding_inserted {
            filters.push(QiCutVisualFilter::Chain(format!(
                "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
            )));
        }
        filters.push(QiCutVisualFilter::CssGlow {
            sigma_px: qicut_scalar_track_initial(track, clip.animation_offset_us),
            commands: qicut_filter_animation_commands(
                track,
                clip.animation_offset_us,
                filter_timing.duration_us,
                filter_timing.frame_rate,
                &clip.id,
                filter_command_budget,
            )?,
            width: render_width,
            height: render_height,
        });
    }
    filters.extend(
        qicut_animated_filter_tracks(&clip.animations, &effect_time, &visual.effects)
            .into_iter()
            .map(QiCutVisualFilter::Chain),
    );
    filters.push(QiCutVisualFilter::Chain("format=rgba".to_owned()));
    if [
        visual.crop.top_percent,
        visual.crop.right_percent,
        visual.crop.bottom_percent,
        visual.crop.left_percent,
    ]
    .into_iter()
    .any(|percent| percent != 0.0)
    {
        filters.push(QiCutVisualFilter::Chain(
            qicut_clip_crop_filter_with_padding(visual.crop, width, height, glow_padding),
        ));
    }

    let transform_time = format!("(t+{})", qicut_seconds(clip.animation_offset_us));
    let (rotation_offset_x, rotation_offset_y) = if let Some((transform, offset_x, offset_y)) =
        qicut_animated_visual_transform(
            &clip.id,
            &clip.animations,
            visual.rotation_deg,
            render_width,
            render_height,
            &transform_time,
        )? {
        filters.extend(transform.into_iter().map(QiCutVisualFilter::Chain));
        (offset_x, offset_y)
    } else {
        let angle = visual.rotation_deg.to_radians();
        let rotated_width = (f64::from(render_width) * angle.cos().abs()
            + f64::from(render_height) * angle.sin().abs())
        .ceil()
        .max(1.0);
        let rotated_height = (f64::from(render_width) * angle.sin().abs()
            + f64::from(render_height) * angle.cos().abs())
        .ceil()
        .max(1.0);
        if rotated_width > 16_384.0 || rotated_height > 16_384.0 {
            return Err(QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: "rotated clip dimensions exceed the 16384-pixel render bound".to_owned(),
            });
        }
        if visual.rotation_deg.rem_euclid(360.0) == 0.0 {
            (0.0, 0.0)
        } else {
            filters.push(QiCutVisualFilter::Chain(format!(
                "rotate={angle:.12}:ow={rotated_width:.0}:oh={rotated_height:.0}:c=black@0"
            )));
            (
                -(rotated_width - f64::from(render_width)) / 2.0,
                -(rotated_height - f64::from(render_height)) / 2.0,
            )
        }
    };
    let position_track = clip
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Position);
    let position_time = format!(
        "(t+({})-{}+{})",
        qicut_signed_seconds(sample_offset_seconds),
        qicut_seconds(clip.start_us),
        qicut_seconds(clip.animation_offset_us)
    );
    let position_x = position_track.and_then(|track| {
        qicut_animation_expression(track, &position_time, QiCutAnimationComponent::X)
    });
    let position_y = position_track.and_then(|track| {
        qicut_animation_expression(track, &position_time, QiCutAnimationComponent::Y)
    });
    let position_x = position_x.map(|value| format!("({value})-{glow_padding}"));
    let position_y = position_y.map(|value| format!("({value})-{glow_padding}"));
    let anchor_offset = qicut_anchor_offset_expressions(
        visual.anchor,
        &clip.animations,
        visual.rotation_deg,
        &transform_time,
    );
    let overlay_x = qicut_overlay_coordinate(
        position_x.as_deref(),
        visual.x_px - f64::from(glow_padding),
        rotation_offset_x,
        anchor_offset.as_ref().map(|(x, _)| x.as_str()),
    );
    let overlay_y = qicut_overlay_coordinate(
        position_y.as_deref(),
        visual.y_px - f64::from(glow_padding),
        rotation_offset_y,
        anchor_offset.as_ref().map(|(_, y)| y.as_str()),
    );

    let opacity_track = clip
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Opacity);
    let animated_opacity = opacity_track.and_then(|track| {
        qicut_animation_expression(
            track,
            &format!("(t+{})", qicut_seconds(clip.animation_offset_us)),
            QiCutAnimationComponent::Scalar,
        )
    });
    if let Some(opacity) = animated_opacity {
        filters.push(QiCutVisualFilter::Chain(qicut_escape_filter_expression(
            &format!("geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='alpha(X,Y)*({opacity})'",),
        )));
    } else if visual.opacity < 1.0 {
        filters.push(QiCutVisualFilter::Chain(format!(
            "colorchannelmixer=aa={:.6}",
            visual.opacity
        )));
    }
    Ok(QiCutVisualGeometry {
        filters,
        overlay_x,
        overlay_y,
    })
}

fn qicut_visual_filter_graph(
    source_label: &str,
    input_chain: &str,
    filters: &[QiCutVisualFilter],
    output_chain: &str,
    output_label: &str,
    graph_id: &str,
    frame_rate: &str,
) -> String {
    let mut graph = format!("{source_label}{input_chain}");
    let mut active_label = None;
    for (step_index, filter) in filters.iter().enumerate() {
        match filter {
            QiCutVisualFilter::Chain(filter) => {
                if let Some(label) = active_label.take() {
                    graph.push_str(&format!(";[{label}]{filter}"));
                } else {
                    graph.push(',');
                    graph.push_str(filter);
                }
            }
            QiCutVisualFilter::AnimatedGaussianBlur { sigma_px, commands } => {
                let id = format!("{graph_id}_blur_{step_index}");
                let output = format!("{id}_out");
                let blur_filter = qicut_runtime_gblur_filter(&id, *sigma_px, commands);
                if let Some(label) = active_label.take() {
                    graph.push_str(&format!(";[{label}]{blur_filter}[{output}]"));
                } else {
                    graph.push(',');
                    graph.push_str(&blur_filter);
                    graph.push_str(&format!("[{output}]"));
                }
                active_label = Some(output);
            }
            QiCutVisualFilter::CssGlow {
                sigma_px,
                commands,
                width,
                height,
            } => {
                // CSS drop-shadow needs a blurred alpha mask composited behind the untouched image.
                let id = format!("{graph_id}_glow_{step_index}");
                let source = format!("{id}_source");
                let alpha_source = format!("{id}_alpha_source");
                let alpha = format!("{id}_alpha");
                let white = format!("{id}_white");
                let shadow = format!("{id}_shadow");
                let output = format!("{id}_out");
                let animated_blur =
                    qicut_runtime_gblur_filter(&format!("{id}_blur"), *sigma_px, commands);
                if let Some(label) = active_label.take() {
                    graph.push_str(&format!(
                        ";[{label}]format=rgba,split=2[{source}][{alpha_source}]"
                    ));
                } else {
                    graph.push_str(&format!(",format=rgba,split=2[{source}][{alpha_source}]"));
                }
                graph.push_str(&format!(
                    ";[{alpha_source}]alphaextract,format=gray,{animated_blur}[{alpha}];color=c=white:s={width}x{height}:r={frame_rate},format=rgb24[{white}];[{white}][{alpha}]alphamerge,colorchannelmixer=aa=0.85[{shadow}];[{shadow}][{source}]overlay=x=0:y=0:eof_action=pass:shortest=1:format=auto[{output}]",
                ));
                active_label = Some(output);
            }
        }
    }
    if let Some(label) = active_label {
        graph.push_str(&format!(";[{label}]{output_chain}[{output_label}]"));
    } else {
        graph.push(',');
        graph.push_str(output_chain);
        graph.push_str(&format!("[{output_label}]"));
    }
    graph
}

fn qicut_runtime_gblur_filter(
    instance_id: &str,
    sigma_px: f64,
    commands: &[(String, f64)],
) -> String {
    let blur_filter = format!("gblur@{instance_id}");
    if commands.is_empty() {
        return format!("{blur_filter}=sigma={}", qicut_decimal(sigma_px));
    }
    let command_list = commands
        .iter()
        .map(|(at, sigma)| format!("{at} {blur_filter} sigma {}", qicut_decimal(*sigma)))
        .collect::<Vec<_>>()
        .join(";");
    format!(
        "sendcmd=c='{command_list}',{blur_filter}=sigma={}",
        qicut_decimal(sigma_px)
    )
}

fn qicut_animated_filter_track(
    animations: &[QiCutAnimationTrack],
    property: QiCutAnimatedProperty,
) -> Option<&QiCutAnimationTrack> {
    animations
        .iter()
        .find(|track| track.property == property && !track.keyframes.is_empty())
}

fn qicut_scalar_track_max(track: &QiCutAnimationTrack) -> f64 {
    track
        .keyframes
        .iter()
        .filter_map(|keyframe| match &keyframe.value {
            QiCutValue::Scalar { value } => Some(*value),
            _ => None,
        })
        .fold(0.0_f64, f64::max)
}

fn qicut_scalar_track_initial(track: &QiCutAnimationTrack, animation_offset_us: u64) -> f64 {
    track
        .sample(animation_offset_us)
        .and_then(|value| match value {
            QiCutValue::Scalar { value } => Some(value),
            _ => None,
        })
        .unwrap_or(0.0)
}

fn qicut_filter_animation_commands(
    track: &QiCutAnimationTrack,
    animation_offset_us: u64,
    duration_us: u64,
    frame_rate: QiCutRational,
    object_id: &str,
    max_commands: u128,
) -> Result<Vec<(String, f64)>, QiCutRenderError> {
    if frame_rate.numerator == 0 || frame_rate.denominator == 0 {
        return Err(QiCutRenderError::InvalidFrameRate);
    }
    let frames_numerator = u128::from(duration_us)
        .checked_mul(u128::from(frame_rate.numerator))
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: object_id.to_owned(),
            message: "animated CSS filter frame schedule exceeds the supported time range"
                .to_owned(),
        })?;
    let frames_denominator = 1_000_000_u128 * u128::from(frame_rate.denominator);
    let frame_count =
        frames_numerator.saturating_add(frames_denominator.saturating_sub(1)) / frames_denominator;
    if frame_count.saturating_sub(1) > max_commands {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: object_id.to_owned(),
            message: format!(
                "animated CSS filter exceeds its {max_commands}-command render budget"
            ),
        });
    }
    let mut commands = Vec::with_capacity(frame_count.saturating_sub(1) as usize);
    let mut previous = qicut_decimal(qicut_scalar_track_initial(track, animation_offset_us));
    for frame_index in 1..frame_count {
        let frame_time_numerator = frame_index
            .saturating_mul(u128::from(frame_rate.denominator))
            .saturating_mul(1_000_000);
        let frame_delta_us = frame_time_numerator / u128::from(frame_rate.numerator);
        let Ok(frame_delta_us) = u64::try_from(frame_delta_us) else {
            return Err(QiCutRenderError::InvalidEffect {
                clip_id: object_id.to_owned(),
                message: "animated CSS filter frame timestamp exceeds the supported time range"
                    .to_owned(),
            });
        };
        let animation_time_us = animation_offset_us.saturating_add(frame_delta_us);
        let value = qicut_scalar_track_initial(track, animation_time_us);
        let formatted_value = qicut_decimal(value);
        if formatted_value != previous {
            commands.push((qicut_seconds(frame_delta_us), value));
            previous = formatted_value;
        }
    }
    Ok(commands)
}

fn qicut_animated_filter_for_effect(
    effect: &QiCutEffect,
    animations: &[QiCutAnimationTrack],
    time: &str,
) -> Option<String> {
    let property = match effect {
        QiCutEffect::Hue { .. } => QiCutAnimatedProperty::FilterHueDeg,
        QiCutEffect::FilterBrightness { .. } => QiCutAnimatedProperty::FilterBrightness,
        QiCutEffect::FilterContrast { .. } => QiCutAnimatedProperty::FilterContrast,
        QiCutEffect::FilterSaturation { .. } => QiCutAnimatedProperty::FilterSaturation,
        QiCutEffect::FilterGrayscale { .. } => QiCutAnimatedProperty::FilterGrayscale,
        QiCutEffect::FilterInvert { .. } => QiCutAnimatedProperty::FilterInvert,
        _ => return None,
    };
    let track = animations.iter().find(|track| track.property == property)?;
    let value = qicut_animation_expression(track, time, QiCutAnimationComponent::Scalar)?;
    Some(qicut_filter_animation(property, &value))
}

fn qicut_animated_filter_tracks(
    animations: &[QiCutAnimationTrack],
    time: &str,
    effects: &[QiCutEffect],
) -> Vec<String> {
    animations
        .iter()
        .filter_map(|track| {
            if !matches!(
                track.property,
                QiCutAnimatedProperty::FilterBrightness
                    | QiCutAnimatedProperty::FilterContrast
                    | QiCutAnimatedProperty::FilterSaturation
                    | QiCutAnimatedProperty::FilterHueDeg
                    | QiCutAnimatedProperty::FilterGrayscale
                    | QiCutAnimatedProperty::FilterInvert
            ) || effects
                .iter()
                .any(|effect| qicut_filter_property_for_effect(effect) == Some(track.property))
            {
                return None;
            }
            let value = qicut_animation_expression(track, time, QiCutAnimationComponent::Scalar)?;
            Some(qicut_filter_animation(track.property, &value))
        })
        .collect()
}

fn qicut_filter_property_for_effect(effect: &QiCutEffect) -> Option<QiCutAnimatedProperty> {
    Some(match effect {
        QiCutEffect::Hue { .. } => QiCutAnimatedProperty::FilterHueDeg,
        QiCutEffect::FilterBrightness { .. } => QiCutAnimatedProperty::FilterBrightness,
        QiCutEffect::FilterContrast { .. } => QiCutAnimatedProperty::FilterContrast,
        QiCutEffect::FilterSaturation { .. } => QiCutAnimatedProperty::FilterSaturation,
        QiCutEffect::FilterGrayscale { .. } => QiCutAnimatedProperty::FilterGrayscale,
        QiCutEffect::FilterInvert { .. } => QiCutAnimatedProperty::FilterInvert,
        _ => return None,
    })
}

fn qicut_filter_animation(property: QiCutAnimatedProperty, value: &str) -> String {
    let red = "r(X,Y)";
    let green = "g(X,Y)";
    let blue = "b(X,Y)";
    match property {
        QiCutAnimatedProperty::FilterBrightness => qicut_geq_rgb_filter(
            &format!("clip({red}*({value}),0,255)"),
            &format!("clip({green}*({value}),0,255)"),
            &format!("clip({blue}*({value}),0,255)"),
        ),
        QiCutAnimatedProperty::FilterContrast => qicut_geq_rgb_filter(
            &format!("clip(({red}-127.5)*({value})+127.5,0,255)"),
            &format!("clip(({green}-127.5)*({value})+127.5,0,255)"),
            &format!("clip(({blue}-127.5)*({value})+127.5,0,255)"),
        ),
        QiCutAnimatedProperty::FilterSaturation => qicut_css_saturation_filter(value),
        QiCutAnimatedProperty::FilterHueDeg => {
            let angle = format!("(({value})*PI/180)");
            let cosine = format!("cos({angle})");
            let sine = format!("sin({angle})");
            qicut_geq_rgb_filter(
                &format!(
                    "clip({red}*(0.213+{cosine}*0.787-{sine}*0.213)+{green}*(0.715-{cosine}*0.715-{sine}*0.715)+{blue}*(0.072-{cosine}*0.072+{sine}*0.928),0,255)"
                ),
                &format!(
                    "clip({red}*(0.213-{cosine}*0.213+{sine}*0.143)+{green}*(0.715+{cosine}*0.285+{sine}*0.140)+{blue}*(0.072-{cosine}*0.072-{sine}*0.283),0,255)"
                ),
                &format!(
                    "clip({red}*(0.213-{cosine}*0.213-{sine}*0.787)+{green}*(0.715-{cosine}*0.715+{sine}*0.715)+{blue}*(0.072+{cosine}*0.928+{sine}*0.072),0,255)"
                ),
            )
        }
        QiCutAnimatedProperty::FilterGrayscale => {
            qicut_css_saturation_filter(&format!("(1-({value}))"))
        }
        QiCutAnimatedProperty::FilterInvert => qicut_geq_rgb_filter(
            &format!("clip({red}*(1-2*({value}))+255*({value}),0,255)"),
            &format!("clip({green}*(1-2*({value}))+255*({value}),0,255)"),
            &format!("clip({blue}*(1-2*({value}))+255*({value}),0,255)"),
        ),
        _ => "null".to_owned(),
    }
}

fn qicut_css_saturation_filter(amount: &str) -> String {
    let red = "r(X,Y)";
    let green = "g(X,Y)";
    let blue = "b(X,Y)";
    let remainder = format!("(1-({amount}))");
    qicut_geq_rgb_filter(
        &format!(
            "clip({red}*(0.2126+0.7874*({amount}))+{green}*(0.7152*{remainder})+{blue}*(0.0722*{remainder}),0,255)"
        ),
        &format!(
            "clip({red}*(0.2126*{remainder})+{green}*(0.7152+0.2848*({amount}))+{blue}*(0.0722*{remainder}),0,255)"
        ),
        &format!(
            "clip({red}*(0.2126*{remainder})+{green}*(0.7152*{remainder})+{blue}*(0.0722+0.9278*({amount})),0,255)"
        ),
    )
}

fn qicut_geq_rgb_filter(red: &str, green: &str, blue: &str) -> String {
    format!(
        "geq=r='{}':g='{}':b='{}':a='alpha(X,Y)'",
        qicut_escape_filter_expression(red),
        qicut_escape_filter_expression(green),
        qicut_escape_filter_expression(blue),
    )
}

fn qicut_clip_crop_filter(crop: QiCutCrop, width: u32, height: u32) -> String {
    let left = qicut_decimal(f64::from(width) * crop.left_percent / 100.0);
    let right = qicut_decimal(f64::from(width) * (1.0 - crop.right_percent / 100.0));
    let top = qicut_decimal(f64::from(height) * crop.top_percent / 100.0);
    let bottom = qicut_decimal(f64::from(height) * (1.0 - crop.bottom_percent / 100.0));
    format!(
        "geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='alpha(X,Y)*max(0,min(X+1,{right})-max(X,{left}))*max(0,min(Y+1,{bottom})-max(Y,{top}))"
    )
}

fn qicut_clip_crop_filter_with_padding(
    crop: QiCutCrop,
    width: u32,
    height: u32,
    padding: u32,
) -> String {
    if padding == 0 {
        return qicut_clip_crop_filter(crop, width, height);
    }
    let left = qicut_decimal(f64::from(padding) + f64::from(width) * crop.left_percent / 100.0);
    let right =
        qicut_decimal(f64::from(padding) + f64::from(width) * (1.0 - crop.right_percent / 100.0));
    let top = qicut_decimal(f64::from(padding) + f64::from(height) * crop.top_percent / 100.0);
    let bottom =
        qicut_decimal(f64::from(padding) + f64::from(height) * (1.0 - crop.bottom_percent / 100.0));
    format!(
        "geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='alpha(X,Y)*max(0,min(X+1,{right})-max(X,{left}))*max(0,min(Y+1,{bottom})-max(Y,{top}))"
    )
}

#[derive(Clone, Copy)]
enum QiCutAnimationComponent {
    X,
    Y,
    Scalar,
}

fn qicut_animation_expression(
    track: &QiCutAnimationTrack,
    time: &str,
    component: QiCutAnimationComponent,
) -> Option<String> {
    let value = |value: &QiCutValue| match (component, value) {
        (QiCutAnimationComponent::X, QiCutValue::Vector2 { x, .. }) => Some(qicut_decimal(*x)),
        (QiCutAnimationComponent::Y, QiCutValue::Vector2 { y, .. }) => Some(qicut_decimal(*y)),
        (QiCutAnimationComponent::Scalar, QiCutValue::Scalar { value }) => {
            Some(format!("{value:.8}"))
        }
        _ => None,
    };
    let first = track.keyframes.first()?;
    let mut expression = value(&track.keyframes.last()?.value)?;
    for pair in track.keyframes.windows(2).rev() {
        let left = &pair[0];
        let right = &pair[1];
        let left_value = value(&left.value)?;
        let right_value = value(&right.value)?;
        let segment = match left.easing {
            qicut_project::QiCutEasing::Hold => left_value,
            qicut_project::QiCutEasing::Linear => {
                let start = qicut_seconds(left.at_us);
                let end = qicut_seconds(right.at_us);
                let progress = format!("(({time}-{start})/({end}-{start}))");
                format!("({left_value}+({right_value}-{left_value})*{progress})")
            }
            qicut_project::QiCutEasing::Bezier => {
                let start = qicut_seconds(left.at_us);
                let end = qicut_seconds(right.at_us);
                let progress = format!("(({time}-{start})/({end}-{start}))");
                let easing =
                    qicut_bezier_easing_expression(&progress, left.bezier.unwrap_or_default());
                format!("({left_value}+({right_value}-{left_value})*({easing}))")
            }
        };
        expression = format!(
            "if(lt({time},{}),{segment},{expression})",
            qicut_seconds(right.at_us)
        );
    }
    Some(format!(
        "if(lt({time},{}),{first_value},{expression})",
        qicut_seconds(first.at_us),
        first_value = value(&first.value)?,
    ))
}

fn qicut_bezier_easing_expression(progress: &str, curve: QiCutBezierCurve) -> String {
    const SEGMENTS: u32 = 32;
    let mut expression = format!("{:.8}", curve.sample(1.0));
    for index in (0..SEGMENTS).rev() {
        let start = f64::from(index) / f64::from(SEGMENTS);
        let end = f64::from(index + 1) / f64::from(SEGMENTS);
        let start_value = curve.sample(start);
        let end_value = curve.sample(end);
        let segment = format!(
            "({start_value:.8}+({end_value:.8}-{start_value:.8})*(({progress}-{start:.8})/{span:.8}))",
            span = end - start,
        );
        expression = format!("if(lt({progress},{end:.8}),{segment},{expression})");
    }
    expression
}

fn qicut_anchor_offset_expressions(
    anchor: QiCutTransformAnchor,
    animations: &[QiCutAnimationTrack],
    static_rotation_deg: f64,
    time: &str,
) -> Option<(String, String)> {
    let anchor_track = animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::Anchor && !track.keyframes.is_empty()
    });
    let scale_track = animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::Scale && !track.keyframes.is_empty()
    });
    let rotation_track = animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::RotationDeg && !track.keyframes.is_empty()
    });
    if scale_track.is_none()
        && rotation_track.is_none()
        && static_rotation_deg.rem_euclid(360.0) == 0.0
    {
        return None;
    }
    let anchor_x = anchor_track
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::X))
        .unwrap_or_else(|| qicut_decimal(anchor.x_offset_px));
    let anchor_y = anchor_track
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::Y))
        .unwrap_or_else(|| qicut_decimal(anchor.y_offset_px));
    if anchor_track.is_none() && anchor.x_offset_px == 0.0 && anchor.y_offset_px == 0.0 {
        return None;
    }
    let scale_x = scale_track
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::X))
        .unwrap_or_else(|| "1".to_owned());
    let scale_y = scale_track
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::Y))
        .unwrap_or_else(|| "1".to_owned());
    let angle = rotation_track
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::Scalar))
        .map(|degrees| format!("({degrees})*PI/180"))
        .unwrap_or_else(|| qicut_decimal(static_rotation_deg.to_radians()));
    Some((
        format!(
            "(1-({scale_x})*cos({angle}))*{}+({scale_y})*sin({angle})*{}",
            anchor_x, anchor_y,
        ),
        format!(
            "-({scale_x})*sin({angle})*{}+(1-({scale_y})*cos({angle}))*{}",
            anchor_x, anchor_y,
        ),
    ))
}

fn qicut_overlay_coordinate(
    animated_position: Option<&str>,
    static_position: f64,
    transform_offset: f64,
    anchor_offset: Option<&str>,
) -> String {
    if animated_position.is_none() && anchor_offset.is_none() {
        return qicut_decimal(static_position + transform_offset);
    }
    let position = animated_position.map_or_else(|| qicut_decimal(static_position), str::to_owned);
    let anchor = anchor_offset.unwrap_or("0");
    qicut_escape_filter_expression(&format!(
        "'({position})+{}+({anchor})'",
        qicut_decimal(transform_offset)
    ))
}

fn qicut_escape_filter_expression(expression: &str) -> String {
    expression.replace(',', "\\,")
}

fn qicut_bounded_dimension(dimension: f64) -> u32 {
    dimension.ceil().clamp(1.0, 16_384.0) as u32
}

fn qicut_decimal(value: f64) -> String {
    format!("{value:.3}")
}

fn qicut_atempo_factors(rate: QiCutRational) -> Vec<f64> {
    let mut factor = f64::from(rate.numerator) / f64::from(rate.denominator);
    let mut factors = Vec::new();
    while factor > 2.0 {
        factors.push(2.0);
        factor /= 2.0;
    }
    while factor < 0.5 {
        factors.push(0.5);
        factor /= 0.5;
    }
    factors.push(factor);
    factors
}

fn qicut_resolve_render_range(
    from_us: Option<u64>,
    to_us: Option<u64>,
    sequence_duration_us: u64,
) -> Result<(u64, u64), QiCutRenderError> {
    match (from_us, to_us) {
        (None, None) => Ok((0, sequence_duration_us)),
        (Some(_), Some(to_us)) if to_us > sequence_duration_us => {
            Err(QiCutRenderError::RenderRangeOutOfBounds {
                end_us: to_us,
                duration_us: sequence_duration_us,
            })
        }
        (Some(from_us), Some(to_us)) if from_us < to_us => Ok((from_us, to_us - from_us)),
        _ => Err(QiCutRenderError::InvalidRenderRange),
    }
}

fn qicut_resolve_motion_blur(
    frame_rate: QiCutRational,
    options: QiCutRenderOptions,
) -> Result<(u32, QiCutRational, Vec<f64>, f64), QiCutRenderError> {
    let shutter = options.shutter.unwrap_or(0.5);
    if !shutter.is_finite() || !(0.0..=1.0).contains(&shutter) {
        return Err(QiCutRenderError::InvalidMotionBlur);
    }
    let requested_samples = options
        .samples
        .unwrap_or(if options.motion_blur { 8 } else { 1 });
    if !(1..=64).contains(&requested_samples) {
        return Err(QiCutRenderError::InvalidMotionBlur);
    }
    let sample_count = if requested_samples == 1 || shutter == 0.0 {
        1
    } else {
        requested_samples
    };
    let sample_rate_numerator = frame_rate
        .numerator
        .checked_mul(sample_count)
        .ok_or(QiCutRenderError::InvalidMotionBlur)?;
    let sample_rate = QiCutRational {
        numerator: sample_rate_numerator,
        denominator: frame_rate.denominator,
    };
    let frame_rate_value = f64::from(frame_rate.numerator) / f64::from(frame_rate.denominator);
    let offsets = if sample_count == 1 {
        vec![0.0]
    } else {
        (0..sample_count)
            .map(|index| {
                (f64::from(index) / f64::from(sample_count) - 0.5) * shutter / frame_rate_value
            })
            .collect()
    };
    Ok((sample_count, sample_rate, offsets, shutter))
}

fn qicut_signed_seconds(seconds: f64) -> String {
    format!("{seconds:.9}")
}

fn qicut_valid_video_output(output_relative_path: &str, alpha: bool) -> bool {
    let output = output_relative_path.to_ascii_lowercase();
    if alpha {
        output.ends_with(".mov")
    } else {
        output.ends_with(".mp4")
    }
}

fn qicut_render_output_dimensions(
    sequence: &QiCutSequence,
    scale: Option<f64>,
    four_k: bool,
) -> Result<(u32, u32), QiCutRenderError> {
    let preserve_native_dimensions = scale.is_none() && !four_k;
    let scale = match scale {
        Some(scale) if scale.is_finite() && (0.1..=8.0).contains(&scale) => scale,
        Some(_) => return Err(QiCutRenderError::InvalidRenderScale),
        None if four_k => 3840.0 / f64::from(sequence.width),
        None => 1.0,
    };
    let (width, height) = if preserve_native_dimensions {
        (sequence.width, sequence.height)
    } else {
        (
            qicut_even_render_dimension(sequence.width, scale),
            qicut_even_render_dimension(sequence.height, scale),
        )
    };
    let minimum_dimension = if preserve_native_dimensions { 1 } else { 2 };
    if !(minimum_dimension..=QICUT_RENDER_MAX_OUTPUT_DIMENSION).contains(&width)
        || !(minimum_dimension..=QICUT_RENDER_MAX_OUTPUT_DIMENSION).contains(&height)
    {
        return Err(QiCutRenderError::RenderOutputOutOfBounds { width, height });
    }
    Ok((width, height))
}

fn qicut_even_render_dimension(dimension: u32, scale: f64) -> u32 {
    (f64::from(dimension) * scale)
        .round()
        .clamp(0.0, f64::from(u32::MAX)) as u32
        & !1
}

fn qicut_seconds(microseconds: u64) -> String {
    format!(
        "{}.{:06}",
        microseconds / 1_000_000,
        microseconds % 1_000_000
    )
}

fn qicut_rate(rate: QiCutRational) -> String {
    format!("{}/{}", rate.numerator, rate.denominator)
}
