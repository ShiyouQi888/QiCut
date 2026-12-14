//! Bounded preparation of registered QiCut audio for provider voice cloning.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use tempfile::TempDir;
use thiserror::Error;
use tokio::{process::Command, time::timeout};

pub const QICUT_VOICE_SAMPLE_MIN_DURATION_SECONDS: u32 = 5;
pub const QICUT_INWORLD_VOICE_SAMPLE_MAX_DURATION_SECONDS: u32 = 30;
pub const QICUT_ELEVENLABS_VOICE_SAMPLE_MAX_DURATION_SECONDS: u32 = 180;
pub const QICUT_VOICE_SAMPLE_SAMPLE_RATE_HZ: u32 = 24_000;
pub const QICUT_VOICE_SAMPLE_MAX_SOURCE_BYTES: u64 = 512 << 20;
const QICUT_VOICE_SAMPLE_MAX_OUTPUT_BYTES: usize = 9 << 20;
const QICUT_VOICE_SAMPLE_PREPARATION_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Error)]
pub enum QiCutVoiceSampleError {
    #[error("cannot inspect the registered QiCut voice sample: {0}")]
    InspectSource(std::io::Error),
    #[error(
        "the registered QiCut voice sample must be a non-empty regular file, not a symbolic link"
    )]
    InvalidSource,
    #[error(
        "the registered QiCut voice sample is {size_bytes} bytes; the limit is {maximum_size_bytes} bytes"
    )]
    SourceTooLarge {
        size_bytes: u64,
        maximum_size_bytes: u64,
    },
    #[error("cannot create a temporary QiCut voice sample workspace: {0}")]
    TemporaryWorkspace(std::io::Error),
    #[error("cannot start FFmpeg to prepare the QiCut voice sample: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("FFmpeg voice sample preparation timed out after {timeout_ms} ms")]
    Timeout { timeout_ms: u64 },
    #[error("FFmpeg could not decode the first audio stream for voice cloning (status {status})")]
    ProcessFailed { status: String },
    #[error("FFmpeg did not create a regular QiCut PCM WAV voice sample")]
    OutputMissing,
    #[error(
        "prepared QiCut voice sample is {size_bytes} bytes; the limit is {maximum_size_bytes} bytes"
    )]
    OutputTooLarge {
        size_bytes: usize,
        maximum_size_bytes: usize,
    },
    #[error(
        "prepared voice sample must contain 5–{maximum_duration_seconds} seconds of mono 24 kHz, 16-bit PCM WAV audio"
    )]
    InvalidWav { maximum_duration_seconds: u32 },
    #[error("cannot read the prepared QiCut voice sample: {0}")]
    ReadOutput(std::io::Error),
}

/// A validated, bounded mono 24 kHz, 16-bit PCM WAV sample.
pub struct QiCutPreparedVoiceSample {
    _temporary_directory: TempDir,
    bytes: Vec<u8>,
}

impl QiCutPreparedVoiceSample {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Convert the first 30 seconds of a registered source for Inworld voice cloning.
pub async fn qicut_prepare_inworld_voice_sample(
    media_path: impl AsRef<Path>,
) -> Result<QiCutPreparedVoiceSample, QiCutVoiceSampleError> {
    qicut_prepare_voice_sample(media_path, QICUT_INWORLD_VOICE_SAMPLE_MAX_DURATION_SECONDS).await
}

/// Convert up to 180 seconds of a registered source for ElevenLabs voice cloning.
pub async fn qicut_prepare_elevenlabs_voice_sample(
    media_path: impl AsRef<Path>,
) -> Result<QiCutPreparedVoiceSample, QiCutVoiceSampleError> {
    qicut_prepare_voice_sample(
        media_path,
        QICUT_ELEVENLABS_VOICE_SAMPLE_MAX_DURATION_SECONDS,
    )
    .await
}

async fn qicut_prepare_voice_sample(
    media_path: impl AsRef<Path>,
    maximum_duration_seconds: u32,
) -> Result<QiCutPreparedVoiceSample, QiCutVoiceSampleError> {
    let media_path = media_path.as_ref();
    let source_metadata =
        fs::symlink_metadata(media_path).map_err(QiCutVoiceSampleError::InspectSource)?;
    if !source_metadata.is_file()
        || source_metadata.file_type().is_symlink()
        || source_metadata.len() == 0
    {
        return Err(QiCutVoiceSampleError::InvalidSource);
    }
    if source_metadata.len() > QICUT_VOICE_SAMPLE_MAX_SOURCE_BYTES {
        return Err(QiCutVoiceSampleError::SourceTooLarge {
            size_bytes: source_metadata.len(),
            maximum_size_bytes: QICUT_VOICE_SAMPLE_MAX_SOURCE_BYTES,
        });
    }

    let temporary_directory = tempfile::Builder::new()
        .prefix("QiCut-Voice-Sample-")
        .tempdir()
        .map_err(QiCutVoiceSampleError::TemporaryWorkspace)?;
    let output_path = temporary_directory.path().join("QiCut-Voice-Sample.wav");
    let executable = env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut command = Command::new(executable);
    command
        .args([
            "-nostdin",
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(media_path)
        .args(["-vn", "-map", "0:a:0", "-t"])
        .arg(maximum_duration_seconds.to_string())
        .args([
            "-ac",
            "1",
            "-ar",
            "24000",
            "-c:a",
            "pcm_s16le",
            "-threads",
            "1",
            "-f",
            "wav",
        ])
        .arg(&output_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let status = timeout(QICUT_VOICE_SAMPLE_PREPARATION_TIMEOUT, command.status())
        .await
        .map_err(|_| QiCutVoiceSampleError::Timeout {
            timeout_ms: QICUT_VOICE_SAMPLE_PREPARATION_TIMEOUT
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        })?
        .map_err(QiCutVoiceSampleError::Spawn)?;
    if !status.success() {
        return Err(QiCutVoiceSampleError::ProcessFailed {
            status: status.code().map_or_else(
                || "terminated by signal".to_owned(),
                |code| code.to_string(),
            ),
        });
    }

    let output_metadata =
        fs::symlink_metadata(&output_path).map_err(|_| QiCutVoiceSampleError::OutputMissing)?;
    if !output_metadata.is_file() || output_metadata.file_type().is_symlink() {
        return Err(QiCutVoiceSampleError::OutputMissing);
    }
    let output_size = usize::try_from(output_metadata.len()).unwrap_or(usize::MAX);
    if output_size > QICUT_VOICE_SAMPLE_MAX_OUTPUT_BYTES {
        return Err(QiCutVoiceSampleError::OutputTooLarge {
            size_bytes: output_size,
            maximum_size_bytes: QICUT_VOICE_SAMPLE_MAX_OUTPUT_BYTES,
        });
    }
    let bytes = fs::read(&output_path).map_err(QiCutVoiceSampleError::ReadOutput)?;
    if bytes.len() != output_size
        || !qicut_voice_sample_is_pcm_wav(&bytes, maximum_duration_seconds)
    {
        return Err(QiCutVoiceSampleError::InvalidWav {
            maximum_duration_seconds,
        });
    }
    Ok(QiCutPreparedVoiceSample {
        _temporary_directory: temporary_directory,
        bytes,
    })
}

fn qicut_voice_sample_is_pcm_wav(bytes: &[u8], maximum_duration_seconds: u32) -> bool {
    if bytes.len() < 44 || !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return false;
    }
    let Some(riff_size) = bytes
        .get(4..8)
        .and_then(|value| value.try_into().ok())
        .map(u32::from_le_bytes)
    else {
        return false;
    };
    if usize::try_from(riff_size)
        .ok()
        .and_then(|size| size.checked_add(8))
        != Some(bytes.len())
    {
        return false;
    }

    let mut offset = 12_usize;
    let mut pcm_format = None;
    let mut pcm_data_bytes = None;
    while offset.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let chunk_id = &bytes[offset..offset + 4];
        let Some(chunk_size) = bytes
            .get(offset + 4..offset + 8)
            .and_then(|value| value.try_into().ok())
            .map(u32::from_le_bytes)
            .and_then(|size| usize::try_from(size).ok())
        else {
            return false;
        };
        let chunk_start = offset + 8;
        let Some(chunk_end) = chunk_start.checked_add(chunk_size) else {
            return false;
        };
        if chunk_end > bytes.len() {
            return false;
        }
        if chunk_id == b"fmt " && chunk_size >= 16 {
            let format = u16::from_le_bytes([bytes[chunk_start], bytes[chunk_start + 1]]);
            let channels = u16::from_le_bytes([bytes[chunk_start + 2], bytes[chunk_start + 3]]);
            let sample_rate = u32::from_le_bytes(
                bytes[chunk_start + 4..chunk_start + 8]
                    .try_into()
                    .unwrap_or_default(),
            );
            let bits_per_sample =
                u16::from_le_bytes([bytes[chunk_start + 14], bytes[chunk_start + 15]]);
            pcm_format = Some((format, channels, sample_rate, bits_per_sample));
        } else if chunk_id == b"data" {
            pcm_data_bytes = Some(chunk_size);
        }
        let Some(next_offset) = chunk_end.checked_add(chunk_size % 2) else {
            return false;
        };
        offset = next_offset;
    }

    let sample_rate = usize::try_from(QICUT_VOICE_SAMPLE_SAMPLE_RATE_HZ).unwrap_or(usize::MAX);
    let minimum_data_bytes = usize::try_from(QICUT_VOICE_SAMPLE_MIN_DURATION_SECONDS)
        .ok()
        .and_then(|seconds| seconds.checked_mul(sample_rate))
        .and_then(|samples| samples.checked_mul(2));
    let maximum_data_bytes = usize::try_from(maximum_duration_seconds)
        .ok()
        .and_then(|seconds| seconds.checked_mul(sample_rate))
        .and_then(|samples| samples.checked_mul(2));
    matches!(pcm_format, Some((1, 1, 24_000, 16)))
        && pcm_data_bytes.is_some_and(|size| {
            minimum_data_bytes.is_some_and(|minimum| size >= minimum)
                && maximum_data_bytes.is_some_and(|maximum| size <= maximum)
        })
}
