//! QiCut media probing through a bounded, network-disabled FFprobe subprocess.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Stdio,
    sync::OnceLock,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use qicut_project::{
    QiCutAssetAudioStream, QiCutAssetKind, QiCutAssetMediaProbe, QiCutAssetVideoStream,
    QiCutRational, qicut_validate_vector_svg,
};
use resvg::usvg;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::{process::Command, time::timeout};

#[path = "QiCutOpenFilmFilters.rs"]
mod qicut_openfilm_filters;
pub use qicut_openfilm_filters::{
    QiCutOpenFilmFilterError, QiCutOpenFilmFilterGrade, QiCutOpenFilmFilterSearchResult,
    qicut_openfilm_filter_catalog, qicut_openfilm_filter_effect,
    qicut_openfilm_filter_effect_from_grade, qicut_openfilm_filter_grade_is_valid,
    qicut_search_openfilm_filters,
};

#[path = "QiCutVoiceSample.rs"]
mod qicut_voice_sample;
pub use qicut_voice_sample::{
    QICUT_ELEVENLABS_VOICE_SAMPLE_MAX_DURATION_SECONDS,
    QICUT_INWORLD_VOICE_SAMPLE_MAX_DURATION_SECONDS, QICUT_VOICE_SAMPLE_MAX_SOURCE_BYTES,
    QiCutPreparedVoiceSample, QiCutVoiceSampleError, qicut_prepare_elevenlabs_voice_sample,
    qicut_prepare_inworld_voice_sample,
};

#[path = "QiCutSavedMediaLibrary.rs"]
mod qicut_saved_media_library;
pub use qicut_saved_media_library::{
    QiCutSavedMediaEntry, QiCutSavedMediaEntryKind, QiCutSavedMediaLibrary,
    QiCutSavedMediaLibraryError, QiCutSavedMediaPage,
};

#[path = "QiCutAudioRecording.rs"]
mod qicut_audio_recording;
pub use qicut_audio_recording::{
    QiCutAudioInputDevice, QiCutAudioRecording, QiCutAudioRecordingError, QiCutRecordedAudio,
    qicut_audio_input_devices, qicut_audio_recording_start,
};

const QICUT_FFPROBE_TIMEOUT: Duration = Duration::from_secs(30);
const QICUT_SPEECH_PREPARATION_TIMEOUT: Duration = Duration::from_secs(600);
const QICUT_LOCAL_CATALOG_MAX_ENTRIES: usize = 20_000;
const QICUT_LOCAL_CATALOG_MAX_DEPTH: usize = 8;
const QICUT_LOCAL_CATALOG_MAX_RESULTS: usize = 100;
const QICUT_LOCAL_MEDIA_INDEX_SCHEMA: u32 = 1;
const QICUT_LOCAL_MEDIA_INDEX_MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const QICUT_LOCAL_MEDIA_INDEX_FILENAME: &str = "QiCut-Media-Index.json";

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

impl From<&QiCutMediaInfo> for QiCutAssetMediaProbe {
    fn from(info: &QiCutMediaInfo) -> Self {
        Self {
            size_bytes: info.size_bytes,
            bit_rate_bps: info.bit_rate_bps,
            format_names: info.format_names.clone(),
            video_streams: info
                .video_streams
                .iter()
                .map(|stream| QiCutAssetVideoStream {
                    index: stream.index,
                    codec: stream.codec.clone(),
                    width: stream.width,
                    height: stream.height,
                    frame_rate: stream.frame_rate,
                    pixel_format: stream.pixel_format.clone(),
                    color_primaries: stream.color_primaries.clone(),
                    color_transfer: stream.color_transfer.clone(),
                    color_matrix: stream.color_matrix.clone(),
                    color_range: stream.color_range.clone(),
                    chroma_location: stream.chroma_location.clone(),
                    bits_per_raw_sample: stream.bits_per_raw_sample,
                    duration_us: stream.duration_us,
                })
                .collect(),
            audio_streams: info
                .audio_streams
                .iter()
                .map(|stream| QiCutAssetAudioStream {
                    index: stream.index,
                    codec: stream.codec.clone(),
                    sample_rate_hz: stream.sample_rate_hz,
                    channels: stream.channels,
                    channel_layout: stream.channel_layout.clone(),
                })
                .collect(),
        }
    }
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
    #[serde(default)]
    pub color_primaries: Option<String>,
    #[serde(default)]
    pub color_transfer: Option<String>,
    #[serde(default)]
    pub color_matrix: Option<String>,
    #[serde(default)]
    pub color_range: Option<String>,
    #[serde(default)]
    pub chroma_location: Option<String>,
    #[serde(default)]
    pub bits_per_raw_sample: Option<u32>,
    #[serde(default)]
    pub duration_us: Option<u64>,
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

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmLibraryCatalog {
    #[serde(default)]
    items: Vec<QiCutOpenFilmLibraryItem>,
}

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmLibraryItem {
    id: String,
    cat: String,
    group: String,
    kind: String,
    name: BTreeMap<String, String>,
    #[serde(default, rename = "durationMs")]
    duration_ms: Option<u64>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    cover: Option<String>,
    #[serde(default)]
    energy: Option<u8>,
    #[serde(default)]
    bpm: Option<u16>,
    #[serde(default, rename = "loop")]
    looped: bool,
    #[serde(default)]
    poster: Option<String>,
    #[serde(default)]
    sample: Option<String>,
    #[serde(default)]
    still: bool,
    #[serde(default)]
    animated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenFilmLibrarySearchResult {
    pub id: String,
    pub category: String,
    pub kind: String,
    pub group: String,
    pub animated: bool,
    pub names: BTreeMap<String, String>,
    pub duration_us: Option<u64>,
    pub tags: Vec<String>,
    pub energy: Option<u8>,
    pub bpm: Option<u16>,
    pub looped: bool,
    pub cover_path: Option<String>,
    pub preview_path: Option<String>,
    pub take_path: Option<String>,
    pub take_supported: bool,
    pub license: String,
    pub relevance_score: f64,
    pub matched_query_terms: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenFilmLibraryCategory {
    pub category: String,
    pub group: String,
    pub item_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenFilmLibraryBrowsePage {
    pub category: String,
    pub group: String,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
    pub items: Vec<QiCutOpenFilmLibrarySearchResult>,
}

#[derive(Debug, Error)]
pub enum QiCutBuiltinLibraryError {
    #[error("result limit must be from 1 through 100")]
    InvalidLimit,
    #[error("library kind must be music, sound, sfx, or sticker")]
    InvalidKind,
    #[error("search query must contain 1-256 non-control characters")]
    InvalidQuery,
}

fn qicut_normalize_openfilm_library_kind(
    kind: Option<&str>,
) -> Result<Option<&'static str>, QiCutBuiltinLibraryError> {
    match kind.map(str::to_ascii_lowercase).as_deref() {
        None => Ok(None),
        Some("music") => Ok(Some("music")),
        Some("sound" | "sfx") => Ok(Some("sound")),
        Some("sticker") => Ok(Some("sticker")),
        Some(_) => Err(QiCutBuiltinLibraryError::InvalidKind),
    }
}

fn qicut_openfilm_library_category(item: &QiCutOpenFilmLibraryItem) -> Option<&'static str> {
    match item.cat.as_str() {
        "music" => Some("music"),
        "sound" => Some("sound"),
        "sticker" => Some("sticker"),
        _ => None,
    }
}

/// Discover the catalog groups available to the QiCut desktop library and MCP clients.
pub fn qicut_list_openfilm_library_categories(
    kind: Option<&str>,
) -> Result<Vec<QiCutOpenFilmLibraryCategory>, QiCutBuiltinLibraryError> {
    let kind = qicut_normalize_openfilm_library_kind(kind)?;
    let mut counts = BTreeMap::<(String, String), usize>::new();
    for item in qicut_openfilm_library_items() {
        let Some(category) = qicut_openfilm_library_category(item) else {
            continue;
        };
        if kind.is_some_and(|wanted| wanted != category) {
            continue;
        }
        *counts
            .entry((category.to_owned(), item.group.clone()))
            .or_default() += 1;
    }
    Ok(counts
        .into_iter()
        .map(
            |((category, group), item_count)| QiCutOpenFilmLibraryCategory {
                category,
                group,
                item_count,
            },
        )
        .collect())
}

/// Browse one catalog group without a search query. Results use stable ID order and support
/// bounded offset pagination so every embedded catalog item can be reached by desktop and MCP.
pub fn qicut_browse_openfilm_library(
    category: &str,
    group: &str,
    offset: usize,
    limit: usize,
) -> Result<QiCutOpenFilmLibraryBrowsePage, QiCutBuiltinLibraryError> {
    if !(1..=100).contains(&limit) {
        return Err(QiCutBuiltinLibraryError::InvalidLimit);
    }
    let Some(category) = qicut_normalize_openfilm_library_kind(Some(category))? else {
        return Err(QiCutBuiltinLibraryError::InvalidKind);
    };
    if group.is_empty() || group.len() > 128 || group.chars().any(char::is_control) {
        return Err(QiCutBuiltinLibraryError::InvalidQuery);
    }

    let mut matching = qicut_openfilm_library_items()
        .iter()
        .filter(|item| {
            qicut_openfilm_library_category(item) == Some(category)
                && item.group.eq_ignore_ascii_case(group)
        })
        .collect::<Vec<_>>();
    matching.sort_by(|left, right| left.id.cmp(&right.id));
    let total = matching.len();
    let items = matching
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|item| qicut_openfilm_library_result(item, category))
        .collect();
    Ok(QiCutOpenFilmLibraryBrowsePage {
        category: category.to_owned(),
        group: group.to_owned(),
        total,
        offset,
        limit,
        items,
    })
}

fn qicut_openfilm_library_result(
    item: &QiCutOpenFilmLibraryItem,
    category: &str,
) -> QiCutOpenFilmLibrarySearchResult {
    let (cover_path, preview_path, take_path) = qicut_openfilm_library_paths(item, category);
    QiCutOpenFilmLibrarySearchResult {
        id: item.id.clone(),
        category: category.to_owned(),
        kind: item.kind.clone(),
        group: item.group.clone(),
        animated: item.animated,
        names: item.name.clone(),
        duration_us: item
            .duration_ms
            .map(|duration| duration.saturating_mul(1000)),
        tags: item.tags.clone(),
        energy: item.energy,
        bpm: item.bpm,
        looped: item.looped,
        cover_path,
        preview_path,
        take_supported: take_path.is_some(),
        take_path,
        license: if category == "sticker" && item.animated {
            "CC0 1.0".to_owned()
        } else if category == "sticker" {
            "MIT".to_owned()
        } else {
            "CC0 1.0".to_owned()
        },
        relevance_score: 0.0,
        matched_query_terms: Vec::new(),
    }
}

fn qicut_openfilm_library_items() -> &'static [QiCutOpenFilmLibraryItem] {
    static ITEMS: OnceLock<Vec<QiCutOpenFilmLibraryItem>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let audio = serde_json::from_str::<QiCutOpenFilmLibraryCatalog>(include_str!(
            "QiCut-OpenFilm-Audio-Library.json"
        ))
        .expect("QiCut embedded OpenFilm audio catalog must remain valid JSON");
        let stickers = serde_json::from_str::<QiCutOpenFilmLibraryCatalog>(include_str!(
            "QiCut-OpenFilm-Stickers-Library.json"
        ))
        .expect("QiCut embedded OpenFilm sticker catalog must remain valid JSON");
        let animated = serde_json::from_str::<QiCutOpenFilmLibraryCatalog>(include_str!(
            "QiCut-OpenFilm-Animated-Stickers.json"
        ))
        .expect("QiCut embedded OpenFilm animated sticker catalog must remain valid JSON");
        audio
            .items
            .into_iter()
            .chain(stickers.items)
            .chain(animated.items)
            .collect()
    })
}

/// Search the embedded OpenFilm music, sound-effect, and sticker catalogs. The catalog is
/// searchable offline; taking an audio file or sticker poster is a separate fixed-origin request.
pub fn qicut_search_openfilm_library(
    query: &str,
    kind: Option<&str>,
    duration_seconds: Option<u64>,
    limit: usize,
) -> Result<Vec<QiCutOpenFilmLibrarySearchResult>, QiCutBuiltinLibraryError> {
    if !(1..=100).contains(&limit) {
        return Err(QiCutBuiltinLibraryError::InvalidLimit);
    }
    if query.is_empty() || query.len() > 256 || query.chars().any(char::is_control) {
        return Err(QiCutBuiltinLibraryError::InvalidQuery);
    }
    let kind = qicut_normalize_openfilm_library_kind(kind)?;
    let terms = query
        .split(|character: char| {
            character.is_whitespace()
                || character.is_ascii_punctuation()
                || matches!(character, '，' | '。' | '！' | '？' | '、' | '；' | '：')
        })
        .filter(|term| !term.is_empty())
        .map(|term| term.to_lowercase())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return Err(QiCutBuiltinLibraryError::InvalidQuery);
    }
    let duration_us = duration_seconds.and_then(|seconds| seconds.checked_mul(1_000_000));
    let mut matches = qicut_openfilm_library_items()
        .iter()
        .filter_map(|item| {
            let category = qicut_openfilm_library_category(item)?;
            if kind.is_some_and(|wanted| wanted != category) {
                return None;
            }
            let names = item.name.values().cloned().collect::<Vec<_>>();
            let name_text = names.join(" ").to_lowercase();
            let tags_text = item.tags.join(" ").to_lowercase();
            let searchable = format!(
                "{} {} {} {} {} {}",
                item.id,
                name_text,
                tags_text,
                item.group,
                item.bpm.map(|bpm| bpm.to_string()).unwrap_or_default(),
                item.bpm.map(|_| "bpm").unwrap_or_default()
            )
            .to_lowercase();
            let mut relevance_score = 0.0;
            let mut matched_term_count = 0;
            let mut matched_query_terms = Vec::with_capacity(terms.len());
            for term in &terms {
                let is_cjk = term.chars().any(qicut_is_cjk_character);
                let matched = if is_cjk && term.chars().count() > 2 {
                    let characters = term.chars().collect::<Vec<_>>();
                    let pair_count = characters.len() - 1;
                    let paired = characters
                        .windows(2)
                        .filter(|pair| searchable.contains(&pair.iter().collect::<String>()))
                        .count();
                    searchable.contains(term.as_str()) || paired * 2 >= pair_count
                } else {
                    searchable.contains(term.as_str())
                };
                if !matched {
                    continue;
                }
                matched_term_count += 1;
                let named = name_text.contains(term);
                let tagged = item.tags.iter().any(|tag| tag.eq_ignore_ascii_case(term));
                relevance_score += if named {
                    3.0
                } else if tagged {
                    2.0
                } else {
                    1.0
                };
                matched_query_terms.push(term.clone());
            }
            if matched_term_count == 0 {
                return None;
            }
            relevance_score *= matched_term_count as f64 / terms.len() as f64;
            let duration_ms = item.duration_ms;
            let short = category == "music"
                && duration_us.is_some_and(|wanted| {
                    duration_ms.is_some_and(|actual| {
                        u128::from(actual) * 1000 < u128::from(wanted) && !item.looped
                    })
                });
            if category == "music"
                && let (Some(wanted), Some(actual)) = (duration_seconds, duration_ms)
            {
                let wanted = wanted.max(1) as f64;
                let actual = (actual as f64 / 1000.0).max(0.001);
                let distance = (actual / wanted).ln().abs();
                relevance_score *= 1.0 / (1.0 + distance);
            }
            if category == "music" && !short {
                relevance_score += 0.5;
            }
            let mut result = qicut_openfilm_library_result(item, category);
            result.relevance_score = relevance_score;
            result.matched_query_terms = matched_query_terms;
            Some((short, result))
        })
        .collect::<Vec<_>>();
    matches.sort_by(|(left_short, left), (right_short, right)| {
        left_short
            .cmp(right_short)
            .then_with(|| right.relevance_score.total_cmp(&left.relevance_score))
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(matches
        .into_iter()
        .take(limit)
        .map(|(_, result)| result)
        .collect())
}

fn qicut_is_cjk_character(character: char) -> bool {
    matches!(
        character as u32,
        0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x3040..=0x30ff | 0xac00..=0xd7af
    )
}

fn qicut_openfilm_library_paths(
    item: &QiCutOpenFilmLibraryItem,
    category: &str,
) -> (Option<String>, Option<String>, Option<String>) {
    match category {
        "music" | "sound" => {
            let take_path = (item.id.starts_with("audio/music/")
                || item.id.starts_with("audio/sfx/"))
            .then(|| item.id.clone())
            .filter(|path| matches!(path.rsplit('.').next(), Some("mp3" | "m4a")));
            (item.cover.clone(), item.sample.clone(), take_path)
        }
        "sticker" => {
            if item.animated && item.group == "animated" && item.kind == "page" {
                return (None, None, Some(item.id.clone()));
            }
            let poster = item
                .poster
                .as_ref()
                .filter(|path| {
                    item.still && path.starts_with("stickers/emoji/") && path.ends_with(".png")
                })
                .cloned();
            (None, poster.clone(), poster)
        }
        _ => (None, None, None),
    }
}

/// Get one catalog item by exact OpenFilm library ID for its bounded media take operation.
pub fn qicut_openfilm_library_item(id: &str) -> Option<QiCutOpenFilmLibrarySearchResult> {
    qicut_openfilm_library_items()
        .iter()
        .find(|item| item.id == id)
        .map(|item| {
            let category = match item.cat.as_str() {
                "music" => "music",
                "sound" => "sound",
                "sticker" => "sticker",
                _ => return None,
            };
            let (cover_path, preview_path, take_path) =
                qicut_openfilm_library_paths(item, category);
            Some(QiCutOpenFilmLibrarySearchResult {
                id: item.id.clone(),
                category: category.to_owned(),
                kind: item.kind.clone(),
                group: item.group.clone(),
                animated: item.animated,
                names: item.name.clone(),
                duration_us: item
                    .duration_ms
                    .map(|duration| duration.saturating_mul(1000)),
                tags: item.tags.clone(),
                energy: item.energy,
                bpm: item.bpm,
                looped: item.looped,
                cover_path,
                preview_path,
                take_supported: take_path.is_some(),
                take_path,
                license: if category == "sticker" && item.animated {
                    "CC0 1.0".to_owned()
                } else if category == "sticker" {
                    "MIT".to_owned()
                } else {
                    "CC0 1.0".to_owned()
                },
                relevance_score: 0.0,
                matched_query_terms: Vec::new(),
            })
        })?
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QiCutLocalMediaIndexDocument {
    product: String,
    schema_version: u32,
    root_path: PathBuf,
    built_at_unix_ms: u64,
    entries_scanned: usize,
    truncated: bool,
    entries: Vec<QiCutLocalMediaIndexEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QiCutLocalMediaIndexEntry {
    relative_path: PathBuf,
    file_name: String,
    kind: QiCutAssetKind,
    size_bytes: u64,
    modified_unix_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutLocalMediaIndexBuildResponse {
    pub index_path: PathBuf,
    pub root_path: PathBuf,
    pub built_at_unix_ms: u64,
    pub entries_scanned: usize,
    pub indexed_files: usize,
    pub video_files: usize,
    pub audio_files: usize,
    pub image_files: usize,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutLocalMediaIndexSearchResult {
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub file_name: String,
    pub kind: QiCutAssetKind,
    pub size_bytes: u64,
    pub stale: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutLocalMediaIndexSearchResponse {
    pub index_path: PathBuf,
    pub root_path: PathBuf,
    pub query: String,
    pub offset: usize,
    pub indexed_files: usize,
    pub total_matches: usize,
    pub truncated: bool,
    pub refresh_recommended: bool,
    pub built_at_unix_ms: u64,
    pub results: Vec<QiCutLocalMediaIndexSearchResult>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutLocalMediaIndexProbeResponse {
    pub relative_path: PathBuf,
    pub kind: QiCutAssetKind,
    pub indexed_size_bytes: u64,
    pub media_info: QiCutMediaInfo,
}

#[derive(Debug, Error)]
pub enum QiCutLocalMediaIndexError {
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
    #[error("index path must be a project-local absolute file path")]
    InvalidIndexPath,
    #[error("cannot access media index {path}: {source}")]
    IndexAccess {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("media index must be a regular file no larger than 64 MiB")]
    InvalidIndexFile,
    #[error("media index is corrupt, unsupported, or belongs to another product")]
    InvalidIndex,
    #[error("relative media path must be a safe path from the QiCut media index")]
    InvalidRelativePath,
    #[error("result limit must be from 1 through 100")]
    InvalidLimit,
    #[error("result offset must not exceed the 20,000-entry index limit")]
    InvalidOffset,
    #[error("could not persist the QiCut media index: {0}")]
    Persist(String),
}

#[derive(Debug, Error)]
pub enum QiCutLocalMediaIndexProbeError {
    #[error(transparent)]
    Index(#[from] QiCutLocalMediaIndexError),
    #[error(transparent)]
    Probe(#[from] QiCutMediaError),
    #[error("indexed media is stale, missing, or outside its indexed local root")]
    Stale,
    #[error("indexed media changed while FFprobe was inspecting it")]
    Changed,
    #[error("local media index probe worker failed: {0}")]
    Worker(String),
}

impl QiCutLocalMediaIndexProbeError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Index(_) => "MEDIA_INDEX_INVALID",
            Self::Probe(_) => "MEDIA_PROBE_FAILED",
            Self::Stale => "MEDIA_INDEX_ENTRY_STALE",
            Self::Changed => "MEDIA_CHANGED_DURING_PROBE",
            Self::Worker(_) => "MEDIA_INDEX_PROBE_FAILED",
        }
    }
}

/// Build a bounded, persistent QiCut catalog for one caller-selected local directory.
/// The catalog is written only to the supplied project-local index path.
pub fn qicut_build_local_media_index(
    root: impl AsRef<Path>,
    index_path: impl AsRef<Path>,
) -> Result<QiCutLocalMediaIndexBuildResponse, QiCutLocalMediaIndexError> {
    let root_path = qicut_validate_local_catalog_root(root.as_ref())?;
    let index_path = qicut_validate_local_media_index_path(index_path.as_ref())?;
    let mut pending = vec![(root_path.clone(), 0_usize)];
    let mut entries = Vec::new();
    let mut entries_scanned = 0_usize;
    let mut truncated = false;

    'directories: while let Some((directory, depth)) = pending.pop() {
        let Ok(directory) = fs::canonicalize(&directory) else {
            truncated = true;
            continue;
        };
        if !directory.starts_with(&root_path) {
            continue;
        }
        let read_dir = match fs::read_dir(&directory) {
            Ok(read_dir) => read_dir,
            Err(_) => {
                truncated = true;
                continue;
            }
        };
        let mut children = Vec::new();
        for entry in read_dir {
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
            let Ok(canonical_path) = fs::canonicalize(&path) else {
                truncated = true;
                continue;
            };
            if !canonical_path.starts_with(&root_path) {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                truncated = true;
                continue;
            };
            let Some(relative_path) = canonical_path.strip_prefix(&root_path).ok() else {
                continue;
            };
            entries.push(QiCutLocalMediaIndexEntry {
                relative_path: relative_path.to_path_buf(),
                file_name: entry.file_name().to_string_lossy().into_owned(),
                kind,
                size_bytes: metadata.len(),
                modified_unix_ms: qicut_media_modified_unix_ms(&metadata),
            });
        }
        children.sort_by_key(|path| path.file_name().map(|name| name.to_os_string()));
        pending.extend(children.into_iter().rev().map(|path| (path, depth + 1)));
    }

    entries.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    let built_at_unix_ms = qicut_media_now_unix_ms();
    let video_files = entries
        .iter()
        .filter(|entry| entry.kind == QiCutAssetKind::Video)
        .count();
    let audio_files = entries
        .iter()
        .filter(|entry| entry.kind == QiCutAssetKind::Audio)
        .count();
    let image_files = entries
        .iter()
        .filter(|entry| entry.kind == QiCutAssetKind::Image)
        .count();
    let document = QiCutLocalMediaIndexDocument {
        product: "QiCut".to_owned(),
        schema_version: QICUT_LOCAL_MEDIA_INDEX_SCHEMA,
        root_path: root_path.clone(),
        built_at_unix_ms,
        entries_scanned,
        truncated,
        entries,
    };
    qicut_write_local_media_index(&index_path, &document)?;

    Ok(QiCutLocalMediaIndexBuildResponse {
        index_path,
        root_path,
        built_at_unix_ms,
        entries_scanned,
        indexed_files: document.entries.len(),
        video_files,
        audio_files,
        image_files,
        truncated,
    })
}

/// Search a persisted QiCut catalog without traversing the source directory tree.
/// Changed or missing files remain visible and are marked stale until the next rebuild.
pub fn qicut_search_local_media_index(
    index_path: impl AsRef<Path>,
    query: &str,
    kind_filter: Option<QiCutAssetKind>,
    limit: usize,
) -> Result<QiCutLocalMediaIndexSearchResponse, QiCutLocalMediaIndexError> {
    qicut_search_local_media_index_page(index_path, query, kind_filter, 0, limit)
}

/// Search one stable, sorted page of a persisted QiCut catalog.
pub fn qicut_search_local_media_index_page(
    index_path: impl AsRef<Path>,
    query: &str,
    kind_filter: Option<QiCutAssetKind>,
    offset: usize,
    limit: usize,
) -> Result<QiCutLocalMediaIndexSearchResponse, QiCutLocalMediaIndexError> {
    if !(1..=QICUT_LOCAL_CATALOG_MAX_RESULTS).contains(&limit) {
        return Err(QiCutLocalMediaIndexError::InvalidLimit);
    }
    if offset > QICUT_LOCAL_CATALOG_MAX_ENTRIES {
        return Err(QiCutLocalMediaIndexError::InvalidOffset);
    }
    let (index_path, document) = qicut_read_local_media_index(index_path.as_ref())?;
    let canonical_root = fs::canonicalize(&document.root_path).ok();
    let query_terms = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let mut results = Vec::new();
    let mut refresh_recommended = false;
    let mut total_matches = 0_usize;
    for entry in &document.entries {
        if !qicut_local_media_index_relative_path_is_safe(&entry.relative_path)
            || entry.file_name.is_empty()
            || entry.file_name.contains(['\\', '/'])
        {
            return Err(QiCutLocalMediaIndexError::InvalidIndex);
        }
        if kind_filter.is_some_and(|filter| filter != entry.kind) {
            continue;
        }
        let searchable = entry.relative_path.to_string_lossy().to_lowercase();
        if !query_terms
            .iter()
            .all(|term| searchable.contains(term.as_str()))
        {
            continue;
        }
        let path = document.root_path.join(&entry.relative_path);
        let stale = qicut_local_media_index_entry_is_stale(&path, entry, canonical_root.as_deref());
        refresh_recommended |= stale;
        if total_matches >= offset && results.len() < limit {
            results.push(QiCutLocalMediaIndexSearchResult {
                path,
                relative_path: entry.relative_path.clone(),
                file_name: entry.file_name.clone(),
                kind: entry.kind,
                size_bytes: entry.size_bytes,
                stale,
            });
        }
        total_matches += 1;
    }
    Ok(QiCutLocalMediaIndexSearchResponse {
        index_path,
        root_path: document.root_path,
        query: query.to_owned(),
        offset,
        indexed_files: document.entries.len(),
        total_matches,
        truncated: total_matches > offset.saturating_add(limit),
        refresh_recommended,
        built_at_unix_ms: document.built_at_unix_ms,
        results,
    })
}

/// Resolve one exact relative path from the persisted QiCut media index.
/// The caller never supplies an absolute media path, and stale or escaping entries remain marked.
pub fn qicut_find_local_media_index_entry(
    index_path: impl AsRef<Path>,
    relative_path: impl AsRef<Path>,
) -> Result<Option<QiCutLocalMediaIndexSearchResult>, QiCutLocalMediaIndexError> {
    let relative_path = relative_path.as_ref();
    if !qicut_local_media_index_relative_path_is_safe(relative_path) {
        return Err(QiCutLocalMediaIndexError::InvalidRelativePath);
    }
    let (_, document) = qicut_read_local_media_index(index_path.as_ref())?;
    let canonical_root = fs::canonicalize(&document.root_path).ok();
    let mut match_result = None;
    for entry in &document.entries {
        if !qicut_local_media_index_relative_path_is_safe(&entry.relative_path)
            || entry.file_name.is_empty()
            || entry.file_name.contains(['\\', '/'])
        {
            return Err(QiCutLocalMediaIndexError::InvalidIndex);
        }
        if entry.relative_path != relative_path {
            continue;
        }
        if match_result.is_some() {
            return Err(QiCutLocalMediaIndexError::InvalidIndex);
        }
        let path = document.root_path.join(&entry.relative_path);
        let stale = qicut_local_media_index_entry_is_stale(&path, entry, canonical_root.as_deref());
        match_result = Some(QiCutLocalMediaIndexSearchResult {
            path,
            relative_path: entry.relative_path.clone(),
            file_name: entry.file_name.clone(),
            kind: entry.kind,
            size_bytes: entry.size_bytes,
            stale,
        });
    }
    Ok(match_result)
}

/// Probe one exact, fresh media index record without accepting an arbitrary file path.
/// The file is canonicalized inside the indexed root and its identity is checked again afterward.
pub async fn qicut_probe_local_media_index_entry(
    probe: &QiCutMediaProbe,
    index_path: impl AsRef<Path>,
    relative_path: impl AsRef<Path>,
) -> Result<QiCutLocalMediaIndexProbeResponse, QiCutLocalMediaIndexProbeError> {
    let index_path = index_path.as_ref().to_owned();
    let relative_path = relative_path.as_ref().to_owned();
    let snapshot = tokio::task::spawn_blocking(move || {
        qicut_prepare_local_media_index_probe(&index_path, &relative_path)
    })
    .await
    .map_err(|error| QiCutLocalMediaIndexProbeError::Worker(error.to_string()))??;

    let media_info = probe.probe_file(&snapshot.canonical_path).await?;
    let verification = snapshot.clone();
    tokio::task::spawn_blocking(move || qicut_verify_local_media_index_probe(&verification))
        .await
        .map_err(|error| QiCutLocalMediaIndexProbeError::Worker(error.to_string()))??;

    Ok(QiCutLocalMediaIndexProbeResponse {
        relative_path: snapshot.relative_path,
        kind: snapshot.kind,
        indexed_size_bytes: snapshot.size_bytes,
        media_info,
    })
}

#[derive(Clone)]
struct QiCutLocalMediaIndexProbeSnapshot {
    relative_path: PathBuf,
    kind: QiCutAssetKind,
    size_bytes: u64,
    root_path: PathBuf,
    canonical_path: PathBuf,
    modified_unix_ns: Option<u128>,
}

fn qicut_prepare_local_media_index_probe(
    index_path: &Path,
    relative_path: &Path,
) -> Result<QiCutLocalMediaIndexProbeSnapshot, QiCutLocalMediaIndexProbeError> {
    if !qicut_local_media_index_relative_path_is_safe(relative_path) {
        return Err(QiCutLocalMediaIndexError::InvalidRelativePath.into());
    }
    let (_, document) = qicut_read_local_media_index(index_path)?;
    let canonical_root =
        fs::canonicalize(&document.root_path).map_err(|_| QiCutLocalMediaIndexProbeError::Stale)?;
    if qicut_path_is_network(&canonical_root) || !canonical_root.is_dir() {
        return Err(QiCutLocalMediaIndexProbeError::Stale);
    }

    let mut selected = None;
    for entry in &document.entries {
        if !qicut_local_media_index_relative_path_is_safe(&entry.relative_path)
            || entry.file_name.is_empty()
            || entry.file_name.contains(['\\', '/'])
        {
            return Err(QiCutLocalMediaIndexError::InvalidIndex.into());
        }
        if entry.relative_path == relative_path {
            if selected.is_some() {
                return Err(QiCutLocalMediaIndexError::InvalidIndex.into());
            }
            selected = Some(entry);
        }
    }
    let entry = selected.ok_or(QiCutLocalMediaIndexProbeError::Stale)?;
    let indexed_path = canonical_root.join(&entry.relative_path);
    if qicut_local_media_index_entry_is_stale(&indexed_path, entry, Some(&canonical_root)) {
        return Err(QiCutLocalMediaIndexProbeError::Stale);
    }
    let metadata =
        fs::symlink_metadata(&indexed_path).map_err(|_| QiCutLocalMediaIndexProbeError::Stale)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(QiCutLocalMediaIndexProbeError::Stale);
    }
    let canonical_path =
        fs::canonicalize(&indexed_path).map_err(|_| QiCutLocalMediaIndexProbeError::Stale)?;
    if !canonical_path.starts_with(&canonical_root) {
        return Err(QiCutLocalMediaIndexProbeError::Stale);
    }
    Ok(QiCutLocalMediaIndexProbeSnapshot {
        relative_path: entry.relative_path.clone(),
        kind: entry.kind,
        size_bytes: metadata.len(),
        root_path: canonical_root,
        canonical_path,
        modified_unix_ns: qicut_media_modified_unix_ns(&metadata),
    })
}

fn qicut_verify_local_media_index_probe(
    snapshot: &QiCutLocalMediaIndexProbeSnapshot,
) -> Result<(), QiCutLocalMediaIndexProbeError> {
    let metadata = fs::symlink_metadata(&snapshot.canonical_path)
        .map_err(|_| QiCutLocalMediaIndexProbeError::Changed)?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() != snapshot.size_bytes
    {
        return Err(QiCutLocalMediaIndexProbeError::Changed);
    }
    let canonical_path = fs::canonicalize(&snapshot.canonical_path)
        .map_err(|_| QiCutLocalMediaIndexProbeError::Changed)?;
    if canonical_path != snapshot.canonical_path
        || !canonical_path.starts_with(&snapshot.root_path)
        || qicut_media_modified_unix_ns(&metadata) != snapshot.modified_unix_ns
    {
        return Err(QiCutLocalMediaIndexProbeError::Changed);
    }
    Ok(())
}

fn qicut_read_local_media_index(
    index_path: &Path,
) -> Result<(PathBuf, QiCutLocalMediaIndexDocument), QiCutLocalMediaIndexError> {
    let index_path = qicut_validate_local_media_index_path(index_path)?;
    let metadata = fs::symlink_metadata(&index_path).map_err(|source| {
        QiCutLocalMediaIndexError::IndexAccess {
            path: index_path.clone(),
            source,
        }
    })?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() > QICUT_LOCAL_MEDIA_INDEX_MAX_BYTES
    {
        return Err(QiCutLocalMediaIndexError::InvalidIndexFile);
    }
    let bytes = fs::read(&index_path).map_err(|source| QiCutLocalMediaIndexError::IndexAccess {
        path: index_path.clone(),
        source,
    })?;
    let document: QiCutLocalMediaIndexDocument =
        serde_json::from_slice(&bytes).map_err(|_| QiCutLocalMediaIndexError::InvalidIndex)?;
    if document.product != "QiCut"
        || document.schema_version != QICUT_LOCAL_MEDIA_INDEX_SCHEMA
        || !document.root_path.is_absolute()
        || qicut_path_is_network(&document.root_path)
        || document.entries.len() > QICUT_LOCAL_CATALOG_MAX_ENTRIES
    {
        return Err(QiCutLocalMediaIndexError::InvalidIndex);
    }
    Ok((index_path, document))
}

fn qicut_validate_local_catalog_root(root: &Path) -> Result<PathBuf, QiCutLocalMediaIndexError> {
    if !root.is_absolute() {
        return Err(QiCutLocalMediaIndexError::InvalidRoot);
    }
    if qicut_path_is_network(root) {
        return Err(QiCutLocalMediaIndexError::NetworkRoot);
    }
    let root_path =
        fs::canonicalize(root).map_err(|source| QiCutLocalMediaIndexError::RootAccess {
            path: root.to_owned(),
            source,
        })?;
    if qicut_path_is_network(&root_path) {
        return Err(QiCutLocalMediaIndexError::NetworkRoot);
    }
    if !root_path.is_dir() {
        return Err(QiCutLocalMediaIndexError::RootNotDirectory(root_path));
    }
    Ok(root_path)
}

fn qicut_validate_local_media_index_path(
    index_path: &Path,
) -> Result<PathBuf, QiCutLocalMediaIndexError> {
    if !index_path.is_absolute() || index_path.file_name().is_none() {
        return Err(QiCutLocalMediaIndexError::InvalidIndexPath);
    }
    let parent = index_path
        .parent()
        .ok_or(QiCutLocalMediaIndexError::InvalidIndexPath)?;
    let canonical_parent =
        fs::canonicalize(parent).map_err(|source| QiCutLocalMediaIndexError::IndexAccess {
            path: parent.to_owned(),
            source,
        })?;
    if qicut_path_is_network(&canonical_parent) {
        return Err(QiCutLocalMediaIndexError::InvalidIndexPath);
    }
    let canonical_path = canonical_parent.join(
        index_path
            .file_name()
            .ok_or(QiCutLocalMediaIndexError::InvalidIndexPath)?,
    );
    if let Ok(metadata) = fs::symlink_metadata(&canonical_path)
        && metadata.file_type().is_symlink()
    {
        return Err(QiCutLocalMediaIndexError::InvalidIndexFile);
    }
    Ok(canonical_path)
}

fn qicut_write_local_media_index(
    index_path: &Path,
    document: &QiCutLocalMediaIndexDocument,
) -> Result<(), QiCutLocalMediaIndexError> {
    let mut temporary = tempfile::NamedTempFile::new_in(
        index_path
            .parent()
            .ok_or(QiCutLocalMediaIndexError::InvalidIndexPath)?,
    )
    .map_err(|error| QiCutLocalMediaIndexError::Persist(error.to_string()))?;
    serde_json::to_writer(&mut temporary, document)
        .map_err(|error| QiCutLocalMediaIndexError::Persist(error.to_string()))?;
    if temporary
        .as_file()
        .metadata()
        .map_err(|error| QiCutLocalMediaIndexError::Persist(error.to_string()))?
        .len()
        > QICUT_LOCAL_MEDIA_INDEX_MAX_BYTES
    {
        return Err(QiCutLocalMediaIndexError::Persist(
            "serialized media index exceeds 64 MiB".to_owned(),
        ));
    }
    use io::Write;
    temporary
        .flush()
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| QiCutLocalMediaIndexError::Persist(error.to_string()))?;
    temporary
        .persist(index_path)
        .map_err(|error| QiCutLocalMediaIndexError::Persist(error.to_string()))?;
    Ok(())
}

fn qicut_media_modified_unix_ms(metadata: &fs::Metadata) -> Option<u64> {
    metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .try_into()
        .ok()
}

fn qicut_media_modified_unix_ns(metadata: &fs::Metadata) -> Option<u128> {
    metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_nanos())
}

fn qicut_media_now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or_default()
}

fn qicut_local_media_index_relative_path_is_safe(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
}

fn qicut_local_media_index_entry_is_stale(
    path: &Path,
    entry: &QiCutLocalMediaIndexEntry,
    canonical_root: Option<&Path>,
) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return true;
    };
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() != entry.size_bytes
    {
        return true;
    }
    let Ok(canonical_path) = fs::canonicalize(path) else {
        return true;
    };
    if canonical_root.is_none_or(|root| !canonical_path.starts_with(root)) {
        return true;
    }
    match (
        entry.modified_unix_ms,
        qicut_media_modified_unix_ms(&metadata),
    ) {
        (Some(expected), Some(actual)) => expected != actual,
        (None, None) => false,
        _ => true,
    }
}

pub fn qicut_local_media_kind(path: &Path) -> Option<QiCutAssetKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "mpg" | "mpeg" | "wmv" => {
            Some(QiCutAssetKind::Video)
        }
        "wav" | "mp3" | "aac" | "flac" | "m4a" | "ogg" | "opus" | "wma" | "aif" | "aiff" => {
            Some(QiCutAssetKind::Audio)
        }
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff" | "svg" => {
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

const QICUT_SVG_MEDIA_MAX_BYTES: usize = 1 << 20;
const QICUT_SVG_MEDIA_MAX_EDGE: u32 = 16_384;
const QICUT_SVG_MEDIA_MAX_PIXELS: u64 = 100_000_000;

fn qicut_probe_svg_media(path: &Path) -> Result<QiCutMediaInfo, QiCutMediaError> {
    let metadata = fs::metadata(path).map_err(QiCutMediaError::SvgRead)?;
    if !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > QICUT_SVG_MEDIA_MAX_BYTES as u64
    {
        return Err(QiCutMediaError::SvgInvalid(format!(
            "SVG media must contain 1 to {} bytes",
            QICUT_SVG_MEDIA_MAX_BYTES
        )));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)
        .map_err(QiCutMediaError::SvgRead)?
        .take(QICUT_SVG_MEDIA_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(QiCutMediaError::SvgRead)?;
    if bytes.is_empty() || bytes.len() > QICUT_SVG_MEDIA_MAX_BYTES {
        return Err(QiCutMediaError::SvgInvalid(format!(
            "SVG media must contain 1 to {} bytes",
            QICUT_SVG_MEDIA_MAX_BYTES
        )));
    }
    let svg = std::str::from_utf8(&bytes)
        .map_err(|error| QiCutMediaError::SvgInvalid(format!("SVG is not UTF-8: {error}")))?;
    qicut_validate_vector_svg(svg).map_err(QiCutMediaError::SvgInvalid)?;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).map_err(|error| {
        QiCutMediaError::SvgInvalid(format!("SVG could not be parsed: {error}"))
    })?;
    let size = tree.size();
    let width = size.width().ceil();
    let height = size.height().ceil();
    if !width.is_finite() || !height.is_finite() || width < 1.0 || height < 1.0 {
        return Err(QiCutMediaError::SvgInvalid(
            "SVG dimensions must be finite and positive".to_owned(),
        ));
    }
    let width = width as u32;
    let height = height as u32;
    if width > QICUT_SVG_MEDIA_MAX_EDGE
        || height > QICUT_SVG_MEDIA_MAX_EDGE
        || u64::from(width) * u64::from(height) > QICUT_SVG_MEDIA_MAX_PIXELS
    {
        return Err(QiCutMediaError::SvgInvalid(format!(
            "SVG dimensions exceed the {}-pixel edge or {}-megapixel limit",
            QICUT_SVG_MEDIA_MAX_EDGE,
            QICUT_SVG_MEDIA_MAX_PIXELS / 1_000_000
        )));
    }
    Ok(QiCutMediaInfo {
        duration_us: None,
        size_bytes: Some(bytes.len() as u64),
        bit_rate_bps: None,
        format_names: vec!["svg".to_owned()],
        video_streams: vec![QiCutVideoStream {
            index: 0,
            codec: Some("svg".to_owned()),
            width: Some(width),
            height: Some(height),
            frame_rate: None,
            pixel_format: Some("rgba".to_owned()),
            color_primaries: None,
            color_transfer: None,
            color_matrix: None,
            color_range: None,
            chroma_location: None,
            bits_per_raw_sample: None,
            duration_us: None,
        }],
        audio_streams: Vec::new(),
    })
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
    #[error("cannot read QiCut SVG media: {0}")]
    SvgRead(#[source] std::io::Error),
    #[error("invalid QiCut SVG media: {0}")]
    SvgInvalid(String),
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
    let mut command = qicut_media_command(executable);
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
        let media_path = media_path.as_ref();
        if media_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
        {
            return qicut_probe_svg_media(media_path);
        }
        let mut command = qicut_media_command(&self.executable);
        command
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-show_entries",
                "format=format_name,duration,size,bit_rate:stream=index,codec_type,codec_name,width,height,avg_frame_rate,r_frame_rate,pix_fmt,bits_per_raw_sample,color_primaries,color_transfer,color_space,color_range,chroma_location,sample_rate,channels,channel_layout,duration",
                "-of",
                "json",
            ])
            .arg(media_path)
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
    let extension = media_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let media_info = probe.probe_file(media_path).await?;
    let is_image = matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "avif" | "svg"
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
    #[serde(default, deserialize_with = "qicut_probe_optional_u32")]
    bits_per_raw_sample: Option<u32>,
    color_primaries: Option<String>,
    color_transfer: Option<String>,
    color_space: Option<String>,
    color_range: Option<String>,
    chroma_location: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    channel_layout: Option<String>,
    duration: Option<String>,
}

fn qicut_probe_optional_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| match value {
        serde_json::Value::String(text) => text.parse().ok(),
        serde_json::Value::Number(number) => number.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }))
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
                        color_primaries: qicut_probe_color_tag(stream.color_primaries),
                        color_transfer: qicut_probe_color_tag(stream.color_transfer),
                        color_matrix: qicut_probe_color_tag(stream.color_space),
                        color_range: qicut_probe_color_tag(stream.color_range),
                        chroma_location: qicut_probe_color_tag(stream.chroma_location),
                        bits_per_raw_sample: stream
                            .bits_per_raw_sample
                            .filter(|bits| (1..=64).contains(bits)),
                        duration_us: stream
                            .duration
                            .as_deref()
                            .and_then(qicut_seconds_to_microseconds),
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

fn qicut_probe_color_tag(value: Option<String>) -> Option<String> {
    value.filter(|tag| {
        !tag.is_empty()
            && tag.len() <= 64
            && tag
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    })
}

fn qicut_parse_rational(value: &str) -> Option<QiCutRational> {
    let (numerator, denominator) = value.split_once('/').unwrap_or((value, "1"));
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
    let (seconds, fraction) = value.split_once('.').unwrap_or((value, ""));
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

/// Media workers communicate through pipes and must never steal focus from the editor.
pub fn qicut_media_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    qicut_media_worker(program).into()
}

pub fn qicut_media_worker(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let mut worker = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        worker.creation_flags(CREATE_NO_WINDOW);
    }
    worker.stdin(std::process::Stdio::null());
    worker
}
