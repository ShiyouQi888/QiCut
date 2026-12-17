//! QiCut source-aware video proxy cache generation and validation.

use std::{
    fs,
    fs::OpenOptions,
    path::{Path, PathBuf},
    process::Stdio,
    sync::OnceLock,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use qicut_core::QiCutProjectStore;
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe, QiCutVideoStream};
use qicut_project::{QiCutAsset, QiCutAssetKind, QiCutProject};
use serde::Serialize;
use tempfile::Builder;
use thiserror::Error;
use tokio::{sync::Semaphore, time::timeout};

use super::QiCutRenderError;

const QICUT_PROXY_SCHEMA_VERSION: u32 = 1;
const QICUT_PROXY_DEFAULT_SHORT_SIDE_PX: u32 = 720;
const QICUT_PROXY_MIN_SHORT_SIDE_PX: u32 = 360;
const QICUT_PROXY_MAX_SHORT_SIDE_PX: u32 = 1440;
const QICUT_PROXY_MAX_DIMENSION_PX: u32 = 16_384;
const QICUT_PROXY_MAX_SOURCE_PIXELS: u64 = 100_000_000;
const QICUT_PROXY_MAX_OUTPUT_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const QICUT_PROXY_CACHE_MAX_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const QICUT_PROXY_TIMEOUT: Duration = Duration::from_secs(7_200);
static QICUT_PROXY_CACHE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static QICUT_PROXY_SEMAPHORE: OnceLock<Semaphore> = OnceLock::new();

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProxyResult {
    pub project_id: String,
    pub project_revision: u64,
    pub asset_id: String,
    pub source_relative_path: String,
    pub short_side_px: u32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub alpha: bool,
    pub status: &'static str,
    pub cache_relative_path: Option<String>,
    pub cache_hit: bool,
}

#[derive(Debug, Error)]
pub enum QiCutProxyError {
    #[error(transparent)]
    Project(#[from] qicut_core::QiCutCoreError),
    #[error("proxy media inspection failed: {0}")]
    Media(String),
    #[error("proxy cache I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("proxy cache identity serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("asset {0} is not a registered video asset")]
    InvalidAssetKind(String),
    #[error("asset {0} has no video stream with valid dimensions")]
    VideoStreamUnavailable(String),
    #[error("asset {0} is not registered in this project")]
    AssetNotFound(String),
    #[error("asset {asset_id} exceeds the proxy source pixel limit ({width}x{height})")]
    SourceTooLarge {
        asset_id: String,
        width: u32,
        height: u32,
    },
    #[error(
        "proxy short side must be between {QICUT_PROXY_MIN_SHORT_SIDE_PX} and {QICUT_PROXY_MAX_SHORT_SIDE_PX} pixels"
    )]
    InvalidResolution,
    #[error("transparent proxy encoding requires FFmpeg libvpx-vp9 with alpha support: {0}")]
    AlphaEncoderUnavailable(String),
    #[error("FFmpeg could not generate a video proxy (exit {status}): {stderr}")]
    ProcessFailed { status: String, stderr: String },
    #[error("FFmpeg proxy generation exceeded the {timeout_seconds}-second limit")]
    Timeout { timeout_seconds: u64 },
    #[error("proxy output failed validation: {0}")]
    InvalidOutput(String),
    #[error("proxy source changed while generation was running")]
    SourceChanged,
    #[error("proxy generation service is busy")]
    Busy,
}

#[derive(Serialize)]
struct QiCutProxyIdentity<'a> {
    schema_version: u32,
    project_id: &'a str,
    asset_id: &'a str,
    source_relative_path: &'a str,
    linked_source_path: Option<&'a str>,
    source_size_bytes: u64,
    source_modified_unix_ns: u128,
    short_side_px: u32,
    alpha: bool,
}

#[derive(Clone, Debug)]
struct QiCutProxySource {
    asset: QiCutAsset,
    path: PathBuf,
    stream: QiCutVideoStream,
    width: u32,
    height: u32,
    short_side_px: u32,
    alpha: bool,
    cache_file_name: String,
    cache_relative_path: String,
}

impl QiCutProxyError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Project(error) => error.code(),
            Self::InvalidAssetKind(_) => "INVALID_ASSET_KIND",
            Self::AssetNotFound(_) => "NOT_FOUND",
            Self::SourceTooLarge { .. } => "PROXY_SOURCE_TOO_LARGE",
            Self::InvalidResolution => "INVALID_PROXY_RESOLUTION",
            Self::AlphaEncoderUnavailable(_) => "PROXY_ALPHA_UNAVAILABLE",
            Self::VideoStreamUnavailable(_) => "PROXY_VIDEO_UNAVAILABLE",
            Self::Busy => "PROXY_SERVICE_BUSY",
            Self::Timeout { .. } => "PROXY_TIMEOUT",
            Self::ProcessFailed { .. } | Self::InvalidOutput(_) => "PROXY_GENERATION_FAILED",
            Self::SourceChanged => "PROXY_SOURCE_CHANGED",
            Self::Media(_) | Self::Io(_) | Self::Json(_) => "PROXY_CACHE_ERROR",
        }
    }
}

impl From<QiCutProxyError> for QiCutRenderError {
    fn from(error: QiCutProxyError) -> Self {
        Self::Media(error.to_string())
    }
}

pub async fn qicut_inspect_asset_proxy(
    probe: &QiCutMediaProbe,
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    short_side_px: Option<u32>,
) -> Result<QiCutProxyResult, QiCutProxyError> {
    let source = qicut_proxy_source(
        probe,
        store,
        project,
        asset_id,
        qicut_proxy_resolution(short_side_px)?,
    )
    .await?;
    if source.width.min(source.height) <= source.short_side_px {
        let mut result = qicut_proxy_result(project, &source, "not_needed", false);
        result.cache_relative_path = None;
        result.width = Some(source.width);
        result.height = Some(source.height);
        return Ok(result);
    }
    let cache_path = store.resolve_proxy_cache_path(&source.cache_file_name)?;
    let ready = qicut_valid_proxy_file(probe, &cache_path, &source).await;
    Ok(qicut_proxy_result(
        project,
        &source,
        ready.as_ref().map(|_| "ready").unwrap_or("missing"),
        ready.is_some(),
    ))
}

pub async fn qicut_generate_asset_proxy(
    ffmpeg_executable: &Path,
    probe: &QiCutMediaProbe,
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    short_side_px: Option<u32>,
) -> Result<QiCutProxyResult, QiCutProxyError> {
    let short_side_px = qicut_proxy_resolution(short_side_px)?;
    let mut source = qicut_proxy_source(probe, store, project, asset_id, short_side_px).await?;
    if source.width.min(source.height) <= short_side_px {
        let mut result = qicut_proxy_result(project, &source, "not_needed", false);
        result.cache_relative_path = None;
        result.width = Some(source.width);
        result.height = Some(source.height);
        return Ok(result);
    }

    let _permit = QICUT_PROXY_SEMAPHORE
        .get_or_init(|| Semaphore::new(1))
        .acquire()
        .await
        .map_err(|_| QiCutProxyError::Busy)?;
    let _cache_guard = QICUT_PROXY_CACHE_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;

    let cache_path = store.resolve_proxy_cache_path(&source.cache_file_name)?;
    if let Some(info) = qicut_valid_proxy_file(probe, &cache_path, &source).await {
        let dimensions = info.video_streams.first().and_then(qicut_video_dimensions);
        let mut result = qicut_proxy_result(project, &source, "ready", true);
        result.width = dimensions.map(|(width, _)| width);
        result.height = dimensions.map(|(_, height)| height);
        return Ok(result);
    }
    if cache_path.exists() {
        fs::remove_file(&cache_path)?;
    }

    source = qicut_proxy_source(probe, store, project, asset_id, short_side_px).await?;
    let (output_width, output_height) =
        qicut_proxy_output_dimensions(source.width, source.height, short_side_px);
    if output_width > QICUT_PROXY_MAX_DIMENSION_PX || output_height > QICUT_PROXY_MAX_DIMENSION_PX {
        return Err(QiCutProxyError::InvalidOutput(format!(
            "proxy dimensions {output_width}x{output_height} exceed the {} pixel edge limit",
            QICUT_PROXY_MAX_DIMENSION_PX
        )));
    }
    let source_signature = qicut_proxy_source_signature(&source.path)?;
    let parent = cache_path
        .parent()
        .ok_or_else(|| QiCutProxyError::InvalidOutput("cache path has no parent".to_owned()))?;
    let extension = if source.alpha { ".webm" } else { ".mp4" };
    let temporary_file = Builder::new()
        .prefix("QiCut-Proxy-Tmp-")
        .suffix(extension)
        .tempfile_in(parent)?;
    let temporary_path = temporary_file.into_temp_path();
    let temporary_path_buf = temporary_path.to_path_buf();
    let fps = source
        .stream
        .frame_rate
        .as_ref()
        .filter(|rate| rate.denominator != 0)
        .map(|rate| f64::from(rate.numerator) / f64::from(rate.denominator))
        .filter(|rate| rate.is_finite() && *rate > 0.0)
        .unwrap_or(30.0);
    let gop = (fps * 0.5).round().clamp(1.0, 240.0) as u32;
    let scale_filter = format!(
        "scale={output_width}:{output_height}:flags=lanczos,setsar=1,format={}",
        if source.alpha { "yuva420p" } else { "yuv420p" }
    );
    let mut command = qicut_media::qicut_media_command(ffmpeg_executable);
    command
        .args([
            "-nostdin",
            "-hide_banner",
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(&source.path)
        .args(["-map", &format!("0:{}", source.stream.index)])
        .args(["-map_metadata", "-1", "-an", "-sn", "-dn"])
        .args(["-vf", &scale_filter, "-fps_mode", "passthrough"])
        .args(["-force_key_frames", "expr:gte(t,n_forced*0.5)"])
        .args(["-threads", "4"]);
    if source.alpha {
        command.args([
            "-c:v",
            "libvpx-vp9",
            "-deadline",
            "good",
            "-cpu-used",
            "4",
            "-crf",
            "34",
            "-b:v",
            "0",
            "-g",
            &gop.to_string(),
        ]);
    } else {
        command.args([
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "25",
            "-pix_fmt",
            "yuv420p",
            "-g",
            &gop.to_string(),
            "-keyint_min",
            &gop.to_string(),
            "-sc_threshold",
            "0",
            "-movflags",
            "+faststart",
        ]);
    }
    command.args(["-fs", &QICUT_PROXY_MAX_OUTPUT_BYTES.to_string()]);
    command
        .arg(&temporary_path_buf)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = timeout(QICUT_PROXY_TIMEOUT, command.output())
        .await
        .map_err(|_| QiCutProxyError::Timeout {
            timeout_seconds: QICUT_PROXY_TIMEOUT.as_secs(),
        })?
        .map_err(|error| QiCutProxyError::Media(error.to_string()))?;
    if !output.status.success() {
        return Err(QiCutProxyError::ProcessFailed {
            status: output.status.code().map_or_else(
                || "terminated by signal".to_owned(),
                |code| code.to_string(),
            ),
            stderr: String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(4_000)
                .collect(),
        });
    }
    if qicut_proxy_source_signature(&source.path)? != source_signature {
        return Err(QiCutProxyError::SourceChanged);
    }
    let output_metadata = fs::symlink_metadata(&temporary_path_buf)?;
    if !output_metadata.is_file()
        || output_metadata.file_type().is_symlink()
        || output_metadata.len() == 0
        || output_metadata.len() >= QICUT_PROXY_MAX_OUTPUT_BYTES
    {
        return Err(QiCutProxyError::InvalidOutput(
            "FFmpeg did not produce a regular, non-empty file".to_owned(),
        ));
    }
    let output_info = probe
        .probe_file(&temporary_path_buf)
        .await
        .map_err(|error| QiCutProxyError::Media(error.to_string()))?;
    let output_stream = output_info.video_streams.first().ok_or_else(|| {
        QiCutProxyError::InvalidOutput("FFprobe found no proxy video stream".to_owned())
    })?;
    let (actual_width, actual_height) = qicut_video_dimensions(output_stream)
        .ok_or_else(|| QiCutProxyError::InvalidOutput("proxy dimensions are missing".to_owned()))?;
    if actual_width != output_width || actual_height != output_height {
        return Err(QiCutProxyError::InvalidOutput(format!(
            "expected {output_width}x{output_height}, received {actual_width}x{actual_height}"
        )));
    }
    if source.alpha && !qicut_stream_has_alpha(output_stream) {
        return Err(QiCutProxyError::AlphaEncoderUnavailable(
            "FFmpeg output did not retain the source alpha channel".to_owned(),
        ));
    }
    if !qicut_proxy_duration_matches(
        source.stream.duration_us,
        output_stream.duration_us.or(output_info.duration_us),
        source.stream.frame_rate.as_ref(),
    ) {
        return Err(QiCutProxyError::InvalidOutput(
            "encoded proxy duration does not match the source video stream".to_owned(),
        ));
    }
    if let Err(error) = temporary_path.persist(&cache_path) {
        if let Some(info) = qicut_valid_proxy_file(probe, &cache_path, &source).await {
            let dimensions = info.video_streams.first().and_then(qicut_video_dimensions);
            let mut result = qicut_proxy_result(project, &source, "ready", true);
            result.width = dimensions.map(|(width, _)| width);
            result.height = dimensions.map(|(_, height)| height);
            return Ok(result);
        }
        return Err(QiCutProxyError::Io(error.error));
    }
    qicut_prune_proxy_cache(parent, &source.cache_file_name);
    let mut result = qicut_proxy_result(project, &source, "ready", false);
    result.width = Some(actual_width);
    result.height = Some(actual_height);
    Ok(result)
}

pub(crate) async fn qicut_resolve_preview_proxy(
    probe: &QiCutMediaProbe,
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset: &QiCutAsset,
    source_path: &Path,
    source_info: &QiCutMediaInfo,
) -> Result<Option<(PathBuf, QiCutMediaInfo)>, QiCutProxyError> {
    if asset.kind != QiCutAssetKind::Video {
        return Ok(None);
    }
    let stream = source_info
        .video_streams
        .first()
        .ok_or_else(|| QiCutProxyError::VideoStreamUnavailable(asset.id.clone()))?;
    let (width, height) = qicut_video_dimensions(stream)
        .ok_or_else(|| QiCutProxyError::VideoStreamUnavailable(asset.id.clone()))?;
    if width.min(height) <= QICUT_PROXY_DEFAULT_SHORT_SIDE_PX {
        return Ok(None);
    }
    if u64::from(width) * u64::from(height) > QICUT_PROXY_MAX_SOURCE_PIXELS {
        return Ok(None);
    }
    let (proxy_width, proxy_height) =
        qicut_proxy_output_dimensions(width, height, QICUT_PROXY_DEFAULT_SHORT_SIDE_PX);
    if proxy_width > QICUT_PROXY_MAX_DIMENSION_PX || proxy_height > QICUT_PROXY_MAX_DIMENSION_PX {
        return Ok(None);
    }
    let source = qicut_proxy_source_from_media(
        store,
        project,
        asset,
        source_path,
        source_info.clone(),
        QICUT_PROXY_DEFAULT_SHORT_SIDE_PX,
    )?;
    let cache_path = store.resolve_proxy_cache_path(&source.cache_file_name)?;
    if let Some(proxy_media) = qicut_valid_proxy_file(probe, &cache_path, &source).await {
        return Ok(Some((cache_path, proxy_media)));
    }
    Ok(None)
}

async fn qicut_proxy_source(
    probe: &QiCutMediaProbe,
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    short_side_px: u32,
) -> Result<QiCutProxySource, QiCutProxyError> {
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .cloned()
        .ok_or_else(|| QiCutProxyError::AssetNotFound(asset_id.to_owned()))?;
    if asset.kind != QiCutAssetKind::Video {
        return Err(QiCutProxyError::InvalidAssetKind(asset_id.to_owned()));
    }
    let path = store.resolve_asset_path(&asset.relative_path)?;
    let media = probe
        .probe_file(&path)
        .await
        .map_err(|error| QiCutProxyError::Media(error.to_string()))?;
    qicut_proxy_source_from_media(store, project, &asset, &path, media, short_side_px)
}

fn qicut_proxy_source_from_media(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset: &QiCutAsset,
    path: &Path,
    media: QiCutMediaInfo,
    short_side_px: u32,
) -> Result<QiCutProxySource, QiCutProxyError> {
    let stream = media
        .video_streams
        .first()
        .cloned()
        .ok_or_else(|| QiCutProxyError::VideoStreamUnavailable(asset.id.clone()))?;
    let (width, height) = qicut_video_dimensions(&stream)
        .ok_or_else(|| QiCutProxyError::VideoStreamUnavailable(asset.id.clone()))?;
    if u64::from(width) * u64::from(height) > QICUT_PROXY_MAX_SOURCE_PIXELS {
        return Err(QiCutProxyError::SourceTooLarge {
            asset_id: asset.id.clone(),
            width,
            height,
        });
    }
    let (proxy_width, proxy_height) = qicut_proxy_output_dimensions(width, height, short_side_px);
    if proxy_width > QICUT_PROXY_MAX_DIMENSION_PX || proxy_height > QICUT_PROXY_MAX_DIMENSION_PX {
        return Err(QiCutProxyError::InvalidOutput(format!(
            "proxy dimensions {proxy_width}x{proxy_height} exceed the {} pixel edge limit",
            QICUT_PROXY_MAX_DIMENSION_PX
        )));
    }
    let alpha = qicut_stream_has_alpha(&stream);
    let (source_size_bytes, source_modified_unix_ns) = qicut_proxy_source_signature(path)?;
    let identity = QiCutProxyIdentity {
        schema_version: QICUT_PROXY_SCHEMA_VERSION,
        project_id: &project.project_id,
        asset_id: &asset.id,
        source_relative_path: &asset.relative_path,
        linked_source_path: asset.linked_source_path.as_deref(),
        source_size_bytes,
        source_modified_unix_ns,
        short_side_px,
        alpha,
    };
    let identity_json = serde_json::to_vec(&identity)?;
    let digest = qicut_proxy_digest(&identity_json);
    let extension = if alpha { "webm" } else { "mp4" };
    let cache_file_name = format!("QiCut-Proxy-{digest:016x}.{extension}");
    let cache_relative_path = format!("cache/proxies/{cache_file_name}");
    // Resolving here also creates the managed cache directory and checks the project boundary.
    store.resolve_proxy_cache_path(&cache_file_name)?;
    Ok(QiCutProxySource {
        asset: asset.clone(),
        path: path.to_path_buf(),
        stream,
        width,
        height,
        short_side_px,
        alpha,
        cache_file_name,
        cache_relative_path,
    })
}

async fn qicut_valid_proxy_file(
    probe: &QiCutMediaProbe,
    cache_path: &Path,
    source: &QiCutProxySource,
) -> Option<QiCutMediaInfo> {
    let metadata = fs::symlink_metadata(cache_path).ok()?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() == 0 {
        return None;
    }
    let info = probe.probe_file(cache_path).await.ok()?;
    let stream = info.video_streams.first()?;
    let (width, height) = qicut_video_dimensions(stream)?;
    let expected = qicut_proxy_output_dimensions(source.width, source.height, source.short_side_px);
    if width == 0
        || height == 0
        || width > source.width
        || height > source.height
        || width.min(height) > source.short_side_px
        || width > QICUT_PROXY_MAX_DIMENSION_PX
        || height > QICUT_PROXY_MAX_DIMENSION_PX
        || metadata.len() >= QICUT_PROXY_MAX_OUTPUT_BYTES
        || source.alpha != qicut_stream_has_alpha(stream)
        || (width, height) != expected
        || !qicut_proxy_duration_matches(
            source.stream.duration_us,
            stream.duration_us.or(info.duration_us),
            source.stream.frame_rate.as_ref(),
        )
    {
        return None;
    }
    qicut_touch_proxy_cache_file(cache_path);
    Some(info)
}

fn qicut_proxy_result(
    project: &QiCutProject,
    source: &QiCutProxySource,
    status: &'static str,
    cache_hit: bool,
) -> QiCutProxyResult {
    QiCutProxyResult {
        project_id: project.project_id.clone(),
        project_revision: project.revision,
        asset_id: source.asset.id.clone(),
        source_relative_path: source.asset.relative_path.clone(),
        short_side_px: source.short_side_px,
        width: None,
        height: None,
        alpha: source.alpha,
        status,
        cache_relative_path: Some(source.cache_relative_path.clone()),
        cache_hit,
    }
}

fn qicut_proxy_resolution(value: Option<u32>) -> Result<u32, QiCutProxyError> {
    let value = value.unwrap_or(QICUT_PROXY_DEFAULT_SHORT_SIDE_PX);
    if !(QICUT_PROXY_MIN_SHORT_SIDE_PX..=QICUT_PROXY_MAX_SHORT_SIDE_PX).contains(&value) {
        return Err(QiCutProxyError::InvalidResolution);
    }
    Ok(value)
}

fn qicut_proxy_output_dimensions(width: u32, height: u32, short_side_px: u32) -> (u32, u32) {
    let scale = f64::from(short_side_px) / f64::from(width.min(height));
    let scaled_width = (f64::from(width) * scale).floor() as u32;
    let scaled_height = (f64::from(height) * scale).floor() as u32;
    (
        (scaled_width / 2).max(1) * 2,
        (scaled_height / 2).max(1) * 2,
    )
}

fn qicut_video_dimensions(stream: &QiCutVideoStream) -> Option<(u32, u32)> {
    let width = stream.width.filter(|width| *width > 0)?;
    let height = stream.height.filter(|height| *height > 0)?;
    Some((width, height))
}

pub(super) fn qicut_proxy_duration_matches(
    source_duration_us: Option<u64>,
    proxy_duration_us: Option<u64>,
    frame_rate: Option<&qicut_project::QiCutRational>,
) -> bool {
    let (Some(source_duration_us), Some(proxy_duration_us)) =
        (source_duration_us, proxy_duration_us)
    else {
        return true;
    };
    let frame_tolerance_us = frame_rate
        .filter(|rate| rate.is_valid() && rate.numerator > 0)
        .map(|rate| {
            (1_000_000_u128 * u128::from(rate.denominator))
                .div_ceil(u128::from(rate.numerator))
                .min(u128::from(u64::MAX)) as u64
        })
        .unwrap_or(100_000)
        .saturating_mul(2);
    source_duration_us.abs_diff(proxy_duration_us) <= frame_tolerance_us
}

fn qicut_stream_has_alpha(stream: &QiCutVideoStream) -> bool {
    let Some(format) = stream.pixel_format.as_deref() else {
        return false;
    };
    let format = format.to_ascii_lowercase();
    format.starts_with("yuva")
        || format.starts_with("gbrap")
        || format.starts_with("rgba")
        || format.starts_with("bgra")
        || format.starts_with("argb")
        || format.starts_with("abgr")
        || format.starts_with("ayuv")
        || format.starts_with("ya")
        || matches!(format.as_str(), "pal8" | "vuya" | "uyva")
}

fn qicut_proxy_source_signature(path: &Path) -> Result<(u64, u128), QiCutProxyError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(QiCutProxyError::Media(
            "media source is not a regular file".to_owned(),
        ));
    }
    let modified_unix_ns = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(|error| QiCutProxyError::Media(error.to_string()))?
        .as_nanos();
    Ok((metadata.len(), modified_unix_ns))
}

fn qicut_proxy_digest(record: &[u8]) -> u64 {
    let mut digest = 0xcbf29ce484222325_u64;
    for byte in record {
        digest ^= u64::from(*byte);
        digest = digest.wrapping_mul(0x100000001b3);
    }
    digest
}

pub(super) fn qicut_touch_proxy_cache_file(path: &Path) {
    if let Ok(file) = OpenOptions::new().write(true).open(path) {
        let times = fs::FileTimes::new().set_modified(SystemTime::now());
        let _ = file.set_times(times);
    }
}

pub(super) fn qicut_prune_proxy_cache(cache_directory: &Path, protected_file_name: &str) {
    let Ok(directory) = fs::read_dir(cache_directory) else {
        return;
    };
    let mut entries = Vec::<(PathBuf, u64, SystemTime, String)>::new();
    let mut cache_size = 0_u64;
    for entry in directory.flatten() {
        let path = entry.path();
        let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !qicut_is_proxy_cache_file_name(&file_name) {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            continue;
        }
        cache_size = cache_size.saturating_add(metadata.len());
        entries.push((
            path,
            metadata.len(),
            metadata.modified().unwrap_or(UNIX_EPOCH),
            file_name,
        ));
    }
    if cache_size <= QICUT_PROXY_CACHE_MAX_BYTES {
        return;
    }
    entries.sort_by_key(|(_, _, modified, _)| *modified);
    for (path, size, _, file_name) in entries {
        if file_name == protected_file_name || cache_size <= QICUT_PROXY_CACHE_MAX_BYTES {
            continue;
        }
        if fs::remove_file(path).is_ok() {
            cache_size = cache_size.saturating_sub(size);
        }
    }
}

fn qicut_is_proxy_cache_file_name(file_name: &str) -> bool {
    [".mp4", ".webm", ".mov"].into_iter().any(|extension| {
        file_name
            .strip_prefix("QiCut-Proxy-")
            .and_then(|stem| stem.strip_suffix(extension))
            .is_some_and(|key| {
                let expected_length = if extension == ".mov" { 64 } else { 16 };
                key.len() == expected_length && key.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    })
}
