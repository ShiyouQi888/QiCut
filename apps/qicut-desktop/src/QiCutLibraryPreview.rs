//! Native OpenFilm library cover decoding and cancellable audio audition for QiCut.

use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use qicut_media::QiCutMediaProbe;
use qicut_render::QiCutRenderEngine;
use qicut_render::qicut_render_openfilm_animated_sticker_frame;
use qicut_services::qicut_fetch_openfilm_library_file;
use tempfile::Builder;

use super::qicut_audio_output::{
    QICUT_AUDIO_BUFFER_BYTES, QICUT_AUDIO_BUFFER_COUNT, QICUT_AUDIO_SAMPLE_RATE,
    QiCutWaveAudioOutput,
};
use super::qicut_editor::QiCutPreviewFrame;

const QICUT_LIBRARY_COVER_MAX_BYTES: u64 = 8 << 20;
const QICUT_LIBRARY_COVER_WIDTH: u32 = 256;
const QICUT_LIBRARY_COVER_HEIGHT: u32 = 144;
const QICUT_LIBRARY_COVER_MAX_DECODE_BYTES: u64 = 64 << 20;
const QICUT_LIBRARY_PREVIEW_MAX_AUDIO_BYTES: usize = 16 << 20;
const QICUT_LIBRARY_PREVIEW_MAX_DURATION_US: u64 = 300_000_000;
const QICUT_LIBRARY_PREVIEW_DEFAULT_DURATION_US: u64 = 120_000_000;
const QICUT_LIBRARY_PREVIEW_STDERR_MAX_BYTES: usize = 64 << 10;

pub(super) enum QiCutLibraryPreviewUpdate {
    Cover(Result<QiCutPreviewFrame, String>),
    Duration(u64),
    Finished(Result<(), String>),
}

pub(super) struct QiCutLibraryPreviewRequest {
    pub(super) asset_id: String,
    pub(super) title: String,
    pub(super) audio_path: Option<String>,
    pub(super) local_audio_path: Option<PathBuf>,
    pub(super) inline_audio_data: Option<Vec<u8>>,
    pub(super) image_path: Option<String>,
    pub(super) animated_sticker_id: Option<String>,
    pub(super) duration_us: Option<u64>,
    pub(super) local_visual_path: Option<PathBuf>,
}

pub(super) struct QiCutLibraryPreview {
    pub(super) asset_id: String,
    pub(super) title: String,
    cancel: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    updates: Receiver<QiCutLibraryPreviewUpdate>,
    clock_us: Arc<AtomicU64>,
    duration_us: Arc<AtomicU64>,
    control: Arc<Mutex<QiCutLibraryPreviewControl>>,
}

#[derive(Default)]
struct QiCutLibraryPreviewControl {
    paused: bool,
    seek_to_us: Option<u64>,
}

impl QiCutLibraryPreview {
    pub(super) fn start(request: QiCutLibraryPreviewRequest) -> Result<Self, String> {
        let QiCutLibraryPreviewRequest {
            asset_id,
            title,
            audio_path,
            local_audio_path,
            inline_audio_data,
            image_path,
            animated_sticker_id,
            duration_us,
            local_visual_path,
        } = request;
        if audio_path.is_none()
            && local_audio_path.is_none()
            && inline_audio_data.is_none()
            && image_path.is_none()
            && animated_sticker_id.is_none()
            && local_visual_path.is_none()
        {
            return Err("The selected QiCut library item has no previewable media".to_owned());
        }
        if inline_audio_data.as_ref().is_some_and(|audio| {
            audio.is_empty() || audio.len() > QICUT_LIBRARY_PREVIEW_MAX_AUDIO_BYTES
        }) {
            return Err("Bundled QiCut audio preview exceeds the 16 MiB size limit".to_owned());
        }
        let duration_us = if local_visual_path.is_some() || local_audio_path.is_some() {
            0
        } else if inline_audio_data.is_some() {
            duration_us
                .filter(|duration| *duration > 0)
                .unwrap_or(QICUT_LIBRARY_PREVIEW_DEFAULT_DURATION_US)
                .min(QICUT_LIBRARY_PREVIEW_MAX_DURATION_US)
        } else if audio_path.is_some() || animated_sticker_id.is_some() {
            duration_us
                .filter(|duration| *duration > 0)
                .unwrap_or(QICUT_LIBRARY_PREVIEW_DEFAULT_DURATION_US)
                .min(QICUT_LIBRARY_PREVIEW_MAX_DURATION_US)
        } else {
            0
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(None));
        let clock_us = Arc::new(AtomicU64::new(0));
        let duration_state = Arc::new(AtomicU64::new(duration_us));
        let control = Arc::new(Mutex::new(QiCutLibraryPreviewControl::default()));
        let (sender, updates) = channel();
        let job = QiCutLibraryPreviewJob {
            asset_id: asset_id.clone(),
            title: title.clone(),
            audio_path,
            local_audio_path,
            inline_audio_data,
            image_path,
            animated_sticker_id,
            local_visual_path,
            duration_us,
            duration_state: Arc::clone(&duration_state),
            cancel: Arc::clone(&cancel),
            child: Arc::clone(&child),
            clock_us: Arc::clone(&clock_us),
            control: Arc::clone(&control),
            sender,
        };
        thread::Builder::new()
            .name("qicut-library-preview".to_owned())
            .spawn(move || qicut_run_library_preview(job))
            .map_err(|error| format!("QiCut could not start the library preview: {error}"))?;
        Ok(Self {
            asset_id,
            title,
            cancel,
            child,
            updates,
            clock_us,
            duration_us: duration_state,
            control,
        })
    }

    pub(super) fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
        qicut_stop_library_preview_child(&self.child);
    }

    pub(super) fn position_us(&self) -> u64 {
        self.clock_us
            .load(Ordering::Acquire)
            .min(self.duration_us.load(Ordering::Acquire))
    }

    pub(super) fn duration_us(&self) -> u64 {
        self.duration_us.load(Ordering::Acquire)
    }

    pub(super) fn is_paused(&self) -> bool {
        self.control.lock().is_ok_and(|control| control.paused)
    }

    pub(super) fn set_paused(&self, paused: bool) -> Result<(), String> {
        let mut control = self
            .control
            .lock()
            .map_err(|_| "QiCut library preview controls are unavailable".to_owned())?;
        control.paused = paused;
        Ok(())
    }

    pub(super) fn seek(&self, position_us: u64) -> Result<(), String> {
        let position_us = position_us.min(self.duration_us.load(Ordering::Acquire));
        self.clock_us.store(position_us, Ordering::Release);
        let mut control = self
            .control
            .lock()
            .map_err(|_| "QiCut library preview controls are unavailable".to_owned())?;
        control.seek_to_us = Some(position_us);
        Ok(())
    }

    pub(super) fn drain_updates(&self) -> Vec<QiCutLibraryPreviewUpdate> {
        let mut updates = Vec::with_capacity(2);
        while let Ok(update) = self.updates.try_recv() {
            updates.push(update);
        }
        updates
    }
}

impl Drop for QiCutLibraryPreview {
    fn drop(&mut self) {
        self.stop();
    }
}

struct QiCutLibraryPreviewJob {
    asset_id: String,
    title: String,
    audio_path: Option<String>,
    local_audio_path: Option<PathBuf>,
    inline_audio_data: Option<Vec<u8>>,
    image_path: Option<String>,
    animated_sticker_id: Option<String>,
    local_visual_path: Option<PathBuf>,
    duration_us: u64,
    duration_state: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    clock_us: Arc<AtomicU64>,
    control: Arc<Mutex<QiCutLibraryPreviewControl>>,
    sender: Sender<QiCutLibraryPreviewUpdate>,
}

fn qicut_run_library_preview(job: QiCutLibraryPreviewJob) {
    let QiCutLibraryPreviewJob {
        asset_id,
        title,
        audio_path,
        local_audio_path,
        inline_audio_data,
        image_path,
        animated_sticker_id,
        local_visual_path,
        duration_us,
        duration_state,
        cancel,
        child,
        clock_us,
        control,
        sender,
    } = job;
    if let Some(sticker_id) = animated_sticker_id {
        let result = qicut_run_openfilm_animated_sticker_preview(
            &sticker_id,
            duration_us,
            &cancel,
            &clock_us,
            &control,
            &sender,
        );
        let _ = sender.send(QiCutLibraryPreviewUpdate::Finished(result.map_err(
            |error| {
                format!("QiCut animated sticker preview for {title} ({asset_id}) failed: {error}")
            },
        )));
        return;
    }
    if let Some(audio_data) = inline_audio_data {
        let result = qicut_run_inline_audio_preview(
            &audio_data,
            &duration_state,
            &cancel,
            &child,
            &clock_us,
            &control,
            &sender,
        );
        let _ = sender.send(QiCutLibraryPreviewUpdate::Finished(result.map_err(
            |error| format!("QiCut bundled audio preview for {title} ({asset_id}) failed: {error}"),
        )));
        return;
    }
    if let Some(source_path) = local_audio_path {
        let result = qicut_run_local_audio_preview(
            &source_path,
            &duration_state,
            &cancel,
            &child,
            &clock_us,
            &control,
            &sender,
        );
        let _ = sender.send(QiCutLibraryPreviewUpdate::Finished(result.map_err(
            |error| format!("QiCut local audio preview for {title} ({asset_id}) failed: {error}"),
        )));
        return;
    }
    if let Some(source_path) = local_visual_path {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let image = match runtime {
            Ok(runtime) => runtime.block_on(async {
                let renderer = QiCutRenderEngine::from_environment();
                let render = renderer.render_local_media_thumbnail(
                    &source_path,
                    0,
                    QICUT_LIBRARY_COVER_WIDTH,
                    QICUT_LIBRARY_COVER_HEIGHT,
                );
                tokio::pin!(render);
                loop {
                    tokio::select! {
                        result = &mut render => {
                            return result
                                .map_err(|error| error.to_string())
                                .and_then(|bytes| qicut_decode_library_image(&bytes));
                        }
                        () = tokio::time::sleep(Duration::from_millis(20)) => {
                            if cancel.load(Ordering::Acquire) {
                                return Err("preview cancelled".to_owned());
                            }
                        }
                    }
                }
            }),
            Err(error) => Err(format!(
                "QiCut could not start the local preview renderer: {error}"
            )),
        };
        let finished = image
            .as_ref()
            .map(|_| ())
            .map_err(Clone::clone)
            .map_err(|error| {
                format!("QiCut local media preview for {title} ({asset_id}) failed: {error}")
            });
        if !cancel.load(Ordering::Acquire) {
            let _ = sender.send(QiCutLibraryPreviewUpdate::Cover(image));
        }
        let _ = sender.send(QiCutLibraryPreviewUpdate::Finished(finished));
        return;
    }
    if let Some(image_path) = image_path {
        let image = qicut_fetch_openfilm_library_file(&image_path, QICUT_LIBRARY_COVER_MAX_BYTES)
            .map_err(|error| error.to_string())
            .and_then(|image| qicut_decode_library_image(&image.bytes));
        let _ = sender.send(QiCutLibraryPreviewUpdate::Cover(image));
    }

    let result = if cancel.load(Ordering::Acquire) {
        Ok(())
    } else if let Some(audio_path) = audio_path {
        qicut_run_openfilm_audio_preview(
            &audio_path,
            duration_us,
            &cancel,
            &child,
            &clock_us,
            &control,
        )
    } else {
        Ok(())
    };
    let _ = sender.send(QiCutLibraryPreviewUpdate::Finished(result.map_err(
        |error| format!("QiCut library preview for {title} ({asset_id}) failed: {error}"),
    )));
}

fn qicut_run_openfilm_animated_sticker_preview(
    sticker_id: &str,
    duration_us: u64,
    cancel: &AtomicBool,
    clock_us: &AtomicU64,
    control: &Mutex<QiCutLibraryPreviewControl>,
    sender: &Sender<QiCutLibraryPreviewUpdate>,
) -> Result<(), String> {
    let duration_us = duration_us.max(1);
    let mut source_origin_us = 0_u64;
    let mut playback_origin = Instant::now();
    let frame_interval = Duration::from_micros(1_000_000 / 30);
    while !cancel.load(Ordering::Acquire) {
        let (paused, seek_to_us) = {
            let mut control = control
                .lock()
                .map_err(|_| "QiCut animated preview controls are unavailable".to_owned())?;
            (control.paused, control.seek_to_us.take())
        };
        if let Some(position_us) = seek_to_us {
            source_origin_us = position_us.min(duration_us);
            playback_origin = Instant::now();
            clock_us.store(source_origin_us, Ordering::Release);
        }
        if paused {
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        let frame_started = Instant::now();
        let elapsed_us = u64::try_from(playback_origin.elapsed().as_micros()).unwrap_or(u64::MAX);
        let position_us = source_origin_us.saturating_add(elapsed_us) % duration_us;
        let frame = qicut_render_openfilm_animated_sticker_frame(sticker_id, position_us)
            .map_err(|error| error.to_string())?;
        let preview = qicut_decode_library_image(&frame.png_bytes)?;
        if sender
            .send(QiCutLibraryPreviewUpdate::Cover(Ok(preview)))
            .is_err()
        {
            return Ok(());
        }
        clock_us.store(position_us, Ordering::Release);
        thread::sleep(frame_interval.saturating_sub(frame_started.elapsed()));
    }
    Ok(())
}

pub(super) fn qicut_decode_library_image(bytes: &[u8]) -> Result<QiCutPreviewFrame, String> {
    if bytes.is_empty() || bytes.len() as u64 > QICUT_LIBRARY_COVER_MAX_BYTES {
        return Err("Preview image exceeds QiCut's image limit".to_owned());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(QICUT_LIBRARY_COVER_MAX_DECODE_BYTES);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|error| format!("Preview image could not be decoded: {error}"))?
        .thumbnail(QICUT_LIBRARY_COVER_WIDTH, QICUT_LIBRARY_COVER_HEIGHT)
        .to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err("Preview image has invalid dimensions".to_owned());
    }
    let mut bgra_pixels = image.into_raw();
    for pixel in bgra_pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(QiCutPreviewFrame {
        width,
        height,
        bgra_pixels,
        rendered_at_us: None,
        program_source: None,
    })
}

fn qicut_run_openfilm_audio_preview(
    audio_path: &str,
    duration_us: u64,
    cancel: &AtomicBool,
    active_child: &Arc<Mutex<Option<Child>>>,
    clock_us: &AtomicU64,
    control: &Arc<Mutex<QiCutLibraryPreviewControl>>,
) -> Result<(), String> {
    let downloaded = qicut_fetch_openfilm_library_file(audio_path, 64 << 20)
        .map_err(|error| error.to_string())?;
    if cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut temporary = Builder::new()
        .prefix("QiCut-OpenFilm-Preview-")
        .suffix(if downloaded.content_type == "audio/mpeg" {
            ".mp3"
        } else {
            ".m4a"
        })
        .tempfile()
        .map_err(|error| error.to_string())?;
    temporary
        .write_all(&downloaded.bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| error.to_string())?;

    qicut_run_audio_preview_source(
        temporary.path(),
        duration_us,
        cancel,
        active_child,
        clock_us,
        control,
    )
}

fn qicut_run_local_audio_preview(
    source_path: &Path,
    duration_state: &AtomicU64,
    cancel: &AtomicBool,
    active_child: &Arc<Mutex<Option<Child>>>,
    clock_us: &AtomicU64,
    control: &Arc<Mutex<QiCutLibraryPreviewControl>>,
    sender: &Sender<QiCutLibraryPreviewUpdate>,
) -> Result<(), String> {
    let source_path = qicut_resolve_local_audio_path(source_path)?;
    let source_signature = qicut_local_audio_signature(&source_path)?;
    let probe = QiCutMediaProbe::from_environment();
    let probe_future = probe.probe_file(&source_path);
    tokio::pin!(probe_future);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("QiCut could not start local audio inspection: {error}"))?;
    let media_info = runtime.block_on(async {
        loop {
            tokio::select! {
                result = &mut probe_future => break Some(result),
                () = tokio::time::sleep(Duration::from_millis(20)) => {
                    if cancel.load(Ordering::Acquire) {
                        break None;
                    }
                }
            }
        }
    });
    let Some(media_info) = media_info else {
        return Ok(());
    };
    let media_info = media_info.map_err(|error| error.to_string())?;
    if media_info.audio_streams.is_empty() {
        return Err("FFprobe did not find an audio stream in this file".to_owned());
    }
    let duration_us = media_info
        .duration_us
        .filter(|duration| *duration > 0)
        .ok_or_else(|| "The audio file does not report a usable duration".to_owned())?
        .min(QICUT_LIBRARY_PREVIEW_MAX_DURATION_US);
    if qicut_local_audio_signature(&source_path)? != source_signature {
        return Err(
            "The audio file changed during preview inspection; refresh the index".to_owned(),
        );
    }
    if cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    duration_state.store(duration_us, Ordering::Release);
    if sender
        .send(QiCutLibraryPreviewUpdate::Duration(duration_us))
        .is_err()
    {
        return Ok(());
    }
    qicut_run_audio_preview_source(
        &source_path,
        duration_us,
        cancel,
        active_child,
        clock_us,
        control,
    )
}

fn qicut_run_inline_audio_preview(
    audio_data: &[u8],
    duration_state: &AtomicU64,
    cancel: &AtomicBool,
    active_child: &Arc<Mutex<Option<Child>>>,
    clock_us: &AtomicU64,
    control: &Arc<Mutex<QiCutLibraryPreviewControl>>,
    sender: &Sender<QiCutLibraryPreviewUpdate>,
) -> Result<(), String> {
    let mut temporary = Builder::new()
        .prefix("QiCut-Library-Preview-")
        .suffix(".m4a")
        .tempfile()
        .map_err(|error| format!("Could not create a temporary QiCut preview file: {error}"))?;
    temporary
        .write_all(audio_data)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| format!("Could not prepare the bundled audio preview: {error}"))?;
    qicut_run_local_audio_preview(
        temporary.path(),
        duration_state,
        cancel,
        active_child,
        clock_us,
        control,
        sender,
    )
}

fn qicut_resolve_local_audio_path(path: &Path) -> Result<PathBuf, String> {
    let label = path.to_string_lossy();
    if !path.is_absolute() || label.starts_with("\\\\") || label.starts_with("//") {
        return Err("Local audio preview requires an absolute non-network file path".to_owned());
    }
    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("Local audio preview requires a regular file, not a symlink".to_owned());
    }
    let canonical_path = fs::canonicalize(path).map_err(|error| error.to_string())?;
    let canonical_metadata =
        fs::symlink_metadata(&canonical_path).map_err(|error| error.to_string())?;
    if canonical_metadata.file_type().is_symlink() || !canonical_metadata.is_file() {
        return Err("Local audio preview source changed while resolving its path".to_owned());
    }
    Ok(canonical_path)
}

fn qicut_local_audio_signature(path: &Path) -> Result<(u64, u128), String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    let modified = metadata
        .modified()
        .map_err(|error| format!("Could not read audio file modification time: {error}"))?
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| format!("Audio file modification time is invalid: {error}"))?
        .as_nanos();
    Ok((metadata.len(), modified))
}

fn qicut_run_audio_preview_source(
    source_path: &Path,
    duration_us: u64,
    cancel: &AtomicBool,
    active_child: &Arc<Mutex<Option<Child>>>,
    clock_us: &AtomicU64,
    control: &Arc<Mutex<QiCutLibraryPreviewControl>>,
) -> Result<(), String> {
    let ffmpeg = env::var_os("QICUT_FFMPEG")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "ffmpeg".into());
    let mut output = QiCutWaveAudioOutput::open()?;
    let mut start_position_us = 0;
    loop {
        if cancel.load(Ordering::Acquire) || start_position_us >= duration_us {
            if start_position_us >= duration_us {
                clock_us.store(duration_us, Ordering::Release);
            }
            return Ok(());
        }
        let position = format!("{:.6}", start_position_us as f64 / 1_000_000.0);
        let remaining = format!(
            "{:.6}",
            duration_us.saturating_sub(start_position_us) as f64 / 1_000_000.0
        );
        let mut child = qicut_media::qicut_media_worker(&ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-nostats",
                "-nostdin",
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(source_path)
            .args(["-ss"])
            .arg(position)
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-t"])
            .arg(remaining)
            .args(["-ar"])
            .arg(QICUT_AUDIO_SAMPLE_RATE.to_string())
            .args([
                "-ac",
                "2",
                "-threads",
                "1",
                "-c:a",
                "pcm_s16le",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("QiCut could not start FFmpeg for audio preview: {error}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "QiCut could not open the FFmpeg preview audio stream".to_owned())?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| "QiCut could not open the FFmpeg preview error stream".to_owned())?;
        {
            let mut active = active_child
                .lock()
                .map_err(|_| "QiCut library preview process state is unavailable".to_owned())?;
            *active = Some(child);
        }
        if cancel.load(Ordering::Acquire) {
            qicut_stop_library_preview_child(active_child);
        }
        let stderr_reader = thread::Builder::new()
            .name("qicut-preview-stderr".to_owned())
            .spawn(move || qicut_read_bounded_preview_stderr(&mut stderr))
            .map_err(|error| format!("QiCut could not monitor FFmpeg preview output: {error}"))?;
        let sample_origin = output.played_sample_frames()?;
        let stream_state = QiCutLibraryPreviewPcmState {
            start_position_us,
            sample_origin,
            duration_us,
            clock_us,
            control,
        };
        let playback =
            qicut_stream_openfilm_preview_pcm(&mut stdout, &mut output, cancel, &stream_state);
        drop(stdout);
        if cancel.load(Ordering::Acquire)
            || matches!(&playback, Ok(QiCutLibraryPreviewPlayback::Seek(_)))
        {
            qicut_stop_library_preview_child(active_child);
        }
        let status = qicut_wait_library_preview_child(active_child)?;
        let stderr = stderr_reader
            .join()
            .map_err(|_| "QiCut could not collect FFmpeg preview diagnostics".to_owned())?
            .map_err(|error| format!("QiCut could not read FFmpeg preview diagnostics: {error}"))?;
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        match playback? {
            QiCutLibraryPreviewPlayback::Seek(position_us) => {
                // Reopening the WinMM device gives the new decoder segment a zeroed sample clock.
                drop(output);
                output = QiCutWaveAudioOutput::open()?;
                start_position_us = position_us.min(duration_us);
                clock_us.store(start_position_us, Ordering::Release);
            }
            QiCutLibraryPreviewPlayback::Finished => {
                if !status.success() {
                    let diagnostic = String::from_utf8_lossy(&stderr).trim().to_owned();
                    return Err(if diagnostic.is_empty() {
                        "FFmpeg could not decode the selected audio file".to_owned()
                    } else {
                        format!("FFmpeg could not decode the selected audio file: {diagnostic}")
                    });
                }
                return Ok(());
            }
        }
    }
}

enum QiCutLibraryPreviewPlayback {
    Finished,
    Seek(u64),
}

struct QiCutLibraryPreviewPcmState<'a> {
    start_position_us: u64,
    sample_origin: u64,
    duration_us: u64,
    clock_us: &'a AtomicU64,
    control: &'a Mutex<QiCutLibraryPreviewControl>,
}

fn qicut_stream_openfilm_preview_pcm(
    stdout: &mut impl Read,
    output: &mut QiCutWaveAudioOutput,
    cancel: &AtomicBool,
    stream_state: &QiCutLibraryPreviewPcmState<'_>,
) -> Result<QiCutLibraryPreviewPlayback, String> {
    let mut pending = Vec::with_capacity(QICUT_AUDIO_BUFFER_BYTES);
    let mut read_buffer = vec![0; QICUT_AUDIO_BUFFER_BYTES];
    let mut stream_eof = false;
    let mut output_started = false;
    let mut paused = false;
    let mut total_queued_frames = 0_u64;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Ok(QiCutLibraryPreviewPlayback::Finished);
        }
        let (requested_pause, seek_to_us) = {
            let mut control = stream_state
                .control
                .lock()
                .map_err(|_| "QiCut library preview controls are unavailable".to_owned())?;
            (control.paused, control.seek_to_us.take())
        };
        if let Some(position_us) = seek_to_us {
            return Ok(QiCutLibraryPreviewPlayback::Seek(position_us));
        }
        if paused != requested_pause {
            if output_started {
                if requested_pause {
                    output.pause()?;
                } else {
                    output.start()?;
                }
            }
            paused = requested_pause;
        }
        if output_started {
            let played_frames = output
                .played_sample_frames()?
                .saturating_sub(stream_state.sample_origin);
            let elapsed_us = (u128::from(played_frames) * 1_000_000
                / u128::from(QICUT_AUDIO_SAMPLE_RATE))
            .min(u128::from(
                stream_state
                    .duration_us
                    .saturating_sub(stream_state.start_position_us),
            )) as u64;
            stream_state.clock_us.store(
                stream_state.start_position_us.saturating_add(elapsed_us),
                Ordering::Release,
            );
        }

        if !stream_eof && pending.len() < QICUT_AUDIO_BUFFER_BYTES {
            let bytes_read = stdout
                .read(&mut read_buffer)
                .map_err(|error| format!("QiCut could not read FFmpeg preview audio: {error}"))?;
            if bytes_read == 0 {
                stream_eof = true;
            } else {
                pending.extend_from_slice(&read_buffer[..bytes_read]);
            }
        }

        if stream_eof && !pending.len().is_multiple_of(4) {
            return Err("FFmpeg preview ended on a partial stereo PCM frame".to_owned());
        }
        let queue_bytes = if pending.len() >= QICUT_AUDIO_BUFFER_BYTES {
            QICUT_AUDIO_BUFFER_BYTES
        } else if stream_eof {
            pending.len()
        } else {
            0
        };
        if queue_bytes > 0 {
            match output.queue_pcm(&pending[..queue_bytes])? {
                true => {
                    pending.drain(..queue_bytes);
                    total_queued_frames += (queue_bytes / 4) as u64;
                }
                false => {
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
            }
        }

        let queued_buffers_after_queue = output.queued_buffers()?;
        if !output_started
            && (queued_buffers_after_queue >= QICUT_AUDIO_BUFFER_COUNT / 2
                || (stream_eof && pending.is_empty()))
        {
            if queued_buffers_after_queue > 0 && !paused {
                output.start()?;
                output_started = true;
            } else if queued_buffers_after_queue == 0 {
                stream_state
                    .clock_us
                    .store(stream_state.duration_us, Ordering::Release);
                return Ok(QiCutLibraryPreviewPlayback::Finished);
            }
        }

        if stream_eof && pending.is_empty() {
            let queued_buffers = output.queued_buffers()?;
            if queued_buffers == 0 {
                stream_state
                    .clock_us
                    .store(stream_state.duration_us, Ordering::Release);
                return Ok(QiCutLibraryPreviewPlayback::Finished);
            }
            if output_started
                && output
                    .played_sample_frames()?
                    .saturating_sub(stream_state.sample_origin)
                    >= total_queued_frames
            {
                stream_state
                    .clock_us
                    .store(stream_state.duration_us, Ordering::Release);
                return Ok(QiCutLibraryPreviewPlayback::Finished);
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn qicut_read_bounded_preview_stderr(stderr: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut output = Vec::with_capacity(QICUT_LIBRARY_PREVIEW_STDERR_MAX_BYTES);
    let mut buffer = [0; 8192];
    loop {
        let read = stderr.read(&mut buffer)?;
        if read == 0 {
            return Ok(output);
        }
        let keep = (QICUT_LIBRARY_PREVIEW_STDERR_MAX_BYTES - output.len()).min(read);
        output.extend_from_slice(&buffer[..keep]);
    }
}

fn qicut_stop_library_preview_child(active_child: &Arc<Mutex<Option<Child>>>) {
    if let Ok(mut active) = active_child.lock()
        && let Some(child) = active.as_mut()
    {
        let _ = child.kill();
    }
}

fn qicut_wait_library_preview_child(
    active_child: &Arc<Mutex<Option<Child>>>,
) -> Result<std::process::ExitStatus, String> {
    let mut child = active_child
        .lock()
        .map_err(|_| "QiCut library preview process state is unavailable".to_owned())?
        .take()
        .ok_or_else(|| "QiCut FFmpeg preview process is unavailable".to_owned())?;
    child
        .wait()
        .map_err(|error| format!("QiCut could not wait for FFmpeg preview: {error}"))
}
