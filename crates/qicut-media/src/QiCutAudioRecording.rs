//! Native Windows microphone capture for editable QiCut voice-over recordings.

use std::{
    collections::HashSet,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tempfile::TempDir;
use thiserror::Error;
use tokio::time::timeout;

use crate::qicut_media_command;

const QICUT_AUDIO_DEVICE_SCAN_TIMEOUT: Duration = Duration::from_secs(12);
const QICUT_AUDIO_RECORDING_STOP_TIMEOUT: Duration = Duration::from_secs(10);
const QICUT_AUDIO_DEVICE_LIMIT: usize = 64;
const QICUT_AUDIO_DEVICE_NAME_LIMIT: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QiCutAudioInputDevice {
    /// Exact DirectShow display name passed to FFmpeg as a single process argument.
    pub name: String,
}

#[derive(Debug, Error)]
pub enum QiCutAudioRecordingError {
    #[error("FFmpeg could not enumerate Windows audio input devices: {0}")]
    DeviceEnumeration(String),
    #[error("FFmpeg did not find a Windows audio input device")]
    NoAudioInputDevices,
    #[error(
        "the selected audio input device name is empty, too long, or contains control characters"
    )]
    InvalidDeviceName,
    #[error("could not create a temporary voice-over recording: {0}")]
    TemporaryDirectory(#[source] io::Error),
    #[error("could not start microphone recording: {0}")]
    Start(#[source] io::Error),
    #[error(
        "FFmpeg could not open the microphone. Check Windows microphone privacy settings and device availability. {0}"
    )]
    DeviceUnavailable(String),
    #[error("could not finalize microphone recording: {0}")]
    Finalize(#[source] io::Error),
    #[error("FFmpeg did not finish the recording within 10 seconds")]
    FinalizeTimeout,
    #[error("FFmpeg did not produce a readable WAV recording")]
    EmptyRecording,
}

/// Enumerate DirectShow audio inputs without blocking the desktop UI thread.
pub async fn qicut_audio_input_devices()
-> Result<Vec<QiCutAudioInputDevice>, QiCutAudioRecordingError> {
    let executable = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut command = qicut_media_command(executable);
    command
        .args([
            "-hide_banner",
            "-list_devices",
            "true",
            "-f",
            "dshow",
            "-i",
            "dummy",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = timeout(QICUT_AUDIO_DEVICE_SCAN_TIMEOUT, command.output())
        .await
        .map_err(|_| {
            QiCutAudioRecordingError::DeviceEnumeration(
                "the device scan timed out after 12 seconds".to_owned(),
            )
        })?
        .map_err(|error| QiCutAudioRecordingError::DeviceEnumeration(error.to_string()))?;
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    let devices = qicut_parse_audio_input_devices(&diagnostic);
    if !devices.is_empty() {
        return Ok(devices);
    }

    let diagnostic = diagnostic.trim();
    let lower = diagnostic.to_ascii_lowercase();
    if lower.contains("unknown input format") && lower.contains("dshow") {
        return Err(QiCutAudioRecordingError::DeviceEnumeration(
            "this FFmpeg build does not include the DirectShow (dshow) input device".to_owned(),
        ));
    }
    if !output.status.success() && !diagnostic.is_empty() {
        return Err(QiCutAudioRecordingError::DeviceEnumeration(
            qicut_bounded_audio_diagnostic(diagnostic),
        ));
    }
    Err(QiCutAudioRecordingError::NoAudioInputDevices)
}

fn qicut_parse_audio_input_devices(output: &str) -> Vec<QiCutAudioInputDevice> {
    let mut devices = Vec::new();
    let mut names = HashSet::new();
    for line in output.lines() {
        if !line.contains("(audio)") {
            continue;
        }
        let Some((_, quoted)) = line.split_once('"') else {
            continue;
        };
        let Some((name, _)) = quoted.split_once('"') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty()
            || name.len() > QICUT_AUDIO_DEVICE_NAME_LIMIT
            || name.chars().any(char::is_control)
            || !names.insert(name.to_owned())
        {
            continue;
        }
        devices.push(QiCutAudioInputDevice {
            name: name.to_owned(),
        });
        if devices.len() == QICUT_AUDIO_DEVICE_LIMIT {
            break;
        }
    }
    devices
}

fn qicut_bounded_audio_diagnostic(diagnostic: &str) -> String {
    const MAX_BYTES: usize = 1024;
    if diagnostic.len() <= MAX_BYTES {
        return diagnostic.to_owned();
    }
    let mut end = MAX_BYTES;
    while !diagnostic.is_char_boundary(end) {
        end -= 1;
    }
    let mut start = end.saturating_sub(768);
    while !diagnostic.is_char_boundary(start) {
        start += 1;
    }
    format!("{}…", &diagnostic[start..end])
}

/// Own the FFmpeg process and its private temporary directory until stop or discard.
pub struct QiCutAudioRecording {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    temporary_directory: Option<TempDir>,
    output_path: PathBuf,
    log_path: PathBuf,
}

impl QiCutAudioRecording {
    /// Stop FFmpeg cleanly so it can write the WAV duration and data-size headers.
    pub fn stop(mut self) -> Result<QiCutRecordedAudio, QiCutAudioRecordingError> {
        let mut stdin_error = None;
        if let Some(mut stdin) = self.stdin.take()
            && let Err(error) = stdin.write_all(b"q\n").and_then(|()| stdin.flush())
        {
            stdin_error = Some(error);
        }

        let deadline = Instant::now() + QICUT_AUDIO_RECORDING_STOP_TIMEOUT;
        let child = self.child.as_mut().ok_or_else(|| {
            QiCutAudioRecordingError::Finalize(io::Error::other("process missing"))
        })?;
        let status = loop {
            if let Some(status) = child
                .try_wait()
                .map_err(QiCutAudioRecordingError::Finalize)?
            {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                self.child.take();
                return Err(stdin_error.map_or(
                    QiCutAudioRecordingError::FinalizeTimeout,
                    QiCutAudioRecordingError::Finalize,
                ));
            }
            thread::sleep(Duration::from_millis(40));
        };
        self.child.take();
        if !status.success() {
            return Err(self.qicut_device_unavailable_error());
        }

        let size_bytes = fs::metadata(&self.output_path)
            .map(|metadata| metadata.len())
            .unwrap_or_default();
        if size_bytes <= 44 {
            return Err(QiCutAudioRecordingError::EmptyRecording);
        }
        let temporary_directory = self
            .temporary_directory
            .take()
            .ok_or(QiCutAudioRecordingError::EmptyRecording)?;
        Ok(QiCutRecordedAudio {
            temporary_directory,
            path: self.output_path.clone(),
            size_bytes,
        })
    }

    /// Stop and remove an unfinished recording immediately.
    pub fn cancel(mut self) {
        self.qicut_stop_child();
        self.temporary_directory.take();
    }

    fn qicut_device_unavailable_error(&self) -> QiCutAudioRecordingError {
        let diagnostic = fs::read_to_string(&self.log_path).unwrap_or_default();
        let diagnostic = qicut_bounded_audio_diagnostic(diagnostic.trim());
        QiCutAudioRecordingError::DeviceUnavailable(diagnostic)
    }

    fn qicut_stop_child(&mut self) {
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for QiCutAudioRecording {
    fn drop(&mut self) {
        self.qicut_stop_child();
    }
}

/// A finalized recording whose temporary WAV remains available until the import transaction ends.
pub struct QiCutRecordedAudio {
    temporary_directory: TempDir,
    path: PathBuf,
    size_bytes: u64,
}

impl QiCutRecordedAudio {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    pub fn temporary_directory_path(&self) -> &Path {
        self.temporary_directory.path()
    }

    /// Keep the WAV available for manual import if the project transaction cannot commit.
    pub fn keep(self) -> PathBuf {
        let Self {
            temporary_directory,
            path,
            ..
        } = self;
        let _ = temporary_directory.keep();
        path
    }
}

/// Start a 48 kHz mono PCM WAV recording from one enumerated DirectShow audio input.
pub fn qicut_audio_recording_start(
    device_name: &str,
) -> Result<QiCutAudioRecording, QiCutAudioRecordingError> {
    if device_name.is_empty()
        || device_name.len() > QICUT_AUDIO_DEVICE_NAME_LIMIT
        || device_name.chars().any(char::is_control)
    {
        return Err(QiCutAudioRecordingError::InvalidDeviceName);
    }
    let temporary_directory = tempfile::Builder::new()
        .prefix("QiCut-Voice-Over-")
        .tempdir()
        .map_err(QiCutAudioRecordingError::TemporaryDirectory)?;
    let output_path = temporary_directory.path().join("QiCut-Voice-Over.wav");
    let log_path = temporary_directory.path().join("QiCut-Voice-Over.log");
    let log = fs::File::create(&log_path).map_err(QiCutAudioRecordingError::Start)?;
    let executable = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut command = crate::qicut_media_worker(executable);
    let escaped_device_name = device_name.replace('\\', "\\\\").replace(':', "\\:");
    command
        .args([
            "-hide_banner",
            "-nostats",
            "-loglevel",
            "error",
            "-thread_queue_size",
            "512",
            "-f",
            "dshow",
            "-i",
        ])
        .arg(format!("audio={escaped_device_name}"))
        .args([
            "-vn",
            "-ac",
            "1",
            "-ar",
            "48000",
            "-c:a",
            "pcm_s16le",
            "-f",
            "wav",
            "-y",
        ])
        .arg(&output_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log));
    let mut child = command.spawn().map_err(QiCutAudioRecordingError::Start)?;
    let Some(stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        drop(temporary_directory);
        return Err(QiCutAudioRecordingError::Start(io::Error::other(
            "FFmpeg did not provide its stop-control pipe",
        )));
    };
    thread::sleep(Duration::from_millis(200));
    match child.try_wait() {
        Ok(Some(status)) => {
            let diagnostic = fs::read_to_string(&log_path).unwrap_or_default();
            drop(temporary_directory);
            if !status.success() {
                return Err(QiCutAudioRecordingError::DeviceUnavailable(
                    qicut_bounded_audio_diagnostic(diagnostic.trim()),
                ));
            }
            return Err(QiCutAudioRecordingError::EmptyRecording);
        }
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            drop(temporary_directory);
            return Err(QiCutAudioRecordingError::Start(error));
        }
        Ok(None) => {}
    }
    Ok(QiCutAudioRecording {
        child: Some(child),
        stdin: Some(stdin),
        temporary_directory: Some(temporary_directory),
        output_path,
        log_path,
    })
}
