//! Offline source-range face-retouch rendering for shared timeline proxies.

#[path = "QiCutVisionFaceRetouchPreviewCache.rs"]
mod qicut_face_retouch_preview_cache;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use qicut_media::QiCutMediaProbe;
use tempfile::TempPath;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

use super::{QiCutVisionError, QiCutVisionFaceRetouchSettings, qicut_retouch_rgb_frame};

const QICUT_FACE_RETOUCH_VIDEO_MAX_FRAMES: u64 = 108_000;
const QICUT_FACE_RETOUCH_VIDEO_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const QICUT_FACE_RETOUCH_VIDEO_OUTPUT_LIMIT: u64 = 1 << 30;

#[derive(Clone, Debug)]
pub struct QiCutVisionFaceRetouchVideoResult {
    pub width: u32,
    pub height: u32,
    pub frame_rate: String,
    pub frame_count: u64,
    pub duration_us: u64,
    pub frames_with_faces: u64,
    pub output_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct QiCutVisionFaceRetouchFramePreview {
    pub width: u32,
    pub height: u32,
    pub time_us: u64,
    pub faces_detected: usize,
    pub cache_hit: bool,
    pub rgb: Vec<u8>,
}

/// Process one bounded video frame for renderer and MCP frame previews.
pub async fn qicut_preview_face_retouch_frame(
    source_path: impl AsRef<Path>,
    time_us: u64,
    settings: QiCutVisionFaceRetouchSettings,
    max_edge: u32,
) -> Result<QiCutVisionFaceRetouchFramePreview, QiCutVisionError> {
    let source_path = source_path.as_ref().to_path_buf();
    let metadata = fs::symlink_metadata(&source_path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(QiCutVisionError::InvalidInput(
            "the face-retouch preview source must be a regular, non-symlink file".to_owned(),
        ));
    }
    if !(128..=super::qicut_video_preview::QICUT_VISION_FRAME_PREVIEW_MAX_EDGE).contains(&max_edge)
    {
        return Err(QiCutVisionError::InvalidInput(format!(
            "face-retouch preview max_edge must be within 128..={}",
            super::qicut_video_preview::QICUT_VISION_FRAME_PREVIEW_MAX_EDGE
        )));
    }
    let probe = QiCutMediaProbe::from_environment();
    let media = probe.probe_file(&source_path).await?;
    let video = media.video_streams.first().ok_or_else(|| {
        QiCutVisionError::InvalidInput("the source has no video stream".to_owned())
    })?;
    let (source_width, source_height) = super::qicut_validate_image_dimensions(video)?;
    let duration_us = video
        .duration_us
        .or(media.duration_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput("the source video has no finite duration".to_owned())
        })?;
    if time_us >= duration_us {
        return Err(QiCutVisionError::InvalidInput(
            "time_us must be inside the source video duration".to_owned(),
        ));
    }
    let aligned_time_us = super::qicut_video_preview::qicut_video_preview_frame_time(
        time_us,
        duration_us,
        video
            .frame_rate
            .as_ref()
            .map(|rate| (rate.numerator, rate.denominator)),
    )?;
    let scale = (f64::from(max_edge) / f64::from(source_width.max(source_height))).min(1.0);
    let width = (f64::from(source_width) * scale)
        .round()
        .clamp(1.0, f64::from(max_edge)) as u32;
    let height = (f64::from(source_height) * scale)
        .round()
        .clamp(1.0, f64::from(max_edge)) as u32;
    let cache_key = qicut_face_retouch_preview_cache::qicut_face_retouch_preview_cache_key(
        qicut_face_retouch_preview_cache::QiCutFaceRetouchPreviewCacheRequest {
            source_path: &source_path,
            source_metadata: &metadata,
            time_us: aligned_time_us,
            width,
            height,
            settings,
        },
    )?;
    if let Some(preview) =
        qicut_face_retouch_preview_cache::qicut_face_retouch_preview_cache_get(&cache_key)
    {
        return Ok(preview);
    }
    let ffmpeg = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let rgb = super::qicut_video_preview::qicut_decode_preview_frame(
        &ffmpeg,
        &source_path,
        aligned_time_us,
        width,
        height,
    )
    .await?;
    let _permit = timeout(
        super::QICUT_VISION_QUEUE_TIMEOUT,
        super::QICUT_VISION_JOB_GATE.acquire(),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)?
    .map_err(|error| QiCutVisionError::Worker(error.to_string()))?;
    if let Some(preview) =
        qicut_face_retouch_preview_cache::qicut_face_retouch_preview_cache_get(&cache_key)
    {
        return Ok(preview);
    }
    let result = timeout(
        Duration::from_secs(120),
        tokio::task::spawn_blocking(move || qicut_retouch_rgb_frame(&rgb, width, height, settings)),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)?
    .map_err(|error| QiCutVisionError::Worker(error.to_string()))??;
    let preview = QiCutVisionFaceRetouchFramePreview {
        width,
        height,
        time_us: aligned_time_us,
        faces_detected: result.faces_detected,
        cache_hit: false,
        rgb: result.rgb,
    };
    qicut_face_retouch_preview_cache::qicut_face_retouch_preview_cache_insert(
        cache_key,
        preview.clone(),
    );
    Ok(preview)
}

/// Retouch one source-time range and encode a lossless, full-color QTRLE/ARGB MOV proxy.
///
/// The source audio is copied through AAC. Detection and pixel work run locally on each decoded
/// frame; the input is never modified. The output path must be a new `.mov` file.
pub async fn qicut_retouch_video_segment(
    source_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    source_in_us: u64,
    source_out_us: u64,
    settings: QiCutVisionFaceRetouchSettings,
) -> Result<QiCutVisionFaceRetouchVideoResult, QiCutVisionError> {
    qicut_retouch_video_segment_animated(
        source_path,
        output_path,
        source_in_us,
        source_out_us,
        settings,
        Vec::new(),
    )
    .await
}

/// Retouch a source range with one resolved settings value per decoded output frame.
/// An empty schedule applies `settings` to every frame.
pub async fn qicut_retouch_video_segment_animated(
    source_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    source_in_us: u64,
    source_out_us: u64,
    settings: QiCutVisionFaceRetouchSettings,
    frame_settings: Vec<QiCutVisionFaceRetouchSettings>,
) -> Result<QiCutVisionFaceRetouchVideoResult, QiCutVisionError> {
    if source_out_us <= source_in_us {
        return Err(QiCutVisionError::InvalidInput(
            "face-retouch source_out_us must be greater than source_in_us".to_owned(),
        ));
    }
    let _permit = timeout(
        super::QICUT_VISION_QUEUE_TIMEOUT,
        super::QICUT_VISION_JOB_GATE.acquire(),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)?
    .map_err(|error| QiCutVisionError::Worker(error.to_string()))?;

    let source_path = source_path.as_ref().to_path_buf();
    let output_path = output_path.as_ref().to_path_buf();
    let source_metadata = fs::symlink_metadata(&source_path)?;
    if source_metadata.file_type().is_symlink() || !source_metadata.is_file() {
        return Err(QiCutVisionError::InvalidInput(
            "the face-retouch video source must be a regular, non-symlink file".to_owned(),
        ));
    }
    super::qicut_validate_video_cutout_paths(&source_path, &output_path)?;

    let probe = QiCutMediaProbe::from_environment();
    let source_media = probe.probe_file(&source_path).await?;
    let source_video = source_media.video_streams.first().ok_or_else(|| {
        QiCutVisionError::InvalidInput("the source has no video stream".to_owned())
    })?;
    let (width, height) = super::qicut_validate_image_dimensions(source_video)?;
    if u64::from(width) * u64::from(height) > 16_777_216 {
        return Err(QiCutVisionError::InvalidInput(
            "timeline face retouch is limited to 16,777,216 pixels per frame".to_owned(),
        ));
    }
    let source_duration_us = source_video
        .duration_us
        .or(source_media.duration_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput("the source video has no finite duration".to_owned())
        })?;
    if source_in_us >= source_out_us || source_out_us > source_duration_us {
        return Err(QiCutVisionError::InvalidInput(format!(
            "face-retouch source range {source_in_us}..{source_out_us} us exceeds source duration {source_duration_us} us"
        )));
    }
    let duration_us = source_out_us - source_in_us;
    let rate = source_video
        .frame_rate
        .as_ref()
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
    let estimated_frames = (duration_us as f64 / 1_000_000.0 * rate_value).ceil();
    if !estimated_frames.is_finite()
        || estimated_frames < 1.0
        || estimated_frames > QICUT_FACE_RETOUCH_VIDEO_MAX_FRAMES as f64
    {
        return Err(QiCutVisionError::InvalidInput(format!(
            "timeline face retouch is limited to {QICUT_FACE_RETOUCH_VIDEO_MAX_FRAMES} output frames"
        )));
    }
    if frame_settings.len() > QICUT_FACE_RETOUCH_VIDEO_MAX_FRAMES as usize {
        return Err(QiCutVisionError::InvalidInput(format!(
            "timeline face retouch is limited to {QICUT_FACE_RETOUCH_VIDEO_MAX_FRAMES} scheduled frame settings"
        )));
    }

    let ffmpeg = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let output_temp_path =
        super::qicut_temp_path(super::qicut_output_parent(&output_path), ".mov")?;
    let summary = timeout(
        QICUT_FACE_RETOUCH_VIDEO_TIMEOUT,
        qicut_process_face_retouch_video(
            &ffmpeg,
            &source_path,
            &output_temp_path,
            source_in_us,
            duration_us,
            estimated_frames as u64,
            width,
            height,
            rate.numerator,
            rate.denominator,
            settings,
            &frame_settings,
        ),
    )
    .await
    .map_err(|_| QiCutVisionError::Timeout)??;

    let metadata = fs::metadata(&output_temp_path)?;
    if metadata.len() == 0 || metadata.len() > QICUT_FACE_RETOUCH_VIDEO_OUTPUT_LIMIT {
        return Err(QiCutVisionError::Process(
            "face-retouch MOV is empty or exceeds the 1 GiB output limit".to_owned(),
        ));
    }
    let result_media = probe.probe_file(&output_temp_path).await?;
    let result_video = result_media.video_streams.first().ok_or_else(|| {
        QiCutVisionError::Process("face-retouch MOV has no video stream".to_owned())
    })?;
    if result_video.codec.as_deref() != Some("qtrle")
        || result_video.pixel_format.as_deref() != Some("argb")
        || result_video.width != Some(width)
        || result_video.height != Some(height)
        || !qicut_face_retouch_duration_matches(
            duration_us,
            result_video.duration_us.or(result_media.duration_us),
            rate.numerator,
            rate.denominator,
        )
    {
        return Err(QiCutVisionError::Process(
            "face-retouch MOV did not preserve the expected QTRLE/ARGB dimensions and duration"
                .to_owned(),
        ));
    }
    if !source_media.audio_streams.is_empty()
        && !result_media
            .audio_streams
            .iter()
            .any(|stream| stream.codec.as_deref() == Some("aac"))
    {
        return Err(QiCutVisionError::Process(
            "face-retouch MOV did not preserve source audio as AAC".to_owned(),
        ));
    }
    fs::rename(&output_temp_path, &output_path)?;
    Ok(QiCutVisionFaceRetouchVideoResult {
        width,
        height,
        frame_rate: format!("{}/{}", rate.numerator, rate.denominator),
        frame_count: summary.frame_count,
        duration_us,
        frames_with_faces: summary.frames_with_faces,
        output_path,
    })
}

fn qicut_face_retouch_duration_matches(
    expected_duration_us: u64,
    actual_duration_us: Option<u64>,
    rate_numerator: u32,
    rate_denominator: u32,
) -> bool {
    let Some(actual_duration_us) = actual_duration_us else {
        return true;
    };
    let frame_tolerance_us = (1_000_000_u128 * u128::from(rate_denominator))
        .div_ceil(u128::from(rate_numerator))
        .min(u128::from(u64::MAX)) as u64;
    expected_duration_us.abs_diff(actual_duration_us) <= frame_tolerance_us.saturating_mul(2)
}

struct QiCutFaceRetouchVideoSummary {
    frame_count: u64,
    frames_with_faces: u64,
}

#[allow(clippy::too_many_arguments)]
async fn qicut_process_face_retouch_video(
    ffmpeg: &Path,
    source_path: &Path,
    output_path: &TempPath,
    source_in_us: u64,
    duration_us: u64,
    max_frames: u64,
    width: u32,
    height: u32,
    rate_numerator: u32,
    rate_denominator: u32,
    settings: QiCutVisionFaceRetouchSettings,
    frame_settings: &[QiCutVisionFaceRetouchSettings],
) -> Result<QiCutFaceRetouchVideoSummary, QiCutVisionError> {
    let rate = format!("{rate_numerator}/{rate_denominator}");
    let start = format!("{:.6}", source_in_us as f64 / 1_000_000.0);
    let duration = format!("{:.6}", duration_us as f64 / 1_000_000.0);
    let mut decoder = Command::new(ffmpeg)
        .kill_on_drop(true)
        .args(["-v", "error", "-nostdin", "-ss"])
        .arg(&start)
        .arg("-i")
        .arg(source_path)
        .args(["-map", "0:v:0", "-vf"])
        .arg(format!("fps={rate},format=rgb24"))
        .args(["-t", &duration, "-frames:v"])
        .arg(max_frames.saturating_add(1).to_string())
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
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

    let video_size = format!("{width}x{height}");
    let mut encoder = Command::new(ffmpeg)
        .kill_on_drop(true)
        .args(["-v", "error", "-nostdin", "-ss"])
        .arg(&start)
        .arg("-i")
        .arg(source_path)
        .args([
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgb24",
            "-video_size",
            &video_size,
            "-framerate",
            &rate,
            "-i",
            "pipe:0",
            "-map",
            "1:v:0",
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
    let mut encoder_stdin = encoder.stdin.take().ok_or_else(|| {
        QiCutVisionError::Worker("FFmpeg encoder did not expose its RGB input".to_owned())
    })?;
    let frame_bytes = usize::try_from(u64::from(width) * u64::from(height) * 3)
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    let mut frame = vec![0_u8; frame_bytes];
    let mut frame_count = 0_u64;
    let mut frames_with_faces = 0_u64;
    loop {
        if decoder_stdout.read(&mut frame[..1]).await? == 0 {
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
                "decoded video exceeded the {max_frames}-frame face-retouch limit"
            )));
        }
        let frame_settings = usize::try_from(frame_count - 1)
            .ok()
            .and_then(|index| frame_settings.get(index))
            .or_else(|| frame_settings.last())
            .copied()
            .unwrap_or(settings);
        let frame_rgb = std::mem::take(&mut frame);
        let processed = tokio::task::spawn_blocking(move || {
            qicut_retouch_rgb_frame(&frame_rgb, width, height, frame_settings)
        })
        .await
        .map_err(|error| QiCutVisionError::Worker(error.to_string()))??;
        frames_with_faces += u64::from(processed.faces_detected > 0);
        encoder_stdin.write_all(&processed.rgb).await?;
        frame = processed.rgb;
    }
    drop(encoder_stdin);
    let decoder_status = decoder.wait().await?;
    let decoder_stderr = decoder_stderr_task
        .await
        .map_err(|error| QiCutVisionError::Worker(error.to_string()))?;
    if !decoder_status.success() {
        return Err(QiCutVisionError::Process(super::qicut_process_error(
            &decoder_stderr,
        )));
    }
    if frame_count == 0 {
        return Err(QiCutVisionError::InvalidInput(
            "FFmpeg decoded no frames for face retouch".to_owned(),
        ));
    }
    let output = timeout(Duration::from_secs(120), encoder.wait_with_output())
        .await
        .map_err(|_| QiCutVisionError::Timeout)??;
    if !output.status.success() {
        return Err(QiCutVisionError::Process(super::qicut_process_error(
            &output.stderr,
        )));
    }
    Ok(QiCutFaceRetouchVideoSummary {
        frame_count,
        frames_with_faces,
    })
}
