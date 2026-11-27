//! QiCut media probing through a bounded, network-disabled FFprobe subprocess.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use qicut_project::{QiCutAssetKind, QiCutRational};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::{process::Command, time::timeout};

const QICUT_FFPROBE_TIMEOUT: Duration = Duration::from_secs(30);
const QICUT_SPEECH_PREPARATION_TIMEOUT: Duration = Duration::from_secs(600);
const QICUT_LOCAL_CATALOG_MAX_ENTRIES: usize = 20_000;
const QICUT_LOCAL_CATALOG_MAX_DEPTH: usize = 8;
const QICUT_LOCAL_CATALOG_MAX_RESULTS: usize = 100;

#[derive(Clone, Debug)]
pub struct QiCutMediaProbe {
    executable: PathBuf,
    timeout: Duration,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutMediaInfo {
    pub duration_us: Option<u64>,
    pub size_bytes: Option<u64>,
    pub bit_rate_bps: Option<u64>,
    pub format_names: Vec<String>,
    pub video_streams: Vec<QiCutVideoStream>,
    pub audio_streams: Vec<QiCutAudioStream>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutMediaImportAnalysis {
    pub media_info: QiCutMediaInfo,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
}

#[derive(Debug, Error)]
pub enum QiCutMediaImportAnalysisError {
    #[error(transparent)]
    Probe(#[from] QiCutMediaError),
    #[error("FFprobe did not find a supported audio or video stream")]
    UnsupportedMedia,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutVideoStream {
    pub index: u32,
    pub codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<QiCutRational>,
    pub pixel_format: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutAudioStream {
    pub index: u32,
    pub codec: Option<String>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutBuiltinSound {
    pub id: &'static str,
    pub title: &'static str,
    pub title_zh: &'static str,
    pub collection: &'static str,
    pub duration_us: u64,
    pub tags: &'static str,
    pub license: &'static str,
    pub size_bytes: usize,
    #[serde(skip)]
    pub data: &'static [u8],
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutBuiltinSoundSearchResult {
    pub id: &'static str,
    pub title: &'static str,
    pub title_zh: &'static str,
    pub collection: &'static str,
    pub duration_us: u64,
    pub tags: Vec<&'static str>,
    pub license: &'static str,
    pub size_bytes: usize,
    pub relevance_score: u32,
}

#[derive(Debug, Error)]
pub enum QiCutBuiltinLibraryError {
    #[error("result limit must be from 1 through 100")]
    InvalidLimit,
}

macro_rules! qicut_builtin_sound {
    ($id:literal, $title:literal, $title_zh:literal, $collection:literal, $duration_us:literal, $tags:literal, $data:expr) => {
        QiCutBuiltinSound {
            id: $id,
            title: $title,
            title_zh: $title_zh,
            collection: $collection,
            duration_us: $duration_us,
            tags: $tags,
            license: "CC0",
            size_bytes: $data.len(),
            data: $data,
        }
    };
}

const QICUT_BUILTIN_SOUNDS: &[QiCutBuiltinSound] = &[
    qicut_builtin_sound!(
        "sounds/whoosh.m4a",
        "Whoosh",
        "嗖·快速",
        "transition",
        700_000,
        "transition|whoosh|intense|zumbido",
        include_bytes!("QiCut-Library/QiCut-whoosh.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/whoosh-low.m4a",
        "Low whoosh",
        "嗖·低沉",
        "transition",
        1_200_000,
        "transition|whoosh|low|zumbido",
        include_bytes!("QiCut-Library/QiCut-whoosh-low.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/swish.m4a",
        "Swish",
        "刷",
        "transition",
        350_000,
        "whoosh|transition|swish|silbido",
        include_bytes!("QiCut-Library/QiCut-swish.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/riser.m4a",
        "Riser",
        "上升音",
        "transition",
        2_200_000,
        "trailer|riser|transition|subida",
        include_bytes!("QiCut-Library/QiCut-riser.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/drop.m4a",
        "Drop",
        "下落音",
        "transition",
        1_400_000,
        "drop|water|transition|caida",
        include_bytes!("QiCut-Library/QiCut-drop.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/ding.m4a",
        "Ding",
        "叮",
        "ui",
        1_400_000,
        "chime|ui|ding|interface",
        include_bytes!("QiCut-Library/QiCut-ding.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/pop.m4a",
        "Pop",
        "啵",
        "ui",
        150_000,
        "pop|bubble-pop|ui|interface",
        include_bytes!("QiCut-Library/QiCut-pop.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/click.m4a",
        "Click",
        "点击",
        "ui",
        60_000,
        "ui|click|clic|interface",
        include_bytes!("QiCut-Library/QiCut-click.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/typing.m4a",
        "Typing",
        "键盘打字",
        "ui",
        1_750_000,
        "typing|ui|tecleo|interface",
        include_bytes!("QiCut-Library/QiCut-typing.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/shutter.m4a",
        "Camera shutter",
        "相机快门",
        "ui",
        300_000,
        "camera|ui|shutter|obturador|interface",
        include_bytes!("QiCut-Library/QiCut-shutter.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/buzz.m4a",
        "Phone buzz",
        "手机震动",
        "ui",
        900_000,
        "ui|phone|buzz|vibration|interface",
        include_bytes!("QiCut-Library/QiCut-buzz.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/notify.m4a",
        "Notification",
        "提示音",
        "ui",
        800_000,
        "ui|chime|notification|notify|interface",
        include_bytes!("QiCut-Library/QiCut-notify.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/tick.m4a",
        "Clock ticking",
        "时钟滴答",
        "ui",
        2_000_000,
        "clock|countdown|click|ui|tick|tictac|interface",
        include_bytes!("QiCut-Library/QiCut-tick.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/boom.m4a",
        "Boom",
        "重低音",
        "impact",
        1_600_000,
        "impact|explosion|bass|boom|estruendo",
        include_bytes!("QiCut-Library/QiCut-boom.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/hit.m4a",
        "Hit",
        "打击",
        "impact",
        500_000,
        "impact|hit|golpe",
        include_bytes!("QiCut-Library/QiCut-hit.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/kick.m4a",
        "Kick drum",
        "鼓点",
        "impact",
        450_000,
        "drums|impact|kick|drum|bombo",
        include_bytes!("QiCut-Library/QiCut-kick.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/heartbeat.m4a",
        "Heartbeat",
        "心跳",
        "impact",
        1_600_000,
        "heartbeat|impact|latido",
        include_bytes!("QiCut-Library/QiCut-heartbeat.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/zap.m4a",
        "Zap",
        "电流",
        "impact",
        400_000,
        "impact|zap|electric|descarga",
        include_bytes!("QiCut-Library/QiCut-zap.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/rain.m4a",
        "Rain",
        "雨声",
        "ambience",
        8_000_000,
        "weather|rain|ambience|ambient|lluvia",
        include_bytes!("QiCut-Library/QiCut-rain.m4a")
    ),
    qicut_builtin_sound!(
        "sounds/wind.m4a",
        "Wind",
        "风声",
        "ambience",
        8_000_000,
        "weather|wind|woodwinds|ambience|ambient|viento",
        include_bytes!("QiCut-Library/QiCut-wind.m4a")
    ),
];

pub fn qicut_builtin_sound(id: &str) -> Option<&'static QiCutBuiltinSound> {
    QICUT_BUILTIN_SOUNDS.iter().find(|sound| sound.id == id)
}

pub fn qicut_search_builtin_sounds(
    query: &str,
    limit: usize,
) -> Result<Vec<QiCutBuiltinSoundSearchResult>, QiCutBuiltinLibraryError> {
    if !(1..=100).contains(&limit) {
        return Err(QiCutBuiltinLibraryError::InvalidLimit);
    }
    let terms = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let mut matches = QICUT_BUILTIN_SOUNDS
        .iter()
        .filter_map(|sound| {
            let tags = sound.tags.split('|').collect::<Vec<_>>();
            let searchable = format!(
                "{} {} {} {}",
                sound.id, sound.title, sound.title_zh, sound.collection
            )
            .to_lowercase();
            let mut relevance_score = 0_u32;
            for term in &terms {
                if !searchable.contains(term.as_str())
                    && !tags.iter().any(|tag| tag.to_lowercase().contains(term))
                {
                    return None;
                }
                relevance_score = relevance_score.saturating_add(
                    if sound.title.to_lowercase().contains(term)
                        || sound.title_zh.contains(term.as_str())
                    {
                        3
                    } else if tags.iter().any(|tag| tag.eq_ignore_ascii_case(term)) {
                        2
                    } else {
                        1
                    },
                );
            }
            Some((
                relevance_score,
                QiCutBuiltinSoundSearchResult {
                    id: sound.id,
                    title: sound.title,
                    title_zh: sound.title_zh,
                    collection: sound.collection,
                    duration_us: sound.duration_us,
                    tags,
                    license: sound.license,
                    size_bytes: sound.size_bytes,
                    relevance_score,
                },
            ))
        })
        .collect::<Vec<_>>();
    matches.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.id.cmp(right.1.id)));
    Ok(matches
        .into_iter()
        .take(limit)
        .map(|(_, result)| result)
        .collect())
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutLocalMediaSearchResult {
    pub path: PathBuf,
    pub file_name: String,
    pub kind: QiCutAssetKind,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutLocalMediaSearchResponse {
    pub root_path: PathBuf,
    pub query: String,
    pub entries_scanned: usize,
    pub truncated: bool,
    pub results: Vec<QiCutLocalMediaSearchResult>,
}

#[derive(Debug, Error)]
pub enum QiCutLocalMediaSearchError {
    #[error("catalog root must be an absolute local directory")]
    InvalidRoot,
    #[error("network catalog roots are not supported")]
    NetworkRoot,
    #[error("cannot access catalog root {path}: {source}")]
    RootAccess {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("catalog root is not a directory: {0}")]
    RootNotDirectory(PathBuf),
    #[error("result limit must be from 1 through 100")]
    InvalidLimit,
}

/// Search a caller-selected local folder without following symbolic links or making network
/// requests. This is the offline base for QiCut's media-provider workflow.
pub fn qicut_search_local_media(
    root: impl AsRef<Path>,
    query: &str,
    kind_filter: Option<QiCutAssetKind>,
    limit: usize,
) -> Result<QiCutLocalMediaSearchResponse, QiCutLocalMediaSearchError> {
    if !(1..=QICUT_LOCAL_CATALOG_MAX_RESULTS).contains(&limit) {
        return Err(QiCutLocalMediaSearchError::InvalidLimit);
    }
    let requested_root = root.as_ref();
    if !requested_root.is_absolute() {
        return Err(QiCutLocalMediaSearchError::InvalidRoot);
    }
    if qicut_path_is_network(requested_root) {
        return Err(QiCutLocalMediaSearchError::NetworkRoot);
    }
    let root_path = fs::canonicalize(requested_root).map_err(|source| {
        QiCutLocalMediaSearchError::RootAccess {
            path: requested_root.to_owned(),
            source,
        }
    })?;
    if qicut_path_is_network(&root_path) {
        return Err(QiCutLocalMediaSearchError::NetworkRoot);
    }
    if !root_path.is_dir() {
        return Err(QiCutLocalMediaSearchError::RootNotDirectory(root_path));
    }

    let query_terms = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let mut pending = vec![(root_path.clone(), 0_usize)];
    let mut results = Vec::new();
    let mut entries_scanned = 0_usize;
    let mut truncated = false;

    'directories: while let Some((directory, depth)) = pending.pop() {
        let Ok(directory) = fs::canonicalize(directory) else {
            truncated = true;
            continue;
        };
        if !directory.starts_with(&root_path) {
            continue;
        }
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => {
                truncated = true;
                continue;
            }
        };
        let mut children = Vec::new();
        for entry in entries {
            if entries_scanned == QICUT_LOCAL_CATALOG_MAX_ENTRIES {
                truncated = true;
                break 'directories;
            }
            entries_scanned += 1;
            let Ok(entry) = entry else {
                truncated = true;
                continue;
            };
            let Ok(file_type) = entry.file_type() else {
                truncated = true;
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                if depth < QICUT_LOCAL_CATALOG_MAX_DEPTH {
                    children.push(path);
                } else {
                    truncated = true;
                }
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let Some(kind) = qicut_local_media_kind(&path) else {
                continue;
            };
            if kind_filter.is_some_and(|filter| filter != kind) {
                continue;
            }
            let Ok(canonical_path) = fs::canonicalize(&path) else {
                truncated = true;
                continue;
            };
            if !canonical_path.starts_with(&root_path) {
                continue;
            }
            let relative = canonical_path
                .strip_prefix(&root_path)
                .unwrap_or(&canonical_path);
            let searchable = relative.to_string_lossy().to_lowercase();
            if !query_terms
                .iter()
                .all(|term| searchable.contains(term.as_str()))
            {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                truncated = true;
                continue;
            };
            results.push((
                searchable,
                QiCutLocalMediaSearchResult {
                    file_name: entry.file_name().to_string_lossy().into_owned(),
                    path: canonical_path,
                    kind,
                    size_bytes: metadata.len(),
                },
            ));
        }
        children.sort_by_key(|path| path.file_name().map(|name| name.to_os_string()));
        pending.extend(children.into_iter().rev().map(|path| (path, depth + 1)));
    }

    results.sort_by(|(left, _), (right, _)| left.cmp(right));
    truncated |= results.len() > limit;
    let results = results
        .into_iter()
        .take(limit)
        .map(|(_, result)| result)
        .collect();
    Ok(QiCutLocalMediaSearchResponse {
        root_path,
        query: query.to_owned(),
        entries_scanned,
        truncated,
        results,
    })
}

fn qicut_local_media_kind(path: &Path) -> Option<QiCutAssetKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "mpg" | "mpeg" | "wmv" => {
            Some(QiCutAssetKind::Video)
        }
        "wav" | "mp3" | "aac" | "flac" | "m4a" | "ogg" | "opus" | "wma" | "aif" | "aiff" => {
            Some(QiCutAssetKind::Audio)
        }
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff" => {
            Some(QiCutAssetKind::Image)
        }
        _ => None,
    }
}

#[cfg(windows)]
fn qicut_path_is_network(path: &Path) -> bool {
    path.to_string_lossy().starts_with("\\\\")
}

#[cfg(not(windows))]
fn qicut_path_is_network(_path: &Path) -> bool {
    false
}

#[derive(Debug, Error)]
pub enum QiCutMediaError {
    #[error("cannot start FFprobe: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("FFprobe timed out after {timeout_ms} ms")]
    Timeout { timeout_ms: u64 },
    #[error("FFprobe exited with status {status}: {stderr}")]
    ProcessFailed { status: String, stderr: String },
    #[error("FFprobe returned invalid JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
}

#[derive(Debug, Error)]
pub enum QiCutSpeechPreparationError {
    #[error("cannot create a temporary QiCut speech workspace: {0}")]
    TemporaryWorkspace(#[from] std::io::Error),
    #[error("cannot start FFmpeg to prepare speech: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("FFmpeg speech preparation timed out after {timeout_ms} ms")]
    Timeout { timeout_ms: u64 },
    #[error(
        "FFmpeg could not extract an audio stream; check the asset's audio track and FFmpeg codecs"
    )]
    ProcessFailed { status: String },
    #[error("prepared speech is {size_bytes} bytes; the limit is {maximum_size_bytes} bytes")]
    TooLarge {
        size_bytes: u64,
        maximum_size_bytes: u64,
    },
    #[error("FFmpeg did not create a regular MP3 speech file")]
    OutputMissing,
}

/// A mono, 16 kHz, 32 kbps MP3 derived from one selected project media file.
/// The private temporary directory keeps the output alive until the caller drops this guard.
pub struct QiCutPreparedSpeech {
    _temporary_directory: tempfile::TempDir,
    path: PathBuf,
    size_bytes: u64,
}

impl QiCutPreparedSpeech {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }
}

/// Extract and compress only the first audio stream for a bounded transcription upload.
pub async fn qicut_prepare_speech_upload(
    media_path: impl AsRef<Path>,
    maximum_size_bytes: u64,
) -> Result<QiCutPreparedSpeech, QiCutSpeechPreparationError> {
    let media_path = media_path.as_ref();
    let temporary_directory = tempfile::Builder::new().prefix("QiCut-Speech-").tempdir()?;
    let output_path = temporary_directory.path().join("QiCut-Speech.mp3");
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
        .args([
            "-vn",
            "-map",
            "0:a:0",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-af",
            "aresample=async=1:first_pts=0",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "32k",
            "-threads",
            "1",
            "-f",
            "mp3",
        ])
        .arg(&output_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let status = timeout(QICUT_SPEECH_PREPARATION_TIMEOUT, command.status())
        .await
        .map_err(|_| QiCutSpeechPreparationError::Timeout {
            timeout_ms: QICUT_SPEECH_PREPARATION_TIMEOUT
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        })?
        .map_err(QiCutSpeechPreparationError::Spawn)?;
    if !status.success() {
        return Err(QiCutSpeechPreparationError::ProcessFailed {
            status: status.code().map_or_else(
                || "terminated by signal".to_owned(),
                |code| code.to_string(),
            ),
        });
    }
    let metadata = fs::symlink_metadata(&output_path)
        .map_err(|_| QiCutSpeechPreparationError::OutputMissing)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(QiCutSpeechPreparationError::OutputMissing);
    }
    if metadata.len() > maximum_size_bytes {
        return Err(QiCutSpeechPreparationError::TooLarge {
            size_bytes: metadata.len(),
            maximum_size_bytes,
        });
    }
    Ok(QiCutPreparedSpeech {
        _temporary_directory: temporary_directory,
        path: output_path,
        size_bytes: metadata.len(),
    })
}

impl QiCutMediaProbe {
    pub fn from_environment() -> Self {
        let executable = env::var_os("QICUT_FFPROBE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("ffprobe"));
        Self {
            executable,
            timeout: QICUT_FFPROBE_TIMEOUT,
        }
    }

    pub fn new(executable: impl Into<PathBuf>, timeout: Duration) -> Self {
        Self {
            executable: executable.into(),
            timeout,
        }
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    pub async fn probe_file(
        &self,
        media_path: impl AsRef<Path>,
    ) -> Result<QiCutMediaInfo, QiCutMediaError> {
        let mut command = Command::new(&self.executable);
        command
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-show_entries",
                "format=format_name,duration,size,bit_rate:stream=index,codec_type,codec_name,width,height,avg_frame_rate,r_frame_rate,pix_fmt,sample_rate,channels,channel_layout,duration",
                "-of",
                "json",
            ])
            .arg(media_path.as_ref())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let output = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutMediaError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })?
            .map_err(QiCutMediaError::Spawn)?;

        if !output.status.success() {
            return Err(QiCutMediaError::ProcessFailed {
                status: output.status.code().map_or_else(
                    || "terminated by signal".to_owned(),
                    |code| code.to_string(),
                ),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }

        let raw: QiCutRawProbe = serde_json::from_slice(&output.stdout)?;
        Ok(QiCutMediaInfo::from(raw))
    }
}

/// Inspect a local import candidate and apply QiCut's shared media-kind and duration rules.
pub async fn qicut_analyze_media_import(
    probe: &QiCutMediaProbe,
    media_path: impl AsRef<Path>,
) -> Result<QiCutMediaImportAnalysis, QiCutMediaImportAnalysisError> {
    let media_path = media_path.as_ref();
    let media_info = probe.probe_file(media_path).await?;
    let extension = media_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_image = matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "avif"
    );
    let kind = if is_image && !media_info.video_streams.is_empty() {
        QiCutAssetKind::Image
    } else if !media_info.video_streams.is_empty() {
        QiCutAssetKind::Video
    } else if !media_info.audio_streams.is_empty() {
        QiCutAssetKind::Audio
    } else {
        return Err(QiCutMediaImportAnalysisError::UnsupportedMedia);
    };
    let duration_us = if kind == QiCutAssetKind::Image {
        None
    } else {
        media_info.duration_us.filter(|duration| *duration > 0)
    };
    Ok(QiCutMediaImportAnalysis {
        media_info,
        kind,
        duration_us,
    })
}

#[derive(Debug, Deserialize)]
struct QiCutRawProbe {
    format: Option<QiCutRawFormat>,
    streams: Option<Vec<QiCutRawStream>>,
}

#[derive(Debug, Deserialize)]
struct QiCutRawFormat {
    format_name: Option<String>,
    duration: Option<String>,
    size: Option<String>,
    bit_rate: Option<String>,
}

#[derive(Debug, Deserialize)]
struct QiCutRawStream {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    pix_fmt: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    channel_layout: Option<String>,
    duration: Option<String>,
}

impl From<QiCutRawProbe> for QiCutMediaInfo {
    fn from(raw: QiCutRawProbe) -> Self {
        let format_duration = raw
            .format
            .as_ref()
            .and_then(|format| format.duration.as_deref())
            .and_then(qicut_seconds_to_microseconds);
        let format_names = raw
            .format
            .as_ref()
            .and_then(|format| format.format_name.as_deref())
            .map(|names| names.split(',').map(str::to_owned).collect())
            .unwrap_or_default();
        let size_bytes = raw
            .format
            .as_ref()
            .and_then(|format| format.size.as_deref())
            .and_then(|value| value.parse().ok());
        let bit_rate_bps = raw
            .format
            .as_ref()
            .and_then(|format| format.bit_rate.as_deref())
            .and_then(|value| value.parse().ok());

        let mut duration_us = format_duration;
        let mut video_streams = Vec::new();
        let mut audio_streams = Vec::new();
        for stream in raw.streams.unwrap_or_default() {
            let stream_duration = stream
                .duration
                .as_deref()
                .and_then(qicut_seconds_to_microseconds);
            duration_us = match (duration_us, stream_duration) {
                (Some(current), Some(candidate)) => Some(current.max(candidate)),
                (current, candidate) => current.or(candidate),
            };

            match stream.codec_type.as_deref() {
                Some("video") => {
                    let frame_rate = stream
                        .avg_frame_rate
                        .as_deref()
                        .and_then(qicut_parse_rational)
                        .or_else(|| {
                            stream
                                .r_frame_rate
                                .as_deref()
                                .and_then(qicut_parse_rational)
                        });
                    video_streams.push(QiCutVideoStream {
                        index: stream.index,
                        codec: stream.codec_name,
                        width: stream.width,
                        height: stream.height,
                        frame_rate,
                        pixel_format: stream.pix_fmt,
                    });
                }
                Some("audio") => audio_streams.push(QiCutAudioStream {
                    index: stream.index,
                    codec: stream.codec_name,
                    sample_rate_hz: stream.sample_rate.and_then(|value| value.parse().ok()),
                    channels: stream.channels,
                    channel_layout: stream.channel_layout,
                }),
                _ => {}
            }
        }

        Self {
            duration_us,
            size_bytes,
            bit_rate_bps,
            format_names,
            video_streams,
            audio_streams,
        }
    }
}

fn qicut_parse_rational(value: &str) -> Option<QiCutRational> {
    let (numerator, denominator) = value.split_once('/').map_or((value, "1"), |parts| parts);
    let rational = QiCutRational {
        numerator: numerator.parse().ok()?,
        denominator: denominator.parse().ok()?,
    };
    rational.is_valid().then_some(rational)
}

fn qicut_seconds_to_microseconds(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() || value.starts_with('-') {
        return None;
    }
    let (seconds, fraction) = value.split_once('.').map_or((value, ""), |parts| parts);
    let whole_seconds: u64 = seconds.parse().ok()?;
    if !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    let digits = fraction.as_bytes();
    let mut micros = 0_u64;
    for index in 0..6 {
        micros *= 10;
        if let Some(digit) = digits.get(index) {
            micros += u64::from(*digit - b'0');
        }
    }
    if digits.get(6).is_some_and(|digit| *digit >= b'5') {
        micros = micros.checked_add(1)?;
    }

    whole_seconds.checked_mul(1_000_000)?.checked_add(micros)
}
