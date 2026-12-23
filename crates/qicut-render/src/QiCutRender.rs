//! QiCut deterministic timeline render plan shared by frame previews and exports.

#[path = "QiCutAnimatedSticker.rs"]
mod qicut_animated_sticker;
#[path = "QiCutAudioExport.rs"]
mod qicut_audio_export;
pub use qicut_audio_export::{
    QiCutAudioStemExportFile, QiCutAudioStemExportOptions, QiCutAudioStemExportResult,
    QiCutAudioStemGrouping, QiCutAudioStemRole,
};
#[path = "QiCutBlend.rs"]
mod qicut_blend;
#[path = "QiCutDeliveryFrame.rs"]
mod qicut_delivery_frame;
pub use qicut_delivery_frame::QiCutFrameFill;
use qicut_delivery_frame::{
    qicut_delivery_frame_filter, qicut_delivery_long_edge_dimensions,
    qicut_delivery_short_edge_dimensions, qicut_parse_delivery_frame,
};
#[path = "QiCutGifExport.rs"]
mod qicut_gif_export;
pub use qicut_gif_export::{QiCutGifExportOptions, QiCutGifExportResult};
#[path = "QiCutStillDocuments.rs"]
mod qicut_still_documents;
#[path = "QiCutStillExport.rs"]
mod qicut_still_export;
pub use qicut_still_export::{
    QiCutStillBatchExportOptions, QiCutStillBatchExportResult, QiCutStillExportOptions,
    QiCutStillExportResult, QiCutStillFormat, QiCutStillMomentSuggestionSource,
    QiCutStillSetDelivery, qicut_normalize_still_moments, qicut_still_every_moments,
    qicut_still_moment_suggestions, qicut_still_scene_middles,
};
#[path = "QiCutCaption.rs"]
mod qicut_caption;
#[path = "QiCutColorBalance.rs"]
mod qicut_color_balance;
#[path = "QiCutColorLutExport.rs"]
mod qicut_color_lut_export;
#[path = "QiCutColorMatch.rs"]
mod qicut_color_match;
#[path = "QiCutColorScopes.rs"]
mod qicut_color_scopes;
#[path = "QiCutRenderCustomMaskCss.rs"]
mod qicut_custom_mask_css;
pub use qicut_custom_mask_css::{
    QICUT_CSS_MASK_MAX_EXPRESSION_BYTES, QICUT_CSS_MASK_MAX_LAYERS, QICUT_CSS_MASK_MAX_STOPS,
};
#[path = "QiCutCompositionCache.rs"]
mod qicut_composition_cache;
#[path = "QiCutCutoutProxy.rs"]
mod qicut_cutout_proxy;
#[path = "QiCutFaceRetouchProxy.rs"]
mod qicut_face_retouch_proxy;
#[path = "QiCutHueCurves.rs"]
mod qicut_hue_curves;
#[path = "QiCutLoudness.rs"]
mod qicut_loudness;
#[path = "QiCutMask.rs"]
mod qicut_mask;
#[path = "QiCutOpenFilmFilter.rs"]
mod qicut_openfilm_filter;
#[path = "QiCutParticleRender.rs"]
mod qicut_particle_render;
#[path = "QiCutPngSequenceExport.rs"]
mod qicut_png_sequence_export;
#[path = "QiCutProxy.rs"]
mod qicut_proxy;
#[path = "QiCutSvg.rs"]
mod qicut_svg;
#[path = "QiCutTextGradient.rs"]
mod qicut_text_gradient;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use fontdb::{
    Database as QiCutFontDatabase, Family as QiCutFontFamily, Query as QiCutFontQuery,
    Source as QiCutFontSource, Stretch as QiCutFontStretch, Style as QiCutFontDbStyle,
    Weight as QiCutFontDbWeight,
};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
pub use qicut_animated_sticker::{
    QiCutRenderedSticker, QiCutStickerPreviewFrame, QiCutStickerRenderError,
    qicut_render_openfilm_animated_sticker, qicut_render_openfilm_animated_sticker_frame,
};
use qicut_blend::qicut_hsl_blend_component_expression;
use qicut_caption::qicut_webvtt_to_ass;
use qicut_color::{
    qicut_color_wheels_acescct_cube, qicut_color_wheels_cube, qicut_rgb_curves_cube,
};
pub use qicut_color_balance::{
    QICUT_WHITE_BALANCE_POINT_MAX_ITERATIONS, QiCutColorBalanceAnalysis,
    QiCutPointWhiteBalanceAnalysis, qicut_recommend_color_balance, qicut_white_balance_point_step,
};
pub use qicut_color_match::{
    QiCutColorMatchAnalysis, QiCutColorMatchGrade, QiCutColorMatchMoments,
    QiCutColorMatchReference, qicut_aggregate_color_match_moments, qicut_color_match_grade,
    qicut_color_match_sample_times,
};
use qicut_color_scopes::qicut_analyze_color_scopes;
pub use qicut_color_scopes::{
    QiCutColorHistogram, QiCutColorMeasurements, QiCutColorScopes, QiCutColorVectorscope,
    QiCutColorWaveform, QiCutIreMeasurements, QiCutSaturationMeasurement, QiCutSkinMeasurement,
    QiCutVectorscopePoint, QiCutVectorscopeTargets, QiCutWhiteBalanceMeasurement,
    QiCutWhiteEstimateSource,
};
use qicut_core::{QiCutCoreError, QiCutProjectStore};
use qicut_custom_mask_css::{
    QiCutCustomMaskCssImageAsset, QiCutCustomMaskCssImageLayerRequest,
    QiCutCustomMaskCssImageRequest, QiCutCustomMaskCssRenderLayer, QiCutMaskComposite,
    qicut_custom_mask_css_animation_filter, qicut_custom_mask_css_filter,
    qicut_custom_mask_css_image_asset_ids, qicut_custom_mask_css_render_layers,
    qicut_render_custom_mask_css_image, qicut_render_custom_mask_css_image_layer_file,
    qicut_render_custom_mask_css_inline_svg_layer_file,
};
use qicut_hue_curves::qicut_hue_curves_cube;
use qicut_loudness::{QiCutAudioPlaybackBus, qicut_process_f32le_file};
use qicut_mask::{
    QiCutCornerRadiiExpressions, QiCutCornerRadiusExpressions, QiCutMaskExpressions,
    qicut_mask_fade_filter, qicut_mask_filter, qicut_mask_stroke_filter,
};
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe, QiCutVideoStream};
use qicut_openfilm_filter::qicut_openfilm_filter_curve_cube;
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAsset, QiCutAssetKind, QiCutBezierCurve,
    QiCutBlendMode, QiCutChromaKeyAlgorithm, QiCutClip, QiCutClipColorGrade, QiCutClipSource,
    QiCutClipVisual, QiCutColorAdjust, QiCutColorGradeLayer, QiCutColorTransformChainEntry,
    QiCutColorTransformChainRole, QiCutColorTransformChainTarget, QiCutColorWheels,
    QiCutComposition, QiCutCornerRadii, QiCutCrop, QiCutEffect, QiCutFontStyle, QiCutHueCurves,
    QiCutLayer, QiCutLayerContent, QiCutLutInterpolation, QiCutMask, QiCutObjectFit,
    QiCutObjectPosition, QiCutProject, QiCutRational, QiCutSequence, QiCutShape, QiCutTextAlign,
    QiCutTextAnimation, QiCutTextGradientFill, QiCutTextPreset, QiCutTextShadow,
    QiCutTextTransform, QiCutTextUnit, QiCutTextWhiteSpace, QiCutTrack, QiCutTrackKind,
    QiCutTransform3d, QiCutTransformAnchor, QiCutTransformProjection, QiCutValue,
    QiCutVideoCutoutModel, QiCutWebVttDocument, qicut_builtin_input_transform,
    qicut_builtin_output_transform, qicut_color_adjust_acescct_luts, qicut_convert_ctf_lut_to_cube,
    qicut_convert_openfilm_lut_chain_to_cube, qicut_css_color_rgba, qicut_hue_curves_acescct_cube,
    qicut_openfilm_filter_interpolate, qicut_parse_cube_lut, qicut_rgb_curves_acescct_cube,
};
pub use qicut_proxy::{QiCutProxyError, QiCutProxyResult};
use qicut_proxy::{
    qicut_generate_asset_proxy, qicut_inspect_asset_proxy, qicut_resolve_preview_proxy,
};
use qicut_svg::{
    qicut_render_static_svg_file_png, qicut_render_static_svg_png,
    qicut_render_svg_background_gradient_animation, qicut_render_svg_trim_animation,
};
use qicut_text_gradient::{QiCutTextGradientFilter, qicut_append_text_gradient_fill};
use read_fonts::{FontRef, TableProvider};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::{Builder, NamedTempFile, TempDir, TempPath};
use thiserror::Error;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::{Child, ChildStdout},
    sync::Semaphore,
    task::JoinHandle,
    time::timeout,
};

const QICUT_RENDER_TIMEOUT: Duration = Duration::from_secs(7_200);
const QICUT_THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(60);
const QICUT_LOCAL_AUDIO_PREVIEW_MAX_DURATION_US: u64 = 30_000_000;
const QICUT_LOCAL_AUDIO_PREVIEW_BYTES_PER_SECOND: u64 = 32_000;
const QICUT_LOCAL_AUDIO_PREVIEW_HEADER_ALLOWANCE_BYTES: u64 = 64 * 1024;
const QICUT_COLOR_SCOPE_TIMEOUT: Duration = Duration::from_secs(120);
const QICUT_THUMBNAIL_MAX_DIMENSION: u32 = 4096;
const QICUT_THUMBNAIL_MAX_SOURCE_PIXELS: u64 = 100_000_000;
const QICUT_RENDER_SVG_PROXY_BUDGET: u64 = 1 << 30;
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
const QICUT_LOUDNESS_SAMPLE_RATE: u32 = 48_000;
const QICUT_PLAYBACK_SAMPLE_RATE: u32 = 48_000;
const QICUT_PLAYBACK_RAW_BUFFER_BYTES: usize = 65_536;
const QICUT_PLAYBACK_MAX_FRAME_DIMENSION: u32 = 4_096;
const QICUT_COLOR_SCOPE_DEFAULT_MAX_EDGE: u32 = 1_024;
const QICUT_COLOR_SCOPE_MIN_MAX_EDGE: u32 = 256;
const QICUT_COLOR_SCOPE_MAX_MAX_EDGE: u32 = 2_048;
const QICUT_COLOR_SCOPE_MAX_PNG_BYTES: u64 = 32 * 1024 * 1024;
const QICUT_CAPTION_FILE_TOKEN_PREFIX: &str = "QICUT_CAPTION_FILE_";
const QICUT_RENDER_MAX_LAYER_DIMENSION: f64 = 16_384.0;
const QICUT_RENDER_MAX_OUTPUT_DIMENSION: u32 = 16_384;
const QICUT_RENDER_MAX_3D_STAGE_PIXELS: u64 = 128 * 1024 * 1024;
const QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS: u128 = 1_000_000;
const QICUT_RENDER_MAX_UNIQUE_RGB_CURVE_LUTS: usize = 128;
const QICUT_RENDER_MAX_UNIQUE_COLOR_WHEEL_LUTS: usize = 128;
const QICUT_RENDER_MAX_UNIQUE_COLOR_ADJUST_LUTS: usize = 128;
const QICUT_RENDER_MAX_UNIQUE_HUE_CURVE_LUTS: usize = 16;
const QICUT_RENDER_MAX_UNIQUE_OPENFILM_FILTER_CURVES: usize = 128;
static QICUT_MEDIA_ANALYSIS_SEMAPHORE: OnceLock<Semaphore> = OnceLock::new();
static QICUT_MEDIA_CACHE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static QICUT_SYSTEM_FONT_DATABASE: OnceLock<QiCutFontDatabase> = OnceLock::new();
static QICUT_SYSTEM_FONT_FAMILIES: OnceLock<Vec<QiCutSystemFontFamily>> = OnceLock::new();
static QICUT_SYSTEM_FONT_CJK_PRIORITIES: OnceLock<HashMap<String, u8>> = OnceLock::new();

#[derive(Clone, Debug, Serialize)]
pub struct QiCutSystemFontFamily {
    pub family: String,
    pub locale: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    pub weights: Vec<u16>,
    pub styles: Vec<String>,
}

#[derive(Default)]
struct QiCutSystemFontFamilyBuilder {
    family: String,
    locale: &'static str,
    aliases: std::collections::BTreeSet<String>,
    weights: std::collections::BTreeSet<u16>,
    styles: std::collections::BTreeSet<String>,
    sample: Option<String>,
}

fn qicut_system_font_database() -> &'static QiCutFontDatabase {
    QICUT_SYSTEM_FONT_DATABASE.get_or_init(|| {
        let mut database = QiCutFontDatabase::new();
        database.load_system_fonts();
        database
    })
}

/// List installed system font families with the exact faces used by QiCut text measurement.
pub fn qicut_list_system_fonts() -> Vec<QiCutSystemFontFamily> {
    QICUT_SYSTEM_FONT_FAMILIES
        .get_or_init(qicut_build_system_font_families)
        .clone()
}

fn qicut_build_system_font_families() -> Vec<QiCutSystemFontFamily> {
    let database = qicut_system_font_database();
    let mut families = std::collections::BTreeMap::<String, QiCutSystemFontFamilyBuilder>::new();
    for face in database.faces() {
        let weight = face.weight.0;
        let style = match face.style {
            fontdb::Style::Normal => "normal",
            fontdb::Style::Italic => "italic",
            fontdb::Style::Oblique => "oblique",
        };
        let (locale, sample) = qicut_font_locale_and_sample(database, face);
        let Some((family, _)) = face.families.first() else {
            continue;
        };
        if family.starts_with('.') || family.trim().is_empty() {
            continue;
        }
        let key = family.to_lowercase();
        let entry = families
            .entry(key)
            .or_insert_with(|| QiCutSystemFontFamilyBuilder {
                family: family.clone(),
                locale: "latin",
                ..QiCutSystemFontFamilyBuilder::default()
            });
        if entry.locale == "latin" && locale != "latin" {
            entry.locale = locale;
        }
        if entry.sample.is_none() {
            entry.sample = sample;
        }
        entry.weights.insert(weight);
        entry.styles.insert(style.to_owned());
        for (alias, _) in face.families.iter().skip(1) {
            if !alias.eq_ignore_ascii_case(&entry.family) {
                entry.aliases.insert(alias.clone());
            }
        }
    }

    families
        .into_values()
        .map(|family| QiCutSystemFontFamily {
            family: family.family,
            locale: family.locale,
            aliases: family.aliases.into_iter().collect(),
            sample: family.sample,
            weights: family.weights.into_iter().collect(),
            styles: family.styles.into_iter().collect(),
        })
        .collect()
}

fn qicut_font_locale_and_sample(
    database: &QiCutFontDatabase,
    face: &fontdb::FaceInfo,
) -> (&'static str, Option<String>) {
    const SCRIPTS: [(&str, char, [char; 4]); 3] = [
        ("zh-CN", '永', ['中', '国', '汉', '语']),
        ("ja-JP", 'あ', ['日', '本', '語', 'ア']),
        ("ko-KR", '한', ['한', '글', '가', '나']),
    ];

    let declared_locale = face.families.iter().find_map(|(_, language)| {
        match (language.primary_language(), language.region()) {
            ("zh", _) => Some("zh-CN"),
            ("ja", _) => Some("ja-JP"),
            ("ko", _) => Some("ko-KR"),
            _ => None,
        }
    });
    let covered_locale = || {
        database
            .with_face_data(face.id, |data, face_index| {
                let font = FontRef::from_index(data, face_index).ok()?;
                let cmap = font.cmap().ok()?;
                SCRIPTS
                    .iter()
                    .find(|(_, _, required)| {
                        required
                            .iter()
                            .all(|character| cmap.map_codepoint(*character as u32).is_some())
                    })
                    .map(|(locale, _, _)| *locale)
            })
            .flatten()
    };
    let Some(locale) = declared_locale.or_else(covered_locale) else {
        return ("latin", None);
    };
    let sample = SCRIPTS
        .iter()
        .find(|(candidate, _, _)| *candidate == locale)
        .and_then(|(_, sample, _)| {
            database
                .with_face_data(face.id, |data, face_index| {
                    let font = FontRef::from_index(data, face_index).ok()?;
                    let cmap = font.cmap().ok()?;
                    cmap.map_codepoint(*sample as u32)
                        .map(|_| sample.to_string())
                })
                .flatten()
        });
    (locale, sample)
}

/// List system fonts with verified Simplified Chinese, Japanese, and Korean coverage first.
///
/// Coverage is determined from representative required glyphs in installed font cmap tables,
/// not from family-name heuristics. Fonts remain alphabetically ordered within each group.
pub fn qicut_list_system_fonts_cjk_first() -> Vec<QiCutSystemFontFamily> {
    let priorities = QICUT_SYSTEM_FONT_CJK_PRIORITIES.get_or_init(|| {
        const SCRIPT_SAMPLES: [&[char]; 3] = [
            &['中', '国', '汉', '语'],
            &['日', '本', '語', 'あ', 'ア'],
            &['한', '글', '가', '나'],
        ];

        let database = qicut_system_font_database();
        let mut priorities = HashMap::<String, u8>::new();
        for face in database.faces() {
            let priority = database
                .with_face_data(face.id, |data, face_index| {
                    let font = FontRef::from_index(data, face_index).ok()?;
                    let cmap = font.cmap().ok()?;
                    SCRIPT_SAMPLES
                        .iter()
                        .position(|sample| {
                            sample
                                .iter()
                                .all(|character| cmap.map_codepoint(*character as u32).is_some())
                        })
                        .and_then(|priority| u8::try_from(priority).ok())
                })
                .flatten();
            let Some(priority) = priority else {
                continue;
            };
            for (family, _) in &face.families {
                if family.starts_with('.') || family.trim().is_empty() {
                    continue;
                }
                priorities
                    .entry(family.to_lowercase())
                    .and_modify(|current| *current = (*current).min(priority))
                    .or_insert(priority);
            }
        }
        priorities
    });

    let mut fonts = qicut_list_system_fonts();
    fonts.sort_by_key(|font| {
        (
            priorities
                .get(&font.family.to_lowercase())
                .copied()
                .unwrap_or(3),
            font.family.to_lowercase(),
        )
    });
    fonts
}

#[derive(Clone, Debug)]
pub struct QiCutRenderEngine {
    ffmpeg_executable: PathBuf,
    media_probe: QiCutMediaProbe,
    timeout: Duration,
    default_rec709_luts: Arc<OnceLock<Result<Arc<QiCutDefaultRec709Luts>, String>>>,
    default_hdr_sdr_luts: Arc<Mutex<QiCutDefaultHdrSdrLuts>>,
}

/// Codec-aware rate-control quality choices shared by QiCut UI, CLI, MCP, and asynchronous render jobs.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutRenderQuality {
    Standard,
    #[default]
    High,
    Master,
}

impl QiCutRenderQuality {
    fn crf(self, codec: QiCutRenderVideoCodec) -> u8 {
        match (codec, self) {
            (QiCutRenderVideoCodec::H264, Self::Standard) => 23,
            (QiCutRenderVideoCodec::H264, Self::High) => 18,
            (QiCutRenderVideoCodec::H264, Self::Master) => 14,
            (QiCutRenderVideoCodec::H265, Self::Standard) => 28,
            (QiCutRenderVideoCodec::H265, Self::High) => 23,
            (QiCutRenderVideoCodec::H265, Self::Master) => 14,
            (QiCutRenderVideoCodec::Vp9, Self::Standard) => 36,
            (QiCutRenderVideoCodec::Vp9, Self::High) => 30,
            (QiCutRenderVideoCodec::Vp9, Self::Master) => 20,
            (QiCutRenderVideoCodec::Prores422Hq | QiCutRenderVideoCodec::Prores4444, _) => {
                unreachable!("ProRes uses a fixed codec profile")
            }
            (QiCutRenderVideoCodec::Png, _) => {
                unreachable!("PNG sequences are lossless and have no quality control")
            }
        }
    }

    fn encoder_preset(self) -> &'static str {
        match self {
            Self::Master => "slow",
            Self::Standard | Self::High => "medium",
        }
    }
}

/// Video encoders available to the shared QiCut render pipeline.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutRenderVideoCodec {
    #[default]
    H264,
    H265,
    Vp9,
    Png,
    #[serde(rename = "prores422hq")]
    Prores422Hq,
    #[serde(rename = "prores4444")]
    Prores4444,
}

impl QiCutRenderVideoCodec {
    fn ffmpeg_encoder(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
            Self::H265 => "libx265",
            Self::Vp9 => "libvpx-vp9",
            Self::Png => "png",
            Self::Prores422Hq | Self::Prores4444 => "prores_ks",
        }
    }

    fn requires_hvc1_tag(self) -> bool {
        self == Self::H265
    }

    pub fn output_extension(self, alpha: bool) -> &'static str {
        match self {
            Self::Prores422Hq | Self::Prores4444 => "mov",
            Self::Vp9 => "webm",
            Self::Png => "zip",
            Self::H264 if alpha => "mov",
            Self::H264 | Self::H265 => "mp4",
        }
    }

    fn supports_alpha(self) -> bool {
        matches!(self, Self::H264 | Self::Vp9 | Self::Png | Self::Prores4444)
    }
}

/// Output options applied by the shared preview/export render engine.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct QiCutRenderOptions {
    /// Preserve transparency for alpha-capable video codecs or PNG frame sequences.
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
    /// Optional integrated loudness target in LUFS, from -70 through -5.
    pub loudness_lufs: Option<f64>,
    /// Video codec; defaults to H.264. PNG emits a silent frame-sequence ZIP; alpha is supported.
    #[serde(default)]
    pub video_codec: QiCutRenderVideoCodec,
    /// Codec-specific quality; omitted means high. Mutually exclusive with bitrate.
    pub quality: Option<QiCutRenderQuality>,
    /// Average H.264/H.265 bitrate in bits per second, from 100,000 through 200,000,000.
    pub bitrate: Option<u64>,
    /// Optional peak H.264/H.265 bitrate, from bitrate through twice bitrate.
    pub maxrate: Option<u64>,
    /// Include the sequence mix; omitted means true for backward compatibility.
    pub include_audio: Option<bool>,
}

/// Render configuration and progress channel for one asynchronous export job.
#[derive(Clone, Debug)]
pub struct QiCutRenderJobOptions {
    pub render: QiCutRenderOptions,
    pub progress: Arc<AtomicU8>,
    /// Durable directory used by MCP render jobs to preserve completed video chunks.
    pub checkpoint_directory: Option<PathBuf>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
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
    #[serde(default)]
    pub video_codec: QiCutRenderVideoCodec,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loudness: Option<QiCutRenderLoudness>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutAudioExportFormat {
    Wav,
    M4a,
    Mp3,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct QiCutAudioExportOptions {
    /// Optional half-open timeline range [from_us, to_us).
    pub from_us: Option<u64>,
    pub to_us: Option<u64>,
    /// Optional integrated loudness target from -70 through -5 LUFS.
    pub loudness_lufs: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutAudioExportResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub output_relative_path: String,
    pub format: QiCutAudioExportFormat,
    pub start_us: u64,
    pub duration_us: u64,
    pub sample_rate_hz: u32,
    pub channels: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loudness: Option<QiCutRenderLoudness>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct QiCutLoudnessMeasurement {
    pub integrated_lufs: Option<f64>,
    pub loudness_range_lu: Option<f64>,
    pub true_peak_dbfs: Option<f64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct QiCutRenderLoudness {
    pub target_lufs: f64,
    pub before: QiCutLoudnessMeasurement,
    pub after: QiCutLoudnessMeasurement,
    pub within_target: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutSequenceLoudnessResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub start_us: u64,
    pub duration_us: u64,
    pub measurement: QiCutLoudnessMeasurement,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorScopesResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_id: Option<String>,
    pub time_us: u64,
    pub width: u32,
    pub height: u32,
    pub requested_max_edge: u32,
    pub scopes: QiCutColorScopes,
}

pub struct QiCutWhiteBalancePointRequest<'a> {
    pub store: &'a QiCutProjectStore,
    pub project: &'a QiCutProject,
    pub sequence_id: &'a str,
    pub clip_id: &'a str,
    pub time_us: Option<u64>,
    pub x_percent: f64,
    pub y_percent: f64,
    pub max_edge: Option<u32>,
}

/// A cancellable, bounded-memory PCM stream rendered from a prepared QiCut sequence.
pub struct QiCutAudioPcmStream {
    child: Child,
    stdout: ChildStdout,
    stderr_reader: Option<JoinHandle<std::io::Result<Vec<u8>>>>,
    _filter_file: NamedTempFile,
    timeout: Duration,
    bus: QiCutAudioPlaybackBus,
    raw_buffer: Vec<u8>,
    raw_pending: Vec<u8>,
    pcm_pending: VecDeque<u8>,
    input_eof: bool,
    audio_finished: bool,
    process_finished: bool,
}

/// One decoded video frame from a native playback stream.
pub struct QiCutVideoFrame {
    pub presentation_time_us: u64,
    pub width: u32,
    pub height: u32,
    pub bgra_pixels: Vec<u8>,
}

/// A bounded-memory, cancellable raw-video stream backed by one FFmpeg process.
pub struct QiCutVideoFrameStream {
    child: Child,
    stdout: ChildStdout,
    stderr_reader: Option<JoinHandle<std::io::Result<Vec<u8>>>>,
    _filter_file: NamedTempFile,
    _caption_files: Vec<NamedTempFile>,
    timeout: Duration,
    frame_count: u64,
    frames_read: u64,
    frame_bytes: usize,
    pending_frame: Vec<u8>,
    pending_bytes: usize,
    width: u32,
    height: u32,
    frame_rate: QiCutRational,
    process_finished: bool,
}

impl QiCutVideoFrameStream {
    /// Decode the next BGRA frame without writing an intermediate image file.
    pub async fn next_frame(&mut self) -> Result<Option<QiCutVideoFrame>, QiCutRenderError> {
        if self.frames_read >= self.frame_count {
            self.finish().await?;
            return Ok(None);
        }

        while self.pending_bytes < self.frame_bytes {
            let read = self
                .stdout
                .read(&mut self.pending_frame[self.pending_bytes..])
                .await?;
            if read == 0 {
                self.finish().await?;
                return Err(QiCutRenderError::Media(format!(
                    "FFmpeg video stream ended during frame {} ({} of {} bytes read)",
                    self.frames_read, self.pending_bytes, self.frame_bytes
                )));
            }
            self.pending_bytes += read;
        }

        let presentation_time_us =
            (u128::from(self.frames_read) * 1_000_000 * u128::from(self.frame_rate.denominator)
                / u128::from(self.frame_rate.numerator))
            .min(u128::from(u64::MAX)) as u64;
        self.frames_read += 1;
        self.pending_bytes = 0;
        let pixels = std::mem::replace(&mut self.pending_frame, vec![0; self.frame_bytes]);
        Ok(Some(QiCutVideoFrame {
            presentation_time_us,
            width: self.width,
            height: self.height,
            bgra_pixels: pixels,
        }))
    }

    /// Stop FFmpeg promptly when the owning native playback session is cancelled.
    pub async fn cancel(&mut self) {
        let _ = self.child.kill().await;
        if let Some(stderr_reader) = self.stderr_reader.take() {
            stderr_reader.abort();
        }
    }

    /// Reap FFmpeg and report any decode or filter-graph failure.
    pub async fn finish(&mut self) -> Result<(), QiCutRenderError> {
        if self.process_finished {
            return Ok(());
        }
        let status = timeout(self.timeout, self.child.wait())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        self.process_finished = true;
        let stderr_reader = self.stderr_reader.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg error stream was already collected".to_owned())
        })?;
        let stderr = stderr_reader
            .await
            .map_err(|error| QiCutRenderError::Io(std::io::Error::other(error.to_string())))??;
        if status.success() {
            Ok(())
        } else {
            Err(qicut_process_error(status, &stderr))
        }
    }
}

impl QiCutAudioPcmStream {
    /// Read the next stereo signed 16-bit PCM bytes after the shared QiCut master audio bus.
    pub async fn read_pcm(&mut self, buffer: &mut [u8]) -> Result<usize, QiCutRenderError> {
        if buffer.len() < 4 {
            return Err(QiCutRenderError::Media(
                "QiCut playback buffer must hold at least one stereo sample frame".to_owned(),
            ));
        }
        while self.pcm_pending.len() < buffer.len() && !self.audio_finished {
            if self.input_eof {
                if !self.raw_pending.is_empty() {
                    return Err(QiCutRenderError::WaveformPcmInvalid);
                }
                let processed = self.bus.process(&[], true).map_err(QiCutRenderError::Io)?;
                self.qicut_append_playback_pcm(&processed);
                self.audio_finished = true;
                break;
            }

            let read = self
                .stdout
                .read(&mut self.raw_buffer)
                .await
                .map_err(QiCutRenderError::Io)?;
            if read == 0 {
                self.input_eof = true;
                continue;
            }
            self.raw_pending.extend_from_slice(&self.raw_buffer[..read]);
            let complete_bytes = self.raw_pending.len() / 8 * 8;
            if complete_bytes > 0 {
                let processed = self
                    .bus
                    .process(&self.raw_pending[..complete_bytes], false)
                    .map_err(QiCutRenderError::Io)?;
                self.raw_pending.drain(..complete_bytes);
                self.qicut_append_playback_pcm(&processed);
            }
        }

        let output_bytes = buffer.len().min(self.pcm_pending.len()) / 4 * 4;
        {
            let pending = self.pcm_pending.make_contiguous();
            buffer[..output_bytes].copy_from_slice(&pending[..output_bytes]);
        }
        self.pcm_pending.drain(..output_bytes);
        Ok(output_bytes)
    }

    fn qicut_append_playback_pcm(&mut self, float_pcm: &[u8]) {
        for sample_bytes in float_pcm.as_chunks::<4>().0 {
            let sample = f32::from_le_bytes([
                sample_bytes[0],
                sample_bytes[1],
                sample_bytes[2],
                sample_bytes[3],
            ])
            .clamp(-1.0, 1.0);
            let scale = if sample.is_sign_negative() {
                32_768.0
            } else {
                32_767.0
            };
            let sample = (sample * scale).round() as i16;
            self.pcm_pending.extend(sample.to_le_bytes());
        }
    }

    /// Stop FFmpeg promptly when the owning native playback session is cancelled.
    pub async fn cancel(&mut self) {
        let _ = self.child.kill().await;
        if let Some(stderr_reader) = self.stderr_reader.take() {
            stderr_reader.abort();
        }
    }

    /// Collect the process status after the stream reaches EOF.
    pub async fn finish(&mut self) -> Result<(), QiCutRenderError> {
        if self.process_finished {
            return Ok(());
        }
        let status = timeout(self.timeout, self.child.wait())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        self.process_finished = true;
        let stderr_reader = self.stderr_reader.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg error stream was already collected".to_owned())
        })?;
        let stderr = stderr_reader
            .await
            .map_err(|error| QiCutRenderError::Io(std::io::Error::other(error.to_string())))??;
        if status.success() {
            Ok(())
        } else {
            Err(qicut_process_error(status, &stderr))
        }
    }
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

#[derive(Clone, Copy, Debug)]
pub struct QiCutColorShotThumbnailRequest<'a> {
    pub sequence_id: &'a str,
    pub track_id: &'a str,
    pub clip_id: &'a str,
    pub max_width: u32,
    pub max_height: u32,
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

#[derive(Clone, Debug, Serialize)]
pub struct QiCutLocalWaveformResult {
    pub start_us: u64,
    pub end_us: u64,
    pub bins_per_second: u32,
    pub sample_rate_hz: u32,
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
    #[error("video output extension does not match the selected codec and alpha mode")]
    InvalidVideoOutput,
    #[error("audio export requires a .wav, .m4a, or .mp3 output path")]
    InvalidAudioOutput,
    #[error("GIF export requires a .gif output path")]
    InvalidGifOutput,
    #[error("still export requires a .png or .jpg output path")]
    InvalidStillOutput,
    #[error("still short edge must be between 64 and 4096 pixels")]
    InvalidStillShortEdge,
    #[error("still batch accepts at most 500 requested frame moments")]
    InvalidStillBatchCount,
    #[error("PDF/PPTX slide export accepts at most 200 frame moments")]
    InvalidStillDocumentCount,
    #[error("still batch output name must be a plain filename stem")]
    InvalidStillBatchName,
    #[error("still ZIP archive failed: {0}")]
    StillArchive(String),
    #[error("PNG sequence ZIP packaging failed: {0}")]
    PngSequenceArchive(String),
    #[error("PNG sequence export is limited to 108000 frames (requested {requested_frames})")]
    PngSequenceFrameLimit { requested_frames: u64 },
    #[error("still document packaging failed: {0}")]
    StillDocument(String),
    #[error("delivery frame must be native or a ratio from 1:4 through 4:1")]
    InvalidDeliveryFrame,
    #[error("GIF width must be between 32 and 8192 pixels")]
    InvalidGifWidth,
    #[error("GIF frame rate must be between 1 and 120 frames per second")]
    InvalidGifFrameRate,
    #[error("render range requires both from_us and to_us, with from_us less than to_us")]
    InvalidRenderRange,
    #[error("render range end {end_us} us exceeds sequence duration {duration_us} us")]
    RenderRangeOutOfBounds { end_us: u64, duration_us: u64 },
    #[error("render scale must be a finite number between 0.1 and 8")]
    InvalidRenderScale,
    #[error("motion blur requires 1–64 samples and a finite shutter from 0 through 1")]
    InvalidMotionBlur,
    #[error("loudness target must be a finite value from -70 through -5 LUFS")]
    InvalidLoudnessTarget,
    #[error("video quality and bitrate cannot both be selected")]
    ConflictingVideoRateControl,
    #[error("video bitrate must be from 100000 through 200000000 bits per second")]
    InvalidVideoBitrate,
    #[error("maxrate requires bitrate and must be between bitrate and twice bitrate")]
    InvalidVideoMaxrate,
    #[error("quality and bitrate controls are supported for H.264 and H.265 MP4 output only")]
    UnsupportedVideoRateControl,
    #[error("the selected video codec cannot preserve alpha transparency")]
    UnsupportedAlphaVideoCodec,
    #[error("loudness normalization requires included audio")]
    LoudnessWithoutAudio,
    #[error(
        "render output dimensions are outside the supported 1..=16384 pixel bounds ({width}x{height})"
    )]
    RenderOutputOutOfBounds { width: u32, height: u32 },
    #[error("frame preview requires a .png output path")]
    InvalidPreviewOutput,
    #[error("color scope resolution must be between 256 and 2048 pixels per edge")]
    InvalidColorScopeResolution,
    #[error("rendered color scope PNG is {size_bytes} bytes; the limit is {max_bytes} bytes")]
    ColorScopeFrameTooLarge { size_bytes: u64, max_bytes: u64 },
    #[error("rendered color scope frame could not be decoded: {0}")]
    ColorScopeDecode(String),
    #[error("rendered color scope frame could not be analyzed: {0}")]
    ColorScopeAnalysis(String),
    #[error("color scope analysis could not acquire a rendering slot")]
    ColorScopeServiceUnavailable,
    #[error("invalid color-match request: {0}")]
    ColorMatchInput(String),
    #[error("invalid color-balance request: {0}")]
    ColorBalanceInput(String),
    #[error("clip {0} was not found in the requested sequence")]
    ColorScopeClipNotFound(String),
    #[error("clip {0} must belong to a video or overlay track for isolated scope analysis")]
    ColorScopeClipNotVisual(String),
    #[error("clip {0} has invalid timeline timing for isolated scope analysis")]
    ColorScopeClipTimingInvalid(String),
    #[error(
        "scope time {requested_us} us is outside clip {clip_id} interval [{start_us}, {end_us})"
    )]
    ColorScopeClipOutOfRange {
        clip_id: String,
        requested_us: u64,
        start_us: u64,
        end_us: u64,
    },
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
            Self::InvalidAudioOutput => "INVALID_AUDIO_OUTPUT",
            Self::InvalidGifOutput => "INVALID_GIF_OUTPUT",
            Self::InvalidStillOutput => "INVALID_STILL_OUTPUT",
            Self::InvalidStillShortEdge => "INVALID_STILL_SIZE",
            Self::InvalidStillBatchCount => "INVALID_STILL_BATCH_SIZE",
            Self::InvalidStillDocumentCount => "INVALID_STILL_DOCUMENT_SIZE",
            Self::InvalidStillBatchName => "INVALID_STILL_BATCH_NAME",
            Self::StillArchive(_) => "STILL_ARCHIVE_ERROR",
            Self::PngSequenceArchive(_) => "PNG_SEQUENCE_ERROR",
            Self::PngSequenceFrameLimit { .. } => "PNG_SEQUENCE_LIMIT",
            Self::StillDocument(_) => "STILL_DOCUMENT_ERROR",
            Self::InvalidDeliveryFrame => "INVALID_DELIVERY_FRAME",
            Self::InvalidGifWidth => "INVALID_GIF_WIDTH",
            Self::InvalidGifFrameRate => "INVALID_GIF_FRAME_RATE",
            Self::InvalidRenderRange => "INVALID_TIME_RANGE",
            Self::RenderRangeOutOfBounds { .. } => "TIME_OUT_OF_RANGE",
            Self::InvalidRenderScale => "INVALID_RENDER_SCALE",
            Self::InvalidMotionBlur => "INVALID_MOTION_BLUR",
            Self::InvalidLoudnessTarget => "INVALID_LOUDNESS_TARGET",
            Self::ConflictingVideoRateControl => "INVALID_RATE_CONTROL",
            Self::InvalidVideoBitrate => "INVALID_BITRATE",
            Self::InvalidVideoMaxrate => "INVALID_MAXRATE",
            Self::UnsupportedVideoRateControl => "UNSUPPORTED_RATE_CONTROL",
            Self::UnsupportedAlphaVideoCodec => "UNSUPPORTED_VIDEO_CODEC",
            Self::LoudnessWithoutAudio => "INVALID_AUDIO_CONFIGURATION",
            Self::RenderOutputOutOfBounds { .. } => "RENDER_BOUNDS",
            Self::InvalidPreviewOutput => "INVALID_PREVIEW_OUTPUT",
            Self::InvalidColorScopeResolution => "INVALID_SCOPE_RESOLUTION",
            Self::ColorScopeFrameTooLarge { .. } => "FRAME_TOO_LARGE",
            Self::ColorScopeDecode(_) => "MEDIA_DECODE_ERROR",
            Self::ColorScopeAnalysis(_) => "COLOR_SCOPE_ERROR",
            Self::ColorScopeServiceUnavailable => "SERVICE_UNAVAILABLE",
            Self::ColorMatchInput(_) => "INVALID_COLOR_MATCH",
            Self::ColorBalanceInput(_) => "INVALID_COLOR_BALANCE",
            Self::ColorScopeClipNotFound(_) => "NOT_FOUND",
            Self::ColorScopeClipNotVisual(_) => "UNSUPPORTED_TRACK",
            Self::ColorScopeClipTimingInvalid(_) => "INVALID_CLIP",
            Self::ColorScopeClipOutOfRange { .. } => "TIME_OUT_OF_RANGE",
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
    video_filter_graph: String,
    audio_filter_graph: String,
    caption_ass: Vec<String>,
    duration_us: u64,
    render_start_us: u64,
    render_duration_us: u64,
    render_options: QiCutRenderOptions,
    motion_blur_samples: u32,
    shutter: f64,
    alpha_export: bool,
    loudness_target_lufs: Option<f64>,
    output_width: u32,
    output_height: u32,
    sequence: QiCutSequence,
    _composition_temp_dir: Option<TempDir>,
    _svg_temp_dir: Option<TempDir>,
    _lut_temp_dir: Option<TempDir>,
    _custom_mask_temp_dir: Option<TempDir>,
    _video_cutout_frame_previews: Vec<NamedTempFile>,
}

#[derive(Clone, Copy, Debug)]
struct QiCutRenderPassOptions {
    video_only: bool,
    progress_range: (u8, u8),
    frame_limit: Option<u64>,
}

struct QiCutRenderAudioBusExportContext<'a> {
    store: &'a QiCutProjectStore,
    project: &'a QiCutProject,
    sequence_id: &'a str,
    plan: &'a QiCutRenderPlan,
    output_path: &'a PathBuf,
    overwrite: bool,
    progress: Option<Arc<AtomicU8>>,
    checkpoint_directory: Option<&'a Path>,
}

struct QiCutRenderCheckpointExportContext<'a> {
    store: &'a QiCutProjectStore,
    project: &'a QiCutProject,
    sequence_id: &'a str,
    plan: &'a QiCutRenderPlan,
    checkpoint_directory: &'a Path,
    video_output_path: &'a Path,
    progress: Option<Arc<AtomicU8>>,
}

const QICUT_RENDER_CHECKPOINT_SCHEMA_VERSION: u32 = 1;
const QICUT_RENDER_CHECKPOINT_CHUNK_SECONDS: u64 = 30;
const QICUT_RENDER_CHECKPOINT_MANIFEST_LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
struct QiCutRenderCheckpointManifest {
    schema_version: u32,
    fingerprint: String,
    total_frames: u64,
    frames_per_chunk: u64,
    chunks: Vec<QiCutRenderCheckpointChunk>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct QiCutRenderCheckpointChunk {
    index: u64,
    first_frame: u64,
    frame_count: u64,
    file_name: String,
    file_size: u64,
    sha256: String,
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
    preview_proxy: Option<(PathBuf, QiCutMediaInfo)>,
    video_cutout_proxy: Option<(PathBuf, QiCutMediaInfo)>,
    video_cutout_frame_preview: Option<(PathBuf, QiCutMediaInfo)>,
    video_source_range_us: Option<(u64, u64)>,
}

#[derive(Clone, Copy)]
enum QiCutVideoCutoutPlanMode {
    CachedSourceRange,
    FramePreview(u64),
}

impl QiCutVideoCutoutPlanMode {
    /// A single-frame plan only needs sources covering the requested timeline instant.
    fn qicut_needs_clip(self, start_us: u64, end_us: u64, options: &QiCutRenderOptions) -> bool {
        match self {
            Self::CachedSourceRange => {
                end_us > options.from_us.unwrap_or(0)
                    && start_us < options.to_us.unwrap_or(u64::MAX)
            }
            Self::FramePreview(time_us) => (start_us..end_us).contains(&time_us),
        }
    }
}

#[cfg(test)]
mod qicut_frame_plan_tests {
    use super::QiCutVideoCutoutPlanMode;

    #[test]
    fn frame_preview_uses_half_open_clip_intervals() {
        let preview = QiCutVideoCutoutPlanMode::FramePreview(10);
        let options = Default::default();
        assert!(!preview.qicut_needs_clip(0, 10, &options));
        assert!(preview.qicut_needs_clip(10, 20, &options));
        assert!(!preview.qicut_needs_clip(11, 20, &options));
        assert!(!preview.qicut_needs_clip(10, 10, &options));
        let range = super::QiCutRenderOptions {
            from_us: Some(10),
            to_us: Some(20),
            ..options
        };
        let export = QiCutVideoCutoutPlanMode::CachedSourceRange;
        assert!(!export.qicut_needs_clip(0, 10, &range));
        assert!(export.qicut_needs_clip(9, 11, &range));
        assert!(!export.qicut_needs_clip(20, 25, &range));
    }
}

struct QiCutRenderVideoLayer {
    clip_index: usize,
    filter: String,
    x: String,
    y: String,
    blend_mode: QiCutBlendMode,
}

#[derive(Clone)]
struct QiCutRenderLut {
    path: PathBuf,
    interpolation: QiCutLutInterpolation,
}

fn qicut_render_lut3d_filter(lut: &QiCutRenderLut) -> String {
    format!(
        "lut3d=file='{}':interp={}",
        qicut_escape_filter_option(&lut.path.to_string_lossy()),
        lut.interpolation.ffmpeg_name(),
    )
}

#[derive(Clone, Copy)]
struct QiCutRenderLutPaths<'a> {
    lut3d: &'a HashMap<String, QiCutRenderLut>,
    default_input_transform: Option<&'a Path>,
    default_output_transform: Option<&'a Path>,
    hdr_sdr_input_transforms: Option<&'a HashMap<&'static str, PathBuf>>,
    has_project_output_transform: bool,
    rgb_curves: &'a HashMap<String, PathBuf>,
    color_wheels: &'a HashMap<String, PathBuf>,
    color_adjust: &'a HashMap<String, QiCutRenderColorAdjustLutPaths>,
    hue_curves: &'a HashMap<String, PathBuf>,
    openfilm_filter_curves: &'a HashMap<String, PathBuf>,
    color_grade_layers: &'a [QiCutColorGradeLayer],
    custom_mask_images: &'a HashMap<String, QiCutRenderCustomMaskImageAsset>,
    custom_mask_temp_dir: Option<&'a Path>,
}

#[derive(Clone)]
struct QiCutRenderCustomMaskImageAsset {
    path: PathBuf,
    width: u32,
    height: u32,
}

struct QiCutRenderCustomMaskLayer {
    coverage: QiCutRenderCustomMaskLayerCoverage,
    composite: QiCutMaskComposite,
}

enum QiCutRenderCustomMaskLayerCoverage {
    Image(PathBuf),
    Gradient(String),
}

struct QiCutRenderCustomMaskContext<'a> {
    images: &'a HashMap<String, QiCutRenderCustomMaskImageAsset>,
    temp_dir: &'a Path,
}

#[derive(Debug)]
struct QiCutDefaultRec709Luts {
    _temp_dir: TempDir,
    input: PathBuf,
    output: PathBuf,
}

#[derive(Debug, Default)]
struct QiCutDefaultHdrSdrLuts {
    temp_dir: Option<TempDir>,
    transforms: HashMap<&'static str, PathBuf>,
}

#[derive(Clone)]
struct QiCutRenderColorAdjustLutPaths {
    primary: Option<PathBuf>,
    saturation: f64,
    tone: Option<PathBuf>,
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

#[derive(Clone, Copy)]
struct QiCutAnimatedDropShadowContext<'a> {
    time: &'a str,
    animation_offset_us: u64,
    duration_us: u64,
    frame_rate: QiCutRational,
    object_id: &'a str,
    max_commands: u128,
    inset: bool,
    render_shadow_only: bool,
    width: u32,
    height: u32,
}

enum QiCutVisualFilter {
    Chain(String),
    CustomMaskImage {
        path: PathBuf,
    },
    CustomMaskCssLayers {
        layers: Vec<QiCutRenderCustomMaskLayer>,
    },
    OpenFilmChromaKey {
        color: String,
        tolerance: f64,
        softness: f64,
        edge: f64,
        shrink: f64,
        despill: f64,
    },
    Perspective3d {
        width: u32,
        height: u32,
        duration: String,
        x: String,
        y: String,
        filter: String,
    },
    AnimatedGaussianBlur {
        sigma_px: f64,
        commands: Vec<(String, f64)>,
    },
    CssGlow {
        inset: bool,
        inset_expression: Option<String>,
        render_shadow_only: bool,
        offset_x_expression: String,
        offset_y_expression: String,
        spread_expression: String,
        max_spread_px: u32,
        sigma_px: f64,
        red_expression: String,
        green_expression: String,
        blue_expression: String,
        alpha_expression: String,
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
    track_gain: f64,
    track_pan: f64,
}

/// Clone a project for an isolated clip render while keeping its original clip-local animation
/// clock and transparent canvas semantics. The clip's source blend mode is suppressed here so
/// callers can preserve it on the resulting still and composite it against the real lower tracks.
pub fn qicut_isolate_visual_clip_project(
    project: &QiCutProject,
    sequence_id: &str,
    track_id: &str,
    clip_id: &str,
) -> Option<QiCutProject> {
    let mut isolated = project.clone();
    let sequence = isolated
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)?;
    let mut found = false;
    for track in &mut sequence.tracks {
        if track.id != track_id {
            track.enabled = false;
            continue;
        }
        for clip in &mut track.clips {
            if clip.id != clip_id {
                clip.enabled = false;
                continue;
            }
            clip.start_us = 0;
            clip.visual.blend_mode = QiCutBlendMode::Normal;
            found = true;
        }
    }
    found.then_some(isolated)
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
            default_rec709_luts: Arc::new(OnceLock::new()),
            default_hdr_sdr_luts: Arc::new(Mutex::new(QiCutDefaultHdrSdrLuts::default())),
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
            default_rec709_luts: Arc::new(OnceLock::new()),
            default_hdr_sdr_luts: Arc::new(Mutex::new(QiCutDefaultHdrSdrLuts::default())),
        }
    }

    /// Inspect whether the source-aware project cache contains a valid preview proxy.
    pub async fn inspect_asset_proxy(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        asset_id: &str,
        short_side_px: Option<u32>,
    ) -> Result<QiCutProxyResult, QiCutProxyError> {
        qicut_inspect_asset_proxy(&self.media_probe, store, project, asset_id, short_side_px).await
    }

    /// Generate a source-aware video proxy in the managed project cache.
    pub async fn generate_asset_proxy(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        asset_id: &str,
        short_side_px: Option<u32>,
    ) -> Result<QiCutProxyResult, QiCutProxyError> {
        qicut_generate_asset_proxy(
            &self.ffmpeg_executable,
            &self.media_probe,
            store,
            project,
            asset_id,
            short_side_px,
        )
        .await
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
        let mut _svg_render_temp_dir = None;
        let render_input_path = if qicut_render_path_is_svg(&source_path) {
            let directory = Builder::new().prefix("QiCut-svg-thumbnail-").tempdir()?;
            let output_path = directory.path().join("QiCut-thumbnail-source.png");
            qicut_render_svg_asset_path(source_path.clone(), output_path.clone()).await?;
            _svg_render_temp_dir = Some(directory);
            output_path
        } else {
            source_path.clone()
        };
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
            source_relative_path: qicut_media_cache_identity_path(asset),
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
                            source_relative_path: qicut_media_cache_identity_path(asset),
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
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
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
            .arg(&render_input_path)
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
            source_relative_path: qicut_media_cache_identity_path(asset),
            cache_relative_path,
            time_us,
            max_width,
            max_height,
            cache_hit: false,
            size_bytes,
        })
    }

    /// Decode one bounded preview frame from a local, unregistered media file.
    /// This is used by the desktop Library before the user imports the file into a project.
    pub async fn render_local_media_thumbnail(
        &self,
        source_path: impl AsRef<Path>,
        time_us: u64,
        max_width: u32,
        max_height: u32,
    ) -> Result<Vec<u8>, QiCutRenderError> {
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

        let source_path = source_path.as_ref();
        let source_label = source_path.to_string_lossy();
        if !source_path.is_absolute()
            || source_label.starts_with("\\\\")
            || source_label.starts_with("//")
        {
            return Err(QiCutRenderError::Media(
                "local previews require an absolute, non-network file path".to_owned(),
            ));
        }
        let source_metadata = fs::symlink_metadata(source_path)?;
        if source_metadata.file_type().is_symlink() || !source_metadata.is_file() {
            return Err(QiCutRenderError::Media(
                "local preview source must be a regular file, not a symlink".to_owned(),
            ));
        }
        let source_path = fs::canonicalize(source_path)?;
        let source_signature = qicut_media_file_signature(&source_path)?;
        let mut _svg_render_temp_dir = None;
        let render_input_path = if qicut_render_path_is_svg(&source_path) {
            let directory = Builder::new()
                .prefix("QiCut-svg-local-preview-")
                .tempdir()?;
            let output_path = directory.path().join("QiCut-local-preview-source.png");
            qicut_render_svg_asset_path(source_path.clone(), output_path.clone()).await?;
            _svg_render_temp_dir = Some(directory);
            output_path
        } else {
            source_path.clone()
        };
        let media_info = self
            .media_probe
            .probe_file(&source_path)
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        let stream = media_info
            .video_streams
            .first()
            .ok_or_else(|| QiCutRenderError::ThumbnailStreamMissing("local media".to_owned()))?;
        let (width, height) = match (stream.width, stream.height) {
            (Some(width), Some(height)) if width > 0 && height > 0 => (width, height),
            _ => {
                return Err(QiCutRenderError::ThumbnailDimensionsUnavailable(
                    "local media".to_owned(),
                ));
            }
        };
        if u64::from(width) * u64::from(height) > QICUT_THUMBNAIL_MAX_SOURCE_PIXELS {
            return Err(QiCutRenderError::ThumbnailSourceTooLarge {
                asset_id: "local media".to_owned(),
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
        if qicut_media_file_signature(&source_path)? != source_signature {
            return Err(QiCutRenderError::Media(
                "source media changed during preview inspection; retry the request".to_owned(),
            ));
        }

        let mut output_temp = Builder::new()
            .prefix("QiCut-Local-Preview-")
            .suffix(".png")
            .tempfile()?;
        let scale_filter = format!(
            "scale=w='min({max_width},iw)':h='min({max_height},ih)':force_original_aspect_ratio=decrease"
        );
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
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
            .arg(&render_input_path)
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
        if qicut_media_file_signature(&source_path)? != source_signature {
            return Err(QiCutRenderError::Media(
                "source media changed during preview generation; retry the request".to_owned(),
            ));
        }
        let size_bytes = output_temp.as_file().metadata()?.len();
        if size_bytes > QICUT_THUMBNAIL_MAX_BYTES {
            return Err(QiCutRenderError::ThumbnailTooLarge);
        }
        qicut_verify_png_signature(output_temp.as_file_mut())?;
        output_temp.as_file_mut().seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::with_capacity(size_bytes as usize);
        output_temp.as_file_mut().read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Decode a short, bounded mono WAV sample from an unregistered local audio file.
    /// This read-only preview is intended for the QiCut media browser and MCP clients.
    pub async fn render_local_media_audio_preview(
        &self,
        source_path: impl AsRef<Path>,
        start_us: u64,
        duration_us: u64,
    ) -> Result<Vec<u8>, QiCutRenderError> {
        let _permit = QICUT_MEDIA_ANALYSIS_SEMAPHORE
            .get_or_init(|| Semaphore::new(QICUT_MEDIA_ANALYSIS_ACTIVE_LIMIT))
            .acquire()
            .await
            .map_err(|_| QiCutRenderError::ThumbnailServiceUnavailable)?;
        if duration_us == 0 || duration_us > QICUT_LOCAL_AUDIO_PREVIEW_MAX_DURATION_US {
            return Err(QiCutRenderError::Media(
                "local audio preview duration must be from 1 through 30 seconds".to_owned(),
            ));
        }

        let source_path = source_path.as_ref();
        let source_label = source_path.to_string_lossy();
        if !source_path.is_absolute()
            || source_label.starts_with("\\\\")
            || source_label.starts_with("//")
        {
            return Err(QiCutRenderError::Media(
                "local previews require an absolute, non-network file path".to_owned(),
            ));
        }
        let source_metadata = fs::symlink_metadata(source_path)?;
        if source_metadata.file_type().is_symlink() || !source_metadata.is_file() {
            return Err(QiCutRenderError::Media(
                "local preview source must be a regular file, not a symlink".to_owned(),
            ));
        }
        let source_path = fs::canonicalize(source_path)?;
        let source_signature = qicut_media_file_signature(&source_path)?;
        let media_info = self
            .media_probe
            .probe_file(&source_path)
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        if media_info.audio_streams.is_empty() {
            return Err(QiCutRenderError::Media(
                "local audio preview source has no audio stream".to_owned(),
            ));
        }
        if media_info
            .duration_us
            .is_some_and(|media_duration_us| start_us >= media_duration_us)
        {
            return Err(QiCutRenderError::Media(
                "local audio preview start time is outside the source duration".to_owned(),
            ));
        }
        if qicut_media_file_signature(&source_path)? != source_signature {
            return Err(QiCutRenderError::Media(
                "source media changed during preview inspection; retry the request".to_owned(),
            ));
        }

        let mut output_temp = Builder::new()
            .prefix("QiCut-Audio-Preview-")
            .suffix(".wav")
            .tempfile()?;
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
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
                "-ss",
            ])
            .arg(qicut_seconds(start_us))
            .arg("-i")
            .arg(&source_path)
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-t"])
            .arg(qicut_seconds(duration_us))
            .args([
                "-map_metadata",
                "-1",
                "-ac",
                "1",
                "-ar",
                "16000",
                "-c:a",
                "pcm_s16le",
                "-f",
                "wav",
            ])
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
        if qicut_media_file_signature(&source_path)? != source_signature {
            return Err(QiCutRenderError::Media(
                "source media changed during preview generation; retry the request".to_owned(),
            ));
        }
        let size_bytes = output_temp.as_file().metadata()?.len();
        let max_bytes = duration_us
            .saturating_mul(QICUT_LOCAL_AUDIO_PREVIEW_BYTES_PER_SECOND)
            .div_ceil(1_000_000)
            .saturating_add(QICUT_LOCAL_AUDIO_PREVIEW_HEADER_ALLOWANCE_BYTES);
        if size_bytes < 44 || size_bytes > max_bytes {
            return Err(QiCutRenderError::Media(
                "local audio preview has an invalid or oversized WAV payload".to_owned(),
            ));
        }
        output_temp.as_file_mut().seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::with_capacity(size_bytes as usize);
        output_temp.as_file_mut().read_to_end(&mut bytes)?;
        if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
            return Err(QiCutRenderError::Media(
                "local audio preview did not produce a valid WAV payload".to_owned(),
            ));
        }
        Ok(bytes)
    }

    /// Analyze an unregistered local audio/video file into bounded peak and RMS windows.
    /// The caller must resolve the source through QiCut's media index before calling this method.
    pub async fn analyze_local_media_waveform(
        &self,
        source_path: impl AsRef<Path>,
        start_us: u64,
        end_us: u64,
        bins_per_second: u32,
    ) -> Result<QiCutLocalWaveformResult, QiCutRenderError> {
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

        let source_path = source_path.as_ref();
        let source_label = source_path.to_string_lossy();
        if !source_path.is_absolute()
            || source_label.starts_with("\\\\")
            || source_label.starts_with("//")
        {
            return Err(QiCutRenderError::Media(
                "local previews require an absolute, non-network file path".to_owned(),
            ));
        }
        let source_metadata = fs::symlink_metadata(source_path)?;
        if source_metadata.file_type().is_symlink() || !source_metadata.is_file() {
            return Err(QiCutRenderError::Media(
                "local preview source must be a regular file, not a symlink".to_owned(),
            ));
        }
        let source_path = fs::canonicalize(source_path)?;
        let source_signature = qicut_media_file_signature(&source_path)?;
        let media_info = self
            .media_probe
            .probe_file(&source_path)
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        if media_info.audio_streams.is_empty() {
            return Err(QiCutRenderError::WaveformAudioStreamMissing(
                "indexed local media".to_owned(),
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
        let expected_pcm_bytes =
            (u128::from(duration_us) * u128::from(sample_rate_hz) * 2).div_ceil(1_000_000);
        if expected_pcm_bytes > QICUT_WAVEFORM_MAX_PCM_BYTES as u128 {
            return Err(QiCutRenderError::WaveformTooLarge);
        }
        if qicut_media_file_signature(&source_path)? != source_signature {
            return Err(QiCutRenderError::Media(
                "source media changed during waveform inspection; retry the request".to_owned(),
            ));
        }

        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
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
        if qicut_media_file_signature(&source_path)? != source_signature {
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
        Ok(QiCutLocalWaveformResult {
            start_us,
            end_us,
            bins_per_second,
            sample_rate_hz,
            points,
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
            source_relative_path: qicut_media_cache_identity_path(asset),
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
                    source_relative_path: qicut_media_cache_identity_path(asset),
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
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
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
            source_relative_path: qicut_media_cache_identity_path(asset),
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
        self.render_frame_with_scale(
            store,
            project,
            sequence_id,
            time_us,
            output_relative_path,
            overwrite,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    /// Render a preview at an explicit output scale while retaining project coordinates.
    pub async fn render_frame_with_scale(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        time_us: u64,
        output_relative_path: &str,
        overwrite: bool,
        scale: Option<f64>,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        let plan = self
            .qicut_build_plan_with_cutout_mode(
                store,
                project,
                sequence_id,
                QiCutRenderOptions {
                    scale,
                    ..QiCutRenderOptions::default()
                },
                true,
                QiCutVideoCutoutPlanMode::FramePreview(time_us),
            )
            .await?;
        let session = QiCutRenderSession {
            project: project.clone(),
            plan,
        };
        self.render_session_frame(store, &session, time_us, output_relative_path, overwrite)
            .await
    }

    /// Render one isolated visual shot with its transforms, shared/local grades, effects, and
    /// clip-local animation applied. The bounded PNG is returned to the desktop for its
    /// revision-scoped in-memory shot-strip cache.
    pub async fn render_color_shot_thumbnail_png(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        request: QiCutColorShotThumbnailRequest<'_>,
    ) -> Result<Vec<u8>, QiCutRenderError> {
        let QiCutColorShotThumbnailRequest {
            sequence_id,
            track_id,
            clip_id,
            max_width,
            max_height,
        } = request;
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
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .filter(|track| matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
            .ok_or_else(|| QiCutRenderError::Media("color-shot track is unavailable".to_owned()))?;
        let clip = track
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .ok_or_else(|| QiCutRenderError::Media("color-shot clip is unavailable".to_owned()))?;
        let duration_us = clip
            .timeline_duration_us()
            .filter(|duration| *duration > 0)
            .ok_or_else(|| QiCutRenderError::Media("color-shot duration is invalid".to_owned()))?;
        let isolated_project =
            qicut_isolate_visual_clip_project(project, sequence_id, track_id, clip_id).ok_or_else(
                || QiCutRenderError::Media("color-shot clip could not be isolated".to_owned()),
            )?;
        let requested_scale = (f64::from(max_width) / f64::from(sequence.width))
            .min(f64::from(max_height) / f64::from(sequence.height))
            .min(1.0);
        let time_us = (duration_us / 2).min(duration_us.saturating_sub(1));
        let mut plan = self
            .qicut_build_plan_with_cutout_mode(
                store,
                &isolated_project,
                sequence_id,
                QiCutRenderOptions {
                    scale: Some(requested_scale.max(0.1)),
                    include_audio: Some(false),
                    ..QiCutRenderOptions::default()
                },
                false,
                QiCutVideoCutoutPlanMode::FramePreview(time_us),
            )
            .await?;
        let output_width = qicut_even_render_dimension(sequence.width, requested_scale);
        let output_height = qicut_even_render_dimension(sequence.height, requested_scale);
        if output_width < plan.output_width || output_height < plan.output_height {
            let graph_tail = "[qicut_video_scaled]null[vout];";
            if !plan.video_filter_graph.ends_with(graph_tail) {
                return Err(QiCutRenderError::Media(
                    "the color-shot render graph has an unexpected output shape".to_owned(),
                ));
            }
            let replacement = format!(
                "[qicut_video_scaled]scale={output_width}:{output_height}:flags=lanczos,format=rgba,setsar=1[vout];"
            );
            plan.video_filter_graph = plan.video_filter_graph.replace(graph_tail, &replacement);
            plan.filter_graph = plan.filter_graph.replace(graph_tail, &replacement);
            plan.output_width = output_width;
            plan.output_height = output_height;
        }
        let output_temp = Builder::new()
            .prefix("QiCut-ColorShot-")
            .suffix(".png")
            .tempfile()?;
        let output_path = output_temp.into_temp_path();
        fs::remove_file(&output_path)?;
        let output_path_buf = output_path.to_path_buf();
        self.qicut_run(&plan, &output_path_buf, false, Some(time_us), None)
            .await?;
        let bytes = tokio::fs::read(&output_path_buf).await?;
        if bytes.len() as u64 > QICUT_THUMBNAIL_MAX_BYTES {
            return Err(QiCutRenderError::ThumbnailTooLarge);
        }
        if bytes.len() < 8 || bytes[..8] != [137, 80, 78, 71, 13, 10, 26, 10] {
            return Err(QiCutRenderError::Media(
                "color-shot renderer returned invalid PNG data".to_owned(),
            ));
        }
        Ok(bytes)
    }

    /// Render one full-quality frame with explicit graph options, such as a transparent canvas.
    /// Unlike the interactive preview path, this builds the plan without proxy media.
    pub async fn render_transparent_frame(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        time_us: u64,
        output_relative_path: &str,
        overwrite: bool,
    ) -> Result<QiCutRenderResult, QiCutRenderError> {
        let plan = self
            .qicut_build_plan_with_cutout_mode(
                store,
                project,
                sequence_id,
                QiCutRenderOptions {
                    alpha: true,
                    ..QiCutRenderOptions::default()
                },
                false,
                QiCutVideoCutoutPlanMode::FramePreview(time_us),
            )
            .await?;
        let session = QiCutRenderSession {
            project: project.clone(),
            plan,
        };
        self.render_session_frame(store, &session, time_us, output_relative_path, overwrite)
            .await
    }

    /// Analyze one graded sequence frame using the same render plan used by preview and export.
    /// The analysis is read-only and bounds the decoded frame to at most 2048 pixels per edge.
    pub async fn analyze_color_scopes(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        time_us: u64,
        max_edge: Option<u32>,
    ) -> Result<QiCutColorScopesResult, QiCutRenderError> {
        let (image, requested_max_edge) = self
            .qicut_render_color_scope_frame(store, project, sequence_id, time_us, max_edge)
            .await?;
        let width = image.width();
        let height = image.height();
        let scopes = qicut_analyze_color_scopes(image.as_raw(), width, height)
            .map_err(QiCutRenderError::ColorScopeAnalysis)?;
        Ok(QiCutColorScopesResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: sequence_id.to_owned(),
            clip_id: None,
            time_us,
            width,
            height,
            requested_max_edge,
            scopes,
        })
    }

    async fn qicut_render_color_scope_frame(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        time_us: u64,
        max_edge: Option<u32>,
    ) -> Result<(image::RgbaImage, u32), QiCutRenderError> {
        let _permit = QICUT_MEDIA_ANALYSIS_SEMAPHORE
            .get_or_init(|| Semaphore::new(QICUT_MEDIA_ANALYSIS_ACTIVE_LIMIT))
            .acquire()
            .await
            .map_err(|_| QiCutRenderError::ColorScopeServiceUnavailable)?;
        let requested_max_edge = max_edge.unwrap_or(QICUT_COLOR_SCOPE_DEFAULT_MAX_EDGE);
        if !(QICUT_COLOR_SCOPE_MIN_MAX_EDGE..=QICUT_COLOR_SCOPE_MAX_MAX_EDGE)
            .contains(&requested_max_edge)
        {
            return Err(QiCutRenderError::InvalidColorScopeResolution);
        }
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        let longest_dimension = sequence.width.max(sequence.height);
        let requested_scale =
            (f64::from(requested_max_edge) / f64::from(longest_dimension)).min(1.0);
        let render_scale = requested_scale.max(0.1);
        let mut plan = self
            .qicut_build_plan_with_cutout_mode(
                store,
                project,
                sequence_id,
                QiCutRenderOptions {
                    scale: Some(render_scale),
                    ..QiCutRenderOptions::default()
                },
                false,
                QiCutVideoCutoutPlanMode::FramePreview(time_us),
            )
            .await?;
        let output_width = qicut_even_render_dimension(sequence.width, requested_scale);
        let output_height = qicut_even_render_dimension(sequence.height, requested_scale);
        if output_width < plan.output_width || output_height < plan.output_height {
            let graph_tail = "[qicut_video_scaled]null[vout];";
            if !plan.video_filter_graph.ends_with(graph_tail) {
                return Err(QiCutRenderError::Media(
                    "the color-scope render graph has an unexpected output shape".to_owned(),
                ));
            }
            let replacement = format!(
                "[qicut_video_scaled]scale={output_width}:{output_height}:flags=lanczos,format=rgba,setsar=1[vout];"
            );
            plan.video_filter_graph = plan.video_filter_graph.replace(graph_tail, &replacement);
            plan.filter_graph = plan.filter_graph.replace(graph_tail, &replacement);
            plan.output_width = output_width;
            plan.output_height = output_height;
        }
        if time_us >= plan.duration_us {
            return Err(QiCutRenderError::PreviewOutOfRange {
                requested_us: time_us,
                duration_us: plan.duration_us,
            });
        }
        let temporary_directory = Builder::new().prefix("QiCut-color-scopes-").tempdir()?;
        let frame_path = temporary_directory.path().join("QiCut-scopes.png");
        let mut scope_engine = self.clone();
        scope_engine.timeout = QICUT_COLOR_SCOPE_TIMEOUT;
        scope_engine
            .qicut_run(&plan, &frame_path, false, Some(time_us), None)
            .await?;
        let frame_bytes = fs::metadata(&frame_path)?.len();
        if frame_bytes > QICUT_COLOR_SCOPE_MAX_PNG_BYTES {
            return Err(QiCutRenderError::ColorScopeFrameTooLarge {
                size_bytes: frame_bytes,
                max_bytes: QICUT_COLOR_SCOPE_MAX_PNG_BYTES,
            });
        }
        let frame_bytes = fs::read(&frame_path)?;
        let image = image::load_from_memory_with_format(&frame_bytes, image::ImageFormat::Png)
            .map_err(|error| QiCutRenderError::ColorScopeDecode(error.to_string()))?
            .into_rgba8();
        Ok((image, requested_max_edge))
    }

    /// Analyze a single visual clip without changing the project snapshot.
    /// The clip is rendered on its original timeline interval with its own visual state and
    /// animation, while all other tracks and caption overlays are removed from a private clone.
    pub async fn analyze_clip_color_scopes(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        clip_id: &str,
        time_us: u64,
        max_edge: Option<u32>,
    ) -> Result<QiCutColorScopesResult, QiCutRenderError> {
        let sequence_index = project
            .sequences
            .iter()
            .position(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        let sequence = &project.sequences[sequence_index];
        let (track_id, track_kind, clip) = sequence
            .tracks
            .iter()
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| (track.id.clone(), track.kind, clip))
            })
            .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
        if !matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            return Err(QiCutRenderError::ColorScopeClipNotVisual(
                clip_id.to_owned(),
            ));
        }
        let start_us = clip.start_us;
        let duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| QiCutRenderError::ColorScopeClipTimingInvalid(clip_id.to_owned()))?;
        if duration_us == 0 {
            return Err(QiCutRenderError::ColorScopeClipTimingInvalid(
                clip_id.to_owned(),
            ));
        }
        let end_us = start_us
            .checked_add(duration_us)
            .ok_or_else(|| QiCutRenderError::ColorScopeClipTimingInvalid(clip_id.to_owned()))?;
        if !(start_us..end_us).contains(&time_us) {
            return Err(QiCutRenderError::ColorScopeClipOutOfRange {
                clip_id: clip_id.to_owned(),
                requested_us: time_us,
                start_us,
                end_us,
            });
        }

        let mut isolated_project = project.clone();
        let isolated_sequence = &mut isolated_project.sequences[sequence_index];
        for track in &mut isolated_sequence.tracks {
            track.captions.clear();
            if track.id == track_id {
                track.enabled = true;
                track.clips.retain(|clip| clip.id == clip_id);
                if let Some(clip) = track.clips.first_mut() {
                    clip.enabled = true;
                }
            } else {
                track.enabled = false;
                track.clips.clear();
            }
        }

        let mut result = self
            .analyze_color_scopes(store, &isolated_project, sequence_id, time_us, max_edge)
            .await?;
        result.clip_id = Some(clip_id.to_owned());
        Ok(result)
    }

    /// Pick a neutral point from one isolated clip frame and solve a bounded local white-balance
    /// correction by re-rendering through the shared graph after each temperature/tint update.
    pub async fn pick_clip_white_balance(
        &self,
        request: QiCutWhiteBalancePointRequest<'_>,
    ) -> Result<QiCutPointWhiteBalanceAnalysis, QiCutRenderError> {
        let QiCutWhiteBalancePointRequest {
            store,
            project,
            sequence_id,
            clip_id,
            time_us,
            x_percent,
            y_percent,
            max_edge,
        } = request;
        if !x_percent.is_finite()
            || !y_percent.is_finite()
            || !(0.0..=100.0).contains(&x_percent)
            || !(0.0..=100.0).contains(&y_percent)
        {
            return Err(QiCutRenderError::ColorBalanceInput(
                "white-balance point coordinates must be finite percentages in 0..=100".to_owned(),
            ));
        }
        let sequence_index = project
            .sequences
            .iter()
            .position(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        let sequence = &project.sequences[sequence_index];
        let (track_id, track_kind, clip) = sequence
            .tracks
            .iter()
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| (track.id.clone(), track.kind, clip))
            })
            .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
        if !matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            return Err(QiCutRenderError::ColorScopeClipNotVisual(
                clip_id.to_owned(),
            ));
        }
        let start_us = clip.start_us;
        let duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| QiCutRenderError::ColorScopeClipTimingInvalid(clip_id.to_owned()))?;
        if duration_us == 0 {
            return Err(QiCutRenderError::ColorScopeClipTimingInvalid(
                clip_id.to_owned(),
            ));
        }
        let end_us = start_us
            .checked_add(duration_us)
            .ok_or_else(|| QiCutRenderError::ColorScopeClipTimingInvalid(clip_id.to_owned()))?;
        let time_us = time_us.unwrap_or(start_us + (duration_us - 1) / 2);
        if !(start_us..end_us).contains(&time_us) {
            return Err(QiCutRenderError::ColorScopeClipOutOfRange {
                clip_id: clip_id.to_owned(),
                requested_us: time_us,
                start_us,
                end_us,
            });
        }
        let original_adjust = clip.visual.color_adjust.clone();
        let mut color_adjust = original_adjust.clone();
        let mut isolated_project = project.clone();
        for track in &mut isolated_project.sequences[sequence_index].tracks {
            track.captions.clear();
            if track.id == track_id {
                track.enabled = true;
                track.clips.retain(|clip| clip.id == clip_id);
                if let Some(clip) = track.clips.first_mut() {
                    clip.enabled = true;
                }
            } else {
                track.enabled = false;
                track.clips.clear();
            }
        }

        let mut sample_rgb_before = None;
        let mut sample_rgb_after = [0.0; 3];
        let mut sample_pixels = 0;
        let mut iterations = 0_u8;
        let mut last_rendered_adjust = None;
        for _ in 0..QICUT_WHITE_BALANCE_POINT_MAX_ITERATIONS {
            let clip = isolated_project.sequences[sequence_index]
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .and_then(|track| track.clips.iter_mut().find(|clip| clip.id == clip_id))
                .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
            clip.visual.color_adjust = color_adjust.clone();
            let (image, _) = self
                .qicut_render_color_scope_frame(
                    store,
                    &isolated_project,
                    sequence_id,
                    time_us,
                    max_edge,
                )
                .await?;
            let (sample_rgb, pixels) = qicut_sample_color_point(&image, x_percent, y_percent)
                .map_err(QiCutRenderError::ColorBalanceInput)?;
            sample_rgb_before.get_or_insert(sample_rgb);
            sample_rgb_after = sample_rgb;
            sample_pixels = pixels;
            last_rendered_adjust = Some(color_adjust.clone());

            let (temperature_delta, tint_delta) = qicut_white_balance_point_step(sample_rgb)
                .map_err(QiCutRenderError::ColorBalanceInput)?;
            if temperature_delta.abs() < 0.01 && tint_delta.abs() < 0.01 {
                break;
            }
            let next_temperature =
                (color_adjust.temperature + temperature_delta).clamp(-100.0, 100.0);
            let next_tint = (color_adjust.tint + tint_delta).clamp(-100.0, 100.0);
            if next_temperature == color_adjust.temperature && next_tint == color_adjust.tint {
                break;
            }
            color_adjust.temperature = next_temperature;
            color_adjust.tint = next_tint;
            iterations = iterations.saturating_add(1);
        }

        if last_rendered_adjust.as_ref() != Some(&color_adjust) {
            let clip = isolated_project.sequences[sequence_index]
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .and_then(|track| track.clips.iter_mut().find(|clip| clip.id == clip_id))
                .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
            clip.visual.color_adjust = color_adjust.clone();
            let (image, _) = self
                .qicut_render_color_scope_frame(
                    store,
                    &isolated_project,
                    sequence_id,
                    time_us,
                    max_edge,
                )
                .await?;
            (sample_rgb_after, sample_pixels) =
                qicut_sample_color_point(&image, x_percent, y_percent)
                    .map_err(QiCutRenderError::ColorBalanceInput)?;
        }

        let sample_rgb_before = sample_rgb_before.ok_or_else(|| {
            QiCutRenderError::ColorBalanceInput(
                "white-balance point did not produce a sample".to_owned(),
            )
        })?;
        Ok(QiCutPointWhiteBalanceAnalysis {
            time_us,
            x_percent,
            y_percent,
            sample_pixels,
            sample_rgb_before,
            sample_rgb_after,
            iterations,
            temperature_delta: color_adjust.temperature - original_adjust.temperature,
            tint_delta: color_adjust.tint - original_adjust.tint,
            color_adjust,
        })
    }

    /// Analyze three temporal samples and recommend a bounded SDR white-balance/exposure grade.
    pub async fn balance_clip_color(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        clip_id: &str,
        max_edge: Option<u32>,
    ) -> Result<QiCutColorBalanceAnalysis, QiCutRenderError> {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        let (track_kind, clip) = sequence
            .tracks
            .iter()
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| (track.kind, clip))
            })
            .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
        if !matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            return Err(QiCutRenderError::ColorScopeClipNotVisual(
                clip_id.to_owned(),
            ));
        }
        let duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| QiCutRenderError::ColorScopeClipTimingInvalid(clip_id.to_owned()))?;
        let sample_times_us = qicut_color_match_sample_times(clip.start_us, duration_us)
            .map_err(QiCutRenderError::ColorBalanceInput)?;
        let mut samples = Vec::with_capacity(sample_times_us.len());
        for time_us in sample_times_us {
            samples.push(
                self.analyze_clip_color_scopes(
                    store,
                    project,
                    sequence_id,
                    clip_id,
                    time_us,
                    max_edge,
                )
                .await?,
            );
        }
        qicut_recommend_color_balance(&samples, sample_times_us, &clip.visual.color_adjust)
            .map_err(QiCutRenderError::ColorBalanceInput)
    }

    /// Analyze a source clip against either another timeline clip or a still image and calculate
    /// a display-referred RGB affine grade. The source's previous match is omitted while sampling.
    pub async fn match_clip_color(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        clip_id: &str,
        reference: QiCutColorMatchReference<'_>,
        max_edge: Option<u32>,
    ) -> Result<QiCutColorMatchAnalysis, QiCutRenderError> {
        let (reference_clip_id, reference_asset_id) = match reference {
            QiCutColorMatchReference::Clip(id) => (Some(id), None),
            QiCutColorMatchReference::ImageAsset(id) => (None, Some(id)),
        };
        if reference_clip_id.is_some() == reference_asset_id.is_some() {
            return Err(QiCutRenderError::ColorMatchInput(
                "choose exactly one reference clip or image asset".to_owned(),
            ));
        }
        if reference_clip_id == Some(clip_id) {
            return Err(QiCutRenderError::ColorMatchInput(
                "source and reference clips must be different".to_owned(),
            ));
        }
        let sequence_index = project
            .sequences
            .iter()
            .position(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        let sequence = &project.sequences[sequence_index];
        let find_clip = |target_id: &str| {
            sequence.tracks.iter().find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == target_id)
                    .map(|clip| (track.kind, clip))
            })
        };
        let (source_track_kind, source_clip) = find_clip(clip_id)
            .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
        let reference_clip = if let Some(reference_clip_id) = reference_clip_id {
            Some(find_clip(reference_clip_id).ok_or_else(|| {
                QiCutRenderError::ColorScopeClipNotFound(reference_clip_id.to_owned())
            })?)
        } else {
            None
        };
        let reference_asset = if let Some(reference_asset_id) = reference_asset_id {
            Some(
                project
                    .assets
                    .iter()
                    .find(|asset| asset.id == reference_asset_id)
                    .ok_or_else(|| {
                        QiCutRenderError::AssetNotFound(reference_asset_id.to_owned())
                    })?,
            )
        } else {
            None
        };
        if !matches!(
            source_track_kind,
            QiCutTrackKind::Video | QiCutTrackKind::Overlay
        ) {
            return Err(QiCutRenderError::ColorMatchInput(
                "the source clip must be on a video or overlay track".to_owned(),
            ));
        }
        if let Some((reference_track_kind, _)) = reference_clip
            && !matches!(
                reference_track_kind,
                QiCutTrackKind::Video | QiCutTrackKind::Overlay
            )
        {
            return Err(QiCutRenderError::ColorMatchInput(
                "the reference clip must be on a video or overlay track".to_owned(),
            ));
        }
        if let Some(reference_asset) = reference_asset {
            if reference_asset.kind != QiCutAssetKind::Image {
                return Err(QiCutRenderError::ColorMatchInput(
                    "a standalone color-match reference must be a still image asset".to_owned(),
                ));
            }
            if matches!(
                &source_clip.source,
                QiCutClipSource::Asset { asset_id } if asset_id == &reference_asset.id
            ) {
                return Err(QiCutRenderError::ColorMatchInput(
                    "the source clip cannot use the same image as its reference".to_owned(),
                ));
            }
        }
        let source_sample_times_us = qicut_color_match_sample_times(
            source_clip.start_us,
            source_clip
                .timeline_duration_us()
                .ok_or_else(|| QiCutRenderError::ColorScopeClipTimingInvalid(clip_id.to_owned()))?,
        )
        .map_err(QiCutRenderError::ColorMatchInput)?;
        let reference_sample_times_us = if let Some((_, reference_clip)) = reference_clip {
            qicut_color_match_sample_times(
                reference_clip.start_us,
                reference_clip.timeline_duration_us().ok_or_else(|| {
                    QiCutRenderError::ColorScopeClipTimingInvalid(reference_clip.id.clone())
                })?,
            )
            .map_err(QiCutRenderError::ColorMatchInput)?
            .to_vec()
        } else {
            vec![0]
        };

        let mut source_project = project.clone();
        let source_clip_without_previous_match = source_project.sequences[sequence_index]
            .tracks
            .iter_mut()
            .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            .and_then(|track| track.clips.iter_mut().find(|clip| clip.id == clip_id))
            .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
        source_clip_without_previous_match
            .visual
            .effects
            .retain(|effect| !matches!(effect, QiCutEffect::ColorMatch { .. }));

        let mut source_frames = Vec::with_capacity(source_sample_times_us.len());
        for time_us in source_sample_times_us {
            source_frames.push(
                self.analyze_clip_color_scopes(
                    store,
                    &source_project,
                    sequence_id,
                    clip_id,
                    time_us,
                    max_edge,
                )
                .await?,
            );
        }
        let reference_frames = if let Some((_, reference_clip)) = reference_clip {
            let mut frames = Vec::with_capacity(reference_sample_times_us.len());
            for time_us in reference_sample_times_us.iter().copied() {
                frames.push(
                    self.analyze_clip_color_scopes(
                        store,
                        project,
                        sequence_id,
                        &reference_clip.id,
                        time_us,
                        max_edge,
                    )
                    .await?,
                );
            }
            frames
        } else {
            let reference_asset = reference_asset.ok_or_else(|| {
                QiCutRenderError::ColorMatchInput("reference image was not selected".to_owned())
            })?;
            let requested_max_edge = max_edge.unwrap_or(QICUT_COLOR_SCOPE_DEFAULT_MAX_EDGE);
            if !(QICUT_COLOR_SCOPE_MIN_MAX_EDGE..=QICUT_COLOR_SCOPE_MAX_MAX_EDGE)
                .contains(&requested_max_edge)
            {
                return Err(QiCutRenderError::InvalidColorScopeResolution);
            }
            let thumbnail = self
                .render_asset_thumbnail(
                    store,
                    project,
                    &reference_asset.id,
                    0,
                    requested_max_edge,
                    requested_max_edge,
                )
                .await?;
            let thumbnail_name = thumbnail
                .cache_relative_path
                .rsplit('/')
                .next()
                .filter(|name| !name.is_empty())
                .ok_or_else(|| {
                    QiCutRenderError::ColorMatchInput(
                        "reference thumbnail cache path is invalid".to_owned(),
                    )
                })?;
            let thumbnail_path = store.resolve_thumbnail_cache_path(thumbnail_name)?;
            let thumbnail_size = fs::metadata(&thumbnail_path)?.len();
            if thumbnail_size > QICUT_COLOR_SCOPE_MAX_PNG_BYTES {
                return Err(QiCutRenderError::ColorScopeFrameTooLarge {
                    size_bytes: thumbnail_size,
                    max_bytes: QICUT_COLOR_SCOPE_MAX_PNG_BYTES,
                });
            }
            let thumbnail_bytes = fs::read(&thumbnail_path)?;
            let image =
                image::load_from_memory_with_format(&thumbnail_bytes, image::ImageFormat::Png)
                    .map_err(|error| QiCutRenderError::ColorScopeDecode(error.to_string()))?
                    .into_rgba8();
            let width = image.width();
            let height = image.height();
            let scopes = qicut_analyze_color_scopes(image.as_raw(), width, height)
                .map_err(QiCutRenderError::ColorScopeAnalysis)?;
            let sample = QiCutColorScopesResult {
                project_id: project.project_id.clone(),
                project_revision: project.revision,
                sequence_id: sequence_id.to_owned(),
                clip_id: None,
                time_us: 0,
                width,
                height,
                requested_max_edge,
                scopes,
            };
            vec![sample]
        };
        let source = qicut_aggregate_color_match_moments(&source_frames)
            .map_err(QiCutRenderError::ColorMatchInput)?;
        let reference = qicut_aggregate_color_match_moments(&reference_frames)
            .map_err(QiCutRenderError::ColorMatchInput)?;
        let grade = qicut_color_match_grade(source, reference)
            .map_err(QiCutRenderError::ColorMatchInput)?;
        Ok(QiCutColorMatchAnalysis {
            source_sample_times_us,
            reference_sample_times_us,
            source,
            reference,
            grade,
        })
    }

    pub async fn analyze_sequence_loudness(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        from_us: Option<u64>,
        to_us: Option<u64>,
    ) -> Result<QiCutSequenceLoudnessResult, QiCutRenderError> {
        if !qicut_render_range_input_is_valid(from_us, to_us) {
            return Err(QiCutRenderError::InvalidRenderRange);
        }
        let plan = self
            .qicut_build_plan(
                store,
                project,
                sequence_id,
                QiCutRenderOptions {
                    from_us,
                    to_us,
                    ..QiCutRenderOptions::default()
                },
                false,
            )
            .await?;
        let measurement = self.qicut_measure_audio_graph(&plan).await?;
        Ok(QiCutSequenceLoudnessResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: plan.sequence.id.clone(),
            start_us: plan.render_start_us,
            duration_us: plan.render_duration_us,
            measurement,
        })
    }

    /// Prepare validated media and composition inputs once for repeated timeline frame sampling.
    pub async fn prepare_render_session(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
    ) -> Result<QiCutRenderSession, QiCutRenderError> {
        self.prepare_render_session_with_options(
            store,
            project,
            sequence_id,
            QiCutRenderOptions::default(),
        )
        .await
    }

    pub async fn prepare_render_session_with_options(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        options: QiCutRenderOptions,
    ) -> Result<QiCutRenderSession, QiCutRenderError> {
        let plan = self
            .qicut_build_plan(store, project, sequence_id, options, true)
            .await?;
        Ok(QiCutRenderSession {
            project: project.clone(),
            plan,
        })
    }

    /// Stream sequence audio from a prepared session as stereo 48 kHz PCM for native playback.
    pub async fn render_session_audio_stream(
        &self,
        session: &QiCutRenderSession,
        start_us: u64,
        end_us: u64,
    ) -> Result<QiCutAudioPcmStream, QiCutRenderError> {
        self.render_session_audio_stream_at_rate(session, start_us, end_us, QiCutRational::ONE)
            .await
    }

    /// Stream sequence audio as pitch-preserving PCM at a positive timeline playback rate.
    pub async fn render_session_audio_stream_at_rate(
        &self,
        session: &QiCutRenderSession,
        start_us: u64,
        end_us: u64,
        playback_rate: QiCutRational,
    ) -> Result<QiCutAudioPcmStream, QiCutRenderError> {
        if start_us >= session.plan.duration_us || end_us > session.plan.duration_us {
            return Err(QiCutRenderError::PreviewOutOfRange {
                requested_us: end_us.max(start_us),
                duration_us: session.plan.duration_us,
            });
        }
        if !playback_rate.is_valid_playback_rate() {
            return Err(QiCutRenderError::Media(
                "QiCut audio playback rate must be between 0.1× and 100×".to_owned(),
            ));
        }
        if start_us >= end_us {
            return Err(QiCutRenderError::Media(
                "QiCut audio playback range must have start_us < end_us".to_owned(),
            ));
        }
        let remaining_us = end_us - start_us;
        let output_duration_us = (u128::from(remaining_us) * u128::from(playback_rate.denominator))
            .div_ceil(u128::from(playback_rate.numerator))
            .min(u128::from(u64::MAX)) as u64;
        let mut audio_graph = format!(
            "{};[aout]atrim=start={}:end={},asetpts=PTS-STARTPTS",
            session.plan.audio_filter_graph,
            qicut_seconds(start_us),
            qicut_seconds(end_us),
        );
        for factor in qicut_atempo_factors(playback_rate) {
            if (factor - 1.0).abs() > f64::EPSILON {
                audio_graph.push_str(&format!(",atempo={factor:.8}"));
            }
        }
        audio_graph.push_str("[qicut_audio_playback]");
        let mut filter_file = NamedTempFile::new()?;
        filter_file.write_all(audio_graph.as_bytes())?;
        filter_file.as_file().sync_all()?;

        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-nostats"])
            .args(&session.plan.input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .args(["-map", "[qicut_audio_playback]", "-t"])
            .arg(qicut_seconds(output_duration_us))
            .args(["-vn", "-ar"])
            .arg(QICUT_PLAYBACK_SAMPLE_RATE.to_string())
            .args(["-ac", "2", "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn()?;
        let stdout = child.stdout.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg audio pipe is unavailable".to_owned())
        })?;
        let mut stderr = child.stderr.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg error pipe is unavailable".to_owned())
        })?;
        let stderr_reader = tokio::spawn(async move {
            let mut output = Vec::new();
            stderr.read_to_end(&mut output).await.map(|_| output)
        });
        Ok(QiCutAudioPcmStream {
            child,
            stdout,
            stderr_reader: Some(stderr_reader),
            _filter_file: filter_file,
            timeout: self.timeout,
            bus: QiCutAudioPlaybackBus::new(),
            raw_buffer: vec![0; QICUT_PLAYBACK_RAW_BUFFER_BYTES],
            raw_pending: Vec::with_capacity(8),
            pcm_pending: VecDeque::with_capacity(QICUT_PLAYBACK_RAW_BUFFER_BYTES),
            input_eof: false,
            audio_finished: false,
            process_finished: false,
        })
    }

    /// Decode a prepared sequence to a bounded raw BGRA pipe using one FFmpeg process.
    ///
    /// The stream is frame-rate normalized to the sequence rate and keeps at most one
    /// decoded frame in memory at a time. Very large canvases are scaled to a 4096-pixel
    /// longest edge for responsive desktop preview; sequence exports retain full resolution.
    pub async fn render_session_video_stream(
        &self,
        session: &QiCutRenderSession,
    ) -> Result<QiCutVideoFrameStream, QiCutRenderError> {
        self.qicut_video_stream_at_size(session, None, 0).await
    }

    pub async fn render_session_video_stream_from(
        &self,
        session: &QiCutRenderSession,
        start_us: u64,
    ) -> Result<QiCutVideoFrameStream, QiCutRenderError> {
        self.qicut_video_stream_at_size(session, None, start_us)
            .await
    }

    /// Stream a small analysis raster through the same compositing graph as playback.
    pub async fn render_session_analysis_stream(
        &self,
        session: &QiCutRenderSession,
    ) -> Result<QiCutVideoFrameStream, QiCutRenderError> {
        self.qicut_video_stream_at_size(session, Some((96, 54)), 0)
            .await
    }

    async fn qicut_video_stream_at_size(
        &self,
        session: &QiCutRenderSession,
        analysis_size: Option<(u32, u32)>,
        start_us: u64,
    ) -> Result<QiCutVideoFrameStream, QiCutRenderError> {
        let plan = &session.plan;
        if !plan.sequence.frame_rate.is_valid() || plan.duration_us == 0 {
            return Err(QiCutRenderError::InvalidRenderRange);
        }

        let frame_rate = plan.sequence.frame_rate;
        let frame_denominator = 1_000_000_u128 * u128::from(frame_rate.denominator);
        let frame_count = (u128::from(plan.duration_us) * u128::from(frame_rate.numerator))
            .div_ceil(frame_denominator);
        let total_frames =
            u64::try_from(frame_count).map_err(|_| QiCutRenderError::InvalidRenderRange)?;
        let first_frame = ((u128::from(start_us) * u128::from(frame_rate.numerator))
            / frame_denominator)
            .min(u128::from(total_frames)) as u64;
        let frame_count = total_frames - first_frame;
        if frame_count == 0 {
            return Err(QiCutRenderError::InvalidRenderRange);
        }

        let longest_dimension = plan.output_width.max(plan.output_height);
        let (width, height) = if let Some((max_width, max_height)) = analysis_size {
            let scale = (f64::from(max_width) / f64::from(plan.output_width))
                .min(f64::from(max_height) / f64::from(plan.output_height));
            (
                (f64::from(plan.output_width) * scale).round().max(1.0) as u32,
                (f64::from(plan.output_height) * scale).round().max(1.0) as u32,
            )
        } else if longest_dimension > QICUT_PLAYBACK_MAX_FRAME_DIMENSION {
            let width = (u64::from(plan.output_width)
                * u64::from(QICUT_PLAYBACK_MAX_FRAME_DIMENSION)
                / u64::from(longest_dimension))
            .max(1) as u32;
            let height = (u64::from(plan.output_height)
                * u64::from(QICUT_PLAYBACK_MAX_FRAME_DIMENSION)
                / u64::from(longest_dimension))
            .max(1) as u32;
            (width, height)
        } else {
            (plan.output_width, plan.output_height)
        };
        let frame_bytes = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|pixels| pixels.checked_mul(4))
            .and_then(|bytes| usize::try_from(bytes).ok())
            .ok_or(QiCutRenderError::InvalidRenderRange)?;

        let caption_files = plan
            .caption_ass
            .iter()
            .map(|ass| {
                let mut file = Builder::new()
                    .prefix("QiCut-caption-")
                    .suffix(".ass")
                    .tempfile()?;
                file.write_all(ass.as_bytes())?;
                file.as_file().sync_all()?;
                Ok(file)
            })
            .collect::<Result<Vec<_>, QiCutRenderError>>()?;
        let mut filter_graph = plan.video_filter_graph.clone();
        for (caption_index, caption_file) in caption_files.iter().enumerate() {
            let filename = caption_file
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    QiCutRenderError::Media(
                        "temporary caption filename is not valid UTF-8".to_owned(),
                    )
                })?;
            filter_graph = filter_graph.replace(
                &format!("{QICUT_CAPTION_FILE_TOKEN_PREFIX}{caption_index}"),
                filename,
            );
        }
        let trimmed_length = filter_graph.trim_end_matches(';').len();
        filter_graph.truncate(trimmed_length);
        filter_graph.push_str(&format!(
            ";[vout]trim=start_frame={first_frame},setpts=PTS-STARTPTS,scale={width}:{height}:flags=bicubic[qicut_stream_out]"
        ));
        let mut filter_file = NamedTempFile::new()?;
        filter_file.write_all(filter_graph.as_bytes())?;
        filter_file.as_file().sync_all()?;

        let frame_count_text = frame_count.to_string();
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-nostats"])
            .args(&plan.input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .args(["-map", "[qicut_stream_out]"])
            .args(["-r"])
            .arg(qicut_rate(frame_rate))
            .args(["-frames:v"])
            .arg(frame_count_text)
            .args([
                "-an", "-c:v", "rawvideo", "-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if !caption_files.is_empty() {
            command.current_dir(std::env::temp_dir());
        }
        let mut child = command.spawn()?;
        let stdout = child.stdout.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg video pipe is unavailable".to_owned())
        })?;
        let mut stderr = child.stderr.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg error pipe is unavailable".to_owned())
        })?;
        let stderr_reader = tokio::spawn(async move {
            let mut output = Vec::new();
            stderr.read_to_end(&mut output).await.map(|_| output)
        });

        Ok(QiCutVideoFrameStream {
            child,
            stdout,
            stderr_reader: Some(stderr_reader),
            _filter_file: filter_file,
            _caption_files: caption_files,
            timeout: self.timeout,
            frame_count: total_frames,
            frames_read: first_frame,
            frame_bytes,
            pending_frame: vec![0; frame_bytes],
            pending_bytes: 0,
            width,
            height,
            frame_rate,
            process_finished: false,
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
        Ok(self.qicut_result(&session.project, &session.plan, output_relative_path, None))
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
        if !qicut_valid_video_output(output_relative_path, options.alpha, options.video_codec) {
            return Err(QiCutRenderError::InvalidVideoOutput);
        }
        let plan = self
            .qicut_build_plan(store, project, sequence_id, options, false)
            .await?;
        let output = store.resolve_export_path(output_relative_path)?;
        let loudness_measurements = if plan.render_options.video_codec == QiCutRenderVideoCodec::Png
        {
            self.qicut_export_png_sequence(&plan, &output, overwrite, None)
                .await?;
            None
        } else {
            self.qicut_export_with_audio_bus(QiCutRenderAudioBusExportContext {
                store,
                project,
                sequence_id,
                plan: &plan,
                output_path: &output,
                overwrite,
                progress: None,
                checkpoint_directory: None,
            })
            .await?
        };
        Ok(self.qicut_result(project, &plan, output_relative_path, loudness_measurements))
    }

    /// Render native compositions and their shared nested dependencies as atomic alpha MOVs.
    /// The outputs are project-local intermediates for interchange formats that cannot represent
    /// QiCut's native composition graph. Common dependencies are rendered once per batch.
    pub async fn render_composition_media_batch(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        composition_ids: &[String],
        frame_rate: QiCutRational,
        output_relative_paths: &[String],
    ) -> Result<Vec<PathBuf>, QiCutRenderError> {
        if composition_ids.len() != output_relative_paths.len()
            || output_relative_paths
                .iter()
                .any(|path| !path.to_ascii_lowercase().ends_with(".mov"))
        {
            return Err(QiCutRenderError::InvalidVideoOutput);
        }
        if composition_ids.is_empty() {
            return Ok(Vec::new());
        }
        if !frame_rate.is_valid() {
            return Err(QiCutRenderError::InvalidFrameRate);
        }
        let mut unique_compositions = HashSet::new();
        for composition_id in composition_ids {
            if !unique_compositions.insert(composition_id.as_str()) {
                return Err(QiCutRenderError::CompositionNotSupported(
                    composition_id.clone(),
                ));
            }
            if !project
                .compositions
                .iter()
                .any(|composition| composition.id == *composition_id)
            {
                return Err(QiCutRenderError::CompositionNotSupported(
                    composition_id.clone(),
                ));
            }
        }
        let project_diagnostics = project.diagnostics();
        if !project_diagnostics.is_empty() {
            return Err(QiCutRenderError::Media(format!(
                "project validation failed: {project_diagnostics:?}"
            )));
        }

        let mut output_paths = Vec::with_capacity(output_relative_paths.len());
        let mut unique_output_paths = HashSet::new();
        for output_relative_path in output_relative_paths {
            let output = store.resolve_export_path(output_relative_path)?;
            if output.exists() {
                return Err(QiCutRenderError::OutputExists(output.display().to_string()));
            }
            if !unique_output_paths.insert(output.clone()) {
                return Err(QiCutRenderError::InvalidVideoOutput);
            }
            output_paths.push(output);
        }
        let dependency_directory = Builder::new()
            .prefix("QiCut-composition-dependencies-")
            .tempdir()?;
        let composition_order = qicut_composition_order(project, composition_ids)?;
        let mut rendered_compositions = HashMap::new();
        let mut root_temp_paths = HashMap::new();
        let mut root_temporary_files = Vec::with_capacity(output_paths.len());
        for (composition_id, output) in composition_ids.iter().zip(&output_paths) {
            let parent = output
                .parent()
                .ok_or(QiCutRenderError::InvalidVideoOutput)?;
            let temporary = Builder::new()
                .prefix("QiCut-FCPXML-Composition-")
                .suffix(".mov")
                .tempfile_in(parent)?
                .into_temp_path();
            root_temp_paths.insert(composition_id.clone(), temporary.to_path_buf());
            root_temporary_files.push(temporary);
        }

        for (index, current_id) in composition_order.iter().enumerate() {
            let composition = project
                .compositions
                .iter()
                .find(|composition| composition.id == *current_id)
                .ok_or_else(|| QiCutRenderError::CompositionNotSupported(current_id.clone()))?;
            let composition_output = if let Some(path) = root_temp_paths.get(current_id) {
                path.clone()
            } else {
                dependency_directory
                    .path()
                    .join(format!("QiCut-composition-{index:04}.mov"))
            };
            self.qicut_render_composition(
                store,
                project,
                composition,
                frame_rate,
                &rendered_compositions,
                (&composition_output, None),
            )
            .await?;
            rendered_compositions.insert(current_id.clone(), composition_output);
        }

        for temporary in &root_temporary_files {
            fs::OpenOptions::new()
                .write(true)
                .open(temporary)?
                .sync_all()?;
        }
        let mut committed_paths = Vec::with_capacity(output_paths.len());
        for (temporary, output) in root_temporary_files.into_iter().zip(&output_paths) {
            if let Err(error) = temporary.persist_noclobber(output) {
                for committed_path in &committed_paths {
                    let _ = fs::remove_file(committed_path);
                }
                return Err(if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                    QiCutRenderError::OutputExists(output.display().to_string())
                } else {
                    QiCutRenderError::Io(error.error)
                });
            }
            committed_paths.push(output.clone());
        }
        Ok(output_paths)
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
                checkpoint_directory: None,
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
        if !qicut_valid_video_output(
            output_relative_path,
            job_options.render.alpha,
            job_options.render.video_codec,
        ) {
            return Err(QiCutRenderError::InvalidVideoOutput);
        }
        job_options.progress.store(0, Ordering::Release);
        let plan = self
            .qicut_build_plan(store, project, sequence_id, job_options.render, false)
            .await?;
        let output = store.resolve_export_path(output_relative_path)?;
        let loudness_measurements = if plan.render_options.video_codec == QiCutRenderVideoCodec::Png
        {
            self.qicut_export_png_sequence(
                &plan,
                &output,
                overwrite,
                Some(job_options.progress.clone()),
            )
            .await?;
            if let Some(checkpoint_directory) = job_options.checkpoint_directory.as_deref() {
                qicut_clear_render_checkpoint_files(checkpoint_directory);
            }
            None
        } else {
            self.qicut_export_with_audio_bus(QiCutRenderAudioBusExportContext {
                store,
                project,
                sequence_id,
                plan: &plan,
                output_path: &output,
                overwrite,
                progress: Some(job_options.progress),
                checkpoint_directory: job_options.checkpoint_directory.as_deref(),
            })
            .await?
        };
        Ok(self.qicut_result(project, &plan, output_relative_path, loudness_measurements))
    }

    async fn qicut_build_plan(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        options: QiCutRenderOptions,
        use_video_proxies: bool,
    ) -> Result<QiCutRenderPlan, QiCutRenderError> {
        self.qicut_build_plan_with_cutout_mode(
            store,
            project,
            sequence_id,
            options,
            use_video_proxies,
            QiCutVideoCutoutPlanMode::CachedSourceRange,
        )
        .await
    }

    async fn qicut_build_plan_with_cutout_mode(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        options: QiCutRenderOptions,
        use_video_proxies: bool,
        cutout_mode: QiCutVideoCutoutPlanMode,
    ) -> Result<QiCutRenderPlan, QiCutRenderError> {
        if options
            .loudness_lufs
            .is_some_and(|target| !target.is_finite() || !(-70.0..=-5.0).contains(&target))
        {
            return Err(QiCutRenderError::InvalidLoudnessTarget);
        }
        if options.quality.is_some() && options.bitrate.is_some() {
            return Err(QiCutRenderError::ConflictingVideoRateControl);
        }
        if options
            .bitrate
            .is_some_and(|bitrate| !(100_000..=200_000_000).contains(&bitrate))
        {
            return Err(QiCutRenderError::InvalidVideoBitrate);
        }
        if options.maxrate.is_some_and(|maxrate| {
            options
                .bitrate
                .is_none_or(|bitrate| maxrate < bitrate || maxrate > bitrate.saturating_mul(2))
        }) {
            return Err(QiCutRenderError::InvalidVideoMaxrate);
        }
        let fixed_profile = matches!(
            options.video_codec,
            QiCutRenderVideoCodec::Prores422Hq
                | QiCutRenderVideoCodec::Prores4444
                | QiCutRenderVideoCodec::Png
        );
        let qtrle_alpha = options.alpha && options.video_codec == QiCutRenderVideoCodec::H264;
        if (fixed_profile || qtrle_alpha)
            && (options.quality.is_some() || options.bitrate.is_some() || options.maxrate.is_some())
        {
            return Err(QiCutRenderError::UnsupportedVideoRateControl);
        }
        if options.alpha && !options.video_codec.supports_alpha() {
            return Err(QiCutRenderError::UnsupportedAlphaVideoCodec);
        }
        if options.include_audio == Some(false) && options.loudness_lufs.is_some() {
            return Err(QiCutRenderError::LoudnessWithoutAudio);
        }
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
        let project_font_directory = if let Some(font) = project.fonts.first() {
            let path = store
                .resolve_asset_path(&font.relative_path)
                .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
            Some(
                path.parent()
                    .ok_or_else(|| {
                        QiCutRenderError::Media("project font has no parent directory".to_owned())
                    })?
                    .to_path_buf(),
            )
        } else {
            None
        };
        for font in project.fonts.iter().skip(1) {
            store
                .resolve_asset_path(&font.relative_path)
                .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        }
        let caption_fontsdir = project_font_directory
            .as_deref()
            .map(|directory| {
                format!(
                    ":fontsdir='{}'",
                    qicut_escape_filter_option(&directory.to_string_lossy())
                )
            })
            .unwrap_or_default();

        let mut composition_roots = Vec::new();
        let mut preview_source_time = None;
        for track in &sequence.tracks {
            for clip in &track.clips {
                if !clip.enabled || !track.enabled {
                    continue;
                }
                if track.kind == QiCutTrackKind::Audio && track.muted {
                    continue;
                }
                let clip_end = clip
                    .start_us
                    .saturating_add(clip.timeline_duration_us().unwrap_or(0));
                if cutout_mode.qicut_needs_clip(clip.start_us, clip_end, &options)
                    && let QiCutClipSource::Composition { composition_id } = &clip.source
                {
                    composition_roots.push(composition_id.clone());
                    if let QiCutVideoCutoutPlanMode::FramePreview(time) = cutout_mode
                        && clip.playback_rate.numerator == clip.playback_rate.denominator
                        && clip.visual.effects.is_empty()
                        && motion_blur_samples == 1
                    {
                        preview_source_time =
                            Some(clip.source_in_us.saturating_add(time - clip.start_us));
                    }
                }
            }
        }
        let (composition_temp_dir, composition_paths) = if composition_roots.is_empty() {
            (None, HashMap::new())
        } else {
            let (directory, paths) = self
                .qicut_prepare_compositions(
                    store,
                    project,
                    &composition_roots,
                    sampling_frame_rate,
                    matches!(cutout_mode, QiCutVideoCutoutPlanMode::FramePreview(_)),
                    preview_source_time,
                )
                .await?;
            (Some(directory), paths)
        };

        let mut media_cache = HashMap::<PathBuf, QiCutMediaInfo>::new();
        let mut svg_render_paths = HashMap::<PathBuf, PathBuf>::new();
        let mut svg_render_bytes = 0_u64;
        let mut svg_temp_dir = None;
        let mut preview_proxy_cache = HashMap::<String, Option<(PathBuf, QiCutMediaInfo)>>::new();
        let mut cutout_preview_files = Vec::<NamedTempFile>::new();
        let mut schedule = Vec::new();
        let mut caption_ass = Vec::<String>::new();
        let mut duration_us = 0_u64;
        for (track_index, track) in sequence.tracks.iter().enumerate() {
            if track.kind == QiCutTrackKind::Captions && track.enabled && !track.muted {
                for cue in &track.captions {
                    duration_us = duration_us.max(cue.end_us);
                }
                if !track.captions.is_empty() {
                    let document = QiCutWebVttDocument {
                        header: track.caption_header.clone(),
                        notes: track.caption_notes.clone(),
                        regions: track.caption_regions.clone(),
                        styles: track.caption_styles.clone(),
                        cues: track.captions.clone(),
                    };
                    caption_ass.push(
                        qicut_webvtt_to_ass(
                            &document,
                            sequence.width,
                            sequence.height,
                            sequence.frame_rate,
                            track_index,
                        )
                        .map_err(QiCutRenderError::Media)?,
                    );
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
                    || !cutout_mode.qicut_needs_clip(clip.start_us, clip_end, &options)
                {
                    continue;
                }

                let (asset_kind, path, asset) = match &clip.source {
                    QiCutClipSource::Asset { asset_id } => {
                        let asset = project
                            .assets
                            .iter()
                            .find(|asset| asset.id == *asset_id)
                            .ok_or_else(|| QiCutRenderError::AssetNotFound(asset_id.clone()))?;
                        (
                            asset.kind,
                            store.resolve_asset_path(&asset.relative_path)?,
                            Some(asset),
                        )
                    }
                    QiCutClipSource::Composition { composition_id } => (
                        QiCutAssetKind::Video,
                        composition_paths
                            .get(composition_id)
                            .cloned()
                            .ok_or_else(|| {
                                QiCutRenderError::CompositionNotSupported(composition_id.clone())
                            })?,
                        None,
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
                let render_path =
                    if asset_kind == QiCutAssetKind::Image && qicut_render_path_is_svg(&path) {
                        if let Some(render_path) = svg_render_paths.get(&path) {
                            render_path.clone()
                        } else {
                            if svg_temp_dir.is_none() {
                                svg_temp_dir =
                                    Some(Builder::new().prefix("QiCut-svg-assets-").tempdir()?);
                            }
                            let directory = svg_temp_dir.as_ref().ok_or_else(|| {
                                QiCutRenderError::Media(
                                    "SVG render workspace is unavailable".to_owned(),
                                )
                            })?;
                            let output_path = directory
                                .path()
                                .join(format!("QiCut-svg-asset-{:04}.png", svg_render_paths.len()));
                            qicut_render_svg_asset_path(path.clone(), output_path.clone()).await?;
                            let size_bytes = tokio::fs::metadata(&output_path)
                                .await
                                .map_err(QiCutRenderError::Io)?
                                .len();
                            svg_render_bytes =
                                svg_render_bytes.checked_add(size_bytes).ok_or_else(|| {
                                    QiCutRenderError::Media(
                                        "SVG render proxy size overflowed".to_owned(),
                                    )
                                })?;
                            if svg_render_bytes > QICUT_RENDER_SVG_PROXY_BUDGET {
                                return Err(QiCutRenderError::Media(format!(
                                    "SVG render proxies exceed QiCut's {} MiB per-render budget",
                                    QICUT_RENDER_SVG_PROXY_BUDGET >> 20
                                )));
                            }
                            svg_render_paths.insert(path.clone(), output_path.clone());
                            output_path
                        }
                    } else {
                        path.clone()
                    };
                let is_visual_track =
                    matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay);
                let video_cutout_effect = clip
                    .visual
                    .effects
                    .iter()
                    .find(|effect| matches!(effect, QiCutEffect::VideoCutout { .. }));
                let face_retouch_effect = clip
                    .visual
                    .effects
                    .iter()
                    .find(|effect| matches!(effect, QiCutEffect::FaceRetouch { .. }));
                let video_cutout_frame_preview = if let (
                    Some(effect),
                    QiCutVideoCutoutPlanMode::FramePreview(time_us),
                ) = (video_cutout_effect, cutout_mode)
                {
                    if let Some(source_time_us) = qicut_clip_source_time_at_timeline(clip, time_us)
                    {
                        let _asset = asset.ok_or_else(|| QiCutRenderError::InvalidEffect {
                            clip_id: clip.id.clone(),
                            message: "AI VideoCutout requires a registered source video asset"
                                .to_owned(),
                        })?;
                        if !is_visual_track || asset_kind != QiCutAssetKind::Video {
                            return Err(QiCutRenderError::InvalidEffect {
                                clip_id: clip.id.clone(),
                                message: "AI VideoCutout only applies to video and overlay tracks"
                                    .to_owned(),
                            });
                        }
                        let QiCutEffect::VideoCutout {
                            model,
                            edge,
                            shrink,
                            temporal_stability,
                        } = effect
                        else {
                            unreachable!("the selected clip effect is a VideoCutout")
                        };
                        let source_video = media
                            .video_streams
                            .first()
                            .ok_or_else(|| QiCutRenderError::VideoStreamMissing(clip.id.clone()))?;
                        let max_edge = source_video
                            .width
                            .zip(source_video.height)
                            .map(|(width, height)| width.max(height).clamp(128, 1280))
                            .unwrap_or(1280);
                        let preview = qicut_vision::qicut_preview_video_cutout_frame(
                            &path,
                            source_time_us,
                            qicut_video_cutout_preview_model(*model),
                            qicut_vision::QiCutVisionMaskOptions {
                                edge: *edge as f32,
                                shrink: *shrink as f32,
                                temporal_stability: *temporal_stability as f32,
                                chroma_key: qicut_vision::QiCutVisionChromaKeySettings::default(),
                            },
                            max_edge,
                        )
                        .await
                        .map_err(|error| {
                            QiCutRenderError::Media(format!(
                                "AI video cutout frame preview failed for clip {}: {error}",
                                clip.id
                            ))
                        })?;
                        let mut preview_rgba = preview.rgba;
                        if let Some(effect) = face_retouch_effect {
                            let settings = qicut_face_retouch_settings_at(
                                effect,
                                &clip.animations,
                                qicut_clip_animation_time(clip, time_us),
                            )
                            .ok_or_else(|| {
                                QiCutRenderError::InvalidEffect {
                                    clip_id: clip.id.clone(),
                                    message: "the face-retouch effect parameters are invalid"
                                        .to_owned(),
                                }
                            })?;
                            let retouched = qicut_vision::qicut_preview_face_retouch_frame(
                                &path,
                                source_time_us,
                                settings,
                                max_edge,
                            )
                            .await
                            .map_err(|error| {
                                QiCutRenderError::Media(format!(
                                    "AI face-retouch frame preview failed for clip {}: {error}",
                                    clip.id
                                ))
                            })?;
                            if retouched.width != preview.width
                                || retouched.height != preview.height
                            {
                                return Err(QiCutRenderError::Media(
                                        "cutout and face-retouch previews resolved different frame dimensions"
                                            .to_owned(),
                                    ));
                            }
                            for (rgba, rgb) in preview_rgba
                                .as_chunks_mut::<4>()
                                .0
                                .iter_mut()
                                .zip(retouched.rgb.as_chunks::<3>().0.iter())
                            {
                                rgba[..3].copy_from_slice(rgb);
                            }
                        }
                        let mut preview_file = Builder::new()
                            .prefix("QiCut-video-cutout-frame-")
                            .suffix(".png")
                            .tempfile()?;
                        PngEncoder::new(preview_file.as_file_mut())
                            .write_image(
                                &preview_rgba,
                                preview.width,
                                preview.height,
                                ExtendedColorType::Rgba8,
                            )
                            .map_err(|error| {
                                QiCutRenderError::Media(format!(
                                    "AI video cutout frame preview could not be encoded: {error}"
                                ))
                            })?;
                        preview_file.as_file().sync_all()?;
                        let preview_path = preview_file.path().to_path_buf();
                        let preview_media = self
                            .media_probe
                            .probe_file(&preview_path)
                            .await
                            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                        cutout_preview_files.push(preview_file);
                        Some((preview_path, preview_media))
                    } else {
                        None
                    }
                } else {
                    None
                };
                let video_cutout_frame_preview = if video_cutout_frame_preview.is_some() {
                    video_cutout_frame_preview
                } else if let (Some(effect), QiCutVideoCutoutPlanMode::FramePreview(time_us)) =
                    (face_retouch_effect, cutout_mode)
                {
                    if let Some(source_time_us) = qicut_clip_source_time_at_timeline(clip, time_us)
                    {
                        let _asset = asset.ok_or_else(|| QiCutRenderError::InvalidEffect {
                            clip_id: clip.id.clone(),
                            message: "FaceRetouch requires a registered source video asset"
                                .to_owned(),
                        })?;
                        if !is_visual_track || asset_kind != QiCutAssetKind::Video {
                            return Err(QiCutRenderError::InvalidEffect {
                                clip_id: clip.id.clone(),
                                message: "FaceRetouch only applies to video and overlay tracks"
                                    .to_owned(),
                            });
                        }
                        let settings = qicut_face_retouch_settings_at(
                            effect,
                            &clip.animations,
                            qicut_clip_animation_time(clip, time_us),
                        )
                        .ok_or_else(|| {
                            QiCutRenderError::InvalidEffect {
                                clip_id: clip.id.clone(),
                                message: "the face-retouch effect parameters are invalid"
                                    .to_owned(),
                            }
                        })?;
                        let source_video = media
                            .video_streams
                            .first()
                            .ok_or_else(|| QiCutRenderError::VideoStreamMissing(clip.id.clone()))?;
                        let max_edge = source_video
                            .width
                            .zip(source_video.height)
                            .map(|(width, height)| width.max(height).clamp(128, 1280))
                            .unwrap_or(1280);
                        let preview = qicut_vision::qicut_preview_face_retouch_frame(
                            &path,
                            source_time_us,
                            settings,
                            max_edge,
                        )
                        .await
                        .map_err(|error| {
                            QiCutRenderError::Media(format!(
                                "AI face-retouch frame preview failed for clip {}: {error}",
                                clip.id
                            ))
                        })?;
                        let mut preview_file = Builder::new()
                            .prefix("QiCut-face-retouch-frame-")
                            .suffix(".png")
                            .tempfile()?;
                        PngEncoder::new(preview_file.as_file_mut())
                            .write_image(
                                &preview.rgb,
                                preview.width,
                                preview.height,
                                ExtendedColorType::Rgb8,
                            )
                            .map_err(|error| {
                                QiCutRenderError::Media(format!(
                                    "AI face-retouch frame preview could not be encoded: {error}"
                                ))
                            })?;
                        preview_file.as_file().sync_all()?;
                        let preview_path = preview_file.path().to_path_buf();
                        let preview_media = self
                            .media_probe
                            .probe_file(&preview_path)
                            .await
                            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                        cutout_preview_files.push(preview_file);
                        Some((preview_path, preview_media))
                    } else {
                        None
                    }
                } else {
                    None
                };
                let video_cutout_proxy =
                    if matches!(cutout_mode, QiCutVideoCutoutPlanMode::FramePreview(_)) {
                        None
                    } else if face_retouch_effect.is_some() || video_cutout_effect.is_some() {
                        let asset = asset.ok_or_else(|| QiCutRenderError::InvalidEffect {
                            clip_id: clip.id.clone(),
                            message:
                                "AI video vision effects require a registered source video asset"
                                    .to_owned(),
                        })?;
                        if !is_visual_track || asset_kind != QiCutAssetKind::Video {
                            return Err(QiCutRenderError::InvalidEffect {
                                clip_id: clip.id.clone(),
                                message:
                                    "AI video vision effects only apply to video and overlay tracks"
                                        .to_owned(),
                            });
                        }
                        let face_retouch_proxy = if let Some(effect) = face_retouch_effect {
                            Some(
                                qicut_face_retouch_proxy::qicut_resolve_face_retouch_proxy(
                                    qicut_face_retouch_proxy::QiCutFaceRetouchProxyRequest {
                                        probe: &self.media_probe,
                                        store,
                                        project,
                                        asset,
                                        source_path: &path,
                                        source_media: &media,
                                        clip,
                                        effect,
                                    },
                                )
                                .await?,
                            )
                        } else {
                            None
                        };
                        if let Some(effect) = video_cutout_effect {
                            let (source_path, source_media) = face_retouch_proxy
                                .as_ref()
                                .map_or((&path, &media), |proxy| (&proxy.0, &proxy.1));
                            let mut retouched_clip = clip.clone();
                            if face_retouch_proxy.is_some() {
                                retouched_clip.source_in_us = 0;
                                retouched_clip.source_out_us =
                                    clip.source_out_us.saturating_sub(clip.source_in_us);
                            }
                            Some(
                                qicut_cutout_proxy::qicut_resolve_video_cutout_proxy(
                                    qicut_cutout_proxy::QiCutVideoCutoutProxyRequest {
                                        probe: &self.media_probe,
                                        store,
                                        project,
                                        asset,
                                        source_path,
                                        source_media,
                                        clip: &retouched_clip,
                                        effect,
                                    },
                                )
                                .await?,
                            )
                        } else {
                            face_retouch_proxy
                        }
                    } else {
                        None
                    };
                let hdr_input = media
                    .video_streams
                    .first()
                    .is_some_and(|stream| qicut_hdr_input_transfer(stream).is_some());
                let preview_proxy = if use_video_proxies
                    && is_visual_track
                    && video_cutout_proxy.is_none()
                    && video_cutout_frame_preview.is_none()
                    && !hdr_input
                    && !qicut_render_path_is_svg(&path)
                {
                    if let Some(asset) = asset {
                        if !preview_proxy_cache.contains_key(&asset.id) {
                            let proxy = qicut_resolve_preview_proxy(
                                &self.media_probe,
                                store,
                                project,
                                asset,
                                &path,
                                &media,
                            )
                            .await
                            .map_err(QiCutRenderError::from)?;
                            preview_proxy_cache.insert(asset.id.clone(), proxy);
                        }
                        preview_proxy_cache.get(&asset.id).cloned().flatten()
                    } else {
                        None
                    }
                } else {
                    None
                };
                schedule.push(QiCutClipSchedule {
                    track_index,
                    track,
                    clip,
                    timeline_duration_us: clip_duration,
                    asset_kind,
                    media,
                    path: render_path,
                    preview_proxy,
                    video_source_range_us: video_cutout_proxy
                        .as_ref()
                        .or(video_cutout_frame_preview.as_ref())
                        .map(|_| (0, clip.source_out_us.saturating_sub(clip.source_in_us))),
                    video_cutout_proxy,
                    video_cutout_frame_preview,
                });
            }
        }
        if duration_us == 0
            || (schedule.is_empty()
                && caption_ass.is_empty()
                && matches!(cutout_mode, QiCutVideoCutoutPlanMode::CachedSourceRange)
                && options.from_us.is_none())
        {
            return Err(QiCutRenderError::EmptySequence);
        }
        let (render_start_us, render_duration_us) =
            qicut_resolve_render_range(options.from_us, options.to_us, duration_us)?;
        let render_end_us = render_start_us + render_duration_us;
        let has_render_range = render_start_us > 0 || render_duration_us < duration_us;

        let mut lut_temp_dir = None;
        let mut lut_paths = HashMap::<String, QiCutRenderLut>::new();
        let mut rgb_curve_paths = HashMap::<String, PathBuf>::new();
        let mut color_wheel_paths = HashMap::<String, PathBuf>::new();
        let mut color_adjust_paths = HashMap::<String, QiCutRenderColorAdjustLutPaths>::new();
        let mut hue_curve_paths = HashMap::<String, PathBuf>::new();
        let mut openfilm_filter_curve_paths = HashMap::<String, PathBuf>::new();
        let project_has_output_transform =
            project.color_management.output_transform_lut_id.is_some();
        let hdr_sdr_input_transform_ids = schedule
            .iter()
            .filter(|item| !qicut_visual_has_input_transform(&item.clip.visual))
            .filter_map(|item| {
                item.media
                    .video_streams
                    .first()
                    .and_then(qicut_hdr_sdr_input_transform_id)
            })
            .collect::<HashSet<_>>();
        let default_hdr_sdr_input_transforms = if !hdr_sdr_input_transform_ids.is_empty() {
            let cache = Arc::clone(&self.default_hdr_sdr_luts);
            let transform_ids = hdr_sdr_input_transform_ids;
            Some(
                tokio::task::spawn_blocking(move || {
                    let mut cached = cache.lock().map_err(|error| {
                        QiCutRenderError::Media(format!(
                            "default HDR display LUT cache is unavailable: {error}"
                        ))
                    })?;
                    for transform_id in transform_ids {
                        qicut_prepare_default_hdr_sdr_lut(&mut cached, transform_id)
                            .map_err(QiCutRenderError::Media)?;
                    }
                    Ok::<_, QiCutRenderError>(cached.transforms.clone())
                })
                .await
                .map_err(|error| {
                    QiCutRenderError::Media(format!(
                        "default HDR display LUT worker failed: {error}"
                    ))
                })??,
            )
        } else {
            None
        };
        let needs_default_input_transform = schedule.iter().any(|item| {
            qicut_visual_uses_acescct_working_space(&item.clip.visual, &project.color_grade_layers)
                && !qicut_visual_has_input_transform(&item.clip.visual)
        });
        let needs_default_output_transform = !project_has_output_transform
            && schedule.iter().any(|item| {
                qicut_visual_uses_acescct_working_space(
                    &item.clip.visual,
                    &project.color_grade_layers,
                ) && !qicut_visual_has_output_transform(&item.clip.visual)
            });
        let default_rec709_luts = if needs_default_input_transform || needs_default_output_transform
        {
            let cache = Arc::clone(&self.default_rec709_luts);
            Some(
                tokio::task::spawn_blocking(move || {
                    cache
                        .get_or_init(|| qicut_create_default_rec709_luts().map(Arc::new))
                        .as_ref()
                        .map(Arc::clone)
                        .map_err(|error| QiCutRenderError::Media(error.clone()))
                })
                .await
                .map_err(|error| {
                    QiCutRenderError::Media(format!("default Rec.709 LUT worker failed: {error}"))
                })??,
            )
        } else {
            None
        };
        let default_input_transform_path = default_rec709_luts
            .as_ref()
            .filter(|_| needs_default_input_transform)
            .map(|luts| luts.input.as_path());
        let default_output_transform_path = default_rec709_luts
            .as_ref()
            .filter(|_| needs_default_output_transform)
            .map(|luts| luts.output.as_path());
        for item in &schedule {
            let grade_layers = item
                .clip
                .visual
                .color_grade_layer_ids
                .iter()
                .map(|layer_id| {
                    project
                        .color_grade_layers
                        .iter()
                        .find(|layer| layer.id == *layer_id)
                        .ok_or_else(|| QiCutRenderError::AssetNotFound(layer_id.clone()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let acescct_working_space = qicut_visual_uses_acescct_working_space(
                &item.clip.visual,
                &project.color_grade_layers,
            );
            if acescct_working_space {
                for adjust in std::iter::once(&item.clip.visual.color_adjust)
                    .chain(grade_layers.iter().map(|layer| &layer.grade.color_adjust))
                {
                    if *adjust == QiCutColorAdjust::default() {
                        continue;
                    }
                    let cache_key = serde_json::to_string(adjust)
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    if color_adjust_paths.contains_key(&cache_key) {
                        continue;
                    }
                    if color_adjust_paths.len() >= QICUT_RENDER_MAX_UNIQUE_COLOR_ADJUST_LUTS {
                        return Err(QiCutRenderError::InvalidEffect {
                            clip_id: item.clip.id.clone(),
                            message: format!(
                                "render uses more than {QICUT_RENDER_MAX_UNIQUE_COLOR_ADJUST_LUTS} unique ACEScct basic color grades"
                            ),
                        });
                    }
                    if lut_temp_dir.is_none() {
                        lut_temp_dir = Some(Builder::new().prefix("QiCut-color-luts-").tempdir()?);
                    }
                    let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                        QiCutRenderError::Media(
                            "color LUT temporary directory is unavailable".to_owned(),
                        )
                    })?;
                    let adjust_directory = directory.path().join("qicut-color-adjust");
                    tokio::fs::create_dir_all(&adjust_directory)
                        .await
                        .map_err(QiCutRenderError::Io)?;
                    let compiled = qicut_color_adjust_acescct_luts(adjust).map_err(|message| {
                        QiCutRenderError::InvalidEffect {
                            clip_id: item.clip.id.clone(),
                            message,
                        }
                    })?;
                    let index = color_adjust_paths.len();
                    let primary = if let Some(cube_text) = compiled.primary_cube {
                        let path = adjust_directory.join(format!("adjust-{index}-primary.cube"));
                        tokio::fs::write(&path, cube_text.as_bytes())
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        Some(path)
                    } else {
                        None
                    };
                    let tone = if let Some(cube_text) = compiled.tone_cube {
                        let path = adjust_directory.join(format!("adjust-{index}-tone.cube"));
                        tokio::fs::write(&path, cube_text.as_bytes())
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        Some(path)
                    } else {
                        None
                    };
                    color_adjust_paths.insert(
                        cache_key,
                        QiCutRenderColorAdjustLutPaths {
                            primary,
                            saturation: compiled.saturation,
                            tone,
                        },
                    );
                }
            }
            for wheels in std::iter::once(&*item.clip.visual.color_wheels)
                .chain(grade_layers.iter().map(|layer| &layer.grade.color_wheels))
            {
                if *wheels == QiCutColorWheels::default() {
                    continue;
                }
                let cache_key = serde_json::to_string(&(wheels, acescct_working_space))
                    .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                if !color_wheel_paths.contains_key(&cache_key) {
                    if color_wheel_paths.len() >= QICUT_RENDER_MAX_UNIQUE_COLOR_WHEEL_LUTS {
                        return Err(QiCutRenderError::InvalidEffect {
                            clip_id: item.clip.id.clone(),
                            message: format!(
                                "render uses more than {QICUT_RENDER_MAX_UNIQUE_COLOR_WHEEL_LUTS} unique color wheel grades"
                            ),
                        });
                    }
                    if lut_temp_dir.is_none() {
                        lut_temp_dir = Some(Builder::new().prefix("QiCut-color-luts-").tempdir()?);
                    }
                    let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                        QiCutRenderError::Media(
                            "color LUT temporary directory is unavailable".to_owned(),
                        )
                    })?;
                    let wheel_directory = directory.path().join("qicut-color-wheels");
                    tokio::fs::create_dir_all(&wheel_directory)
                        .await
                        .map_err(QiCutRenderError::Io)?;
                    let cached_path =
                        wheel_directory.join(format!("grade-{}.cube", color_wheel_paths.len()));
                    let wheel_values = [
                        [
                            wheels.shadows.red,
                            wheels.shadows.green,
                            wheels.shadows.blue,
                            wheels.shadows.master,
                        ],
                        [
                            wheels.midtones.red,
                            wheels.midtones.green,
                            wheels.midtones.blue,
                            wheels.midtones.master,
                        ],
                        [
                            wheels.highlights.red,
                            wheels.highlights.green,
                            wheels.highlights.blue,
                            wheels.highlights.master,
                        ],
                    ];
                    let cube_text = if acescct_working_space {
                        qicut_color_wheels_acescct_cube(wheel_values)
                    } else {
                        qicut_color_wheels_cube(wheel_values)
                    };
                    tokio::fs::write(&cached_path, cube_text.as_bytes())
                        .await
                        .map_err(QiCutRenderError::Io)?;
                    color_wheel_paths.insert(cache_key, cached_path);
                }
            }
            for effect in item.clip.visual.effects.iter().chain(
                grade_layers
                    .iter()
                    .flat_map(|layer| layer.grade.color_effects.iter()),
            ) {
                match effect {
                    QiCutEffect::Lut3d { lut_id }
                    | QiCutEffect::ColorInputTransform { lut_id }
                    | QiCutEffect::ColorOutputTransform { lut_id } => {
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
                        let metadata =
                            qicut_parse_cube_lut(&cube_text).map_err(QiCutRenderError::Media)?;
                        if metadata.size != lut.size {
                            return Err(QiCutRenderError::Media(format!(
                                "3D LUT {} changed after it was imported",
                                lut.id
                            )));
                        }
                        if lut_temp_dir.is_none() {
                            lut_temp_dir =
                                Some(Builder::new().prefix("QiCut-color-luts-").tempdir()?);
                        }
                        let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                            QiCutRenderError::Media(
                                "color LUT temporary directory is unavailable".to_owned(),
                            )
                        })?;
                        let cached_path = directory.path().join(format!("{}.cube", lut.id));
                        tokio::fs::write(&cached_path, cube_text.as_bytes())
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        lut_paths.insert(
                            lut.id.clone(),
                            QiCutRenderLut {
                                path: cached_path,
                                interpolation: lut.interpolation,
                            },
                        );
                    }
                    QiCutEffect::RgbCurves {
                        master,
                        red,
                        green,
                        blue,
                    } => {
                        let cache_key = serde_json::to_string(&(
                            master,
                            red,
                            green,
                            blue,
                            acescct_working_space,
                        ))
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                        if rgb_curve_paths.contains_key(&cache_key) {
                            continue;
                        }
                        if rgb_curve_paths.len() >= QICUT_RENDER_MAX_UNIQUE_RGB_CURVE_LUTS {
                            return Err(QiCutRenderError::InvalidEffect {
                                clip_id: item.clip.id.clone(),
                                message: format!(
                                    "render uses more than {QICUT_RENDER_MAX_UNIQUE_RGB_CURVE_LUTS} unique RGB curve stacks"
                                ),
                            });
                        }
                        if lut_temp_dir.is_none() {
                            lut_temp_dir =
                                Some(Builder::new().prefix("QiCut-color-luts-").tempdir()?);
                        }
                        let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                            QiCutRenderError::Media(
                                "color LUT temporary directory is unavailable".to_owned(),
                            )
                        })?;
                        let curve_directory = directory.path().join("qicut-rgb-curves");
                        tokio::fs::create_dir_all(&curve_directory)
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        let cached_path =
                            curve_directory.join(format!("curve-{}.cube", rgb_curve_paths.len()));
                        let cube_text = if acescct_working_space {
                            qicut_rgb_curves_acescct_cube(master, red, green, blue)
                        } else {
                            qicut_rgb_curves_cube(master, red, green, blue)
                        }
                        .map_err(QiCutRenderError::Media)?;
                        tokio::fs::write(&cached_path, cube_text.as_bytes())
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        rgb_curve_paths.insert(cache_key, cached_path);
                    }
                    QiCutEffect::OpenFilmFilter {
                        amount,
                        curves: Some(curves),
                        ..
                    } => {
                        let cache_key = serde_json::to_string(&(curves, amount))
                            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                        if openfilm_filter_curve_paths.contains_key(&cache_key) {
                            continue;
                        }
                        if openfilm_filter_curve_paths.len()
                            >= QICUT_RENDER_MAX_UNIQUE_OPENFILM_FILTER_CURVES
                        {
                            return Err(QiCutRenderError::InvalidEffect {
                                clip_id: item.clip.id.clone(),
                                message: format!(
                                    "render uses more than {QICUT_RENDER_MAX_UNIQUE_OPENFILM_FILTER_CURVES} unique OpenFilm filter curve tables"
                                ),
                            });
                        }
                        if lut_temp_dir.is_none() {
                            lut_temp_dir =
                                Some(Builder::new().prefix("QiCut-color-luts-").tempdir()?);
                        }
                        let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                            QiCutRenderError::Media(
                                "color LUT temporary directory is unavailable".to_owned(),
                            )
                        })?;
                        let curve_directory = directory.path().join("qicut-openfilm-filters");
                        tokio::fs::create_dir_all(&curve_directory)
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        let cached_path = curve_directory
                            .join(format!("curve-{}.cube", openfilm_filter_curve_paths.len()));
                        let cube_text = qicut_openfilm_filter_curve_cube(curves, *amount);
                        tokio::fs::write(&cached_path, cube_text.as_bytes())
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        openfilm_filter_curve_paths.insert(cache_key, cached_path);
                    }
                    QiCutEffect::HueCurves { curves } => {
                        if curves.as_ref() == &QiCutHueCurves::default() {
                            continue;
                        }
                        let cache_key = serde_json::to_string(&(curves, acescct_working_space))
                            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                        if hue_curve_paths.contains_key(&cache_key) {
                            continue;
                        }
                        if hue_curve_paths.len() >= QICUT_RENDER_MAX_UNIQUE_HUE_CURVE_LUTS {
                            return Err(QiCutRenderError::InvalidEffect {
                                clip_id: item.clip.id.clone(),
                                message: format!(
                                    "render uses more than {QICUT_RENDER_MAX_UNIQUE_HUE_CURVE_LUTS} unique hue curve grades"
                                ),
                            });
                        }
                        if lut_temp_dir.is_none() {
                            lut_temp_dir =
                                Some(Builder::new().prefix("QiCut-color-luts-").tempdir()?);
                        }
                        let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                            QiCutRenderError::Media(
                                "color LUT temporary directory is unavailable".to_owned(),
                            )
                        })?;
                        let hue_directory = directory.path().join("qicut-hue-curves");
                        tokio::fs::create_dir_all(&hue_directory)
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        let cached_path =
                            hue_directory.join(format!("grade-{}.cube", hue_curve_paths.len()));
                        let curves = curves.clone();
                        let cube_text = tokio::task::spawn_blocking(move || {
                            if acescct_working_space {
                                qicut_hue_curves_acescct_cube(&curves)
                            } else {
                                qicut_hue_curves_cube(&curves)
                            }
                        })
                        .await
                        .map_err(|error| {
                            QiCutRenderError::Media(format!("hue curve LUT worker failed: {error}"))
                        })?
                        .map_err(QiCutRenderError::Media)?;
                        tokio::fs::write(&cached_path, cube_text.as_bytes())
                            .await
                            .map_err(QiCutRenderError::Io)?;
                        hue_curve_paths.insert(cache_key, cached_path);
                    }
                    _ => {}
                }
            }
        }

        if let Some(lut_id) = project.color_management.output_transform_lut_id.as_ref()
            && !lut_paths.contains_key(lut_id)
        {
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
                lut_temp_dir = Some(Builder::new().prefix("QiCut-color-luts-").tempdir()?);
            }
            let directory = lut_temp_dir.as_ref().ok_or_else(|| {
                QiCutRenderError::Media("color LUT temporary directory is unavailable".to_owned())
            })?;
            let cached_path = directory.path().join(format!("{}.cube", lut.id));
            tokio::fs::write(&cached_path, cube_text.as_bytes())
                .await
                .map_err(QiCutRenderError::Io)?;
            lut_paths.insert(
                lut.id.clone(),
                QiCutRenderLut {
                    path: cached_path,
                    interpolation: lut.interpolation,
                },
            );
        }

        let mut custom_mask_asset_ids = sequence
            .tracks
            .iter()
            .filter(|track| {
                track.enabled
                    && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
            })
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.enabled)
            .filter_map(|clip| clip.visual.custom_mask_css.as_ref())
            .flat_map(|mask| mask.image_asset_ids.iter().cloned())
            .collect::<HashSet<_>>();
        for composition_id in qicut_composition_order(project, &composition_roots)? {
            if let Some(composition) = project
                .compositions
                .iter()
                .find(|composition| composition.id == composition_id)
            {
                custom_mask_asset_ids.extend(
                    composition
                        .layers
                        .iter()
                        .filter_map(|layer| {
                            layer
                                .visual
                                .custom_mask_css
                                .as_ref()
                                .map(|mask| mask.image_asset_ids.iter().cloned())
                        })
                        .flatten(),
                );
            }
        }
        let custom_mask_images = self
            .qicut_resolve_custom_mask_images(store, project, custom_mask_asset_ids)
            .await?;
        let custom_mask_temp_dir = if custom_mask_images.is_empty() {
            None
        } else {
            Some(
                Builder::new()
                    .prefix("QiCut-custom-mask-images-")
                    .tempdir()?,
            )
        };
        let render_lut_paths = QiCutRenderLutPaths {
            lut3d: &lut_paths,
            default_input_transform: default_input_transform_path,
            default_output_transform: default_output_transform_path,
            hdr_sdr_input_transforms: default_hdr_sdr_input_transforms.as_ref(),
            has_project_output_transform: project_has_output_transform,
            rgb_curves: &rgb_curve_paths,
            color_wheels: &color_wheel_paths,
            color_adjust: &color_adjust_paths,
            hue_curves: &hue_curve_paths,
            openfilm_filter_curves: &openfilm_filter_curve_paths,
            color_grade_layers: &project.color_grade_layers,
            custom_mask_images: &custom_mask_images,
            custom_mask_temp_dir: custom_mask_temp_dir.as_ref().map(TempDir::path),
        };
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

        let mut next_input_index = 0_usize;
        for (clip_index, item) in ordered_schedule.into_iter().enumerate() {
            let path = &item.path;
            let original_input_index = next_input_index;
            next_input_index += 1;
            if item.asset_kind == QiCutAssetKind::Image {
                input_args.push(OsString::from("-loop"));
                input_args.push(OsString::from("1"));
                input_args.push(OsString::from("-framerate"));
                input_args.push(OsString::from(&sampling_rate));
            }
            input_args.push(OsString::from("-i"));
            input_args.push(path.as_os_str().to_owned());

            if item.video_cutout_frame_preview.is_some() {
                input_args.extend([
                    OsString::from("-loop"),
                    OsString::from("1"),
                    OsString::from("-framerate"),
                    OsString::from(&sampling_rate),
                ]);
            }

            let video_proxy = item
                .video_cutout_frame_preview
                .as_ref()
                .or(item.video_cutout_proxy.as_ref())
                .or(item.preview_proxy.as_ref());
            let (video_input_index, video_media) =
                if let Some((proxy_path, proxy_media)) = video_proxy {
                    let proxy_input_index = next_input_index;
                    next_input_index += 1;
                    input_args.push(OsString::from("-i"));
                    input_args.push(proxy_path.as_os_str().to_owned());
                    (proxy_input_index, proxy_media)
                } else {
                    (original_input_index, &item.media)
                };

            let visual_track = matches!(
                item.track.kind,
                QiCutTrackKind::Video | QiCutTrackKind::Overlay
            );
            let audio_track = item.track.kind == QiCutTrackKind::Audio;
            if visual_track {
                let video = video_media
                    .video_streams
                    .first()
                    .ok_or_else(|| QiCutRenderError::VideoStreamMissing(item.clip.id.clone()))?;
                let source_labels = if motion_blur_samples == 1 {
                    vec![format!("[{video_input_index}:{}]", video.index)]
                } else {
                    let labels = (0..motion_blur_samples)
                        .map(|sample_index| {
                            format!("[qicut_video_source_{clip_index}_{sample_index}]")
                        })
                        .collect::<Vec<_>>();
                    video_source_splits.push(format!(
                        "[{video_input_index}:{}]split={motion_blur_samples}{}",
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
                        video,
                        &render_lut_paths,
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
                    let (source_in_us, source_out_us) = item
                        .video_source_range_us
                        .unwrap_or((item.clip.source_in_us, item.clip.source_out_us));
                    let input_chain = format!(
                        "trim=start={source_in}:end={source_out},setpts=(PTS-STARTPTS)*{denominator}/{numerator},fps={sampling_rate}",
                        source_in = qicut_seconds(source_in_us),
                        source_out = qicut_seconds(source_out_us),
                        denominator = item.clip.playback_rate.denominator,
                        numerator = item.clip.playback_rate.numerator,
                    );
                    let output_chain = format!(
                        "setsar=1,format=rgba{tail_hold},setpts=PTS+({start}-({sample_offset}))/TB",
                        start = qicut_seconds(item.clip.start_us),
                        sample_offset = qicut_signed_seconds(*sample_offset),
                    );
                    let output_label = format!("v{clip_index}_{sample_index}");
                    let graph_id = format!("clip_{clip_index}_{sample_index}");
                    let clip_filter = qicut_visual_filter_graph(
                        source_label,
                        &input_chain,
                        &geometry.filters,
                        &output_chain,
                        &output_label,
                        &graph_id,
                        &sampling_rate,
                    )?;
                    video_filters[sample_index].push(QiCutRenderVideoLayer {
                        clip_index,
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
                        original_input_index,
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
                            track_gain: item.track.audio_gain,
                            track_pan: item.track.audio_pan,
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
                    original_input_index,
                    audio.index,
                    item.clip,
                    audio_index,
                    QiCutAudioSchedule {
                        timeline_duration_us: item.timeline_duration_us,
                        timeline_start_us: item.clip.start_us,
                        playback_rate: item.clip.playback_rate,
                        sample_rate_hz: audio.sample_rate_hz.unwrap_or(sequence.audio_sample_rate),
                        track_gain: item.track.audio_gain,
                        track_pan: item.track.audio_pan,
                    },
                ));
                audio_index += 1;
            }
        }

        let duration = qicut_seconds(duration_us);
        let background_color = if options.alpha { "black@0" } else { "black" };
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
            if !caption_ass.is_empty() {
                let offset_label = format!("qicut_caption_offset_{sample_index}");
                filter_graph.push_str(&format!(
                    "[{previous_video_label}]setpts=PTS+({sample_offset})/TB[{offset_label}];"
                ));
                let mut caption_input_label = offset_label;
                for (caption_index, _) in caption_ass.iter().enumerate() {
                    filter_graph.push_str(&format!(
                        "[{caption_input_label}]ass=filename='{QICUT_CAPTION_FILE_TOKEN_PREFIX}{caption_index}'{caption_fontsdir}"
                    ));
                    let is_last_caption = caption_index + 1 == caption_ass.len();
                    let next_label = if is_last_caption {
                        video_before_caption.clone()
                    } else {
                        format!("qicut_caption_{}_{}", caption_index, sample_index)
                    };
                    if is_last_caption {
                        filter_graph
                            .push_str(&format!(",setpts=PTS-({sample_offset})/TB[{next_label}];"));
                    } else {
                        filter_graph.push_str(&format!("[{next_label}];"));
                    }
                    caption_input_label = next_label;
                }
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
        let video_before_range =
            if let Some(lut_id) = project.color_management.output_transform_lut_id.as_deref() {
                let path = lut_paths.get(lut_id).ok_or_else(|| {
                    QiCutRenderError::Media(format!(
                        "project output color transform {lut_id} was not prepared for rendering"
                    ))
                })?;
                filter_graph.push_str(&format!(
                    "[qicut_video_scaled]{}[qicut_video_output_transformed];",
                    qicut_render_lut3d_filter(path)
                ));
                "qicut_video_output_transformed"
            } else {
                "qicut_video_scaled"
            };
        if has_render_range {
            filter_graph.push_str(&format!(
                "[{video_before_range}]trim=start={}:end={},setpts=PTS-STARTPTS[vout];",
                qicut_seconds(render_start_us),
                qicut_seconds(render_end_us),
            ));
        } else {
            filter_graph.push_str(&format!("[{video_before_range}]null[vout];"));
        }

        let mut audio_filter_graph = String::new();
        if audio_filters.is_empty() {
            audio_filter_graph.push_str(&format!(
                "anullsrc=r={}:cl=stereo,atrim=duration={},asetpts=PTS-STARTPTS[qicut_audio_full];",
                sequence.audio_sample_rate, duration
            ));
        } else {
            for filter in &audio_filters {
                audio_filter_graph.push_str(filter);
                audio_filter_graph.push(';');
            }
            let labels = (0..audio_filters.len())
                .map(|index| format!("[a{index}]"))
                .collect::<String>();
            audio_filter_graph.push_str(&format!(
                "{labels}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0,atrim=duration={},asetpts=PTS-STARTPTS[qicut_audio_full];",
                audio_filters.len(), duration
            ));
        }
        if has_render_range {
            audio_filter_graph.push_str(&format!(
                "[qicut_audio_full]atrim=start={}:end={},asetpts=PTS-STARTPTS[aout]",
                qicut_seconds(render_start_us),
                qicut_seconds(render_end_us),
            ));
        } else {
            audio_filter_graph.push_str("[qicut_audio_full]anull[aout]");
        }
        let video_filter_graph = filter_graph.clone();
        filter_graph.push_str(&audio_filter_graph);

        Ok(QiCutRenderPlan {
            input_args,
            filter_graph,
            video_filter_graph,
            audio_filter_graph,
            caption_ass,
            duration_us,
            render_start_us,
            render_duration_us,
            render_options: options,
            motion_blur_samples,
            shutter,
            alpha_export: options.alpha,
            loudness_target_lufs: options.loudness_lufs,
            output_width,
            output_height,
            sequence,
            _composition_temp_dir: composition_temp_dir,
            _svg_temp_dir: svg_temp_dir,
            _lut_temp_dir: lut_temp_dir,
            _custom_mask_temp_dir: custom_mask_temp_dir,
            _video_cutout_frame_previews: cutout_preview_files,
        })
    }

    async fn qicut_resolve_custom_mask_images(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        asset_ids: HashSet<String>,
    ) -> Result<HashMap<String, QiCutRenderCustomMaskImageAsset>, QiCutRenderError> {
        let mut resolved = HashMap::with_capacity(asset_ids.len());
        for asset_id in asset_ids {
            let asset = project
                .assets
                .iter()
                .find(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutRenderError::AssetNotFound(asset_id.clone()))?;
            if asset.kind != QiCutAssetKind::Image {
                return Err(QiCutRenderError::InvalidEffect {
                    clip_id: asset_id,
                    message: "custom CSS mask URL must reference a registered image asset"
                        .to_owned(),
                });
            }
            let path = store.resolve_asset_path(&asset.relative_path)?;
            let media = self
                .media_probe
                .probe_file(&path)
                .await
                .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
            let stream =
                media
                    .video_streams
                    .first()
                    .ok_or_else(|| QiCutRenderError::InvalidEffect {
                        clip_id: asset.id.clone(),
                        message: "custom CSS mask image has no visual stream".to_owned(),
                    })?;
            let (Some(width), Some(height)) = (stream.width, stream.height) else {
                return Err(QiCutRenderError::InvalidEffect {
                    clip_id: asset.id.clone(),
                    message: "custom CSS mask image dimensions are unavailable".to_owned(),
                });
            };
            resolved.insert(
                asset.id.clone(),
                QiCutRenderCustomMaskImageAsset {
                    path,
                    width,
                    height,
                },
            );
        }
        Ok(resolved)
    }

    async fn qicut_prepare_compositions(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        roots: &[String],
        frame_rate: QiCutRational,
        preview: bool,
        preview_source_time: Option<u64>,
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
            // Never truncate a shared intermediate or a nested composition.
            let frame_limit = if roots.len() == 1
                && order.len() == 1
                && composition.timeline_sequence_id.is_none()
            {
                preview_source_time.and_then(|time| {
                    qicut_composition_cache::prefix_frames(
                        time,
                        composition.duration_us,
                        frame_rate,
                    )
                })
            } else {
                None
            };
            let key = if preview {
                qicut_composition_cache::key(
                    composition,
                    frame_rate,
                    &self.ffmpeg_executable,
                    project,
                    frame_limit,
                )
            } else {
                None
            };
            if let Some(bytes) = key.and_then(qicut_composition_cache::get) {
                std::fs::write(&output, bytes.as_ref())?;
            } else {
                self.qicut_render_composition(
                    store,
                    project,
                    composition,
                    frame_rate,
                    &paths,
                    (&output, frame_limit),
                )
                .await?;
                if let Some(key) = key {
                    qicut_composition_cache::remember(key, &output);
                }
            }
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
        (output, frame_limit): (&std::path::Path, Option<u64>),
    ) -> Result<(), QiCutRenderError> {
        let workspace = output.parent().ok_or_else(|| {
            QiCutRenderError::Media("composition output has no parent directory".to_owned())
        })?;
        let composition_order =
            qicut_composition_order(project, std::slice::from_ref(&composition.id))?;
        let custom_mask_asset_ids = composition_order
            .iter()
            .filter_map(|composition_id| {
                project
                    .compositions
                    .iter()
                    .find(|candidate| candidate.id == *composition_id)
            })
            .flat_map(|composition| &composition.layers)
            .filter_map(|layer| layer.visual.custom_mask_css.as_ref())
            .flat_map(|mask| mask.image_asset_ids.iter().cloned())
            .collect::<HashSet<_>>();
        let custom_mask_images = self
            .qicut_resolve_custom_mask_images(store, project, custom_mask_asset_ids)
            .await?;
        let rate = qicut_rate(frame_rate);
        let duration = qicut_seconds(composition.duration_us);
        let mut input_args = Vec::new();
        let mut timeline_rendered_path = None;
        let base_filter = if let Some(sequence_id) = composition.timeline_sequence_id.as_deref() {
            let plan = Box::pin(self.qicut_build_plan(
                store,
                project,
                sequence_id,
                QiCutRenderOptions {
                    alpha: true,
                    include_audio: Some(true),
                    ..QiCutRenderOptions::default()
                },
                false,
            ))
            .await;
            let rendered = Builder::new()
                .prefix("QiCut-composition-timeline-")
                .suffix(".mov")
                .tempfile_in(workspace)?
                .into_temp_path();
            match plan {
                Ok(plan) => {
                    self.qicut_run_internal(
                        &plan,
                        &rendered.to_path_buf(),
                        true,
                        None,
                        None,
                        QiCutRenderPassOptions {
                            video_only: false,
                            progress_range: (0, 99),
                            frame_limit: None,
                        },
                    )
                    .await?;
                }
                Err(QiCutRenderError::EmptySequence) => {
                    let nested_sequence = project
                        .sequences
                        .iter()
                        .find(|sequence| sequence.id == sequence_id)
                        .ok_or_else(|| {
                            QiCutRenderError::SequenceNotFound(sequence_id.to_owned())
                        })?;
                    self.qicut_render_empty_timeline(
                        nested_sequence,
                        composition.duration_us,
                        frame_rate,
                        &rendered,
                    )
                    .await?;
                }
                Err(error) => return Err(error),
            }
            input_args.extend([OsString::from("-i"), rendered.as_os_str().to_owned()]);
            timeline_rendered_path = Some(rendered);
            "[0:v:0]tpad=stop_mode=add:stop_duration={duration}:color=black@0,trim=duration={duration},setpts=PTS-STARTPTS,fps={rate},scale={width}:{height},setsar=1,format=rgba[qicut_comp_base];"
                .replace("{duration}", &duration)
                .replace("{rate}", &rate)
                .replace("{width}", &composition.width.to_string())
                .replace("{height}", &composition.height.to_string())
        } else {
            format!(
                "color=c=black@0:s={}x{}:r={}:d={},format=rgba[qicut_comp_base];",
                composition.width, composition.height, rate, duration
            )
        };
        let mut filter_graph = base_filter;
        let mut previous = "qicut_comp_base".to_owned();
        let mut text_files = Vec::<NamedTempFile>::new();
        let mut rendered_svg_layers = Vec::<TempPath>::new();
        let mut next_input_index = usize::from(timeline_rendered_path.is_some());
        let animated_filter_stage_count = composition
            .layers
            .iter()
            .map(|layer| {
                let scalar_stages = [
                    QiCutAnimatedProperty::FilterBlurPx,
                    QiCutAnimatedProperty::FilterGlowPx,
                ]
                .into_iter()
                .filter(|property| {
                    qicut_animated_filter_track(&layer.animations, *property)
                        .is_some_and(|track| qicut_scalar_track_max(track) > 0.0)
                })
                .count();
                scalar_stages
                    + qicut_animated_drop_shadow_tracks(&layer.animations)
                        .iter()
                        .flatten()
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
                    let source_path = store.resolve_asset_path(&asset.relative_path)?;
                    let media = self
                        .media_probe
                        .probe_file(&source_path)
                        .await
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    let path = if asset.kind == QiCutAssetKind::Image
                        && qicut_render_path_is_svg(&source_path)
                    {
                        let output_path = workspace.join(format!("QiCut-layer-svg-{index:04}.png"));
                        qicut_render_svg_asset_path(source_path, output_path.clone()).await?;
                        output_path
                    } else {
                        source_path
                    };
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
                    let source_filter =
                        qicut_image_layer_source_filter_graph(QiCutImageSourceFilterContext {
                            layer,
                            input_index,
                            stream_index: video.index,
                            duration: &duration,
                            rate: &rate,
                            width: width_px,
                            height: height_px,
                            layer_index: index,
                        });
                    (width_px, height_px, source_filter)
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
                    let fit = qicut_object_fit_filter(
                        layer.visual.fit,
                        layer.visual.object_position,
                        width_px,
                        height_px,
                    );
                    (
                        width_px,
                        height_px,
                        format!(
                            "[{input_index}:{}]trim=duration={duration},setpts=PTS-STARTPTS,fps={rate},{fit},setsar=1,format=rgba[qicut_layer_source_{index}]",
                            video.index
                        ),
                    )
                }
                QiCutLayerContent::Text {
                    font_family,
                    font_weight,
                    font_style,
                    ..
                } => {
                    let font_file = qicut_resolve_project_font_file(
                        store,
                        project,
                        font_family,
                        *font_weight,
                        *font_style,
                    )?;
                    (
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
                            font_file.as_deref(),
                        )?,
                    )
                }
                QiCutLayerContent::Shape { shape, fill } => {
                    let width = layer.visual.width_px.unwrap_or(composition.width);
                    let height = layer.visual.height_px.unwrap_or(composition.height);
                    let color_track = layer.animations.iter().find(|track| {
                        track.property == QiCutAnimatedProperty::ShapeColor
                            && !track.keyframes.is_empty()
                    });
                    let source = color_track
                        .and_then(|track| {
                            qicut_animated_shape_layer_filter(
                                *shape,
                                track,
                                width,
                                height,
                                &rate,
                                composition.duration_us,
                                index,
                            )
                        })
                        .unwrap_or_else(|| {
                            qicut_shape_layer_filter(
                                *shape,
                                fill,
                                width,
                                height,
                                &rate,
                                composition.duration_us,
                                index,
                            )
                        });
                    (width, height, source)
                }
                QiCutLayerContent::Particles { field } => {
                    let rendered = Builder::new()
                        .prefix(&format!("QiCut-particles-{index:04}-"))
                        .suffix(".mov")
                        .tempfile_in(workspace)?
                        .into_temp_path();
                    let (width, height) = timeout(
                        self.timeout,
                        qicut_particle_render::qicut_render_particles(
                            field,
                            composition.duration_us,
                            frame_rate,
                            &self.ffmpeg_executable,
                            &rendered,
                        ),
                    )
                    .await
                    .map_err(|_| QiCutRenderError::Timeout {
                        timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
                    })?
                    .map_err(QiCutRenderError::Media)?;
                    let path = rendered.to_path_buf();
                    rendered_svg_layers.push(rendered);
                    let input_index = next_input_index;
                    next_input_index += 1;
                    input_args.extend([OsString::from("-i"), path.as_os_str().to_owned()]);
                    let (width_px, height_px) = qicut_layer_dimensions(
                        &layer.visual,
                        composition.width,
                        composition.height,
                        width,
                        height,
                    );
                    let fit = qicut_object_fit_filter(
                        layer.visual.fit,
                        layer.visual.object_position,
                        width_px,
                        height_px,
                    );
                    (
                        width_px,
                        height_px,
                        format!(
                            "[{input_index}:v:0]trim=duration={duration},setpts=PTS-STARTPTS,fps={rate},{fit},setsar=1,format=rgba[qicut_layer_source_{index}]"
                        ),
                    )
                }
                QiCutLayerContent::Svg {
                    svg,
                    background_gradient,
                } => {
                    let trim_track = layer.animations.iter().find(|track| {
                        track.property == QiCutAnimatedProperty::StrokeTrimPercent
                            && !track.keyframes.is_empty()
                    });
                    let background_gradient_tracks = layer
                        .animations
                        .iter()
                        .filter(|track| {
                            matches!(
                                track.property,
                                QiCutAnimatedProperty::BackgroundGradientPosition
                                    | QiCutAnimatedProperty::BackgroundGradientSize
                                    | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                            ) && !track.keyframes.is_empty()
                        })
                        .collect::<Vec<_>>();
                    let has_animated_svg_source =
                        trim_track.is_some() || !background_gradient_tracks.is_empty();
                    let (path, width, height) = if let Some(fill) = background_gradient
                        && !background_gradient_tracks.is_empty()
                    {
                        let rendered = Builder::new()
                            .prefix(&format!("QiCut-svg-gradient-{index:04}-"))
                            .suffix(".mov")
                            .tempfile_in(workspace)?
                            .into_temp_path();
                        let (width, height) = timeout(
                            self.timeout,
                            qicut_render_svg_background_gradient_animation(
                                svg,
                                fill,
                                &background_gradient_tracks,
                                composition.duration_us,
                                frame_rate,
                                &self.ffmpeg_executable,
                                &rendered,
                            ),
                        )
                        .await
                        .map_err(|_| QiCutRenderError::Timeout {
                            timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
                        })?
                        .map_err(QiCutRenderError::Media)?;
                        let path = rendered.to_path_buf();
                        rendered_svg_layers.push(rendered);
                        (path, width, height)
                    } else if let Some(track) = trim_track {
                        let rendered = Builder::new()
                            .prefix(&format!("QiCut-svg-trim-{index:04}-"))
                            .suffix(".mov")
                            .tempfile_in(workspace)?
                            .into_temp_path();
                        let (width, height) = timeout(
                            self.timeout,
                            qicut_render_svg_trim_animation(
                                svg,
                                track,
                                composition.duration_us,
                                frame_rate,
                                &self.ffmpeg_executable,
                                &rendered,
                            ),
                        )
                        .await
                        .map_err(|_| QiCutRenderError::Timeout {
                            timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
                        })?
                        .map_err(QiCutRenderError::Media)?;
                        let path = rendered.to_path_buf();
                        rendered_svg_layers.push(rendered);
                        (path, width, height)
                    } else {
                        let path = workspace.join(format!("QiCut-static-svg-layer-{index:04}.png"));
                        let (width, height) = qicut_render_static_svg_png(svg, &path)
                            .map_err(QiCutRenderError::Media)?;
                        (path, width, height)
                    };
                    let input_index = next_input_index;
                    next_input_index += 1;
                    if !has_animated_svg_source {
                        input_args.extend([
                            OsString::from("-loop"),
                            OsString::from("1"),
                            OsString::from("-framerate"),
                            OsString::from(&rate),
                        ]);
                    }
                    input_args.extend([OsString::from("-i"), path.as_os_str().to_owned()]);
                    let (width_px, height_px) = qicut_layer_dimensions(
                        &layer.visual,
                        composition.width,
                        composition.height,
                        width,
                        height,
                    );
                    let source_filter =
                        qicut_image_layer_source_filter_graph(QiCutImageSourceFilterContext {
                            layer,
                            input_index,
                            stream_index: 0,
                            duration: &duration,
                            rate: &rate,
                            width: width_px,
                            height: height_px,
                            layer_index: index,
                        });
                    (width_px, height_px, source_filter)
                }
            };

            let source_dimensions = (source_width, source_height);
            let layer_geometry = qicut_layer_visual_geometry(
                layer,
                source_dimensions,
                composition.duration_us,
                frame_rate,
                animated_filter_stage_count,
                (composition.width, composition.height),
                QiCutRenderCustomMaskContext {
                    images: &custom_mask_images,
                    temp_dir: workspace,
                },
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
            )?);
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
        if timeline_rendered_path.is_some() {
            filter_graph.push_str(&format!(
                ";[0:a:0]apad=pad_dur={duration},atrim=duration={duration},asetpts=PTS-STARTPTS[qicut_comp_audio]"
            ));
        }

        let mut filter_file = NamedTempFile::new_in(workspace)?;
        filter_file.write_all(filter_graph.as_bytes())?;
        filter_file.as_file().sync_all()?;
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .args(["-map", "[qicut_comp_out]"]);
        if timeline_rendered_path.is_some() {
            command
                .args([
                    "-map",
                    "[qicut_comp_audio]",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "192k",
                    "-ar",
                ])
                .arg(
                    composition
                        .timeline_sequence_id
                        .as_deref()
                        .and_then(|sequence_id| {
                            project
                                .sequences
                                .iter()
                                .find(|sequence| sequence.id == sequence_id)
                        })
                        .map_or(48_000, |sequence| sequence.audio_sample_rate)
                        .to_string(),
                );
        } else {
            command.arg("-an");
        }
        if let Some(limit) = frame_limit {
            command.arg("-frames:v").arg(limit.to_string());
        }
        command
            .args(["-t"])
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

    async fn qicut_render_empty_timeline(
        &self,
        sequence: &QiCutSequence,
        duration_us: u64,
        frame_rate: QiCutRational,
        output: &Path,
    ) -> Result<(), QiCutRenderError> {
        let duration = qicut_seconds(duration_us);
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(format!(
                "color=c=black@0:s={}x{}:r={}:d={duration}",
                sequence.width,
                sequence.height,
                qicut_rate(frame_rate)
            ))
            .args(["-f", "lavfi", "-i"])
            .arg(format!(
                "anullsrc=r={}:cl=stereo",
                sequence.audio_sample_rate
            ))
            .args(["-map", "0:v:0", "-map", "1:a:0", "-t"])
            .arg(&duration)
            .args([
                "-c:v", "qtrle", "-pix_fmt", "argb", "-c:a", "aac", "-b:a", "192k", "-ar",
            ])
            .arg(sequence.audio_sample_rate.to_string())
            .arg(output)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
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

    async fn qicut_measure_audio_graph(
        &self,
        plan: &QiCutRenderPlan,
    ) -> Result<QiCutLoudnessMeasurement, QiCutRenderError> {
        let audio_file = self.qicut_render_audio_graph_to_raw(plan).await?;
        self.qicut_measure_raw_audio_file(audio_file.as_ref()).await
    }

    async fn qicut_render_audio_graph_to_raw(
        &self,
        plan: &QiCutRenderPlan,
    ) -> Result<tempfile::TempPath, QiCutRenderError> {
        let mut filter_file = NamedTempFile::new()?;
        filter_file.write_all(plan.audio_filter_graph.as_bytes())?;
        filter_file.as_file().sync_all()?;
        let audio_file = Builder::new()
            .prefix("QiCut-loudness-mix-")
            .suffix(".f32le")
            .tempfile()?;
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&plan.input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .args(["-map", "[aout]", "-t"])
            .arg(qicut_seconds(plan.render_duration_us))
            .args(["-vn", "-ar"])
            .arg(QICUT_LOUDNESS_SAMPLE_RATE.to_string())
            .args(["-ac", "2", "-c:a", "pcm_f32le", "-f", "f32le"])
            .arg(audio_file.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let result = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        if !result.status.success() {
            return Err(qicut_process_error(result.status, &result.stderr));
        }
        Ok(audio_file.into_temp_path())
    }

    async fn qicut_measure_raw_audio_file(
        &self,
        path: &Path,
    ) -> Result<QiCutLoudnessMeasurement, QiCutRenderError> {
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "info",
                "-nostats",
                "-f",
                "f32le",
                "-ar",
            ])
            .arg(QICUT_LOUDNESS_SAMPLE_RATE.to_string())
            .args(["-ac", "2", "-i"])
            .arg(path)
            .args(["-vn", "-af", "ebur128=peak=true", "-f", "null", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let result = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        if !result.status.success() {
            return Err(qicut_process_error(result.status, &result.stderr));
        }
        qicut_parse_ebur128_summary(&result.stderr)
    }

    async fn qicut_measure_loudness_file(
        &self,
        path: &Path,
    ) -> Result<QiCutLoudnessMeasurement, QiCutRenderError> {
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "info", "-nostats", "-i"])
            .arg(path)
            .args(["-vn", "-af", "ebur128=peak=true", "-f", "null", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let result = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        if !result.status.success() {
            return Err(qicut_process_error(result.status, &result.stderr));
        }
        qicut_parse_ebur128_summary(&result.stderr)
    }

    async fn qicut_export_png_sequence(
        &self,
        plan: &QiCutRenderPlan,
        output_path: &PathBuf,
        overwrite: bool,
        progress: Option<Arc<AtomicU8>>,
    ) -> Result<(), QiCutRenderError> {
        if plan.loudness_target_lufs.is_some() {
            return Err(QiCutRenderError::LoudnessWithoutAudio);
        }
        if output_path.exists() && !overwrite {
            return Err(QiCutRenderError::OutputExists(
                output_path.display().to_string(),
            ));
        }
        let total_frames =
            qicut_render_frame_count(plan.render_duration_us, plan.sequence.frame_rate)?;
        if total_frames > qicut_png_sequence_export::QICUT_PNG_SEQUENCE_MAX_FRAMES {
            return Err(QiCutRenderError::PngSequenceFrameLimit {
                requested_frames: total_frames,
            });
        }
        let output_parent = output_path
            .parent()
            .ok_or(QiCutRenderError::InvalidVideoOutput)?;
        let frame_directory = Builder::new()
            .prefix("QiCut-PNG-Frames-")
            .tempdir_in(output_parent)?;
        let archive = Builder::new()
            .prefix("QiCut-PNG-Sequence-")
            .suffix(".zip")
            .tempfile_in(output_parent)?
            .into_temp_path();
        let (_caption_files, filter_file) = qicut_prepare_filter_graph(
            &plan.caption_ass,
            plan.video_filter_graph.clone(),
            frame_directory.path(),
        )?;
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&plan.input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .args(["-map", "[vout]", "-an", "-frames:v"])
            .arg(total_frames.to_string())
            .args(["-r"])
            .arg(qicut_rate(plan.sequence.frame_rate))
            .args([
                "-c:v",
                "png",
                "-pix_fmt",
                if plan.alpha_export { "rgba" } else { "rgb24" },
                "-start_number",
                "1",
                "-f",
                "image2",
            ])
            .arg(frame_directory.path().join("QiCut-PNG-Frame-%08d.png"))
            .args(["-progress", "pipe:1", "-nostats"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn()?;
        let stdout = child.stdout.take().ok_or_else(|| {
            QiCutRenderError::Media("PNG sequence progress pipe was not available".to_owned())
        })?;
        let mut stderr = child.stderr.take().ok_or_else(|| {
            QiCutRenderError::Media("PNG sequence diagnostic pipe was not available".to_owned())
        })?;
        let duration_us = plan.render_duration_us.max(1);
        let progress_reader_state = progress.clone();
        let progress_reader = tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Some(line) = lines.next_line().await? {
                if let (Some(progress), Some(value)) = (
                    progress_reader_state.as_ref(),
                    line.strip_prefix("out_time_us=")
                        .and_then(|value| value.parse::<u64>().ok()),
                ) {
                    let percent = (u128::from(value) * 80 / u128::from(duration_us)).min(80) as u8;
                    progress.store(percent, Ordering::Release);
                }
            }
            Ok::<(), std::io::Error>(())
        });
        let stderr_reader = tokio::spawn(async move {
            let mut bytes = Vec::new();
            stderr.read_to_end(&mut bytes).await.map(|_| bytes)
        });
        let mut completed_frames = 0_u64;
        let mut completed_frame_bytes = 0_u64;
        let render_status = timeout(self.timeout, async {
            loop {
                if let Some(status) = child.try_wait()? {
                    return Ok::<_, QiCutRenderError>(status);
                }
                let observed_bytes = qicut_png_sequence_export::qicut_observed_png_sequence_bytes(
                    frame_directory.path(),
                    total_frames,
                    &mut completed_frames,
                    &mut completed_frame_bytes,
                )
                .map_err(QiCutRenderError::PngSequenceArchive)?;
                if observed_bytes > qicut_png_sequence_export::QICUT_PNG_SEQUENCE_MAX_ARCHIVE_BYTES
                {
                    return Err(QiCutRenderError::PngSequenceArchive(format!(
                        "PNG sequence exceeds the {} byte archive limit",
                        qicut_png_sequence_export::QICUT_PNG_SEQUENCE_MAX_ARCHIVE_BYTES
                    )));
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
        let status = match render_status {
            Ok(Ok(status)) => status,
            Ok(Err(error)) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                let _ = progress_reader.await;
                let _ = stderr_reader.await;
                return Err(error);
            }
            Err(_) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                let _ = progress_reader.await;
                let _ = stderr_reader.await;
                return Err(QiCutRenderError::Timeout {
                    timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
                });
            }
        };
        progress_reader
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))??;
        let stderr = stderr_reader
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))??;
        if !status.success() {
            return Err(qicut_process_error(status, &stderr));
        }

        let frames =
            qicut_png_sequence_export::qicut_collect_png_sequence_frames(frame_directory.path())
                .map_err(QiCutRenderError::PngSequenceArchive)?;
        if frames.len() as u64 != total_frames {
            return Err(QiCutRenderError::Media(format!(
                "PNG sequence produced {} frames; expected {total_frames}",
                frames.len()
            )));
        }
        let archive = tokio::task::spawn_blocking({
            let progress = progress.clone();
            move || {
                qicut_png_sequence_export::qicut_package_png_sequence(
                    &frames,
                    &archive,
                    progress.as_deref(),
                )
                .map(|_| archive)
            }
        })
        .await
        .map_err(|error| QiCutRenderError::Media(error.to_string()))?
        .map_err(QiCutRenderError::PngSequenceArchive)?;
        if overwrite {
            archive
                .persist(output_path)
                .map_err(|error| QiCutRenderError::Io(error.error))?;
        } else {
            archive.persist_noclobber(output_path).map_err(|error| {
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

    async fn qicut_export_with_audio_bus(
        &self,
        context: QiCutRenderAudioBusExportContext<'_>,
    ) -> Result<Option<(QiCutLoudnessMeasurement, QiCutLoudnessMeasurement)>, QiCutRenderError>
    {
        let QiCutRenderAudioBusExportContext {
            store,
            project,
            sequence_id,
            plan,
            output_path,
            overwrite,
            progress,
            checkpoint_directory,
        } = context;
        if plan.render_options.video_codec == QiCutRenderVideoCodec::Png {
            return Err(QiCutRenderError::Media(
                "PNG frame sequences are exported through the dedicated sequence path".to_owned(),
            ));
        }
        if output_path.exists() && !overwrite {
            return Err(QiCutRenderError::OutputExists(
                output_path.display().to_string(),
            ));
        }
        let requested_target = plan.loudness_target_lufs;
        let extension = output_path
            .extension()
            .and_then(|value| value.to_str())
            .ok_or(QiCutRenderError::InvalidVideoOutput)?;
        let output_parent = output_path
            .parent()
            .ok_or(QiCutRenderError::InvalidVideoOutput)?;
        let staged_output = Builder::new()
            .prefix("QiCut-loudness-export-")
            .suffix(&format!(".{extension}"))
            .tempfile_in(output_parent)?
            .into_temp_path();
        if plan.render_options.include_audio == Some(false) {
            let staged_path = staged_output.to_path_buf();
            if let Some(checkpoint_directory) = checkpoint_directory {
                self.qicut_render_video_with_checkpoints(QiCutRenderCheckpointExportContext {
                    store,
                    project,
                    sequence_id,
                    plan,
                    checkpoint_directory,
                    video_output_path: &staged_path,
                    progress: progress.clone(),
                })
                .await?;
            } else {
                self.qicut_run_internal(
                    plan,
                    &staged_path,
                    true,
                    None,
                    progress.clone(),
                    QiCutRenderPassOptions {
                        video_only: true,
                        progress_range: (0, 99),
                        frame_limit: None,
                    },
                )
                .await?;
            }
            if overwrite {
                staged_output
                    .persist(output_path)
                    .map_err(|error| QiCutRenderError::Io(error.error))?;
            } else {
                staged_output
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
            if let Some(checkpoint_directory) = checkpoint_directory {
                qicut_clear_render_checkpoint_files(checkpoint_directory);
            }
            return Ok(None);
        }
        let raw_mix = self.qicut_render_audio_graph_to_raw(plan).await?;
        let before = if requested_target.is_some() {
            Some(self.qicut_measure_raw_audio_file(raw_mix.as_ref()).await?)
        } else {
            None
        };
        let video_only = Builder::new()
            .prefix("QiCut-loudness-video-")
            .suffix(&format!(".{extension}"))
            .tempfile_in(output_parent)?
            .into_temp_path();
        let video_only_path = video_only.to_path_buf();
        if let Some(checkpoint_directory) = checkpoint_directory {
            self.qicut_render_video_with_checkpoints(QiCutRenderCheckpointExportContext {
                store,
                project,
                sequence_id,
                plan,
                checkpoint_directory,
                video_output_path: &video_only_path,
                progress: progress.clone(),
            })
            .await?;
        } else {
            self.qicut_run_internal(
                plan,
                &video_only_path,
                true,
                None,
                progress.clone(),
                QiCutRenderPassOptions {
                    video_only: true,
                    progress_range: (0, 50),
                    frame_limit: None,
                },
            )
            .await?;
        }

        let mut gain_db = requested_target
            .zip(before.and_then(|measurement| measurement.integrated_lufs))
            .map_or(0.0, |(target, integrated_lufs)| target - integrated_lufs);
        let mut ceiling_db = -2.0;
        let mut after = None;
        let pass_count = if requested_target.is_some() { 3 } else { 1 };

        for pass in 0..pass_count {
            if let Some(progress) = &progress {
                progress.store(55 + pass * 14, Ordering::Release);
            }
            let processed_audio = Builder::new()
                .prefix("QiCut-loudness-limited-")
                .suffix(".f32le")
                .tempfile()?
                .into_temp_path();
            let raw_mix_path = raw_mix.to_path_buf();
            let processed_audio_path = processed_audio.to_path_buf();
            tokio::task::spawn_blocking(move || {
                qicut_process_f32le_file(&raw_mix_path, &processed_audio_path, gain_db, ceiling_db)
            })
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))??;

            let measurement = self
                .qicut_mux_loudness_audio(
                    &video_only,
                    &processed_audio,
                    &staged_output.to_path_buf(),
                    plan.render_options.video_codec,
                    plan.render_duration_us,
                    requested_target.is_some(),
                )
                .await?;
            after = Some(measurement);
            if let Some(progress) = &progress {
                progress.store(55 + (pass + 1) * 14, Ordering::Release);
            }
            let Some(target) = requested_target else {
                break;
            };
            let before_measurement = before.ok_or_else(|| {
                QiCutRenderError::Media(
                    "loudness-target export did not measure its source mix".to_owned(),
                )
            })?;
            let encoded_measurement = measurement.ok_or_else(|| {
                QiCutRenderError::Media(
                    "loudness-target export did not measure its encoded audio output".to_owned(),
                )
            })?;
            if before_measurement.integrated_lufs.is_none()
                || qicut_loudness_measurement_meets_target(encoded_measurement, target)
                || pass + 1 == pass_count
            {
                break;
            }
            if let Some(integrated_lufs) = encoded_measurement.integrated_lufs {
                gain_db += target - integrated_lufs;
            }
            if let Some(true_peak_dbfs) = encoded_measurement.true_peak_dbfs
                && true_peak_dbfs > -1.0
            {
                ceiling_db -= true_peak_dbfs + 1.0 + 0.1;
            }
        }

        let loudness_report = match (requested_target, before, after) {
            (Some(_), Some(before), Some(Some(after))) => Some((before, after)),
            (Some(_), _, _) => {
                return Err(QiCutRenderError::Media(
                    "loudness export completed without an encoded measurement".to_owned(),
                ));
            }
            (None, _, _) => None,
        };
        if overwrite {
            staged_output
                .persist(output_path)
                .map_err(|error| QiCutRenderError::Io(error.error))?;
        } else {
            staged_output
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
        if let Some(checkpoint_directory) = checkpoint_directory {
            qicut_clear_render_checkpoint_files(checkpoint_directory);
        }
        Ok(loudness_report)
    }

    async fn qicut_render_video_with_checkpoints(
        &self,
        context: QiCutRenderCheckpointExportContext<'_>,
    ) -> Result<(), QiCutRenderError> {
        let QiCutRenderCheckpointExportContext {
            store,
            project,
            sequence_id,
            plan,
            checkpoint_directory,
            video_output_path,
            progress,
        } = context;
        qicut_prepare_render_checkpoint_directory(checkpoint_directory)?;
        let total_frames =
            qicut_render_frame_count(plan.render_duration_us, plan.sequence.frame_rate)?;
        let frames_per_chunk = qicut_render_checkpoint_frames_per_chunk(plan.sequence.frame_rate)?;
        let chunk_count = total_frames.div_ceil(frames_per_chunk);
        if chunk_count > 100_000 {
            return Err(QiCutRenderError::Media(
                "render checkpoint count exceeds the 100000 chunk limit".to_owned(),
            ));
        }
        let fingerprint =
            qicut_render_checkpoint_fingerprint(store, project, plan, &self.ffmpeg_executable)?;
        let extension = plan
            .render_options
            .video_codec
            .output_extension(plan.alpha_export);
        let manifest_path = checkpoint_directory.join("QiCut-Render-Checkpoint.json");
        let mut manifest = qicut_load_render_checkpoint_manifest(
            checkpoint_directory,
            &manifest_path,
            &fingerprint,
            total_frames,
            frames_per_chunk,
            extension,
        )?;
        qicut_save_render_checkpoint_manifest(checkpoint_directory, &manifest_path, &manifest)?;
        let mut valid_chunks = HashMap::new();
        let mut completed_frames = 0_u64;
        for chunk in &manifest.chunks {
            let chunk_path = checkpoint_directory.join(&chunk.file_name);
            let Some((file_size, sha256)) = qicut_render_file_digest(chunk_path.clone()).await?
            else {
                continue;
            };
            if file_size == chunk.file_size && sha256 == chunk.sha256 {
                completed_frames = completed_frames.saturating_add(chunk.frame_count);
                valid_chunks.insert(chunk.index, chunk.clone());
            }
        }
        manifest.chunks = valid_chunks.values().cloned().collect();
        manifest.chunks.sort_by_key(|chunk| chunk.index);
        qicut_save_render_checkpoint_manifest(checkpoint_directory, &manifest_path, &manifest)?;
        if let Some(progress) = &progress {
            progress.store(
                (u128::from(completed_frames) * 50 / u128::from(total_frames)) as u8,
                Ordering::Release,
            );
        }
        let render_start_us = plan.render_start_us;
        for index in 0..chunk_count {
            if valid_chunks.contains_key(&index) {
                continue;
            }
            let first_frame = index.saturating_mul(frames_per_chunk);
            let frame_count = frames_per_chunk.min(total_frames.saturating_sub(first_frame));
            let start_offset_us =
                qicut_render_frame_offset_us(first_frame, plan.sequence.frame_rate)?;
            let end_offset_us = qicut_render_frame_offset_us(
                first_frame.saturating_add(frame_count),
                plan.sequence.frame_rate,
            )?
            .min(plan.render_duration_us);
            let chunk_start_us = render_start_us
                .checked_add(start_offset_us)
                .ok_or_else(|| QiCutRenderError::Media("render chunk start overflow".to_owned()))?;
            let chunk_end_us = render_start_us
                .checked_add(end_offset_us)
                .ok_or_else(|| QiCutRenderError::Media("render chunk end overflow".to_owned()))?;
            if chunk_end_us <= chunk_start_us {
                return Err(QiCutRenderError::Media(
                    "render chunk has no representable timeline duration".to_owned(),
                ));
            }
            let mut options = plan.render_options;
            options.from_us = Some(chunk_start_us);
            options.to_us = Some(chunk_end_us);
            let chunk_plan = self
                .qicut_build_plan(store, project, sequence_id, options, false)
                .await?;
            let file_name = qicut_render_checkpoint_chunk_name(index, extension);
            let chunk_path = checkpoint_directory.join(&file_name);
            qicut_prepare_render_checkpoint_chunk_output(&chunk_path)?;
            let progress_start =
                (u128::from(completed_frames) * 50 / u128::from(total_frames)) as u8;
            let progress_end = (u128::from(completed_frames.saturating_add(frame_count)) * 50
                / u128::from(total_frames)) as u8;
            self.qicut_run_internal(
                &chunk_plan,
                &chunk_path,
                true,
                None,
                progress.clone(),
                QiCutRenderPassOptions {
                    video_only: true,
                    progress_range: (progress_start, progress_end),
                    frame_limit: Some(frame_count),
                },
            )
            .await?;
            let (file_size, sha256) =
                qicut_render_file_digest(chunk_path).await?.ok_or_else(|| {
                    QiCutRenderError::Media("completed render chunk is missing".to_owned())
                })?;
            let checkpoint_chunk = QiCutRenderCheckpointChunk {
                index,
                first_frame,
                frame_count,
                file_name,
                file_size,
                sha256,
            };
            manifest.chunks.retain(|chunk| chunk.index != index);
            manifest.chunks.push(checkpoint_chunk.clone());
            manifest.chunks.sort_by_key(|chunk| chunk.index);
            valid_chunks.insert(index, checkpoint_chunk);
            qicut_save_render_checkpoint_manifest(checkpoint_directory, &manifest_path, &manifest)?;
            completed_frames = completed_frames.saturating_add(frame_count);
            if let Some(progress) = &progress {
                progress.store(progress_end, Ordering::Release);
            }
        }
        if u64::try_from(valid_chunks.len()).unwrap_or(u64::MAX) != chunk_count {
            return Err(QiCutRenderError::Media(
                "render checkpoint does not contain every required chunk".to_owned(),
            ));
        }
        self.qicut_concat_render_chunks(
            checkpoint_directory,
            &manifest.chunks,
            extension,
            video_output_path,
        )
        .await?;
        if let Some(progress) = progress {
            progress.store(50, Ordering::Release);
        }
        Ok(())
    }

    async fn qicut_concat_render_chunks(
        &self,
        checkpoint_directory: &Path,
        chunks: &[QiCutRenderCheckpointChunk],
        extension: &str,
        output_path: &Path,
    ) -> Result<(), QiCutRenderError> {
        let mut ordered_chunks = chunks.iter().collect::<Vec<_>>();
        ordered_chunks.sort_by_key(|chunk| chunk.index);
        let mut concat_list = Builder::new()
            .prefix("QiCut-Render-Concat-")
            .suffix(".ffconcat")
            .tempfile_in(checkpoint_directory)?;
        concat_list.write_all(b"ffconcat version 1.0\n")?;
        for chunk in ordered_chunks {
            if chunk.file_name != qicut_render_checkpoint_chunk_name(chunk.index, extension) {
                return Err(QiCutRenderError::Media(
                    "render checkpoint contains an unsafe chunk filename".to_owned(),
                ));
            }
            writeln!(concat_list, "file {}", chunk.file_name)?;
        }
        concat_list.as_file().sync_all()?;
        let output_temp = Builder::new()
            .prefix("QiCut-render-concat-")
            .suffix(&format!(".{extension}"))
            .tempfile_in(
                output_path
                    .parent()
                    .ok_or(QiCutRenderError::InvalidVideoOutput)?,
            )?
            .into_temp_path();
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "concat",
                "-safe",
                "1",
                "-i",
            ])
            .arg(concat_list.path())
            .args(["-map", "0:v:0", "-an", "-c:v", "copy"]);
        if !extension.eq_ignore_ascii_case("webm") {
            command.args(["-movflags", "+faststart"]);
        }
        command
            .arg(&output_temp)
            .current_dir(checkpoint_directory)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let result = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        if !result.status.success() {
            return Err(qicut_process_error(result.status, &result.stderr));
        }
        output_temp
            .persist(output_path)
            .map_err(|error| QiCutRenderError::Io(error.error))?;
        Ok(())
    }

    async fn qicut_mux_loudness_audio(
        &self,
        video_path: &Path,
        pcm_path: &Path,
        output_path: &PathBuf,
        codec: QiCutRenderVideoCodec,
        duration_us: u64,
        measure_loudness: bool,
    ) -> Result<Option<QiCutLoudnessMeasurement>, QiCutRenderError> {
        let extension = output_path
            .extension()
            .and_then(|value| value.to_str())
            .ok_or(QiCutRenderError::InvalidVideoOutput)?;
        let output_temp = Builder::new()
            .prefix("QiCut-loudness-mux-")
            .suffix(&format!(".{extension}"))
            .tempfile_in(
                output_path
                    .parent()
                    .ok_or(QiCutRenderError::InvalidVideoOutput)?,
            )?;
        let output_temp_path = output_temp.into_temp_path();
        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(video_path)
            .args(["-f", "f32le", "-ar"])
            .arg(QICUT_LOUDNESS_SAMPLE_RATE.to_string())
            .args(["-ac", "2", "-i"])
            .arg(pcm_path)
            .args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy", "-c:a"]);
        let audio_encoder = match codec {
            QiCutRenderVideoCodec::Prores422Hq | QiCutRenderVideoCodec::Prores4444 => "pcm_s16le",
            QiCutRenderVideoCodec::Vp9 => "libopus",
            QiCutRenderVideoCodec::H264 | QiCutRenderVideoCodec::H265 => "aac",
            QiCutRenderVideoCodec::Png => {
                return Err(QiCutRenderError::Media(
                    "PNG frame sequences do not contain audio".to_owned(),
                ));
            }
        };
        command.arg(audio_encoder);
        match codec {
            QiCutRenderVideoCodec::Prores422Hq | QiCutRenderVideoCodec::Prores4444 => {}
            QiCutRenderVideoCodec::Vp9 => {
                command.args(["-b:a", "160k"]);
            }
            QiCutRenderVideoCodec::H264 | QiCutRenderVideoCodec::H265 => {
                command.args(["-b:a", "192k"]);
            }
            QiCutRenderVideoCodec::Png => {
                return Err(QiCutRenderError::Media(
                    "PNG frame sequences do not contain audio".to_owned(),
                ));
            }
        }
        command
            .args(["-ar", "48000", "-t"])
            .arg(qicut_seconds(duration_us));
        if !extension.eq_ignore_ascii_case("webm") {
            command.args(["-movflags", "+faststart"]);
        }
        command
            .arg(&output_temp_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let result = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        if !result.status.success() {
            return Err(qicut_process_error(result.status, &result.stderr));
        }
        let measurement = if measure_loudness {
            Some(self.qicut_measure_loudness_file(&output_temp_path).await?)
        } else {
            None
        };
        output_temp_path
            .persist(output_path)
            .map_err(|error| QiCutRenderError::Io(error.error))?;
        Ok(measurement)
    }

    async fn qicut_run(
        &self,
        plan: &QiCutRenderPlan,
        output_path: &PathBuf,
        overwrite: bool,
        preview_time_us: Option<u64>,
        progress: Option<Arc<AtomicU8>>,
    ) -> Result<Option<QiCutLoudnessMeasurement>, QiCutRenderError> {
        let result = self
            .qicut_run_internal(
                plan,
                output_path,
                overwrite,
                preview_time_us,
                progress.clone(),
                QiCutRenderPassOptions {
                    video_only: false,
                    progress_range: (0, 99),
                    frame_limit: None,
                },
            )
            .await?;
        if let Some(progress) = progress {
            progress.store(100, Ordering::Release);
        }
        Ok(result)
    }

    async fn qicut_run_internal(
        &self,
        plan: &QiCutRenderPlan,
        output_path: &PathBuf,
        overwrite: bool,
        preview_time_us: Option<u64>,
        progress: Option<Arc<AtomicU8>>,
        pass_options: QiCutRenderPassOptions,
    ) -> Result<Option<QiCutLoudnessMeasurement>, QiCutRenderError> {
        if plan.render_options.video_codec == QiCutRenderVideoCodec::Png {
            return Err(QiCutRenderError::Media(
                "PNG frame sequences are exported through the dedicated sequence path".to_owned(),
            ));
        }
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
        let include_audio = !pass_options.video_only
            && preview_time_us.is_none()
            && plan.render_options.include_audio.unwrap_or(true);
        let base_filter_graph = if !include_audio {
            plan.video_filter_graph.clone()
        } else {
            plan.filter_graph.clone()
        };
        let output_parent = output_path
            .parent()
            .ok_or(QiCutRenderError::InvalidVideoOutput)?;
        let (caption_files, filter_file) =
            qicut_prepare_filter_graph(&plan.caption_ass, base_filter_graph, output_parent)?;

        let mut command = qicut_media::qicut_media_command(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&plan.input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .arg("-map")
            .arg("[vout]");
        if include_audio {
            command.arg("-map").arg("[aout]");
        }
        if !caption_files.is_empty() {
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
            if plan.alpha_export {
                command.args(["-pix_fmt", "rgba"]);
            }
        } else {
            if let Some(frame_limit) = pass_options.frame_limit {
                command.args(["-frames:v"]).arg(frame_limit.to_string());
            } else {
                command
                    .arg("-t")
                    .arg(qicut_seconds(plan.render_duration_us));
            }
            command
                .args(["-r"])
                .arg(qicut_rate(plan.sequence.frame_rate));
            let codec = plan.render_options.video_codec;
            if plan.alpha_export && codec == QiCutRenderVideoCodec::H264 {
                command.args(["-c:v", "qtrle", "-pix_fmt", "argb"]);
            } else if codec == QiCutRenderVideoCodec::Prores422Hq {
                command.args([
                    "-c:v",
                    "prores_ks",
                    "-profile:v",
                    "3",
                    "-vendor",
                    "apl0",
                    "-pix_fmt",
                    "yuv422p10le",
                ]);
            } else if codec == QiCutRenderVideoCodec::Prores4444 {
                command.args(["-c:v", "prores_ks", "-profile:v", "4", "-vendor", "apl0"]);
                command.args([
                    "-pix_fmt",
                    if plan.alpha_export {
                        "yuva444p10le"
                    } else {
                        "yuv444p10le"
                    },
                ]);
            } else if codec == QiCutRenderVideoCodec::Vp9 {
                command.args(["-c:v", "libvpx-vp9", "-row-mt", "1"]);
                if plan.alpha_export {
                    command.args(["-auto-alt-ref", "0"]);
                }
                if let Some(bitrate) = plan.render_options.bitrate {
                    let maxrate = plan
                        .render_options
                        .maxrate
                        .unwrap_or_else(|| bitrate.saturating_add(bitrate / 5));
                    command
                        .args(["-b:v"])
                        .arg(bitrate.to_string())
                        .arg("-maxrate")
                        .arg(maxrate.to_string())
                        .arg("-bufsize")
                        .arg(bitrate.to_string());
                } else {
                    let quality = plan.render_options.quality.unwrap_or_default();
                    command
                        .args(["-b:v", "0", "-crf"])
                        .arg(quality.crf(codec).to_string());
                }
                command
                    .args([
                        "-pix_fmt",
                        if plan.alpha_export {
                            "yuva420p"
                        } else {
                            "yuv420p"
                        },
                    ])
                    .args([
                        "-colorspace",
                        "bt709",
                        "-color_primaries",
                        "bt709",
                        "-color_trc",
                        "bt709",
                        "-color_range",
                        "tv",
                    ]);
            } else {
                command.args(["-c:v", codec.ffmpeg_encoder()]);
                if codec.requires_hvc1_tag() {
                    command.args(["-tag:v", "hvc1"]);
                }
                if let Some(bitrate) = plan.render_options.bitrate {
                    let maxrate = plan
                        .render_options
                        .maxrate
                        .unwrap_or_else(|| bitrate.saturating_add(bitrate / 5));
                    command
                        .args(["-preset", "medium", "-b:v"])
                        .arg(bitrate.to_string())
                        .arg("-maxrate")
                        .arg(maxrate.to_string())
                        .arg("-bufsize")
                        .arg(bitrate.to_string());
                } else {
                    let quality = plan.render_options.quality.unwrap_or_default();
                    command
                        .arg("-preset")
                        .arg(quality.encoder_preset())
                        .arg("-crf")
                        .arg(quality.crf(codec).to_string());
                }
                command.args(["-pix_fmt", "yuv420p"]);
            }
            if include_audio {
                match codec {
                    QiCutRenderVideoCodec::Prores422Hq | QiCutRenderVideoCodec::Prores4444 => {
                        command.args(["-c:a", "pcm_s16le", "-ar"]);
                    }
                    QiCutRenderVideoCodec::Vp9 => {
                        command.args(["-c:a", "libopus", "-b:a", "160k", "-ar"]);
                    }
                    QiCutRenderVideoCodec::H264 | QiCutRenderVideoCodec::H265 => {
                        command.args(["-c:a", "aac", "-b:a", "192k", "-ar"]);
                    }
                    QiCutRenderVideoCodec::Png => {
                        return Err(QiCutRenderError::Media(
                            "PNG frame sequences do not contain audio".to_owned(),
                        ));
                    }
                }
                command.arg(plan.sequence.audio_sample_rate.to_string());
            } else {
                command.arg("-an");
            }
            if !extension.eq_ignore_ascii_case("webm") {
                command.args(["-movflags", "+faststart"]);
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
                    let local_percent = (u128::from(value) * 99
                        / u128::from(render_duration_us.max(1)))
                    .min(99) as u8;
                    let span = pass_options
                        .progress_range
                        .1
                        .saturating_sub(pass_options.progress_range.0);
                    let percent = pass_options
                        .progress_range
                        .0
                        .saturating_add((u16::from(local_percent) * u16::from(span) / 99) as u8);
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

        let loudness_after = if plan.loudness_target_lufs.is_some() && !pass_options.video_only {
            Some(self.qicut_measure_loudness_file(&output_temp_path).await?)
        } else {
            None
        };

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
        Ok(loudness_after)
    }

    fn qicut_result(
        &self,
        project: &QiCutProject,
        plan: &QiCutRenderPlan,
        output_relative_path: &str,
        loudness_measurements: Option<(QiCutLoudnessMeasurement, QiCutLoudnessMeasurement)>,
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
            video_codec: plan.render_options.video_codec,
            loudness: plan.loudness_target_lufs.zip(loudness_measurements).map(
                |(target_lufs, (before, after))| QiCutRenderLoudness {
                    target_lufs,
                    before,
                    after,
                    within_target: after
                        .integrated_lufs
                        .is_some_and(|value| (value - target_lufs).abs() <= 0.5)
                        && after.true_peak_dbfs.is_some_and(|peak| peak <= -1.0),
                },
            ),
        }
    }
}

fn qicut_sample_color_point(
    image: &image::RgbaImage,
    x_percent: f64,
    y_percent: f64,
) -> Result<([f64; 3], u32), String> {
    if image.width() == 0 || image.height() == 0 {
        return Err("white-balance point frame is empty".to_owned());
    }
    let center_x = (x_percent / 100.0 * f64::from(image.width() - 1)).round() as u32;
    let center_y = (y_percent / 100.0 * f64::from(image.height() - 1)).round() as u32;
    let left = center_x.saturating_sub(3);
    let top = center_y.saturating_sub(3);
    let right = center_x.saturating_add(3).min(image.width() - 1);
    let bottom = center_y.saturating_add(3).min(image.height() - 1);
    let mut total = [0.0_f64; 3];
    let mut pixels = 0_u32;
    for y in top..=bottom {
        for x in left..=right {
            let pixel = image.get_pixel(x, y).0;
            if pixel[3] == 0 {
                continue;
            }
            for channel in 0..3 {
                total[channel] += f64::from(pixel[channel]) / 255.0;
            }
            pixels += 1;
        }
    }
    if pixels == 0 {
        return Err("white-balance point contains no visible pixels".to_owned());
    }
    Ok((total.map(|value| value / f64::from(pixels)), pixels))
}

fn qicut_render_frame_count(
    duration_us: u64,
    frame_rate: QiCutRational,
) -> Result<u64, QiCutRenderError> {
    if duration_us == 0 || frame_rate.numerator == 0 || frame_rate.denominator == 0 {
        return Err(QiCutRenderError::Media(
            "render checkpoint needs a positive duration and frame rate".to_owned(),
        ));
    }
    let numerator = u128::from(duration_us)
        .checked_mul(u128::from(frame_rate.numerator))
        .ok_or_else(|| QiCutRenderError::Media("render frame count overflow".to_owned()))?;
    let denominator = 1_000_000_u128 * u128::from(frame_rate.denominator);
    let frame_count = numerator.div_ceil(denominator);
    u64::try_from(frame_count)
        .map_err(|_| QiCutRenderError::Media("render frame count overflow".to_owned()))
}

fn qicut_render_frame_offset_us(
    frame_index: u64,
    frame_rate: QiCutRational,
) -> Result<u64, QiCutRenderError> {
    if frame_rate.numerator == 0 || frame_rate.denominator == 0 {
        return Err(QiCutRenderError::Media(
            "render checkpoint has an invalid frame rate".to_owned(),
        ));
    }
    let numerator = u128::from(frame_index)
        .checked_mul(1_000_000)
        .and_then(|value| value.checked_mul(u128::from(frame_rate.denominator)))
        .ok_or_else(|| QiCutRenderError::Media("render frame offset overflow".to_owned()))?;
    let rounded = numerator
        .checked_add(u128::from(frame_rate.numerator / 2))
        .ok_or_else(|| QiCutRenderError::Media("render frame offset overflow".to_owned()))?
        / u128::from(frame_rate.numerator);
    u64::try_from(rounded)
        .map_err(|_| QiCutRenderError::Media("render frame offset overflow".to_owned()))
}

fn qicut_render_checkpoint_frames_per_chunk(
    frame_rate: QiCutRational,
) -> Result<u64, QiCutRenderError> {
    if frame_rate.numerator == 0 || frame_rate.denominator == 0 {
        return Err(QiCutRenderError::Media(
            "render checkpoint has an invalid frame rate".to_owned(),
        ));
    }
    let numerator = u128::from(frame_rate.numerator)
        .checked_mul(u128::from(QICUT_RENDER_CHECKPOINT_CHUNK_SECONDS))
        .ok_or_else(|| QiCutRenderError::Media("render chunk size overflow".to_owned()))?;
    let rounded = numerator
        .checked_add(u128::from(frame_rate.denominator / 2))
        .ok_or_else(|| QiCutRenderError::Media("render chunk size overflow".to_owned()))?
        / u128::from(frame_rate.denominator);
    u64::try_from(rounded.max(1))
        .map_err(|_| QiCutRenderError::Media("render chunk size overflow".to_owned()))
}

fn qicut_render_checkpoint_chunk_name(index: u64, extension: &str) -> String {
    format!("QiCut-Render-Chunk-{index:08}.{extension}")
}

fn qicut_prepare_render_checkpoint_directory(path: &Path) -> Result<(), QiCutRenderError> {
    if !path.is_absolute() {
        return Err(QiCutRenderError::Media(
            "render checkpoint directory must be absolute".to_owned(),
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        QiCutRenderError::Media("render checkpoint directory has no parent".to_owned())
    })?;
    if parent.exists() && qicut_render_path_is_link_or_reparse(parent)? {
        return Err(QiCutRenderError::Media(
            "render checkpoint parent cannot be a link or reparse point".to_owned(),
        ));
    }
    fs::create_dir_all(parent)?;
    if qicut_render_path_is_link_or_reparse(parent)? {
        return Err(QiCutRenderError::Media(
            "render checkpoint parent cannot be a link or reparse point".to_owned(),
        ));
    }
    if path.exists() && qicut_render_path_is_link_or_reparse(path)? {
        return Err(QiCutRenderError::Media(
            "render checkpoint directory cannot be a link or reparse point".to_owned(),
        ));
    }
    fs::create_dir_all(path)?;
    if qicut_render_path_is_link_or_reparse(path)? {
        return Err(QiCutRenderError::Media(
            "render checkpoint directory cannot be a link or reparse point".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_render_path_is_link_or_reparse(path: &Path) -> Result<bool, QiCutRenderError> {
    let metadata = fs::symlink_metadata(path)?;
    let is_link = metadata.file_type().is_symlink();
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Ok(is_link || metadata.file_attributes() & 0x400 != 0)
    }
    #[cfg(not(windows))]
    {
        Ok(is_link)
    }
}

fn qicut_load_render_checkpoint_manifest(
    directory: &Path,
    manifest_path: &Path,
    fingerprint: &str,
    total_frames: u64,
    frames_per_chunk: u64,
    extension: &str,
) -> Result<QiCutRenderCheckpointManifest, QiCutRenderError> {
    qicut_cleanup_render_checkpoint_temporary_files(directory);
    let mut manifest = None;
    if manifest_path.exists() {
        if qicut_render_path_is_link_or_reparse(manifest_path)? {
            return Err(QiCutRenderError::Media(
                "render checkpoint manifest cannot be a link or reparse point".to_owned(),
            ));
        }
        let metadata = fs::metadata(manifest_path)?;
        if metadata.len() <= QICUT_RENDER_CHECKPOINT_MANIFEST_LIMIT {
            let bytes = fs::read(manifest_path)?;
            manifest = serde_json::from_slice::<QiCutRenderCheckpointManifest>(&bytes).ok();
        }
    }
    let chunk_count = total_frames.div_ceil(frames_per_chunk);
    let Some(manifest) = manifest else {
        return Ok(QiCutRenderCheckpointManifest {
            schema_version: QICUT_RENDER_CHECKPOINT_SCHEMA_VERSION,
            fingerprint: fingerprint.to_owned(),
            total_frames,
            frames_per_chunk,
            chunks: Vec::new(),
        });
    };
    let mut manifest = manifest;
    if manifest.schema_version != QICUT_RENDER_CHECKPOINT_SCHEMA_VERSION
        || manifest.fingerprint != fingerprint
        || manifest.total_frames != total_frames
        || manifest.frames_per_chunk != frames_per_chunk
        || manifest.chunks.len() > 100_000
    {
        qicut_clear_render_checkpoint_files(directory);
        qicut_prepare_render_checkpoint_directory(directory)?;
        return Ok(QiCutRenderCheckpointManifest {
            schema_version: QICUT_RENDER_CHECKPOINT_SCHEMA_VERSION,
            fingerprint: fingerprint.to_owned(),
            total_frames,
            frames_per_chunk,
            chunks: Vec::new(),
        });
    }
    let mut seen = HashSet::new();
    manifest.chunks.retain(|chunk| {
        if chunk.index >= chunk_count || !seen.insert(chunk.index) {
            return false;
        }
        let first_frame = chunk.index.saturating_mul(frames_per_chunk);
        let frame_count = frames_per_chunk.min(total_frames.saturating_sub(first_frame));
        chunk.first_frame == first_frame
            && chunk.frame_count == frame_count
            && chunk.file_name == qicut_render_checkpoint_chunk_name(chunk.index, extension)
            && chunk.file_size > 0
            && chunk.sha256.len() == 64
            && chunk.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    Ok(manifest)
}

fn qicut_save_render_checkpoint_manifest(
    directory: &Path,
    manifest_path: &Path,
    manifest: &QiCutRenderCheckpointManifest,
) -> Result<(), QiCutRenderError> {
    if manifest_path.exists() && qicut_render_path_is_link_or_reparse(manifest_path)? {
        return Err(QiCutRenderError::Media(
            "render checkpoint manifest cannot be a link or reparse point".to_owned(),
        ));
    }
    let bytes =
        serde_json::to_vec(manifest).map_err(|error| QiCutRenderError::Media(error.to_string()))?;
    if bytes.len() as u64 > QICUT_RENDER_CHECKPOINT_MANIFEST_LIMIT {
        return Err(QiCutRenderError::Media(
            "render checkpoint manifest exceeds its 16 MiB limit".to_owned(),
        ));
    }
    let mut temporary = Builder::new()
        .prefix("QiCut-Render-Checkpoint-")
        .suffix(".tmp")
        .tempfile_in(directory)?;
    temporary.write_all(&bytes)?;
    temporary.as_file().sync_all()?;
    temporary
        .into_temp_path()
        .persist(manifest_path)
        .map_err(|error| QiCutRenderError::Io(error.error))?;
    Ok(())
}

fn qicut_clear_render_checkpoint_files(directory: &Path) {
    if qicut_render_path_is_link_or_reparse(directory).unwrap_or(true) {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_manifest = name == "QiCut-Render-Checkpoint.json";
        let is_chunk = name
            .strip_prefix("QiCut-Render-Chunk-")
            .and_then(|value| value.rsplit_once('.'))
            .is_some_and(|(digits, extension)| {
                !digits.is_empty()
                    && digits.len() <= 8
                    && digits.bytes().all(|byte| byte.is_ascii_digit())
                    && matches!(extension, "mp4" | "mov")
            });
        let is_temporary = qicut_is_render_checkpoint_temporary_filename(&name);
        if is_manifest || is_chunk || is_temporary {
            let _ = fs::remove_file(path);
        }
    }
    let _ = fs::remove_dir(directory);
}

fn qicut_cleanup_render_checkpoint_temporary_files(directory: &Path) {
    if qicut_render_path_is_link_or_reparse(directory).unwrap_or(true) {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if qicut_is_render_checkpoint_temporary_filename(&name) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn qicut_is_render_checkpoint_temporary_filename(name: &str) -> bool {
    (name.starts_with("QiCut-render-")
        && matches!(
            Path::new(name).extension().and_then(|value| value.to_str()),
            Some("mp4" | "mov")
        ))
        || (name.starts_with("QiCut-Render-Checkpoint-") && name.ends_with(".tmp"))
        || (name.starts_with("QiCut-Render-Concat-") && name.ends_with(".ffconcat"))
}

fn qicut_render_checkpoint_fingerprint(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    plan: &QiCutRenderPlan,
    ffmpeg_executable: &Path,
) -> Result<String, QiCutRenderError> {
    let mut hasher = Sha256::new();
    hasher.update(b"QiCut render checkpoint v2\0");
    hasher.update(project.project_id.as_bytes());
    hasher.update(project.revision.to_be_bytes());
    hasher.update(plan.sequence.id.as_bytes());
    hasher.update(
        serde_json::to_vec(&plan.render_options)
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?,
    );
    hasher.update(plan.output_width.to_be_bytes());
    hasher.update(plan.output_height.to_be_bytes());
    for caption in &plan.caption_ass {
        hasher.update((caption.len() as u64).to_be_bytes());
        hasher.update(caption.as_bytes());
    }
    for font in &project.fonts {
        hasher.update((font.id.len() as u64).to_be_bytes());
        hasher.update(font.id.as_bytes());
        hasher.update((font.family.len() as u64).to_be_bytes());
        hasher.update(font.family.as_bytes());
        hasher.update(font.weight.to_be_bytes());
        hasher.update([font.style as u8]);
        let path = store
            .resolve_asset_path(&font.relative_path)
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        qicut_hash_render_input_metadata(&mut hasher, &path)?;
    }
    let mut input_index = 0_usize;
    while input_index + 1 < plan.input_args.len() {
        if plan.input_args[input_index] == "-i" {
            let path = PathBuf::from(&plan.input_args[input_index + 1]);
            if qicut_is_generated_composition_input(&path) {
                hasher.update(b"composition-input-from-pinned-project\0");
            } else {
                qicut_hash_render_input_metadata(&mut hasher, &path)?;
            }
            input_index += 2;
        } else {
            input_index += 1;
        }
    }
    for asset in &project.assets {
        hasher.update((asset.id.len() as u64).to_be_bytes());
        hasher.update(asset.id.as_bytes());
        hasher.update((asset.relative_path.len() as u64).to_be_bytes());
        hasher.update(asset.relative_path.as_bytes());
        match store.resolve_asset_path(&asset.relative_path) {
            Ok(path) => match fs::metadata(&path) {
                Ok(metadata) if metadata.is_file() => {
                    qicut_hash_render_input_metadata(&mut hasher, &path)?;
                }
                Ok(_) => hasher.update(b"not-a-file"),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    hasher.update(b"missing")
                }
                Err(error) => return Err(QiCutRenderError::Io(error)),
            },
            Err(error) => hasher.update(error.to_string().as_bytes()),
        }
    }
    for lut in &project.luts {
        hasher.update((lut.relative_path.len() as u64).to_be_bytes());
        hasher.update(lut.relative_path.as_bytes());
        hasher.update(lut.interpolation.ffmpeg_name().as_bytes());
        match store.resolve_asset_path(&lut.relative_path) {
            Ok(path) => match fs::metadata(&path) {
                Ok(metadata) if metadata.is_file() => {
                    qicut_hash_render_input_metadata(&mut hasher, &path)?;
                }
                Ok(_) => hasher.update(b"not-a-file"),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    hasher.update(b"missing")
                }
                Err(error) => return Err(QiCutRenderError::Io(error)),
            },
            Err(error) => hasher.update(error.to_string().as_bytes()),
        }
    }
    qicut_hash_render_input_metadata(&mut hasher, ffmpeg_executable)?;
    Ok(format!("{:x}", hasher.finalize()))
}

fn qicut_is_generated_composition_input(path: &Path) -> bool {
    let is_composition_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("QiCut-composition-"))
        .and_then(|name| name.strip_suffix(".mov"))
        .is_some_and(|index| !index.is_empty() && index.bytes().all(|byte| byte.is_ascii_digit()));
    let is_composition_directory = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("QiCut-compositions-"));
    is_composition_file && is_composition_directory
}

fn qicut_hash_render_input_metadata(
    hasher: &mut Sha256,
    path: &Path,
) -> Result<(), QiCutRenderError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(QiCutRenderError::Media(format!(
            "render checkpoint input is not a regular file: {}",
            path.display()
        )));
    }
    let path_text = path.to_string_lossy();
    hasher.update((path_text.len() as u64).to_be_bytes());
    hasher.update(path_text.as_bytes());
    hasher.update(metadata.len().to_be_bytes());
    let modified_nanos = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    hasher.update(modified_nanos.to_be_bytes());
    Ok(())
}

async fn qicut_render_file_digest(
    path: PathBuf,
) -> Result<Option<(u64, String)>, QiCutRenderError> {
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(QiCutRenderError::Io(error)),
    };
    if qicut_render_path_is_link_or_reparse(&path)? || !metadata.is_file() {
        return Ok(None);
    }
    tokio::task::spawn_blocking(move || {
        let mut file = fs::File::open(&path)?;
        let file_size = file.metadata()?.len();
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 1024 * 1024];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok::<_, std::io::Error>((file_size, format!("{:x}", hasher.finalize())))
    })
    .await
    .map_err(|error| QiCutRenderError::Media(error.to_string()))?
    .map(Some)
    .map_err(QiCutRenderError::Io)
}

fn qicut_prepare_render_checkpoint_chunk_output(path: &Path) -> Result<(), QiCutRenderError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(QiCutRenderError::Io(error)),
    };
    if qicut_render_path_is_link_or_reparse(path)? {
        if metadata.is_dir() {
            return Err(QiCutRenderError::Media(
                "render checkpoint chunk path cannot be a directory link".to_owned(),
            ));
        }
        fs::remove_file(path)?;
    } else if !metadata.is_file() {
        return Err(QiCutRenderError::Media(
            "render checkpoint chunk path is not a regular file".to_owned(),
        ));
    }
    Ok(())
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
        if let Some(sequence_id) = composition.timeline_sequence_id.as_deref() {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
            for track in &sequence.tracks {
                if !track.enabled || (track.kind == QiCutTrackKind::Audio && track.muted) {
                    continue;
                }
                for clip in track.clips.iter().filter(|clip| clip.enabled) {
                    if let QiCutClipSource::Composition { composition_id } = &clip.source {
                        visit(project, composition_id, visiting, visited, order)?;
                    }
                }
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

fn qicut_resolve_project_font_file(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    family_stack: &str,
    weight: f64,
    style: QiCutFontStyle,
) -> Result<Option<PathBuf>, QiCutRenderError> {
    let requested_families = family_stack
        .split(',')
        .map(|family| family.trim().trim_matches(['\'', '"']))
        .filter(|family| !family.is_empty())
        .collect::<Vec<_>>();
    let Some(font) = project
        .fonts
        .iter()
        .filter(|font| {
            requested_families
                .iter()
                .any(|family| family.eq_ignore_ascii_case(&font.family))
        })
        .min_by_key(|font| {
            (
                u8::from(font.style != style),
                (f64::from(font.weight) - weight).abs() as u32,
            )
        })
    else {
        return Ok(qicut_resolve_system_font_file(
            &requested_families,
            weight,
            style,
        ));
    };
    store
        .resolve_asset_path(&font.relative_path)
        .map(Some)
        .map_err(|error| QiCutRenderError::Media(error.to_string()))
}

fn qicut_resolve_system_font_file(
    requested_families: &[&str],
    weight: f64,
    style: QiCutFontStyle,
) -> Option<PathBuf> {
    let database = qicut_system_font_database();
    let style = match style {
        QiCutFontStyle::Normal => QiCutFontDbStyle::Normal,
        QiCutFontStyle::Italic => QiCutFontDbStyle::Italic,
        QiCutFontStyle::Oblique => QiCutFontDbStyle::Oblique,
    };
    let weight = QiCutFontDbWeight(weight.clamp(1.0, 1_000.0).round() as u16);
    for family in requested_families {
        let query = QiCutFontQuery {
            families: &[QiCutFontFamily::Name(family)],
            weight,
            stretch: QiCutFontStretch::Normal,
            style,
        };
        if let Some(path) = qicut_font_query_file_path(database, &query) {
            return Some(path);
        }
    }
    let query = QiCutFontQuery {
        families: &[QiCutFontFamily::SansSerif],
        weight,
        stretch: QiCutFontStretch::Normal,
        style,
    };
    qicut_font_query_file_path(database, &query)
}

fn qicut_font_query_file_path(
    database: &QiCutFontDatabase,
    query: &QiCutFontQuery<'_>,
) -> Option<PathBuf> {
    let face = database.face(database.query(query)?)?;
    match &face.source {
        QiCutFontSource::File(path) => Some(path.clone()),
        QiCutFontSource::SharedFile(path, _) => Some(path.clone()),
        QiCutFontSource::Binary(_) => None,
    }
}

fn qicut_text_draw_font_options(
    font_selector: &str,
    font_file: Option<&Path>,
    workspace: &Path,
    temporary_files: &mut Vec<NamedTempFile>,
) -> Result<String, QiCutRenderError> {
    if let Some(path) = font_file {
        let path = if path.to_string_lossy().contains(':') {
            let extension = path
                .extension()
                .and_then(|extension| extension.to_str())
                .filter(|extension| {
                    !extension.is_empty()
                        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
                .unwrap_or("ttf");
            let temporary_font = Builder::new()
                .prefix("QiCut-font-")
                .suffix(&format!(".{extension}"))
                .tempfile_in(workspace)?;
            fs::copy(path, temporary_font.path())?;
            temporary_font.as_file().sync_all()?;
            let file_name = temporary_font
                .path()
                .file_name()
                .ok_or_else(|| {
                    QiCutRenderError::Media("temporary font has no filename".to_owned())
                })?
                .to_string_lossy()
                .into_owned();
            temporary_files.push(temporary_font);
            file_name
        } else {
            path.to_string_lossy().into_owned()
        };
        Ok(format!("fontfile='{}'", qicut_escape_filter_option(&path)))
    } else {
        Ok(format!(
            "font='{}'",
            qicut_escape_filter_option(font_selector)
        ))
    }
}

fn qicut_text_gradient_animation_expression(
    animations: &[QiCutAnimationTrack],
    property: QiCutAnimatedProperty,
    component: QiCutAnimationComponent,
) -> Option<String> {
    animations
        .iter()
        .find(|animation| animation.property == property)
        .and_then(|animation| qicut_animation_expression(animation, "T", component))
}

fn qicut_text_gradient_stop_color_animation_channels(
    animations: &[QiCutAnimationTrack],
) -> Vec<(u8, [String; 4])> {
    animations
        .iter()
        .filter_map(|animation| {
            let QiCutAnimatedProperty::TextGradientStopColorAt { index } = animation.property
            else {
                return None;
            };
            Some((
                index,
                [
                    qicut_animation_expression(
                        animation,
                        "T",
                        QiCutAnimationComponent::ColorPremultipliedRed,
                    )?,
                    qicut_animation_expression(
                        animation,
                        "T",
                        QiCutAnimationComponent::ColorPremultipliedGreen,
                    )?,
                    qicut_animation_expression(
                        animation,
                        "T",
                        QiCutAnimationComponent::ColorPremultipliedBlue,
                    )?,
                    qicut_animation_expression(
                        animation,
                        "T",
                        QiCutAnimationComponent::ColorAlpha,
                    )?,
                ],
            ))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn qicut_text_layer_filter(
    layer: &QiCutLayer,
    composition_size: (u32, u32),
    duration_us: u64,
    frame_rate: QiCutRational,
    workspace: &std::path::Path,
    text_files: &mut Vec<NamedTempFile>,
    index: usize,
    font_file: Option<&Path>,
) -> Result<String, QiCutRenderError> {
    let QiCutLayerContent::Text {
        text,
        font_family,
        font_size_px,
        line_height_px,
        letter_spacing_px,
        paragraph_spacing_px,
        text_outline_width_px,
        text_outline_color,
        text_shadows,
        font_weight,
        font_style,
        color,
        text_fill_color,
        text_gradient_fill,
        text_align,
        white_space,
        text_transform,
    } = &layer.content
    else {
        unreachable!("QiCut text filter received a non-text layer")
    };
    let width = layer.visual.width_px.unwrap_or(composition_size.0);
    let height = layer.visual.height_px.unwrap_or(composition_size.1);
    let [
        padding_top_px,
        padding_right_px,
        _padding_bottom_px,
        padding_left_px,
    ] = layer.visual.text_insets_px;
    let text_track = layer
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::Text);
    let letter_spacing_track = layer
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::TextLetterSpacingPx);
    let text_color_track = if text_fill_color.is_none() && text_gradient_fill.is_none() {
        layer
            .animations
            .iter()
            .find(|animation| animation.property == QiCutAnimatedProperty::TextColor)
    } else {
        None
    };
    let gradient_position_x = qicut_text_gradient_animation_expression(
        &layer.animations,
        QiCutAnimatedProperty::TextGradientPosition,
        QiCutAnimationComponent::X,
    );
    let gradient_position_y = qicut_text_gradient_animation_expression(
        &layer.animations,
        QiCutAnimatedProperty::TextGradientPosition,
        QiCutAnimationComponent::Y,
    );
    let gradient_size_width = qicut_text_gradient_animation_expression(
        &layer.animations,
        QiCutAnimatedProperty::TextGradientSize,
        QiCutAnimationComponent::X,
    );
    let gradient_size_height = qicut_text_gradient_animation_expression(
        &layer.animations,
        QiCutAnimatedProperty::TextGradientSize,
        QiCutAnimationComponent::Y,
    );
    let gradient_stop_color_channels =
        qicut_text_gradient_stop_color_animation_channels(&layer.animations);
    let font_selector = qicut_text_font_selector(font_family, *font_weight, *font_style);
    let font_options =
        qicut_text_draw_font_options(&font_selector, font_file, workspace, text_files)?;
    if let Some(animation) = &layer.text_animation {
        return qicut_text_split_animation_filter(QiCutTextAnimationRenderContext {
            layer_id: &layer.id,
            animation,
            text,
            text_track,
            color_animation: text_color_track,
            font_family,
            font_file,
            font_size_px: *font_size_px,
            line_height_px: *line_height_px,
            letter_spacing_px: *letter_spacing_px,
            paragraph_spacing_px: *paragraph_spacing_px,
            text_outline_width_px: text_outline_width_px.unwrap_or(0.0),
            text_outline_color: text_outline_color.as_deref().unwrap_or(color),
            text_shadows,
            text_gradient_fill: text_gradient_fill.as_deref(),
            gradient_stop_color_channels: &gradient_stop_color_channels,
            gradient_position_x_percent: gradient_position_x.as_deref(),
            gradient_position_y_percent: gradient_position_y.as_deref(),
            gradient_size_width_percent: gradient_size_width.as_deref(),
            gradient_size_height_percent: gradient_size_height.as_deref(),
            font_weight: *font_weight,
            font_style: *font_style,
            color: text_fill_color.as_deref().unwrap_or(color),
            text_align: *text_align,
            white_space: *white_space,
            text_transform: *text_transform,
            size: (width, height),
            text_insets_px: layer.visual.text_insets_px,
            duration_us,
            frame_rate,
            workspace,
            text_files,
            index,
            segment_index: None,
        });
    }
    let separate_shadows = !text_shadows.is_empty();
    let foreground_color_options = qicut_text_color_filter_options(text_color_track, "t")
        .unwrap_or_else(|| {
            format!(
                "fontcolor='{}'",
                qicut_escape_filter_option(text_fill_color.as_deref().unwrap_or(color))
            )
        });
    let mut active_label = (separate_shadows || text_gradient_fill.is_some())
        .then(|| format!("qicut_text_base_{index}"));
    let mut filter = if let Some(label) = &active_label {
        format!(
            "color=c=black@0:s={width}x{height}:r={}:d={},format=rgba[{label}]",
            qicut_rate(frame_rate),
            qicut_seconds(duration_us)
        )
    } else {
        format!(
            "color=c=black@0:s={width}x{height}:r={}:d={},format=rgba",
            qicut_rate(frame_rate),
            qicut_seconds(duration_us)
        )
    };
    let mut boundaries = vec![0, duration_us];
    if let Some(track) = text_track {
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
        let segment_text = text_track
            .and_then(|track| track.sample(start_us))
            .and_then(|value| match value {
                QiCutValue::Text { value } => Some(value),
                _ => None,
            })
            .unwrap_or_else(|| text.clone());
        if segment_text.is_empty() {
            continue;
        }
        let segment_text = text_transform.apply(&segment_text);
        let segment_text = white_space.normalize_text(&segment_text);
        let enable = format!(
            ":enable='gte(t\\,{})*lt(t\\,{})'",
            qicut_seconds(start_us),
            qicut_seconds(end_us)
        );
        let line_height = line_height_px.unwrap_or(*font_size_px * 1.2);
        let spacing = letter_spacing_px.unwrap_or(0.0);
        let content_width_px = (f64::from(width) - padding_left_px - padding_right_px).max(1.0);
        let metrics = if spacing != 0.0 || white_space.wraps() || letter_spacing_track.is_some() {
            Some(
                qicut_text_font_metrics(
                    font_family,
                    &segment_text,
                    *font_size_px,
                    spacing,
                    0.0,
                    *font_weight,
                    *font_style,
                    font_file,
                )
                .ok_or_else(|| QiCutRenderError::InvalidEffect {
                    clip_id: layer.id.clone(),
                    message: format!(
                        "the system font database could not measure text in `{font_family}`"
                    ),
                })?,
            )
        } else {
            None
        };
        let mut lines = Vec::new();
        for line in segment_text.split('\n') {
            let line = line.trim_end_matches('\r');
            if white_space.wraps() {
                let metrics = metrics
                    .as_ref()
                    .expect("wrapped text has measured font metrics");
                let wrapped = qicut_wrap_text_line(
                    line,
                    content_width_px,
                    metrics,
                    white_space.preserves_whitespace(),
                );
                if wrapped.is_empty() {
                    lines.push(String::new());
                } else {
                    lines.extend(wrapped);
                }
            } else {
                lines.push(line.to_owned());
            }
        }
        let line_refs = lines.iter().map(String::as_str).collect::<Vec<_>>();
        let mut line_y_positions = qicut_text_line_y_positions(
            &line_refs,
            line_height,
            paragraph_spacing_px.unwrap_or(0.0),
        );
        for y_position in &mut line_y_positions {
            *y_position += padding_top_px;
        }
        let mut runs = Vec::new();
        for (line_index, line) in lines.into_iter().enumerate() {
            if let Some(metrics) = &metrics {
                let glyphs = qicut_project::qicut_text_graphemes(&line);
                let widths = glyphs
                    .iter()
                    .map(|glyph| {
                        let mut glyph_metrics = metrics.clone();
                        glyph_metrics.letter_spacing_px = 0.0;
                        glyph_metrics.measure(glyph)
                    })
                    .collect::<Vec<_>>();
                let dynamic_spacing = letter_spacing_track.and_then(|track| {
                    qicut_animation_expression(track, "t", QiCutAnimationComponent::Scalar)
                });
                let width_sum = widths.iter().sum::<f64>();
                let gaps = glyphs.len().saturating_sub(1);
                let total = width_sum + spacing * gaps as f64;
                let mut x = padding_left_px
                    + match text_align {
                        QiCutTextAlign::Left => 0.0,
                        QiCutTextAlign::Center => (content_width_px - total) / 2.0,
                        QiCutTextAlign::Right => content_width_px - total,
                    };
                let mut prefix_advance = 0.0;
                for (glyph_index, (glyph, advance)) in glyphs.into_iter().zip(widths).enumerate() {
                    if !glyph.trim().is_empty() {
                        let x_expression = dynamic_spacing.as_ref().map_or_else(
                            || qicut_decimal(x),
                            |spacing_expression| {
                                let spacing_width = if gaps == 0 {
                                    "0".to_owned()
                                } else {
                                    format!("({spacing_expression})*{gaps}")
                                };
                                let alignment = match text_align {
                                    QiCutTextAlign::Left => "0".to_owned(),
                                    QiCutTextAlign::Center => format!(
                                        "(({content_width_px}-({width_sum}+{spacing_width}))/2)"
                                    ),
                                    QiCutTextAlign::Right => format!(
                                        "({content_width_px}-({width_sum}+{spacing_width}))"
                                    ),
                                };
                                format!(
                                    "({}+{}+{}+({spacing_expression})*{})",
                                    qicut_decimal(padding_left_px),
                                    alignment,
                                    qicut_decimal(prefix_advance),
                                    glyph_index
                                )
                            },
                        );
                        runs.push((glyph, x_expression, line_y_positions[line_index]));
                    }
                    x += advance + spacing;
                    prefix_advance += advance;
                }
            } else if !line.is_empty() {
                runs.push((
                    line.to_owned(),
                    qicut_text_alignment_x_expression(
                        *text_align,
                        padding_left_px,
                        padding_right_px,
                    ),
                    line_y_positions[line_index],
                ));
            }
        }
        for (line_index, (line, x_expression, y_position)) in runs.iter().enumerate() {
            let mut text_file = Builder::new()
                .prefix(&format!("QiCut-text-{index}-{segment_index}-{line_index}-"))
                .suffix(".txt")
                .tempfile_in(workspace)?;
            text_file.write_all(line.as_bytes())?;
            text_file.as_file().sync_all()?;
            let file_name = text_file
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    QiCutRenderError::Media("temporary text filename is not valid UTF-8".to_owned())
                })?;
            let x_expression = x_expression.as_str();
            let y_expression = qicut_decimal(*y_position);
            let mut shadow_base = active_label.clone();
            if separate_shadows {
                let mut shadow_input = shadow_base
                    .clone()
                    .expect("separate text shadows use an explicit base label");
                for (shadow_index, shadow) in text_shadows.iter().enumerate().rev() {
                    let shadow_label = format!(
                        "qicut_text_shadow_{index}_{segment_index}_{line_index}_{shadow_index}"
                    );
                    qicut_append_blurred_text_shadow(
                        &mut filter,
                        &shadow_input,
                        &shadow_label,
                        &format!(
                            "qicut_text_shadow_graph_{index}_{segment_index}_{line_index}_{shadow_index}"
                        ),
                        file_name,
                        &font_options,
                        *font_size_px,
                        letter_spacing_px.unwrap_or(0.0),
                        x_expression,
                        &y_expression,
                        None,
                        &enable,
                        shadow.offset_x_px,
                        shadow.offset_y_px,
                        shadow.blur_radius_px,
                        &shadow.color,
                        (width, height),
                        duration_us,
                        frame_rate,
                    );
                    shadow_input = shadow_label;
                }
                shadow_base = Some(shadow_input);
            }
            let foreground_label =
                format!("qicut_text_foreground_{index}_{segment_index}_{line_index}");
            if let Some(gradient_fill) = text_gradient_fill {
                let text_draw = format!(
                    "drawtext={}:textfile='{}':fontsize={}:x='{}':y={}:fix_bounds=1{}",
                    font_options,
                    qicut_escape_filter_option(file_name),
                    qicut_decimal(*font_size_px),
                    qicut_escape_filter_expression(x_expression),
                    y_expression,
                    enable
                );
                qicut_append_text_gradient_fill(
                    &mut filter,
                    QiCutTextGradientFilter {
                        fill: gradient_fill,
                        animated_stop_color_channels: &gradient_stop_color_channels,
                        base_label: shadow_base
                            .as_deref()
                            .expect("gradient text uses an explicit base label"),
                        output_label: &foreground_label,
                        stem: &format!("qicut_text_gradient_{index}_{segment_index}_{line_index}"),
                        draw_text: &text_draw,
                        outline_width_px: text_outline_width_px.unwrap_or(0.0),
                        outline_color: text_outline_color.as_deref().unwrap_or(color),
                        source_size: (width, height),
                        gradient_size: (width, height),
                        gradient_origin: (0.0, 0.0),
                        position_x_percent: gradient_position_x.as_deref(),
                        position_y_percent: gradient_position_y.as_deref(),
                        size_width_percent: gradient_size_width.as_deref(),
                        size_height_percent: gradient_size_height.as_deref(),
                        duration_us,
                        frame_rate,
                    },
                )
                .map_err(|message| QiCutRenderError::InvalidEffect {
                    clip_id: layer.id.clone(),
                    message,
                })?;
                active_label = Some(foreground_label);
            } else if separate_shadows {
                filter.push_str(&format!(
                    ";[{}]drawtext={}:textfile='{}':fontsize={}:borderw={}:bordercolor='{}':{}:x='{}':y={}:fix_bounds=1{}[{foreground_label}]",
                    shadow_base.as_deref().expect("shadow layer has an explicit label"),
                    font_options,
                    qicut_escape_filter_option(file_name),
                    qicut_decimal(*font_size_px),
                    qicut_decimal(text_outline_width_px.unwrap_or(0.0)),
                    qicut_escape_filter_option(text_outline_color.as_deref().unwrap_or(color)),
                    foreground_color_options,
                    qicut_escape_filter_expression(x_expression),
                    y_expression,
                    enable
                ));
                active_label = Some(foreground_label);
            } else {
                filter.push_str(&format!(
                    ",drawtext={}:textfile='{}':fontsize={}:borderw={}:bordercolor='{}':{}:x='{}':y={}:fix_bounds=1{}",
                    font_options,
                    file_name,
                    qicut_decimal(*font_size_px),
                    qicut_decimal(text_outline_width_px.unwrap_or(0.0)),
                    qicut_escape_filter_option(
                        text_outline_color.as_deref().unwrap_or(color),
                    ),
                    foreground_color_options,
                    qicut_escape_filter_expression(x_expression),
                    y_expression,
                    enable
                ));
            }
            text_files.push(text_file);
        }
    }
    if let Some(active_label) = active_label {
        filter.push_str(&format!(
            ";[{active_label}]format=rgba[qicut_layer_source_{index}]"
        ));
    } else {
        filter.push_str(&format!("[qicut_layer_source_{index}]"));
    }
    Ok(filter)
}

#[derive(Clone, Debug)]
struct QiCutTextFontMetrics {
    font_size_px: f64,
    letter_spacing_px: f64,
    outline_width_px: f64,
    advance_by_character: HashMap<char, f64>,
}

impl QiCutTextFontMetrics {
    fn measure(&self, text: &str) -> f64 {
        let characters = text.chars().collect::<Vec<_>>();
        if characters.contains(&'\u{200d}')
            || characters
                .iter()
                .filter(|character| (0x1f1e6..=0x1f1ff).contains(&(**character as u32)))
                .count()
                >= 2
        {
            let advance = characters
                .iter()
                .map(|character| {
                    self.advance_by_character
                        .get(character)
                        .copied()
                        .unwrap_or_else(|| {
                            qicut_text_fallback_advance(*character, self.font_size_px)
                        })
                })
                .fold(0.0_f64, f64::max);
            return (advance + self.outline_width_px * 2.0).max(0.0);
        }
        let advance = characters
            .iter()
            .map(|character| {
                self.advance_by_character
                    .get(character)
                    .copied()
                    .unwrap_or_else(|| qicut_text_fallback_advance(*character, self.font_size_px))
            })
            .sum::<f64>();
        let spacing = characters.len().saturating_sub(1) as f64 * self.letter_spacing_px;
        (advance + spacing + self.outline_width_px * 2.0).max(0.0)
    }
}

#[derive(Clone, Debug)]
struct QiCutTextDrawPart {
    text: String,
    x_px: f64,
    y_px: f64,
    width_px: f64,
    animation_index: usize,
}

struct QiCutTextLayoutOptions {
    max_width_px: f64,
    text_align: QiCutTextAlign,
    white_space: QiCutTextWhiteSpace,
    line_height_override_px: Option<f64>,
    paragraph_spacing_override_px: Option<f64>,
}

fn qicut_text_shadow_color_opacity(color: &str) -> f64 {
    if color.eq_ignore_ascii_case("transparent") {
        return 0.0;
    }
    let Some(hex) = color.strip_prefix('#') else {
        return 1.0;
    };
    match hex.len() {
        4 => hex
            .as_bytes()
            .get(3)
            .and_then(|value| (*value as char).to_digit(16))
            .map_or(1.0, |alpha| f64::from(alpha) / 15.0),
        8 => hex
            .get(6..8)
            .and_then(|value| u8::from_str_radix(value, 16).ok())
            .map_or(1.0, |alpha| f64::from(alpha) / 255.0),
        _ => 1.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn qicut_append_blurred_text_shadow(
    graph: &mut String,
    base_label: &str,
    output_label: &str,
    graph_id: &str,
    text_file: &str,
    font_options: &str,
    font_size_px: f64,
    _letter_spacing_px: f64,
    x_expression: &str,
    y_expression: &str,
    alpha_expression: Option<&str>,
    enable_clause: &str,
    offset_x_px: f64,
    offset_y_px: f64,
    blur_radius_px: f64,
    color: &str,
    size: (u32, u32),
    duration_us: u64,
    frame_rate: QiCutRational,
) {
    let mask_rgba = format!("{graph_id}_mask_rgba");
    let blurred_mask = format!("{graph_id}_blurred_mask");
    let color_source = format!("{graph_id}_color");
    let shadow = format!("{graph_id}_shadow");
    let alpha_clause = alpha_expression.map_or_else(String::new, |expression| {
        format!(":alpha='{}'", qicut_escape_filter_expression(expression))
    });
    let x =
        qicut_escape_filter_expression(&format!("({x_expression})+{}", qicut_decimal(offset_x_px)));
    let y =
        qicut_escape_filter_expression(&format!("({y_expression})+{}", qicut_decimal(offset_y_px)));
    let shadow_color = qicut_escape_filter_option(color);
    let shadow_opacity = qicut_decimal(qicut_text_shadow_color_opacity(color));
    let shadow_red = qicut_escape_filter_expression("r(X,Y)");
    let shadow_green = qicut_escape_filter_expression("g(X,Y)");
    let shadow_blue = qicut_escape_filter_expression("b(X,Y)");
    let shadow_alpha = qicut_escape_filter_expression("alpha(X,Y)");
    let blur_filter = if blur_radius_px > 0.0 {
        format!(",gblur=sigma={}", qicut_decimal(blur_radius_px))
    } else {
        String::new()
    };
    let duration = qicut_seconds(duration_us);
    let rate = qicut_rate(frame_rate);
    let width = size.0;
    let height = size.1;
    graph.push_str(&format!(
        ";color=c=black@0:s={width}x{height}:r={rate}:d={duration},format=rgba,drawtext={}:textfile='{}':fontsize={}:fontcolor=white:x='{x}':y='{y}'{alpha_clause}:fix_bounds=1{enable_clause}[{mask_rgba}];[{mask_rgba}]alphaextract,format=gray{blur_filter}[{blurred_mask}];color=c='{}':s={width}x{height}:r={rate}:d={duration},format=rgba[{color_source}];[{color_source}][{blurred_mask}]alphamerge,geq=r='{shadow_red}':g='{shadow_green}':b='{shadow_blue}':a='{shadow_alpha}*({shadow_opacity})'[{shadow}];[{base_label}][{shadow}]overlay=x=0:y=0:eof_action=pass:shortest=1:format=auto,format=rgba[{output_label}]",
        font_options,
        qicut_escape_filter_option(text_file),
        qicut_decimal(font_size_px),
        shadow_color,
    ));
}

struct QiCutTextAnimationRenderContext<'a> {
    layer_id: &'a str,
    animation: &'a QiCutTextAnimation,
    text: &'a str,
    text_track: Option<&'a QiCutAnimationTrack>,
    color_animation: Option<&'a QiCutAnimationTrack>,
    font_family: &'a str,
    font_file: Option<&'a Path>,
    font_size_px: f64,
    line_height_px: Option<f64>,
    letter_spacing_px: Option<f64>,
    paragraph_spacing_px: Option<f64>,
    text_outline_width_px: f64,
    text_outline_color: &'a str,
    text_shadows: &'a [QiCutTextShadow],
    text_gradient_fill: Option<&'a QiCutTextGradientFill>,
    gradient_stop_color_channels: &'a [(u8, [String; 4])],
    gradient_position_x_percent: Option<&'a str>,
    gradient_position_y_percent: Option<&'a str>,
    gradient_size_width_percent: Option<&'a str>,
    gradient_size_height_percent: Option<&'a str>,
    font_weight: f64,
    font_style: QiCutFontStyle,
    color: &'a str,
    text_align: QiCutTextAlign,
    white_space: QiCutTextWhiteSpace,
    text_transform: QiCutTextTransform,
    size: (u32, u32),
    text_insets_px: [f64; 4],
    duration_us: u64,
    frame_rate: QiCutRational,
    workspace: &'a std::path::Path,
    text_files: &'a mut Vec<NamedTempFile>,
    index: usize,
    segment_index: Option<usize>,
}

fn qicut_text_split_animation_filter(
    context: QiCutTextAnimationRenderContext<'_>,
) -> Result<String, QiCutRenderError> {
    let mut remaining_blur_commands = QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS;
    if context.text_track.is_none() {
        return qicut_text_split_animation_segment_filter(context, &mut remaining_blur_commands);
    }
    let text_track = context
        .text_track
        .expect("text-keyframe filter branch checked above");
    let segments = text_track.text_keyframe_segments(context.text, context.duration_us);
    let output_label = format!("qicut_layer_source_{}", context.index);
    if segments.is_empty() {
        return Ok(format!(
            "color=c=black@0:s={}x{}:r={}:d={},format=rgba[{output_label}]",
            context.size.0,
            context.size.1,
            qicut_rate(context.frame_rate),
            qicut_seconds(context.duration_us)
        ));
    }

    let base_label = format!("qicut_text_keyframe_base_{}", context.index);
    let mut active_label = base_label.clone();
    let mut graph = format!(
        "color=c=black@0:s={}x{}:r={}:d={},format=rgba[{base_label}]",
        context.size.0,
        context.size.1,
        qicut_rate(context.frame_rate),
        qicut_seconds(context.duration_us)
    );
    for (segment_index, segment) in segments.iter().enumerate() {
        let mut animation = (*context.animation).clone();
        animation.start_us = animation.start_us.max(segment.start_us);
        let segment_filter = qicut_text_split_animation_segment_filter(
            QiCutTextAnimationRenderContext {
                layer_id: context.layer_id,
                animation: &animation,
                text: &segment.text,
                text_track: None,
                color_animation: context.color_animation,
                font_family: context.font_family,
                font_file: context.font_file,
                font_size_px: context.font_size_px,
                line_height_px: context.line_height_px,
                letter_spacing_px: context.letter_spacing_px,
                paragraph_spacing_px: context.paragraph_spacing_px,
                text_outline_width_px: context.text_outline_width_px,
                text_outline_color: context.text_outline_color,
                text_shadows: context.text_shadows,
                text_gradient_fill: context.text_gradient_fill,
                gradient_stop_color_channels: context.gradient_stop_color_channels,
                gradient_position_x_percent: context.gradient_position_x_percent,
                gradient_position_y_percent: context.gradient_position_y_percent,
                gradient_size_width_percent: context.gradient_size_width_percent,
                gradient_size_height_percent: context.gradient_size_height_percent,
                font_weight: context.font_weight,
                font_style: context.font_style,
                color: context.color,
                text_align: context.text_align,
                white_space: context.white_space,
                text_transform: context.text_transform,
                size: context.size,
                text_insets_px: context.text_insets_px,
                duration_us: context.duration_us,
                frame_rate: context.frame_rate,
                workspace: context.workspace,
                text_files: context.text_files,
                index: context.index,
                segment_index: Some(segment_index),
            },
            &mut remaining_blur_commands,
        )?;
        graph.push(';');
        graph.push_str(&segment_filter);
        let next_label = format!(
            "qicut_text_keyframe_canvas_{}_{}",
            context.index, segment_index
        );
        graph.push_str(&format!(
            ";[{active_label}][qicut_layer_source_{}_{}]overlay=x=0:y=0:eof_action=pass:shortest=1:format=auto:enable='gte(t\\,{})*lt(t\\,{})'[{next_label}]",
            context.index,
            segment_index,
            qicut_seconds(segment.start_us),
            qicut_seconds(segment.end_us)
        ));
        active_label = next_label;
    }
    graph.push_str(&format!(";[{active_label}]format=rgba[{output_label}]"));
    Ok(graph)
}

fn qicut_text_split_animation_segment_filter(
    context: QiCutTextAnimationRenderContext<'_>,
    remaining_blur_commands: &mut u128,
) -> Result<String, QiCutRenderError> {
    let graph_key = context.segment_index.map_or_else(
        || context.index.to_string(),
        |segment_index| format!("{}_{}", context.index, segment_index),
    );
    let QiCutTextAnimationRenderContext {
        layer_id,
        animation,
        text,
        text_track: _,
        color_animation,
        font_family,
        font_file,
        font_size_px,
        line_height_px,
        letter_spacing_px,
        paragraph_spacing_px,
        text_outline_width_px,
        text_outline_color,
        text_shadows,
        text_gradient_fill,
        gradient_stop_color_channels,
        gradient_position_x_percent,
        gradient_position_y_percent,
        gradient_size_width_percent,
        gradient_size_height_percent,
        font_weight,
        font_style,
        color,
        text_align,
        white_space,
        text_transform,
        size,
        text_insets_px,
        duration_us,
        frame_rate,
        workspace,
        text_files,
        index,
        segment_index: _,
    } = context;
    let transformed_text = text_transform.apply(text);
    let transformed_text = white_space.normalize_text(&transformed_text);
    let units = animation.split_units(&transformed_text);
    let unit_count = animation.unit_count(&transformed_text);
    let output_label = format!("qicut_layer_source_{graph_key}");
    if unit_count == 0 {
        return Ok(format!(
            "color=c=black@0:s={}x{}:r={}:d={},format=rgba[{output_label}]",
            size.0,
            size.1,
            qicut_rate(frame_rate),
            qicut_seconds(duration_us)
        ));
    }
    let metrics = qicut_text_font_metrics(
        font_family,
        &transformed_text,
        font_size_px,
        letter_spacing_px.unwrap_or(0.0),
        text_outline_width_px,
        font_weight,
        font_style,
        font_file,
    )
    .ok_or_else(|| QiCutRenderError::InvalidEffect {
        clip_id: layer_id.to_owned(),
        message: format!(
            "the system font database could not measure split text in `{font_family}`"
        ),
    })?;
    let [
        padding_top_px,
        padding_right_px,
        _padding_bottom_px,
        padding_left_px,
    ] = text_insets_px;
    let content_width_px = (f64::from(size.0) - padding_left_px - padding_right_px).max(1.0);
    let mut parts = qicut_layout_text_units(
        &units,
        &metrics,
        QiCutTextLayoutOptions {
            max_width_px: content_width_px,
            text_align,
            white_space,
            line_height_override_px: line_height_px,
            paragraph_spacing_override_px: paragraph_spacing_px,
        },
    );
    for part in &mut parts {
        part.x_px += padding_left_px;
        part.y_px += padding_top_px;
    }
    let unit_start_times = animation.unit_start_times(&transformed_text, layer_id);
    let background_label = format!("qicut_text_canvas_{graph_key}_background");
    let mut graph = format!(
        "color=c=black@0:s={}x{}:r={}:d={},format=rgba[{background_label}]",
        size.0,
        size.1,
        qicut_rate(frame_rate),
        qicut_seconds(duration_us)
    );
    let mut active_label = Some(background_label);
    for (part_number, part) in parts.iter().enumerate() {
        let Some(start_us) = unit_start_times.get(part.animation_index).copied() else {
            continue;
        };
        let alpha_expression = qicut_text_entry_expression(animation, start_us, "t");
        let text_file = qicut_write_text_part(workspace, index, part_number, &part.text)?;
        let file_name = text_file
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                QiCutRenderError::Media("temporary text filename is not valid UTF-8".to_owned())
            })?
            .to_owned();
        text_files.push(text_file);
        let font_selector = qicut_text_font_selector(font_family, font_weight, font_style);
        let font_options =
            qicut_text_draw_font_options(&font_selector, font_file, workspace, text_files)?;
        let draw_text_base = format!(
            "drawtext={}:textfile='{}':fontsize={}",
            font_options,
            qicut_escape_filter_option(&file_name),
            qicut_decimal(font_size_px),
        );
        let escaped_alpha = qicut_escape_filter_expression(&alpha_expression);
        let draw_text_position = format!(
            ":x='{}':y='{}':alpha='{escaped_alpha}':fix_bounds=1",
            qicut_escape_filter_expression(&qicut_decimal(part.x_px)),
            qicut_escape_filter_expression(&qicut_text_y_expression(
                animation.preset,
                part.y_px,
                font_size_px,
                &alpha_expression,
            )),
        );
        let foreground_color_options = qicut_text_color_filter_options(color_animation, "t")
            .unwrap_or_else(|| format!("fontcolor='{}'", qicut_escape_filter_option(color)));
        let draw_text = format!(
            "{draw_text_base}:borderw={}:bordercolor='{}':{}{draw_text_position}",
            qicut_decimal(text_outline_width_px),
            qicut_escape_filter_option(text_outline_color),
            foreground_color_options,
        );

        if matches!(
            animation.preset,
            QiCutTextPreset::Fade
                | QiCutTextPreset::Rise
                | QiCutTextPreset::Drop
                | QiCutTextPreset::Typewriter
        ) {
            let label = format!("qicut_text_canvas_{graph_key}_{part_number}");
            let previous = active_label
                .take()
                .expect("text animation canvas is initialized");
            if !text_shadows.is_empty() {
                let mut shadow_base = previous;
                for (shadow_index, shadow) in text_shadows.iter().enumerate().rev() {
                    let shadow_label = format!(
                        "qicut_text_animation_shadow_{graph_key}_{part_number}_{shadow_index}"
                    );
                    qicut_append_blurred_text_shadow(
                        &mut graph,
                        &shadow_base,
                        &shadow_label,
                        &format!(
                            "qicut_text_animation_shadow_graph_{graph_key}_{part_number}_{shadow_index}"
                        ),
                        &file_name,
                        &font_options,
                        font_size_px,
                        letter_spacing_px.unwrap_or(0.0),
                        &qicut_decimal(part.x_px),
                        &qicut_text_y_expression(
                            animation.preset,
                            part.y_px,
                            font_size_px,
                            &alpha_expression,
                        ),
                        Some(&alpha_expression),
                        "",
                        shadow.offset_x_px,
                        shadow.offset_y_px,
                        shadow.blur_radius_px,
                        &shadow.color,
                        size,
                        duration_us,
                        frame_rate,
                    );
                    shadow_base = shadow_label;
                }
                if let Some(gradient_fill) = text_gradient_fill {
                    let gradient_draw_text = format!(
                        "{draw_text_base}:x='{}':y='{}':alpha='{escaped_alpha}':fix_bounds=1",
                        qicut_escape_filter_expression(&qicut_decimal(part.x_px)),
                        qicut_escape_filter_expression(&qicut_text_y_expression(
                            animation.preset,
                            part.y_px,
                            font_size_px,
                            &alpha_expression,
                        )),
                    );
                    qicut_append_text_gradient_fill(
                        &mut graph,
                        QiCutTextGradientFilter {
                            fill: gradient_fill,
                            animated_stop_color_channels: gradient_stop_color_channels,
                            base_label: &shadow_base,
                            output_label: &label,
                            stem: &format!("qicut_text_gradient_{graph_key}_{part_number}"),
                            draw_text: &gradient_draw_text,
                            outline_width_px: text_outline_width_px,
                            outline_color: text_outline_color,
                            source_size: size,
                            gradient_size: size,
                            gradient_origin: (0.0, 0.0),
                            position_x_percent: gradient_position_x_percent,
                            position_y_percent: gradient_position_y_percent,
                            size_width_percent: gradient_size_width_percent,
                            size_height_percent: gradient_size_height_percent,
                            duration_us,
                            frame_rate,
                        },
                    )
                    .map_err(|message| QiCutRenderError::InvalidEffect {
                        clip_id: layer_id.to_owned(),
                        message,
                    })?;
                } else {
                    graph.push_str(&format!(";[{shadow_base}]{draw_text}[{label}]"));
                }
            } else if let Some(gradient_fill) = text_gradient_fill {
                let gradient_draw_text = format!(
                    "{draw_text_base}:x='{}':y='{}':alpha='{escaped_alpha}':fix_bounds=1",
                    qicut_escape_filter_expression(&qicut_decimal(part.x_px)),
                    qicut_escape_filter_expression(&qicut_text_y_expression(
                        animation.preset,
                        part.y_px,
                        font_size_px,
                        &alpha_expression,
                    )),
                );
                qicut_append_text_gradient_fill(
                    &mut graph,
                    QiCutTextGradientFilter {
                        fill: gradient_fill,
                        animated_stop_color_channels: gradient_stop_color_channels,
                        base_label: &previous,
                        output_label: &label,
                        stem: &format!("qicut_text_gradient_{graph_key}_{part_number}"),
                        draw_text: &gradient_draw_text,
                        outline_width_px: text_outline_width_px,
                        outline_color: text_outline_color,
                        source_size: size,
                        gradient_size: size,
                        gradient_origin: (0.0, 0.0),
                        position_x_percent: gradient_position_x_percent,
                        position_y_percent: gradient_position_y_percent,
                        size_width_percent: gradient_size_width_percent,
                        size_height_percent: gradient_size_height_percent,
                        duration_us,
                        frame_rate,
                    },
                )
                .map_err(|message| QiCutRenderError::InvalidEffect {
                    clip_id: layer_id.to_owned(),
                    message,
                })?;
            } else {
                graph.push_str(&format!(";[{previous}]{draw_text}[{label}]"));
            }
            active_label = Some(label);
            continue;
        }

        let base_padding_px = if animation.preset == QiCutTextPreset::Blur {
            36_u32
        } else {
            (font_size_px.mul_add(0.25, part.width_px * 0.08))
                .ceil()
                .clamp(2.0, 1024.0) as u32
        };
        let shadow_padding_px = text_shadows
            .iter()
            .map(|shadow| {
                shadow.blur_radius_px * 3.0 + shadow.offset_x_px.abs().max(shadow.offset_y_px.abs())
            })
            .fold(0.0_f64, f64::max)
            .ceil()
            .clamp(0.0, 1024.0) as u32;
        let padding_px = base_padding_px.saturating_add(shadow_padding_px).min(1024);
        let local_width_px = part.width_px + f64::from(padding_px.saturating_mul(2));
        let local_height_px = font_size_px * 1.5 + f64::from(padding_px.saturating_mul(2));
        if !local_width_px.is_finite()
            || !local_height_px.is_finite()
            || local_width_px > f64::from(QICUT_RENDER_MAX_OUTPUT_DIMENSION)
            || local_height_px > f64::from(QICUT_RENDER_MAX_OUTPUT_DIMENSION)
        {
            return Err(QiCutRenderError::InvalidEffect {
                clip_id: layer_id.to_owned(),
                message: "split text part exceeds the 16384-pixel local render bound".to_owned(),
            });
        }
        let local_width = local_width_px.ceil().max(1.0) as u32;
        let local_height = local_height_px.ceil().max(1.0) as u32;
        let part_label = format!("qicut_text_part_{graph_key}_{part_number}");
        let local_base_label = format!("qicut_text_part_background_{graph_key}_{part_number}");
        let mut local_active_label = local_base_label.clone();
        graph.push_str(&format!(
            ";color=c=black@0:s={local_width}x{local_height}:r={}:d={},format=rgba[{local_base_label}]",
            qicut_rate(frame_rate),
            qicut_seconds(duration_us)
        ));
        for (shadow_index, shadow) in text_shadows.iter().enumerate().rev() {
            let shadow_label =
                format!("qicut_text_part_shadow_{graph_key}_{part_number}_{shadow_index}");
            qicut_append_blurred_text_shadow(
                &mut graph,
                &local_active_label,
                &shadow_label,
                &format!("qicut_text_part_shadow_graph_{graph_key}_{part_number}_{shadow_index}"),
                &file_name,
                &font_options,
                font_size_px,
                letter_spacing_px.unwrap_or(0.0),
                &padding_px.to_string(),
                &padding_px.to_string(),
                Some(&alpha_expression),
                "",
                shadow.offset_x_px,
                shadow.offset_y_px,
                shadow.blur_radius_px,
                &shadow.color,
                (local_width, local_height),
                duration_us,
                frame_rate,
            );
            local_active_label = shadow_label;
        }
        let local_text_label = format!("qicut_text_part_text_{graph_key}_{part_number}");
        let local_draw_text = format!(
            "{draw_text_base}:x={padding_px}:y={padding_px}:alpha='{escaped_alpha}':fix_bounds=1"
        );
        if let Some(gradient_fill) = text_gradient_fill {
            qicut_append_text_gradient_fill(
                &mut graph,
                QiCutTextGradientFilter {
                    fill: gradient_fill,
                    animated_stop_color_channels: gradient_stop_color_channels,
                    base_label: &local_active_label,
                    output_label: &local_text_label,
                    stem: &format!("qicut_text_gradient_{graph_key}_{part_number}"),
                    draw_text: &local_draw_text,
                    outline_width_px: text_outline_width_px,
                    outline_color: text_outline_color,
                    source_size: (local_width, local_height),
                    gradient_size: size,
                    gradient_origin: (
                        part.x_px - f64::from(padding_px),
                        part.y_px - f64::from(padding_px),
                    ),
                    position_x_percent: gradient_position_x_percent,
                    position_y_percent: gradient_position_y_percent,
                    size_width_percent: gradient_size_width_percent,
                    size_height_percent: gradient_size_height_percent,
                    duration_us,
                    frame_rate,
                },
            )
            .map_err(|message| QiCutRenderError::InvalidEffect {
                clip_id: layer_id.to_owned(),
                message,
            })?;
        } else {
            graph.push_str(&format!(
                ";[{local_active_label}]{draw_text_base}:borderw={}:bordercolor='{}':fontcolor='{}':x={padding_px}:y={padding_px}:alpha='{escaped_alpha}':fix_bounds=1[{local_text_label}]",
                qicut_decimal(text_outline_width_px),
                qicut_escape_filter_option(text_outline_color),
                qicut_escape_filter_option(color),
            ));
        }
        local_active_label = local_text_label;
        if animation.preset == QiCutTextPreset::Blur {
            let commands = qicut_text_blur_commands(
                animation,
                start_us,
                duration_us,
                frame_rate,
                layer_id,
                remaining_blur_commands,
            )?;
            let initial_sigma = if animation.direction == qicut_project::QiCutTextDirection::In {
                12.0
            } else {
                0.0
            };
            let blur = qicut_runtime_gblur_filter(
                &format!("text_{graph_key}_{part_number}"),
                initial_sigma,
                &commands,
            );
            graph.push_str(&format!(";[{local_active_label}]{blur}[{part_label}]"));
        } else {
            let zoom_expression = qicut_text_pop_zoom_expression(animation, start_us, frame_rate);
            let center_x = f64::from(padding_px) + part.width_px / 2.0;
            let center_y = f64::from(padding_px) + font_size_px / 2.0;
            let zoom_x = format!("({center_x})-({center_x})/zoom");
            let zoom_y = format!("({center_y})-({center_y})/zoom");
            graph.push_str(&format!(
                ";[{local_active_label}]zoompan=z='{}':x='{}':y='{}':d=1:s={local_width}x{local_height}:fps={},format=rgba[{part_label}]",
                qicut_escape_filter_expression(&zoom_expression),
                qicut_escape_filter_expression(&zoom_x),
                qicut_escape_filter_expression(&zoom_y),
                qicut_rate(frame_rate),
            ));
        }
        let previous = active_label
            .take()
            .expect("text animation background label is initialized");
        let composite_label = format!("qicut_text_canvas_{graph_key}_{part_number}");
        let overlay_x = qicut_decimal(part.x_px - f64::from(padding_px));
        let overlay_y = qicut_decimal(part.y_px - f64::from(padding_px));
        graph.push_str(&format!(
            ";[{previous}][{part_label}]overlay=x={overlay_x}:y={overlay_y}:eof_action=pass:shortest=1:format=auto,format=rgba[{composite_label}]"
        ));
        active_label = Some(composite_label);
    }
    if let Some(active_label) = active_label {
        graph.push_str(&format!(";[{active_label}]format=rgba[{output_label}]"));
    } else {
        graph.push_str(&format!("[{output_label}]"));
    }
    Ok(graph)
}

fn qicut_write_text_part(
    workspace: &std::path::Path,
    layer_index: usize,
    part_index: usize,
    text: &str,
) -> Result<NamedTempFile, QiCutRenderError> {
    let mut text_file = Builder::new()
        .prefix(&format!("QiCut-text-{layer_index}-{part_index}-"))
        .suffix(".txt")
        .tempfile_in(workspace)?;
    text_file.write_all(text.as_bytes())?;
    text_file.as_file().sync_all()?;
    Ok(text_file)
}

fn qicut_text_font_selector(
    font_family: &str,
    font_weight: f64,
    font_style: QiCutFontStyle,
) -> String {
    if font_weight == 400.0 && font_style == QiCutFontStyle::Normal {
        return font_family.to_owned();
    }
    let weight_name = match font_weight {
        weight if weight < 150.0 => "Thin",
        weight if weight < 250.0 => "ExtraLight",
        weight if weight < 350.0 => "Light",
        weight if weight < 450.0 => "Regular",
        weight if weight < 550.0 => "Medium",
        weight if weight < 650.0 => "SemiBold",
        weight if weight < 750.0 => "Bold",
        weight if weight < 850.0 => "ExtraBold",
        _ => "Black",
    };
    let slant_name = match font_style {
        QiCutFontStyle::Normal => "",
        QiCutFontStyle::Italic => " Italic",
        QiCutFontStyle::Oblique => " Oblique",
    };
    format!("{font_family}:style={weight_name}{slant_name}")
}

fn qicut_fontdb_text_style(font_style: QiCutFontStyle) -> fontdb::Style {
    match font_style {
        QiCutFontStyle::Normal => fontdb::Style::Normal,
        QiCutFontStyle::Italic => fontdb::Style::Italic,
        QiCutFontStyle::Oblique => fontdb::Style::Oblique,
    }
}

#[allow(clippy::too_many_arguments)]
fn qicut_text_font_metrics(
    font_family: &str,
    text: &str,
    font_size_px: f64,
    letter_spacing_px: f64,
    outline_width_px: f64,
    font_weight: f64,
    font_style: QiCutFontStyle,
    font_file: Option<&Path>,
) -> Option<QiCutTextFontMetrics> {
    let mut project_database = QiCutFontDatabase::new();
    let database = if let Some(path) = font_file {
        project_database.load_font_file(path).ok()?;
        &project_database
    } else {
        qicut_system_font_database()
    };
    let font_names = font_family
        .split(',')
        .map(|family| family.trim().trim_matches(['\'', '"']))
        .filter(|family| !family.is_empty())
        .collect::<Vec<_>>();
    let mut families = font_names
        .iter()
        .map(|family| match family.to_ascii_lowercase().as_str() {
            "serif" => QiCutFontFamily::Serif,
            "sans-serif" | "system-ui" => QiCutFontFamily::SansSerif,
            "monospace" => QiCutFontFamily::Monospace,
            "cursive" => QiCutFontFamily::Cursive,
            "fantasy" => QiCutFontFamily::Fantasy,
            _ => QiCutFontFamily::Name(family),
        })
        .collect::<Vec<_>>();
    if !families.contains(&QiCutFontFamily::SansSerif) {
        families.push(QiCutFontFamily::SansSerif);
    }
    let face_id = database.query(&QiCutFontQuery {
        families: &families,
        weight: fontdb::Weight(font_weight.round().clamp(1.0, 1000.0) as u16),
        stretch: fontdb::Stretch::Normal,
        style: qicut_fontdb_text_style(font_style),
    })?;
    let characters = text.chars().collect::<HashSet<_>>();
    database.with_face_data(face_id, |data, face_index| {
        let font = FontRef::from_index(data, face_index).ok()?;
        let cmap = font.cmap().ok()?;
        let horizontal_metrics = font.hmtx().ok()?;
        let units_per_em = f64::from(font.head().ok()?.units_per_em());
        if units_per_em <= 0.0 {
            return None;
        }
        let advance_by_character = characters
            .iter()
            .map(|character| {
                let advance = cmap
                    .map_codepoint(*character as u32)
                    .and_then(|glyph| horizontal_metrics.advance(glyph))
                    .map_or_else(
                        || qicut_text_fallback_advance(*character, font_size_px),
                        |advance| f64::from(advance) * font_size_px / units_per_em,
                    );
                (*character, advance)
            })
            .collect();
        Some(QiCutTextFontMetrics {
            font_size_px,
            letter_spacing_px,
            outline_width_px,
            advance_by_character,
        })
    })?
}

fn qicut_text_fallback_advance(character: char, font_size_px: f64) -> f64 {
    if character.is_whitespace()
        || matches!(character as u32, 0x0300..=0x036F | 0x0591..=0x05C7 | 0x064B..=0x065F)
    {
        0.0
    } else if character.is_ascii() {
        font_size_px * 0.56
    } else {
        font_size_px
    }
}

fn qicut_text_alignment_x_expression(
    text_align: QiCutTextAlign,
    padding_left_px: f64,
    padding_right_px: f64,
) -> String {
    let left = qicut_decimal(padding_left_px);
    let right = qicut_decimal(padding_right_px);
    match text_align {
        QiCutTextAlign::Left => left,
        QiCutTextAlign::Center => format!("{left}+(w-{left}-{right}-text_w)/2"),
        QiCutTextAlign::Right => format!("w-{right}-text_w"),
    }
}

fn qicut_text_line_y_positions(
    lines: &[&str],
    line_height_px: f64,
    paragraph_spacing_px: f64,
) -> Vec<f64> {
    let mut positions = Vec::with_capacity(lines.len());
    let mut y_px = 0.0;
    let mut has_content = false;
    let mut blank_lines = 0_usize;
    for line in lines {
        let is_blank = line.trim().is_empty();
        if !is_blank && blank_lines > 0 && has_content {
            y_px += paragraph_spacing_px;
        }
        positions.push(y_px);
        y_px += line_height_px;
        if is_blank {
            blank_lines = blank_lines.saturating_add(1);
        } else {
            blank_lines = 0;
            has_content = true;
        }
    }
    positions
}

fn qicut_layout_text_units(
    units: &[QiCutTextUnit],
    metrics: &QiCutTextFontMetrics,
    options: QiCutTextLayoutOptions,
) -> Vec<QiCutTextDrawPart> {
    let QiCutTextLayoutOptions {
        max_width_px,
        text_align,
        white_space,
        line_height_override_px,
        paragraph_spacing_override_px,
    } = options;
    let max_width_px = max_width_px.max(1.0);
    let line_height_px = line_height_override_px.unwrap_or(metrics.font_size_px * 1.2);
    let paragraph_spacing_px = paragraph_spacing_override_px.unwrap_or(0.0);
    let mut parts = Vec::new();
    let mut x_px = 0.0;
    let mut y_px = 0.0;
    let mut line_has_content = false;
    let mut consecutive_newlines = 0_usize;
    let mut has_text_content = false;
    let mut paragraph_gap_pending = false;
    for unit in units {
        if let Some(animation_index) = unit.animation_index {
            let display_lines = if white_space.wraps() {
                qicut_wrap_text_line(
                    &unit.text,
                    max_width_px,
                    metrics,
                    white_space.preserves_whitespace(),
                )
            } else {
                vec![unit.text.clone()]
            };
            for display_line in display_lines {
                if !display_line.trim().is_empty() {
                    if paragraph_gap_pending {
                        y_px += paragraph_spacing_px;
                        paragraph_gap_pending = false;
                    }
                    has_text_content = true;
                    consecutive_newlines = 0;
                }
                let width_px = metrics.measure(&display_line);
                if line_has_content {
                    x_px += metrics.letter_spacing_px;
                }
                if white_space.wraps() && line_has_content && x_px + width_px > max_width_px {
                    x_px = 0.0;
                    y_px += line_height_px;
                    consecutive_newlines = 0;
                }
                parts.push(QiCutTextDrawPart {
                    text: display_line,
                    x_px,
                    y_px,
                    width_px,
                    animation_index,
                });
                x_px += width_px;
                line_has_content = true;
            }
            continue;
        }
        for character in unit.text.chars() {
            if character == '\n' || character == '\r' {
                if character == '\n' {
                    x_px = 0.0;
                    y_px += line_height_px;
                    line_has_content = false;
                    consecutive_newlines = consecutive_newlines.saturating_add(1);
                    if consecutive_newlines >= 2 && has_text_content {
                        paragraph_gap_pending = true;
                    }
                }
                continue;
            }
            if !character.is_whitespace() {
                if paragraph_gap_pending {
                    y_px += paragraph_spacing_px;
                    paragraph_gap_pending = false;
                }
                consecutive_newlines = 0;
                has_text_content = true;
            }
            let character_width_px = metrics.measure(&character.to_string());
            if line_has_content {
                x_px += metrics.letter_spacing_px;
            }
            if white_space.wraps() && line_has_content && x_px + character_width_px > max_width_px {
                x_px = 0.0;
                y_px += line_height_px;
                consecutive_newlines = 0;
            }
            x_px += character_width_px;
            line_has_content = true;
        }
    }
    if text_align != QiCutTextAlign::Left {
        let mut line_widths = HashMap::new();
        for part in &parts {
            line_widths
                .entry(part.y_px.to_bits())
                .and_modify(|line_width: &mut f64| {
                    *line_width = line_width.max(part.x_px + part.width_px);
                })
                .or_insert(part.x_px + part.width_px);
        }
        for part in &mut parts {
            let line_width = line_widths
                .get(&part.y_px.to_bits())
                .copied()
                .unwrap_or(0.0);
            let slack = max_width_px - line_width;
            part.x_px += match text_align {
                QiCutTextAlign::Left => 0.0,
                QiCutTextAlign::Center => slack / 2.0,
                QiCutTextAlign::Right => slack,
            };
        }
    }
    parts
}

fn qicut_wrap_text_line(
    text: &str,
    max_width_px: f64,
    metrics: &QiCutTextFontMetrics,
    preserve_whitespace: bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut pending_space = String::new();
    let mut word = String::new();
    let mut flush_word = |word: &mut String, pending_space: &mut String, line: &mut String| {
        if word.is_empty() {
            return;
        }
        let separator = if line.is_empty() && !preserve_whitespace {
            String::new()
        } else {
            std::mem::take(pending_space)
        };
        let mut candidate = String::with_capacity(line.len() + separator.len() + word.len());
        candidate.push_str(line);
        candidate.push_str(&separator);
        candidate.push_str(word);
        if !line.is_empty() && metrics.measure(&candidate) > max_width_px {
            if preserve_whitespace {
                line.push_str(&separator);
            }
            lines.push(std::mem::take(line));
            line.push_str(word);
        } else {
            line.push_str(&separator);
            line.push_str(word);
            pending_space.clear();
        }
        word.clear();
    };
    for grapheme in qicut_project::qicut_text_graphemes(text) {
        if grapheme.chars().all(qicut_is_css_collapsible_whitespace) {
            flush_word(&mut word, &mut pending_space, &mut line);
            pending_space.push_str(&grapheme);
        } else if grapheme.chars().any(qicut_text_character_allows_cjk_break) {
            flush_word(&mut word, &mut pending_space, &mut line);
            word.push_str(&grapheme);
            flush_word(&mut word, &mut pending_space, &mut line);
        } else {
            word.push_str(&grapheme);
        }
    }
    flush_word(&mut word, &mut pending_space, &mut line);
    if preserve_whitespace {
        line.push_str(&pending_space);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn qicut_text_character_allows_cjk_break(character: char) -> bool {
    matches!(
        character as u32,
        0x2E80..=0xA4CF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF01..=0xFF60
            | 0x20000..=0x3134F
    )
}

fn qicut_is_css_collapsible_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{000c}')
}

fn qicut_text_entry_expression(
    animation: &QiCutTextAnimation,
    start_us: u64,
    time_expression: &str,
) -> String {
    let duration_us = animation.resolved_duration_us();
    if animation.preset == QiCutTextPreset::Typewriter {
        let end = qicut_seconds(start_us.saturating_add(duration_us));
        return if animation.direction == qicut_project::QiCutTextDirection::In {
            format!("if(gte({time_expression},{end}),1,0)")
        } else {
            format!("if(gte({time_expression},{end}),0,1)")
        };
    }
    let start = qicut_seconds(start_us);
    let end = qicut_seconds(start_us.saturating_add(duration_us));
    let linear = format!(
        "clip(({time_expression}-{start})/{},0,1)",
        qicut_seconds(duration_us)
    );
    let directed_progress = match animation.direction {
        qicut_project::QiCutTextDirection::In => linear,
        qicut_project::QiCutTextDirection::Out => format!("(1-({linear}))"),
    };
    let eased_progress = qicut_text_ease_out_expression(&directed_progress);
    match animation.direction {
        qicut_project::QiCutTextDirection::In => {
            format!("if(gte({time_expression},{end}),1,({eased_progress}))")
        }
        qicut_project::QiCutTextDirection::Out => {
            format!(
                "if(lt({time_expression},{start}),1,if(gte({time_expression},{end}),0,({eased_progress})))"
            )
        }
    }
}

fn qicut_text_ease_out_expression(progress: &str) -> String {
    let mut effects = vec![format!("st(0,{progress})")];
    for index in 1..=6 {
        let previous = format!("ld({})", index - 1);
        let x = format!("(1.74*pow({previous},2)-0.74*pow({previous},3))");
        let derivative = format!("max(0.000001,(3.48*{previous}-2.22*pow({previous},2)))");
        effects.push(format!(
            "st({index},clip({previous}-(({x}-ld(0))/{derivative}),0,1))"
        ));
    }
    let sequence = effects
        .into_iter()
        .map(|effect| format!("0*({effect})"))
        .collect::<Vec<_>>()
        .join("+");
    format!("({sequence}+3*pow(ld(6),2)-2*pow(ld(6),3))")
}

fn qicut_text_y_expression(
    preset: QiCutTextPreset,
    y_px: f64,
    font_size_px: f64,
    entry_expression: &str,
) -> String {
    match preset {
        QiCutTextPreset::Rise => format!(
            "({})+({})*(1-({entry_expression}))",
            qicut_decimal(y_px),
            qicut_decimal(font_size_px * 0.6)
        ),
        QiCutTextPreset::Drop => format!(
            "({})-({})*(1-({entry_expression}))",
            qicut_decimal(y_px),
            qicut_decimal(font_size_px * 0.8)
        ),
        _ => qicut_decimal(y_px),
    }
}

fn qicut_text_pop_zoom_expression(
    animation: &QiCutTextAnimation,
    start_us: u64,
    frame_rate: QiCutRational,
) -> String {
    let frame_time = format!("(on*{}/{})", frame_rate.denominator, frame_rate.numerator);
    let start = qicut_seconds(start_us);
    let duration = qicut_seconds(animation.resolved_duration_us());
    let progress = format!("clip(({frame_time}-{start})/{duration},0,1)");
    match animation.direction {
        qicut_project::QiCutTextDirection::In => {
            let first_segment = qicut_text_ease_out_expression(&format!("({progress}/0.7)"));
            let second_segment = qicut_text_ease_out_expression(&format!("(({progress}-0.7)/0.3)"));
            format!(
                "if(lte({progress},0.7),0.4+0.72*({first_segment}),1.12-0.12*({second_segment}))"
            )
        }
        qicut_project::QiCutTextDirection::Out => {
            let first_local = format!("clip({progress}/0.3,0,1)");
            let first_reverse = qicut_text_ease_out_expression(&format!("(1-{first_local})"));
            let second_local = format!("clip(({progress}-0.3)/0.7,0,1)");
            let second_reverse = qicut_text_ease_out_expression(&format!("(1-{second_local})"));
            format!(
                "if(lte({progress},0.3),1+0.12*(1-({first_reverse})),1.12-0.72*(1-({second_reverse})))"
            )
        }
    }
}

fn qicut_text_blur_commands(
    animation: &QiCutTextAnimation,
    start_us: u64,
    composition_duration_us: u64,
    frame_rate: QiCutRational,
    layer_id: &str,
    remaining_commands: &mut u128,
) -> Result<Vec<(String, f64)>, QiCutRenderError> {
    if frame_rate.numerator == 0 || frame_rate.denominator == 0 {
        return Err(QiCutRenderError::InvalidFrameRate);
    }
    if start_us >= composition_duration_us {
        return Ok(Vec::new());
    }
    let duration_us = animation.resolved_duration_us();
    let end_us = start_us
        .saturating_add(duration_us)
        .min(composition_duration_us);
    let frame_denominator = 1_000_000_u128 * u128::from(frame_rate.denominator);
    let frame_numerator = u128::from(frame_rate.numerator);
    let first_frame = (u128::from(start_us) * frame_numerator).div_ceil(frame_denominator);
    let last_frame = (u128::from(end_us) * frame_numerator).div_ceil(frame_denominator);
    let frame_count = last_frame.saturating_sub(first_frame).saturating_add(1);
    if frame_count > *remaining_commands {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: layer_id.to_owned(),
            message: format!(
                "split text blur exceeds the {QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS}-command render budget"
            ),
        });
    }
    let mut commands = Vec::with_capacity(frame_count as usize);
    let mut previous = None;
    for frame_index in first_frame..=last_frame {
        let frame_time_us = frame_index
            .saturating_mul(u128::from(frame_rate.denominator))
            .saturating_mul(1_000_000)
            / frame_numerator;
        let Ok(frame_time_us) = u64::try_from(frame_time_us) else {
            return Err(QiCutRenderError::InvalidEffect {
                clip_id: layer_id.to_owned(),
                message: "split text blur frame timestamp exceeds the timeline range".to_owned(),
            });
        };
        let entry = animation.unit_progress_at_start(start_us, frame_time_us);
        let sigma = 12.0 * (1.0 - entry);
        let rounded = qicut_decimal(sigma);
        if previous != Some(rounded.clone()) {
            commands.push((qicut_seconds(frame_time_us), sigma));
            previous = Some(rounded);
        }
    }
    *remaining_commands = remaining_commands.saturating_sub(commands.len() as u128);
    Ok(commands)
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
        QiCutShape::Rectangle => {
            format!("color=c='{color}':s={width}x{height}:r={frame_rate}:d={duration},format=rgba")
        }
        QiCutShape::Line => format!(
            "color=c='{color}':s={width}x{height}:r={frame_rate}:d={duration},format=rgba,{}",
            qicut_geq_rgb_filter("r(X,Y)", "g(X,Y)", "b(X,Y)")
                + &format!(
                    ":a='{}'",
                    qicut_escape_filter_expression(
                        "if(between(Y,(H-max(2,H*0.02))/2,(H+max(2,H*0.02))/2),alpha(X,Y),0)"
                    )
                )
        ),
        QiCutShape::Ellipse => format!(
            "color=c='{color}':s={width}x{height}:r={frame_rate}:d={duration},format=rgba,{}",
            qicut_geq_rgb_filter("r(X,Y)", "g(X,Y)", "b(X,Y)",)
                + &format!(
                    ":a='{}'",
                    qicut_escape_filter_expression(
                        "if(lt(pow((X-W/2)/max(W/2,1),2)+pow((Y-H/2)/max(H/2,1),2),1),alpha(X,Y),0)"
                    )
                )
        ),
    };
    format!("{source}[qicut_layer_source_{index}]")
}

fn qicut_animated_shape_layer_filter(
    shape: QiCutShape,
    track: &QiCutAnimationTrack,
    width: u32,
    height: u32,
    frame_rate: &str,
    duration_us: u64,
    index: usize,
) -> Option<String> {
    let source = qicut_animated_shape_color_filter(
        shape,
        track,
        width,
        height,
        frame_rate,
        &qicut_seconds(duration_us),
    )?;
    Some(format!("{source}[qicut_layer_source_{index}]"))
}

fn qicut_animated_shape_color_filter(
    shape: QiCutShape,
    track: &QiCutAnimationTrack,
    width: u32,
    height: u32,
    frame_rate: &str,
    duration: &str,
) -> Option<String> {
    let red =
        qicut_animation_expression(track, "T", QiCutAnimationComponent::ColorPremultipliedRed)?;
    let green =
        qicut_animation_expression(track, "T", QiCutAnimationComponent::ColorPremultipliedGreen)?;
    let blue =
        qicut_animation_expression(track, "T", QiCutAnimationComponent::ColorPremultipliedBlue)?;
    let alpha = qicut_animation_expression(track, "T", QiCutAnimationComponent::ColorAlpha)?;
    let mask = match shape {
        QiCutShape::Rectangle => "1".to_owned(),
        QiCutShape::Line => "if(between(Y,(H-max(2,H*0.02))/2,(H+max(2,H*0.02))/2),1,0)".to_owned(),
        QiCutShape::Ellipse => {
            "if(lt(pow((X-W/2)/max(W/2,1),2)+pow((Y-H/2)/max(H/2,1),2),1),1,0)".to_owned()
        }
    };
    let unpremultiply =
        |channel: &str| format!("if(gt(({alpha}),0.000001),({channel})/({alpha})*255,0)");
    let alpha_expression = format!("({alpha})*255*({mask})");
    Some(format!(
        "color=c=black@0:s={width}x{height}:r={frame_rate}:d={duration},format=rgba,geq=r='{}':g='{}':b='{}':a='{}'",
        qicut_escape_filter_expression(&unpremultiply(&red)),
        qicut_escape_filter_expression(&unpremultiply(&green)),
        qicut_escape_filter_expression(&unpremultiply(&blue)),
        qicut_escape_filter_expression(&alpha_expression),
    ))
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

fn qicut_object_fit_filter(
    fit: QiCutObjectFit,
    position: QiCutObjectPosition,
    width: u32,
    height: u32,
) -> String {
    let x_percent = position.x_percent / 100.0;
    let y_percent = position.y_percent / 100.0;
    match fit {
        QiCutObjectFit::Contain if position == QiCutObjectPosition::default() => format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black@0"
        ),
        QiCutObjectFit::Contain => format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)*{x_percent:.6}:(oh-ih)*{y_percent:.6}:color=black@0"
        ),
        QiCutObjectFit::Cover if position == QiCutObjectPosition::default() => format!(
            "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}"
        ),
        QiCutObjectFit::Cover => format!(
            "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}:(iw-ow)*{x_percent:.6}:(ih-oh)*{y_percent:.6}"
        ),
        QiCutObjectFit::Fill => format!("scale={width}:{height}"),
    }
}

fn qicut_object_fit_filter_animated_position(
    fit: QiCutObjectFit,
    width: u32,
    height: u32,
    x_percent: &str,
    y_percent: &str,
) -> String {
    let x = format!("({x_percent})/100");
    let y = format!("({y_percent})/100");
    match fit {
        QiCutObjectFit::Contain => format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:x='(ow-iw)*{x}':y='(oh-ih)*{y}':color=black@0:eval=frame"
        ),
        QiCutObjectFit::Cover => format!(
            "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}:x='(iw-ow)*{x}':y='(ih-oh)*{y}':exact=1"
        ),
        QiCutObjectFit::Fill => format!("scale={width}:{height}"),
    }
}

struct QiCutImageSourceFilterContext<'a> {
    layer: &'a QiCutLayer,
    input_index: usize,
    stream_index: u32,
    duration: &'a str,
    rate: &'a str,
    width: u32,
    height: u32,
    layer_index: usize,
}

fn qicut_image_layer_source_filter_graph(context: QiCutImageSourceFilterContext<'_>) -> String {
    let QiCutImageSourceFilterContext {
        layer,
        input_index,
        stream_index,
        duration,
        rate,
        width,
        height,
        layer_index,
    } = context;
    let size_track = layer.animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::BackgroundImageSize && !track.keyframes.is_empty()
    });
    let position_track = layer.animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::BackgroundImagePosition
            && !track.keyframes.is_empty()
    });
    if let Some(track) = size_track
        && let (Some(size_width_percent), Some(size_height_percent)) = (
            qicut_animation_expression(track, "t", QiCutAnimationComponent::X),
            qicut_animation_expression(track, "t", QiCutAnimationComponent::Y),
        )
    {
        let position_x_percent = position_track
            .and_then(|track| qicut_animation_expression(track, "t", QiCutAnimationComponent::X))
            .unwrap_or_else(|| qicut_decimal(layer.visual.object_position.x_percent));
        let position_y_percent = position_track
            .and_then(|track| qicut_animation_expression(track, "t", QiCutAnimationComponent::Y))
            .unwrap_or_else(|| qicut_decimal(layer.visual.object_position.y_percent));
        return qicut_background_image_size_filter_graph(QiCutBackgroundImageSizeFilter {
            input_index,
            stream_index,
            duration,
            rate,
            width,
            height,
            size_width_percent: &size_width_percent,
            size_height_percent: &size_height_percent,
            position_x_percent: &position_x_percent,
            position_y_percent: &position_y_percent,
            layer_index,
        });
    }

    let fit = position_track
        .and_then(|track| {
            let x = qicut_animation_expression(track, "t", QiCutAnimationComponent::X)?;
            let y = qicut_animation_expression(track, "t", QiCutAnimationComponent::Y)?;
            Some(qicut_object_fit_filter_animated_position(
                layer.visual.fit,
                width,
                height,
                &x,
                &y,
            ))
        })
        .unwrap_or_else(|| {
            qicut_object_fit_filter(
                layer.visual.fit,
                layer.visual.object_position,
                width,
                height,
            )
        });
    format!(
        "[{input_index}:{stream_index}]trim=duration={duration},setpts=PTS-STARTPTS,fps={rate},{fit},setsar=1,format=rgba[qicut_layer_source_{layer_index}]"
    )
}

struct QiCutBackgroundImageSizeFilter<'a> {
    input_index: usize,
    stream_index: u32,
    duration: &'a str,
    rate: &'a str,
    width: u32,
    height: u32,
    size_width_percent: &'a str,
    size_height_percent: &'a str,
    position_x_percent: &'a str,
    position_y_percent: &'a str,
    layer_index: usize,
}

fn qicut_background_image_size_filter_graph(filter: QiCutBackgroundImageSizeFilter<'_>) -> String {
    let QiCutBackgroundImageSizeFilter {
        input_index,
        stream_index,
        duration,
        rate,
        width,
        height,
        size_width_percent,
        size_height_percent,
        position_x_percent,
        position_y_percent,
        layer_index,
    } = filter;
    format!(
        "color=c=black@0:s={width}x{height}:r={rate}:d={duration},format=rgba[qicut_bg_canvas_{layer_index}];[{input_index}:{stream_index}]trim=duration={duration},setpts=PTS-STARTPTS,fps={rate},scale=w='min({QICUT_RENDER_MAX_LAYER_DIMENSION},max(1,{width}*({size_width_percent})/100))':h='min({QICUT_RENDER_MAX_LAYER_DIMENSION},max(1,{height}*({size_height_percent})/100))':eval=frame,setsar=1,format=rgba[qicut_scaled_bg_{layer_index}];[qicut_bg_canvas_{layer_index}][qicut_scaled_bg_{layer_index}]overlay=x='(W-w)*({position_x_percent})/100':y='(H-h)*({position_y_percent})/100':eval=frame:eof_action=pass:shortest=1:format=auto[qicut_layer_source_{layer_index}]"
    )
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
        "[{backdrop}]format=rgba,split=2[{id}_back_final][{id}_back_input];[{id}_back_input]split=2[{id}_back_rgb_input][{id}_back_alpha_input];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_back_rgb_input]format=gbrp[{id}_back_rgb];[{id}_back_alpha_input]alphaextract,format=gray[{id}_back_alpha];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_layer]format=rgba,split=2[{id}_source_rgb_input][{id}_source_alpha_input];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_source_rgb_input]format=gbrp,split=2[{id}_source_rgb][{id}_source_original];[{id}_source_alpha_input]alphaextract,format=gray[{id}_source_alpha];"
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
        "[{id}_source_original][{id}_mode_rgb][{id}_back_alpha]maskedmerge=planes=7[{id}_effective_rgb];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_effective_rgb][{id}_source_alpha]alphamerge,format=rgba[{id}_effective_rgba];"
    ));
    filter_graph.push_str(&format!(
        "[{id}_back_final][{id}_effective_rgba]overlay=x=0:y=0:eof_action=pass:shortest=0:repeatlast=0:format=auto[{output}];"
    ));
    Ok(())
}

fn qicut_layer_visual_geometry(
    layer: &QiCutLayer,
    source_dimensions: (u32, u32),
    duration_us: u64,
    frame_rate: QiCutRational,
    filter_stage_count: u128,
    stage_size: (u32, u32),
    custom_mask_context: QiCutRenderCustomMaskContext<'_>,
) -> Result<QiCutVisualGeometry, QiCutRenderError> {
    let (width, height) = source_dimensions;
    let custom_mask_images = custom_mask_context.images;
    let custom_mask_temp_dir = custom_mask_context.temp_dir;
    let (stage_width, stage_height) = stage_size;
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
    let drop_shadow_tracks = qicut_animated_drop_shadow_tracks(&layer.animations);
    let glow_max = glow_track.map(qicut_scalar_track_max).unwrap_or(0.0);
    let glow_padding = qicut_static_shadow_padding(&visual.effects, glow_max, &drop_shadow_tracks);
    let render_width = width
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= QICUT_RENDER_MAX_OUTPUT_DIMENSION)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: layer.id.clone(),
            message: "CSS shadow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;
    let render_height = height
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= QICUT_RENDER_MAX_OUTPUT_DIMENSION)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: layer.id.clone(),
            message: "CSS shadow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;
    let filter_command_budget =
        QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS / filter_stage_count.max(1);
    let mut shadow_padding_inserted = false;
    if let Some(glow_track) = glow_track.filter(|track| qicut_scalar_track_max(track) > 0.0) {
        filters.push(QiCutVisualFilter::Chain(format!(
            "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
        )));
        shadow_padding_inserted = true;
        filters.push(QiCutVisualFilter::CssGlow {
            inset: false,
            inset_expression: None,
            render_shadow_only: false,
            offset_x_expression: "0".to_owned(),
            offset_y_expression: "0".to_owned(),
            spread_expression: "0".to_owned(),
            max_spread_px: 0,
            sigma_px: qicut_scalar_track_initial(glow_track, 0),
            red_expression: "255".to_owned(),
            green_expression: "255".to_owned(),
            blue_expression: "255".to_owned(),
            alpha_expression: "0.85".to_owned(),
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
        qicut_animated_filter_tracks(&layer.animations, "t", &visual.effects)
            .into_iter()
            .map(QiCutVisualFilter::Chain),
    );
    let mut blur_effect_seen = false;
    let mut drop_shadow_index = 0_usize;
    for effect in &visual.effects {
        match effect {
            QiCutEffect::GaussianBlur { sigma_px } => {
                if let Some(blur_track) =
                    blur_track.filter(|track| qicut_scalar_track_max(track) > 0.0)
                {
                    if !blur_effect_seen {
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
                } else if blur_track.is_none() && *sigma_px > 0.0 {
                    filters.push(QiCutVisualFilter::Chain(format!(
                        "gblur=sigma={}",
                        qicut_decimal(*sigma_px)
                    )));
                }
                blur_effect_seen = true;
            }
            QiCutEffect::CssGlow { sigma_px } => {
                if glow_track.is_none() && *sigma_px > 0.0 {
                    if !shadow_padding_inserted {
                        filters.push(QiCutVisualFilter::Chain(format!(
                            "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
                        )));
                        shadow_padding_inserted = true;
                    }
                    filters.push(QiCutVisualFilter::CssGlow {
                        inset: false,
                        inset_expression: None,
                        render_shadow_only: false,
                        offset_x_expression: "0".to_owned(),
                        offset_y_expression: "0".to_owned(),
                        spread_expression: "0".to_owned(),
                        max_spread_px: 0,
                        sigma_px: *sigma_px,
                        red_expression: "255".to_owned(),
                        green_expression: "255".to_owned(),
                        blue_expression: "255".to_owned(),
                        alpha_expression: "0.85".to_owned(),
                        commands: Vec::new(),
                        width: render_width,
                        height: render_height,
                    });
                }
            }
            QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px,
                inset,
                color,
                alpha,
            } => {
                let track = drop_shadow_tracks.get(drop_shadow_index).copied().flatten();
                drop_shadow_index += 1;
                if !shadow_padding_inserted {
                    filters.push(QiCutVisualFilter::Chain(format!(
                        "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
                    )));
                    shadow_padding_inserted = true;
                }
                if let Some(track) = track {
                    filters.extend(qicut_animated_drop_shadow_filters(
                        track,
                        QiCutAnimatedDropShadowContext {
                            time,
                            animation_offset_us: 0,
                            duration_us,
                            frame_rate,
                            object_id: &layer.id,
                            max_commands: filter_command_budget,
                            inset: *inset,
                            render_shadow_only: layer.render_shadow_only,
                            width: render_width,
                            height: render_height,
                        },
                    )?);
                } else {
                    filters.push(QiCutVisualFilter::CssGlow {
                        inset: *inset,
                        inset_expression: None,
                        render_shadow_only: layer.render_shadow_only,
                        offset_x_expression: qicut_decimal(*offset_x_px),
                        offset_y_expression: qicut_decimal(*offset_y_px),
                        spread_expression: qicut_decimal(*spread_px),
                        max_spread_px: qicut_static_drop_shadow_max_spread(*spread_px),
                        sigma_px: *sigma_px,
                        red_expression: qicut_decimal(qicut_shadow_color_channel(color, 0)),
                        green_expression: qicut_decimal(qicut_shadow_color_channel(color, 2)),
                        blue_expression: qicut_decimal(qicut_shadow_color_channel(color, 4)),
                        alpha_expression: qicut_decimal(*alpha),
                        commands: Vec::new(),
                        width: render_width,
                        height: render_height,
                    });
                }
            }
            _ => {
                let animated = qicut_animated_filter_for_effect(effect, &layer.animations, time);
                let filter = animated.or_else(|| match effect {
                    QiCutEffect::Brightness { value } => {
                        Some(format!("eq=brightness={}", qicut_decimal(*value)))
                    }
                    QiCutEffect::Contrast { value } => {
                        Some(format!("eq=contrast={}", qicut_decimal(*value)))
                    }
                    QiCutEffect::Saturation { value } => {
                        Some(format!("eq=saturation={}", qicut_decimal(*value)))
                    }
                    QiCutEffect::Gamma { value } => {
                        Some(format!("eq=gamma={}", qicut_decimal(*value)))
                    }
                    QiCutEffect::Hue { degrees } => Some(qicut_filter_animation(
                        QiCutAnimatedProperty::FilterHueDeg,
                        &qicut_decimal(*degrees),
                    )),
                    QiCutEffect::BoxBlur { radius_px } if *radius_px > 0.0 => Some(format!(
                        "boxblur=luma_radius={radius}:luma_power=1:chroma_radius={radius}:chroma_power=1:alpha_radius={radius}:alpha_power=1",
                        radius = qicut_decimal(*radius_px)
                    )),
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
                    QiCutEffect::FilterSepia { amount } => Some(qicut_filter_animation(
                        QiCutAnimatedProperty::FilterSepia,
                        &qicut_decimal(*amount),
                    )),
                    QiCutEffect::FilterInvert { amount } => Some(qicut_filter_animation(
                        QiCutAnimatedProperty::FilterInvert,
                        &qicut_decimal(*amount),
                    )),
                    _ => None,
                });
                if let Some(filter) = filter {
                    filters.push(QiCutVisualFilter::Chain(filter));
                }
            }
        }
    }
    if !blur_effect_seen
        && let Some(blur_track) = blur_track.filter(|track| qicut_scalar_track_max(track) > 0.0)
    {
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
    for track in drop_shadow_tracks.iter().skip(drop_shadow_index).flatten() {
        if !shadow_padding_inserted {
            filters.push(QiCutVisualFilter::Chain(format!(
                "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
            )));
            shadow_padding_inserted = true;
        }
        filters.push(qicut_animated_drop_shadow_filter(
            track,
            QiCutAnimatedDropShadowContext {
                time,
                animation_offset_us: 0,
                duration_us,
                frame_rate,
                object_id: &layer.id,
                max_commands: filter_command_budget,
                inset: false,
                render_shadow_only: false,
                width: render_width,
                height: render_height,
            },
        )?);
    }
    if let Some(mask) = visual.mask {
        let mask_expressions = qicut_mask_expressions(
            &mask,
            &layer.animations,
            time,
            QiCutAnimatedProperty::MaskCornerRadiiPercent,
        );
        filters.push(QiCutVisualFilter::Chain(qicut_mask_filter(
            &mask,
            width,
            height,
            glow_padding,
            &mask_expressions,
        )));
        if let Some(stroke) = &visual.mask_stroke
            && let Some(filter) = qicut_mask_stroke_filter(
                &mask,
                stroke,
                width,
                height,
                glow_padding,
                &mask_expressions,
            )
        {
            filters.push(QiCutVisualFilter::Chain(filter));
        }
    }
    if visual.border_radius_percent.is_some()
        || qicut_animated_filter_track(
            &layer.animations,
            QiCutAnimatedProperty::BorderRadiusPercent,
        )
        .is_some()
    {
        let radius_mask = qicut_border_radius_mask(visual.border_radius_percent);
        let expressions = qicut_mask_expressions(
            &radius_mask,
            &layer.animations,
            time,
            QiCutAnimatedProperty::BorderRadiusPercent,
        );
        filters.push(QiCutVisualFilter::Chain(qicut_mask_filter(
            &radius_mask,
            width,
            height,
            glow_padding,
            &expressions,
        )));
    }
    if let Some(mask_fade) = visual.mask_fade
        && let Some(filter) = qicut_mask_fade_filter(&mask_fade, width, height, glow_padding)
    {
        filters.push(QiCutVisualFilter::Chain(filter));
    }
    let custom_mask_animation = layer
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::CustomMaskCss);
    let custom_mask_animation_time = time.replace('t', "T");
    let animated_custom_mask = custom_mask_animation
        .map(|track| {
            qicut_custom_mask_css_animation_filter(
                track,
                width,
                height,
                glow_padding,
                &custom_mask_animation_time,
            )
        })
        .transpose()
        .map_err(|message| QiCutRenderError::InvalidEffect {
            clip_id: layer.id.clone(),
            message,
        })?
        .flatten();
    if let Some(filter) = animated_custom_mask {
        filters.push(QiCutVisualFilter::Chain(filter));
    } else if let Some(mask) = visual.custom_mask_css.as_ref() {
        let filter = qicut_custom_mask_visual_filter(
            mask,
            &layer.id,
            width,
            height,
            glow_padding,
            custom_mask_images,
            Some(custom_mask_temp_dir),
        )
        .map_err(|message| QiCutRenderError::InvalidEffect {
            clip_id: layer.id.clone(),
            message,
        })?;
        filters.push(filter);
    }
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
    let mut x = qicut_overlay_coordinate(
        position_x.as_deref(),
        visual.x_px - f64::from(glow_padding),
        offset_x,
        anchor_offset.as_ref().map(|(x, _)| x.as_str()),
    );
    let mut y = qicut_overlay_coordinate(
        position_y.as_deref(),
        visual.y_px - f64::from(glow_padding),
        offset_y,
        anchor_offset.as_ref().map(|(_, y)| y.as_str()),
    );
    let opacity = layer
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::Opacity)
        .and_then(|track| qicut_animation_expression(track, "T", QiCutAnimationComponent::Scalar));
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
    if qicut_has_3d_transform(visual.transform_3d, &layer.animations) {
        let perspective = qicut_perspective_filter(
            &layer.id,
            visual.transform_3d,
            &layer.animations,
            visual.x_px,
            visual.y_px,
            visual.anchor,
            width,
            height,
            stage_width,
            stage_height,
            time,
            time,
        )?;
        filters.push(QiCutVisualFilter::Perspective3d {
            width: stage_width,
            height: stage_height,
            duration: qicut_seconds(duration_us),
            x,
            y,
            filter: perspective,
        });
        x = "0".to_owned();
        y = "0".to_owned();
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
    // FFmpeg accepts six/eight digit hex colors. CSS also permits short forms.
    let expanded;
    let value = if let Some(hex) = value.strip_prefix('#')
        && matches!(hex.len(), 3 | 4)
        && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        expanded = format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>());
        expanded.as_str()
    } else {
        value
    };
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

fn qicut_media_cache_identity_path(asset: &QiCutAsset) -> String {
    let Some(source_path) = &asset.linked_source_path else {
        return asset.relative_path.clone();
    };
    let source_digest = qicut_cache_digest(source_path.as_bytes());
    format!("{}#{source_digest:016x}", asset.relative_path)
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
    let expected_samples = (u128::from(requested_duration_us) * u128::from(sample_rate_hz))
        .div_ceil(1_000_000) as usize;
    let missing_samples = expected_samples.saturating_sub(sample_count);
    let max_trailing_silence_samples = (sample_rate_hz as usize).saturating_mul(2);
    if missing_samples > max_trailing_silence_samples {
        return Err(QiCutRenderError::WaveformPcmInvalid);
    }
    // Some containers advertise a slightly longer audio duration than FFmpeg can decode.
    // Treat a bounded final gap as silence while keeping larger truncations as decode errors.
    let bin_aligned_sample_count = expected_points
        .checked_mul(samples_per_bin)
        .ok_or(QiCutRenderError::WaveformPcmInvalid)?;
    let mut padded_pcm = Vec::new();
    let pcm = if sample_count < bin_aligned_sample_count {
        let byte_count = bin_aligned_sample_count
            .checked_mul(2)
            .ok_or(QiCutRenderError::WaveformPcmInvalid)?;
        padded_pcm.extend_from_slice(pcm);
        padded_pcm.resize(byte_count, 0);
        padded_pcm.as_slice()
    } else {
        pcm
    };
    let sample_count = pcm.len() / 2;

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

fn qicut_parse_ebur128_summary(
    stderr: &[u8],
) -> Result<QiCutLoudnessMeasurement, QiCutRenderError> {
    let log = String::from_utf8_lossy(stderr);
    let summary = log
        .rsplit_once("Summary:")
        .map(|(_, summary)| summary)
        .ok_or_else(|| {
            QiCutRenderError::Media(
                "FFmpeg loudness analysis did not return an EBU R128 summary".into(),
            )
        })?;
    let parse_value = |label: &str| -> Result<Option<f64>, QiCutRenderError> {
        let value = summary
            .lines()
            .find_map(|line| {
                let (field, value) = line.trim().split_once(':')?;
                (field == label)
                    .then_some(value.split_whitespace().next())
                    .flatten()
            })
            .ok_or_else(|| {
                QiCutRenderError::Media(format!("FFmpeg loudness summary is missing {label}"))
            })?;
        if value == "-inf" {
            return Ok(None);
        }
        let value = value.parse::<f64>().map_err(|_| {
            QiCutRenderError::Media(format!(
                "FFmpeg loudness summary contains an invalid {label} value"
            ))
        })?;
        if !value.is_finite() {
            return Err(QiCutRenderError::Media(format!(
                "FFmpeg loudness summary contains a non-finite {label} value"
            )));
        }
        Ok(Some(value))
    };
    let integrated_lufs = parse_value("I")?.filter(|value| *value > -70.0);
    let loudness_range_lu = parse_value("LRA")?;
    let true_peak_dbfs = parse_value("Peak")?;
    Ok(QiCutLoudnessMeasurement {
        integrated_lufs,
        loudness_range_lu,
        true_peak_dbfs,
    })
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
    let audio_gain_track = clip
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::AudioGain);
    let animated_gain = audio_gain_track.and_then(|track| {
        let animation_time = format!("(t+{})", qicut_seconds(clip.animation_offset_us));
        qicut_animation_expression(track, &animation_time, QiCutAnimationComponent::Scalar)
    });
    let audio_gain = animated_gain.as_ref().map_or_else(
        || format!("{:.8}", clip.audio_gain),
        |expression| expression.clone(),
    );
    let has_animated_gain = animated_gain.is_some();
    let audio_gain = if (schedule.track_gain - 1.0).abs() > f64::EPSILON {
        format!("({audio_gain})*{:.8}", schedule.track_gain)
    } else {
        audio_gain
    };
    if clip.audio_fade_in_us > 0 || clip.audio_fade_out_us > 0 || has_animated_gain {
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
        let expression = if envelope.is_empty() {
            audio_gain
        } else {
            format!("({audio_gain})*{}", envelope.join("*"))
        };
        filter.push_str(&format!(
            ",volume='{}':eval=frame",
            qicut_escape_filter_expression(&expression)
        ));
    } else {
        filter.push_str(&format!(",volume={audio_gain}"));
    }
    let audio_pan_track = clip
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::AudioPan);
    let animated_pan = audio_pan_track.and_then(|track| {
        let animation_time = format!("(t+{})", qicut_seconds(clip.animation_offset_us));
        qicut_animation_expression(track, &animation_time, QiCutAnimationComponent::Scalar)
    });
    let mut pan_output_chain = false;
    if let Some(expression) = animated_pan {
        let left = format!("qicut_pan_left_{audio_index}");
        let right = format!("qicut_pan_right_{audio_index}");
        let input_label = format!("qicut_pan_input_{audio_index}");
        let merged = format!("qicut_pan_merged_{audio_index}");
        let pan = qicut_escape_filter_expression(&expression);
        filter.push_str(&format!(
            ",aformat=channel_layouts=stereo[{input_label}];[{input_label}]channelsplit=channel_layout=stereo[{left}][{right}];[{left}]volume='max(0,min(1,1-({pan})))':eval=frame[qicut_pan_left_balanced_{audio_index}];[{right}]volume='max(0,min(1,1+({pan})))':eval=frame[qicut_pan_right_balanced_{audio_index}];[qicut_pan_left_balanced_{audio_index}][qicut_pan_right_balanced_{audio_index}]amerge=inputs=2[{merged}];[{merged}]"
        ));
        pan_output_chain = true;
    } else if clip.audio_pan.abs() > f64::EPSILON {
        filter.push_str(&format!(
            ",aformat=channel_layouts=stereo,stereotools=balance_out={:.6}",
            clip.audio_pan
        ));
    }
    if schedule.track_pan.abs() > f64::EPSILON {
        if !pan_output_chain {
            filter.push(',');
        }
        filter.push_str(&format!(
            "aformat=channel_layouts=stereo,stereotools=balance_out={:.6}",
            schedule.track_pan
        ));
        pan_output_chain = false;
    }
    let delay_samples =
        u128::from(schedule.timeline_start_us) * u128::from(schedule.sample_rate_hz) / 1_000_000;
    if !pan_output_chain {
        filter.push(',');
    }
    filter.push_str(&format!(
        "adelay=delays={delay_samples}S:all=1[a{audio_index}]"
    ));
    filter
}

fn qicut_append_color_adjust_grade_filters(
    adjust: &QiCutColorAdjust,
    clip_id: &str,
    acescct_working_space: bool,
    lut_paths: QiCutRenderLutPaths<'_>,
    filters: &mut Vec<QiCutVisualFilter>,
) -> Result<(), QiCutRenderError> {
    if !acescct_working_space {
        filters.extend(
            qicut_color_adjust_filters(adjust)
                .into_iter()
                .map(QiCutVisualFilter::Chain),
        );
        return Ok(());
    }
    if *adjust == QiCutColorAdjust::default() {
        return Ok(());
    }
    let cache_key = serde_json::to_string(adjust)
        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
    let stages =
        lut_paths
            .color_adjust
            .get(&cache_key)
            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                clip_id: clip_id.to_owned(),
                message: "ACEScct basic color-grade LUTs were not prepared for rendering"
                    .to_owned(),
            })?;
    if let Some(path) = &stages.primary {
        filters.push(QiCutVisualFilter::Chain(format!(
            "lut1d=file='{}':interp=linear",
            qicut_escape_filter_option(&path.to_string_lossy())
        )));
    }
    if (stages.saturation - 1.0).abs() > f64::EPSILON {
        filters.push(QiCutVisualFilter::Chain(qicut_css_saturation_filter(
            &qicut_decimal(stages.saturation),
        )));
    }
    if let Some(path) = &stages.tone {
        filters.push(QiCutVisualFilter::Chain(format!(
            "lut1d=file='{}':interp=linear",
            qicut_escape_filter_option(&path.to_string_lossy())
        )));
    }
    Ok(())
}
fn qicut_append_shared_color_grade_filters(
    grade: &QiCutClipColorGrade,
    clip_id: &str,
    acescct_working_space: bool,
    lut_paths: QiCutRenderLutPaths<'_>,
    filters: &mut Vec<QiCutVisualFilter>,
) -> Result<(), QiCutRenderError> {
    qicut_append_color_adjust_grade_filters(
        &grade.color_adjust,
        clip_id,
        acescct_working_space,
        lut_paths,
        filters,
    )?;
    if grade.color_wheels != QiCutColorWheels::default() {
        let cache_key = serde_json::to_string(&(&grade.color_wheels, acescct_working_space))
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        let path = lut_paths.color_wheels.get(&cache_key).ok_or_else(|| {
            QiCutRenderError::InvalidEffect {
                clip_id: clip_id.to_owned(),
                message: "shared color wheel LUT was not prepared for rendering".to_owned(),
            }
        })?;
        filters.push(QiCutVisualFilter::Chain(format!(
            "lut1d=file='{}':interp=linear",
            qicut_escape_filter_option(&path.to_string_lossy())
        )));
    }

    for effect in &grade.color_effects {
        let filter = match effect {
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
            QiCutEffect::FilterSepia { amount } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterSepia,
                &qicut_decimal(*amount),
            )),
            QiCutEffect::FilterInvert { amount } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterInvert,
                &qicut_decimal(*amount),
            )),
            QiCutEffect::OpenFilmFilter {
                amount,
                matrix,
                saturation,
                curves,
                ..
            } => {
                if let Some(matrix) = matrix {
                    let matrix_component = |row: &[f64], diagonal: usize| {
                        let coefficient = |index: usize| {
                            let neutral = if index == diagonal { 1.0 } else { 0.0 };
                            qicut_decimal(qicut_openfilm_filter_interpolate(
                                neutral, row[index], *amount,
                            ))
                        };
                        format!(
                            "clip(r(X,Y)*{}+g(X,Y)*{}+b(X,Y)*{}+255*{},0,255)",
                            coefficient(0),
                            coefficient(1),
                            coefficient(2),
                            qicut_decimal(qicut_openfilm_filter_interpolate(0.0, row[3], *amount)),
                        )
                    };
                    filters.push(QiCutVisualFilter::Chain(qicut_geq_rgb_filter(
                        &matrix_component(&matrix[0..4], 0),
                        &matrix_component(&matrix[4..8], 1),
                        &matrix_component(&matrix[8..12], 2),
                    )));
                }
                let saturation = qicut_openfilm_filter_interpolate(1.0, *saturation, *amount);
                if saturation != 1.0 {
                    filters.push(QiCutVisualFilter::Chain(qicut_css_saturation_filter(
                        &qicut_decimal(saturation),
                    )));
                }
                if let Some(curves) = curves {
                    let cache_key = serde_json::to_string(&(curves, amount))
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    let path = lut_paths
                        .openfilm_filter_curves
                        .get(&cache_key)
                        .ok_or_else(|| QiCutRenderError::InvalidEffect {
                            clip_id: clip_id.to_owned(),
                            message:
                                "shared OpenFilm filter curve table was not prepared for rendering"
                                    .to_owned(),
                        })?;
                    filters.push(QiCutVisualFilter::Chain(format!(
                        "lut1d=file='{}':interp=linear",
                        qicut_escape_filter_option(&path.to_string_lossy())
                    )));
                }
                None
            }
            QiCutEffect::RgbCurves {
                master,
                red,
                green,
                blue,
            } => {
                let cache_key =
                    serde_json::to_string(&(master, red, green, blue, acescct_working_space))
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                let path = lut_paths.rgb_curves.get(&cache_key).ok_or_else(|| {
                    QiCutRenderError::InvalidEffect {
                        clip_id: clip_id.to_owned(),
                        message: "shared RGB curve LUT was not prepared for rendering".to_owned(),
                    }
                })?;
                Some(format!(
                    "lut1d=file='{}':interp=linear",
                    qicut_escape_filter_option(&path.to_string_lossy())
                ))
            }
            QiCutEffect::HueCurves { curves } if curves.as_ref() == &QiCutHueCurves::default() => {
                None
            }
            QiCutEffect::HueCurves { curves } => {
                let cache_key = serde_json::to_string(&(curves, acescct_working_space))
                    .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                let path = lut_paths.hue_curves.get(&cache_key).ok_or_else(|| {
                    QiCutRenderError::InvalidEffect {
                        clip_id: clip_id.to_owned(),
                        message: "shared hue curve LUT was not prepared for rendering".to_owned(),
                    }
                })?;
                Some(format!(
                    "lut3d=file='{}':interp=tetrahedral",
                    qicut_escape_filter_option(&path.to_string_lossy())
                ))
            }
            QiCutEffect::ColorMatch { slope, offset, .. } => {
                let channel = |input: &str, index: usize| {
                    format!(
                        "clip({input}*{}+255*{},0,255)",
                        qicut_decimal(slope[index]),
                        qicut_decimal(offset[index]),
                    )
                };
                Some(qicut_geq_rgb_filter(
                    &channel("r(X,Y)", 0),
                    &channel("g(X,Y)", 1),
                    &channel("b(X,Y)", 2),
                ))
            }
            QiCutEffect::Lut3d { lut_id } | QiCutEffect::ColorOutputTransform { lut_id } => {
                let path =
                    lut_paths
                        .lut3d
                        .get(lut_id)
                        .ok_or_else(|| QiCutRenderError::InvalidEffect {
                            clip_id: clip_id.to_owned(),
                            message: format!(
                                "shared color LUT {lut_id} was not prepared for rendering"
                            ),
                        })?;
                Some(qicut_render_lut3d_filter(path))
            }
            _ => {
                return Err(QiCutRenderError::InvalidEffect {
                    clip_id: clip_id.to_owned(),
                    message: "shared color-grade layer contains an unsupported effect".to_owned(),
                });
            }
        };
        if let Some(filter) = filter {
            filters.push(QiCutVisualFilter::Chain(filter));
        }
    }
    Ok(())
}

fn qicut_render_path_is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

async fn qicut_render_svg_asset_path(
    source: PathBuf,
    output: PathBuf,
) -> Result<PathBuf, QiCutRenderError> {
    let worker_output = output.clone();
    tokio::task::spawn_blocking(move || qicut_render_static_svg_file_png(&source, &worker_output))
        .await
        .map_err(|error| QiCutRenderError::Media(format!("SVG raster worker failed: {error}")))?
        .map_err(QiCutRenderError::Media)?;
    Ok(output)
}

fn qicut_hdr_input_transfer(video: &QiCutVideoStream) -> Option<&'static str> {
    match video.color_transfer.as_deref()? {
        "smpte2084" => Some("smpte2084"),
        "arib-std-b67" => Some("arib-std-b67"),
        _ => None,
    }
}

fn qicut_visual_has_input_transform(visual: &QiCutClipVisual) -> bool {
    visual
        .effects
        .iter()
        .any(|effect| matches!(effect, QiCutEffect::ColorInputTransform { .. }))
}

fn qicut_visual_has_output_transform(visual: &QiCutClipVisual) -> bool {
    visual
        .effects
        .iter()
        .any(|effect| matches!(effect, QiCutEffect::ColorOutputTransform { .. }))
}

fn qicut_effect_is_acescct_grade(effect: &QiCutEffect) -> bool {
    matches!(
        effect,
        QiCutEffect::OpenFilmFilter { .. }
            | QiCutEffect::RgbCurves { .. }
            | QiCutEffect::HueCurves { .. }
            | QiCutEffect::ColorInputTransform { .. }
            | QiCutEffect::ColorOutputTransform { .. }
            | QiCutEffect::Lut3d { .. }
    )
}

fn qicut_visual_uses_acescct_working_space(
    visual: &QiCutClipVisual,
    color_grade_layers: &[QiCutColorGradeLayer],
) -> bool {
    let has_managed_shared_grade = visual.color_grade_layer_ids.iter().any(|layer_id| {
        color_grade_layers
            .iter()
            .find(|layer| layer.id == *layer_id)
            .is_some_and(|layer| {
                layer.grade.color_adjust != QiCutColorAdjust::default()
                    || layer.grade.color_wheels != QiCutColorWheels::default()
                    || layer
                        .grade
                        .color_effects
                        .iter()
                        .any(qicut_effect_is_acescct_grade)
            })
    });
    visual.color_adjust != QiCutColorAdjust::default()
        || *visual.color_wheels != QiCutColorWheels::default()
        || has_managed_shared_grade
        || visual.effects.iter().any(qicut_effect_is_acescct_grade)
}

fn qicut_create_default_rec709_luts() -> Result<QiCutDefaultRec709Luts, String> {
    let input = qicut_builtin_input_transform("rec709")
        .ok_or_else(|| "built-in Rec.709 input transform is unavailable".to_owned())?;
    let output = qicut_builtin_output_transform("rec709")
        .ok_or_else(|| "built-in Rec.709 output transform is unavailable".to_owned())?;
    let input_cube = qicut_convert_ctf_lut_to_cube(input.ctf, "ctf")
        .map_err(|error| format!("could not compile Rec.709 input transform: {error}"))?;
    let output_cube = qicut_convert_ctf_lut_to_cube(output.ctf, "ctf")
        .map_err(|error| format!("could not compile Rec.709 output transform: {error}"))?;
    let temp_dir = Builder::new()
        .prefix("QiCut-default-rec709-luts-")
        .tempdir()
        .map_err(|error| format!("could not create default color LUT directory: {error}"))?;
    let input_path = temp_dir.path().join("QiCut-default-in-rec709.cube");
    let output_path = temp_dir.path().join("QiCut-default-out-rec709.cube");
    fs::write(&input_path, input_cube.as_bytes())
        .map_err(|error| format!("could not write default input LUT: {error}"))?;
    fs::write(&output_path, output_cube.as_bytes())
        .map_err(|error| format!("could not write default output LUT: {error}"))?;
    Ok(QiCutDefaultRec709Luts {
        _temp_dir: temp_dir,
        input: input_path,
        output: output_path,
    })
}

/// Cache one tagged-HDR to Rec.709 display transform only when that transfer is used.
/// A single 65-cube LUT keeps the existing SDR composite graph bounded while preserving the
/// OpenFilm ACES 2.0 tone and gamut mapping instead of applying FFmpeg's generic Mobius curve.
fn qicut_prepare_default_hdr_sdr_lut(
    cache: &mut QiCutDefaultHdrSdrLuts,
    id: &'static str,
) -> Result<(), String> {
    if cache.transforms.contains_key(id) {
        return Ok(());
    }
    let output = qicut_builtin_output_transform("rec709")
        .ok_or_else(|| "built-in Rec.709 output transform is unavailable".to_owned())?;
    let input = qicut_builtin_input_transform(id)
        .ok_or_else(|| format!("built-in {id} input transform is unavailable"))?;
    let cube = qicut_convert_openfilm_lut_chain_to_cube(
        &[
            QiCutColorTransformChainEntry {
                input: input.ctf,
                source_format: "ctf",
                role: QiCutColorTransformChainRole::Input,
            },
            QiCutColorTransformChainEntry {
                input: output.ctf,
                source_format: "ctf",
                role: QiCutColorTransformChainRole::Output,
            },
        ],
        QiCutColorTransformChainTarget::Video,
    )
    .map_err(|error| {
        format!("could not compile the OpenFilm {id}-to-Rec.709 transform: {error}")
    })?;
    if cache.temp_dir.is_none() {
        cache.temp_dir = Some(
            Builder::new()
                .prefix("QiCut-hdr-display-luts-")
                .tempdir()
                .map_err(|error| format!("could not create HDR display LUT directory: {error}"))?,
        );
    }
    let temp_dir = cache.temp_dir.as_ref().ok_or_else(|| {
        "HDR display LUT directory is unavailable after initialization".to_owned()
    })?;
    let path = temp_dir
        .path()
        .join(format!("QiCut-hdr-{id}-to-rec709.cube"));
    fs::write(&path, cube.as_bytes())
        .map_err(|error| format!("could not write the OpenFilm {id} display transform: {error}"))?;
    cache.transforms.insert(id, path);
    Ok(())
}

fn qicut_hdr_sdr_input_transform_id(video: &QiCutVideoStream) -> Option<&'static str> {
    if video.color_primaries.as_deref()? != "bt2020"
        || !matches!(video.color_matrix.as_deref()?, "bt2020nc" | "bt2020c")
    {
        return None;
    }
    match video.color_transfer.as_deref()? {
        "smpte2084" => Some("pq"),
        "arib-std-b67" => Some("hlg"),
        _ => None,
    }
}

fn qicut_append_default_output_transform_filter(
    clip_id: &str,
    lut_paths: &QiCutRenderLutPaths<'_>,
    filters: &mut Vec<QiCutVisualFilter>,
) -> Result<(), QiCutRenderError> {
    let path =
        lut_paths
            .default_output_transform
            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                clip_id: clip_id.to_owned(),
                message: "default Rec.709 output transform was not prepared for rendering"
                    .to_owned(),
            })?;
    filters.push(QiCutVisualFilter::Chain(format!(
        "lut3d=file='{}':interp=tetrahedral",
        qicut_escape_filter_option(&path.to_string_lossy())
    )));
    Ok(())
}

fn qicut_hdr_sdr_input_filter(video: &QiCutVideoStream) -> Option<String> {
    let transfer = qicut_hdr_input_transfer(video)?;
    if video.color_primaries.as_deref()? != "bt2020" {
        return None;
    }
    let matrix = match video.color_matrix.as_deref()? {
        "bt2020nc" => "bt2020nc",
        "bt2020c" => "bt2020c",
        _ => return None,
    };
    let input_range = match video.color_range.as_deref() {
        Some("tv") => ":rangein=limited",
        Some("pc") => ":rangein=full",
        _ => "",
    };
    Some(format!(
        "zscale=primariesin=bt2020:transferin={transfer}:matrixin={matrix}{input_range}:primaries=bt2020:transfer={transfer}:matrix=gbr:range=full,format=gbrpf32le"
    ))
}

fn qicut_custom_mask_visual_filter(
    mask: &qicut_project::QiCutCustomMaskCss,
    object_id: &str,
    width: u32,
    height: u32,
    padding: u32,
    assets: &HashMap<String, QiCutRenderCustomMaskImageAsset>,
    temp_dir: Option<&Path>,
) -> Result<QiCutVisualFilter, String> {
    let render_layers = qicut_custom_mask_css_render_layers(mask, width, height, padding)?;
    let Some(asset_ids) = qicut_custom_mask_css_image_asset_ids(mask)? else {
        return qicut_custom_mask_css_filter(mask, width, height, padding)
            .map(QiCutVisualFilter::Chain);
    };
    let temp_dir = temp_dir.ok_or_else(|| {
        "custom CSS mask image workspace is unavailable during native rendering".to_owned()
    })?;
    let cache_key = format!("{object_id}:{mask:?}:{asset_ids:?}:{width}x{height}:{padding}");
    if render_layers.iter().any(|layer| {
        matches!(
            layer,
            QiCutCustomMaskCssRenderLayer::Gradient { .. }
                | QiCutCustomMaskCssRenderLayer::InlineSvg { .. }
        )
    }) {
        let mut layers = Vec::with_capacity(render_layers.len());
        for (layer_index, layer) in render_layers.into_iter().enumerate() {
            match layer {
                QiCutCustomMaskCssRenderLayer::Gradient {
                    coverage,
                    composite,
                } => layers.push(QiCutRenderCustomMaskLayer {
                    coverage: QiCutRenderCustomMaskLayerCoverage::Gradient(coverage),
                    composite,
                }),
                QiCutCustomMaskCssRenderLayer::UrlImage {
                    asset_id,
                    composite,
                } => {
                    let layer_key = format!("{cache_key}:{layer_index}:{asset_id}");
                    let path = temp_dir.join(format!(
                        "QiCut-mask-image-layer-{:016x}.png",
                        qicut_cache_digest(layer_key.as_bytes())
                    ));
                    if !path.is_file() {
                        let asset =
                            qicut_render_custom_mask_image_asset(&asset_id, assets, temp_dir)?;
                        qicut_render_custom_mask_css_image_layer_file(
                            QiCutCustomMaskCssImageLayerRequest {
                                mask,
                                layer_index,
                                asset: &asset,
                                width,
                                height,
                                padding,
                                output_path: &path,
                            },
                        )?;
                    }
                    layers.push(QiCutRenderCustomMaskLayer {
                        coverage: QiCutRenderCustomMaskLayerCoverage::Image(path),
                        composite,
                    });
                }
                QiCutCustomMaskCssRenderLayer::InlineSvg { svg, composite } => {
                    let layer_key = format!("{cache_key}:{layer_index}:inline-svg");
                    let source_path = temp_dir.join(format!(
                        "QiCut-mask-inline-svg-{:016x}.png",
                        qicut_cache_digest(layer_key.as_bytes())
                    ));
                    let output_path = temp_dir.join(format!(
                        "QiCut-mask-inline-svg-layer-{:016x}.png",
                        qicut_cache_digest(layer_key.as_bytes())
                    ));
                    if !output_path.is_file() {
                        let (source_width, source_height) =
                            qicut_svg::qicut_render_static_svg_png(&svg, &source_path)?;
                        qicut_render_custom_mask_css_inline_svg_layer_file(
                            mask,
                            layer_index,
                            &source_path,
                            (source_width, source_height),
                            (width, height),
                            padding,
                            &output_path,
                        )?;
                    }
                    layers.push(QiCutRenderCustomMaskLayer {
                        coverage: QiCutRenderCustomMaskLayerCoverage::Image(output_path),
                        composite,
                    });
                }
            }
        }
        return Ok(QiCutVisualFilter::CustomMaskCssLayers { layers });
    }

    let mask_path = temp_dir.join(format!(
        "QiCut-mask-image-{:016x}.png",
        qicut_cache_digest(cache_key.as_bytes())
    ));
    if !mask_path.is_file() {
        let image_assets = asset_ids
            .iter()
            .map(|asset_id| qicut_render_custom_mask_image_asset(asset_id, assets, temp_dir))
            .collect::<Result<Vec<_>, _>>()?;
        qicut_render_custom_mask_css_image(QiCutCustomMaskCssImageRequest {
            mask,
            assets: &image_assets,
            width,
            height,
            padding,
            output_path: &mask_path,
        })?;
    }
    Ok(QiCutVisualFilter::CustomMaskImage { path: mask_path })
}

fn qicut_render_custom_mask_image_asset(
    asset_id: &str,
    assets: &HashMap<String, QiCutRenderCustomMaskImageAsset>,
    temp_dir: &Path,
) -> Result<QiCutCustomMaskCssImageAsset, String> {
    let asset = assets
        .get(asset_id)
        .ok_or_else(|| format!("custom CSS mask image asset {asset_id} is unavailable"))?;
    let (source_path, source_width, source_height) = if qicut_render_path_is_svg(&asset.path) {
        let source_raster_path = temp_dir.join(format!(
            "QiCut-mask-source-{:016x}.png",
            qicut_cache_digest(asset_id.as_bytes())
        ));
        let (source_width, source_height) =
            qicut_render_static_svg_file_png(&asset.path, &source_raster_path)?;
        (source_raster_path, source_width, source_height)
    } else {
        (asset.path.clone(), asset.width, asset.height)
    };
    Ok(QiCutCustomMaskCssImageAsset {
        source_path,
        source_width,
        source_height,
    })
}

fn qicut_visual_geometry(
    clip: &QiCutClip,
    sequence: &QiCutSequence,
    source_video: &QiCutVideoStream,
    lut_paths: &QiCutRenderLutPaths<'_>,
    sample_offset_seconds: f64,
    filter_timing: QiCutAnimatedFilterTiming,
) -> Result<QiCutVisualGeometry, QiCutRenderError> {
    let visual = &clip.visual;
    let source_width = source_video
        .width
        .filter(|dimension| *dimension > 0)
        .ok_or_else(|| QiCutRenderError::VideoDimensionsMissing(clip.id.clone()))?;
    let source_height = source_video
        .height
        .filter(|dimension| *dimension > 0)
        .ok_or_else(|| QiCutRenderError::VideoDimensionsMissing(clip.id.clone()))?;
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
    let drop_shadow_tracks = qicut_animated_drop_shadow_tracks(&clip.animations);
    let animated_glow_max = glow_track.map(qicut_scalar_track_max).unwrap_or(0.0);
    let glow_padding =
        qicut_static_shadow_padding(&visual.effects, animated_glow_max, &drop_shadow_tracks);
    let render_width = width
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= 16_384)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "CSS shadow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;
    let render_height = height
        .checked_add(glow_padding.saturating_mul(2))
        .filter(|dimension| *dimension <= 16_384)
        .ok_or_else(|| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message: "CSS shadow expansion exceeds the 16384-pixel render bound".to_owned(),
        })?;

    let fit_filter = qicut_object_fit_filter(visual.fit, visual.object_position, width, height);

    let mut filters = Vec::new();
    let acescct_working_space =
        qicut_visual_uses_acescct_working_space(visual, lut_paths.color_grade_layers);
    let has_explicit_input_transform = qicut_visual_has_input_transform(visual);
    let has_explicit_output_transform = qicut_visual_has_output_transform(visual);
    let use_default_input_transform = acescct_working_space && !has_explicit_input_transform;
    let use_default_output_transform = acescct_working_space
        && !has_explicit_output_transform
        && !lut_paths.has_project_output_transform;
    if !has_explicit_input_transform
        && let Some(profile) = qicut_hdr_sdr_input_transform_id(source_video)
    {
        let path = lut_paths
            .hdr_sdr_input_transforms
            .and_then(|transforms| transforms.get(profile))
            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: format!(
                    "OpenFilm {profile} HDR display transform was not prepared for rendering"
                ),
            })?;
        let input_rgb_filter = qicut_hdr_sdr_input_filter(source_video).ok_or_else(|| {
            QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: format!("OpenFilm {profile} HDR input tags are incomplete"),
            }
        })?;
        filters.push(QiCutVisualFilter::Chain(input_rgb_filter));
        filters.push(QiCutVisualFilter::Chain(format!(
            "lut3d=file='{}':interp=tetrahedral",
            qicut_escape_filter_option(&path.to_string_lossy())
        )));
    }
    if visual
        .effects
        .iter()
        .any(|effect| matches!(effect, QiCutEffect::VideoStabilization {}))
    {
        // Bound the block search for predictable interactive previews while
        // retaining FFmpeg's mirrored edge fill on translated frames.
        filters.push(QiCutVisualFilter::Chain(
            "deshake=rx=32:ry=32:edge=mirror:search=less".to_owned(),
        ));
    }
    for effect in &visual.effects {
        if let QiCutEffect::ChromaKey {
            color,
            similarity,
            blend,
            algorithm: QiCutChromaKeyAlgorithm::OpenFilmRgb,
            edge,
            shrink,
            despill,
        } = effect
        {
            filters.push(QiCutVisualFilter::OpenFilmChromaKey {
                color: color.clone(),
                tolerance: *similarity,
                softness: *blend,
                edge: *edge,
                shrink: *shrink,
                despill: *despill,
            });
        }
    }
    for effect in &visual.effects {
        if let QiCutEffect::ColorInputTransform { lut_id } = effect {
            let path =
                lut_paths
                    .lut3d
                    .get(lut_id)
                    .ok_or_else(|| QiCutRenderError::InvalidEffect {
                        clip_id: clip.id.clone(),
                        message: format!(
                            "input color transform {lut_id} was not prepared for rendering"
                        ),
                    })?;
            filters.push(QiCutVisualFilter::Chain(qicut_render_lut3d_filter(path)));
        }
    }
    if use_default_input_transform {
        let path =
            lut_paths
                .default_input_transform
                .ok_or_else(|| QiCutRenderError::InvalidEffect {
                    clip_id: clip.id.clone(),
                    message: "default Rec.709 input transform was not prepared for rendering"
                        .to_owned(),
                })?;
        filters.push(QiCutVisualFilter::Chain(format!(
            "lut3d=file='{}':interp=tetrahedral",
            qicut_escape_filter_option(&path.to_string_lossy())
        )));
    }
    filters.push(QiCutVisualFilter::Chain(fit_filter));
    for layer_id in &visual.color_grade_layer_ids {
        let layer = lut_paths
            .color_grade_layers
            .iter()
            .find(|layer| layer.id == *layer_id)
            .ok_or_else(|| QiCutRenderError::AssetNotFound(layer_id.clone()))?;
        qicut_append_shared_color_grade_filters(
            &layer.grade,
            &clip.id,
            acescct_working_space,
            *lut_paths,
            &mut filters,
        )?;
    }
    qicut_append_color_adjust_grade_filters(
        &visual.color_adjust,
        &clip.id,
        acescct_working_space,
        *lut_paths,
        &mut filters,
    )?;
    if *visual.color_wheels != QiCutColorWheels::default() {
        let cache_key = serde_json::to_string(&(&visual.color_wheels, acescct_working_space))
            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
        let path = lut_paths.color_wheels.get(&cache_key).ok_or_else(|| {
            QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: "color wheel LUT was not prepared for rendering".to_owned(),
            }
        })?;
        filters.push(QiCutVisualFilter::Chain(format!(
            "lut1d=file='{}':interp=linear",
            qicut_escape_filter_option(&path.to_string_lossy())
        )));
    }
    let mut glow_padding_inserted = false;
    let mut glow_effect_seen = false;
    let mut blur_effect_seen = false;
    let mut drop_shadow_index = 0_usize;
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
    let drop_shadow_stage_count = drop_shadow_tracks.iter().flatten().count() as u128;
    let filter_stage_count = (blur_stage_count + glow_stage_count + drop_shadow_stage_count).max(1);
    let filter_command_budget = QICUT_RENDER_MAX_ANIMATED_FILTER_COMMANDS
        / u128::from(filter_timing.graph_multiplicity.max(1))
        / filter_stage_count;
    let mut ordered_effects = visual.effects.iter().collect::<Vec<_>>();
    if use_default_output_transform {
        ordered_effects.sort_by_key(|effect| !qicut_effect_is_acescct_grade(effect));
    }
    let mut default_output_transform_inserted = false;
    for effect in ordered_effects {
        if use_default_output_transform
            && !default_output_transform_inserted
            && !qicut_effect_is_acescct_grade(effect)
        {
            qicut_append_default_output_transform_filter(&clip.id, lut_paths, &mut filters)?;
            default_output_transform_inserted = true;
        }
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
                    inset: false,
                    inset_expression: None,
                    render_shadow_only: false,
                    offset_x_expression: "0".to_owned(),
                    offset_y_expression: "0".to_owned(),
                    spread_expression: "0".to_owned(),
                    max_spread_px: 0,
                    sigma_px: glow_track
                        .map(|track| qicut_scalar_track_initial(track, clip.animation_offset_us))
                        .unwrap_or(*sigma_px),
                    red_expression: "255".to_owned(),
                    green_expression: "255".to_owned(),
                    blue_expression: "255".to_owned(),
                    alpha_expression: "0.85".to_owned(),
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
        if let QiCutEffect::CssDropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            spread_px,
            inset,
            color,
            alpha,
        } = effect
        {
            let track = drop_shadow_tracks.get(drop_shadow_index).copied().flatten();
            drop_shadow_index += 1;
            if !glow_padding_inserted {
                filters.push(QiCutVisualFilter::Chain(format!(
                    "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
                )));
                glow_padding_inserted = true;
            }
            if let Some(track) = track {
                filters.extend(qicut_animated_drop_shadow_filters(
                    track,
                    QiCutAnimatedDropShadowContext {
                        time: &effect_time,
                        animation_offset_us: clip.animation_offset_us,
                        duration_us: filter_timing.duration_us,
                        frame_rate: filter_timing.frame_rate,
                        object_id: &clip.id,
                        max_commands: filter_command_budget,
                        inset: *inset,
                        render_shadow_only: false,
                        width: render_width,
                        height: render_height,
                    },
                )?);
            } else {
                filters.push(QiCutVisualFilter::CssGlow {
                    inset: *inset,
                    inset_expression: None,
                    render_shadow_only: false,
                    offset_x_expression: qicut_decimal(*offset_x_px),
                    offset_y_expression: qicut_decimal(*offset_y_px),
                    spread_expression: qicut_decimal(*spread_px),
                    max_spread_px: qicut_static_drop_shadow_max_spread(*spread_px),
                    sigma_px: *sigma_px,
                    red_expression: qicut_decimal(qicut_shadow_color_channel(color, 0)),
                    green_expression: qicut_decimal(qicut_shadow_color_channel(color, 2)),
                    blue_expression: qicut_decimal(qicut_shadow_color_channel(color, 4)),
                    alpha_expression: qicut_decimal(*alpha),
                    commands: Vec::new(),
                    width: render_width,
                    height: render_height,
                });
            }
            continue;
        }
        if let QiCutEffect::OpenFilmFilter {
            amount,
            matrix,
            saturation,
            curves,
            ..
        } = effect
        {
            if let Some(matrix) = matrix {
                let matrix_component = |row: &[f64], diagonal: usize| {
                    let coefficient = |index: usize| {
                        let neutral = if index == diagonal { 1.0 } else { 0.0 };
                        qicut_decimal(qicut_openfilm_filter_interpolate(
                            neutral, row[index], *amount,
                        ))
                    };
                    format!(
                        "clip(r(X,Y)*{}+g(X,Y)*{}+b(X,Y)*{}+255*{},0,255)",
                        coefficient(0),
                        coefficient(1),
                        coefficient(2),
                        qicut_decimal(qicut_openfilm_filter_interpolate(0.0, row[3], *amount,)),
                    )
                };
                filters.push(QiCutVisualFilter::Chain(qicut_geq_rgb_filter(
                    &matrix_component(&matrix[0..4], 0),
                    &matrix_component(&matrix[4..8], 1),
                    &matrix_component(&matrix[8..12], 2),
                )));
            }
            let saturation_at_amount = qicut_openfilm_filter_interpolate(1.0, *saturation, *amount);
            if saturation_at_amount != 1.0 {
                filters.push(QiCutVisualFilter::Chain(qicut_css_saturation_filter(
                    &qicut_decimal(saturation_at_amount),
                )));
            }
            if let Some(curves) = curves {
                let cache_key = serde_json::to_string(&(curves, amount))
                    .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                let path = lut_paths
                    .openfilm_filter_curves
                    .get(&cache_key)
                    .ok_or_else(|| QiCutRenderError::InvalidEffect {
                        clip_id: clip.id.clone(),
                        message: "OpenFilm filter curve table was not prepared for rendering"
                            .to_owned(),
                    })?;
                filters.push(QiCutVisualFilter::Chain(format!(
                    "lut1d=file='{}':interp=linear",
                    qicut_escape_filter_option(&path.to_string_lossy())
                )));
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
                QiCutEffect::FilterSepia { amount } => Some(qicut_filter_animation(
                    QiCutAnimatedProperty::FilterSepia,
                    &qicut_decimal(*amount),
                )),
                QiCutEffect::FilterInvert { amount } => Some(qicut_filter_animation(
                    QiCutAnimatedProperty::FilterInvert,
                    &qicut_decimal(*amount),
                )),
                QiCutEffect::ChromaKey {
                    color,
                    similarity,
                    blend,
                    algorithm,
                    ..
                } => match algorithm {
                    QiCutChromaKeyAlgorithm::FfmpegYuv => Some(format!(
                        "format=yuva444p,chromakey=0x{color}:{similarity}:{blend},format=rgba",
                        similarity = qicut_chroma_key_number(*similarity),
                        blend = qicut_chroma_key_number(*blend),
                    )),
                    QiCutChromaKeyAlgorithm::OpenFilmRgb => None,
                },
                QiCutEffect::VideoCutout { .. }
                | QiCutEffect::FaceRetouch { .. }
                | QiCutEffect::VideoStabilization { .. } => None,
                QiCutEffect::CssGlow { .. } | QiCutEffect::CssDropShadow { .. } => None,
                QiCutEffect::RgbCurves {
                    master,
                    red,
                    green,
                    blue,
                } => {
                    let cache_key =
                        serde_json::to_string(&(master, red, green, blue, acescct_working_space))
                            .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    let path = lut_paths.rgb_curves.get(&cache_key).ok_or_else(|| {
                        QiCutRenderError::InvalidEffect {
                            clip_id: clip.id.clone(),
                            message: "RGB curve LUT was not prepared for rendering".to_owned(),
                        }
                    })?;
                    Some(format!(
                        "lut1d=file='{}':interp=linear",
                        qicut_escape_filter_option(&path.to_string_lossy())
                    ))
                }
                QiCutEffect::OpenFilmFilter { .. } => None,
                QiCutEffect::HueCurves { curves }
                    if curves.as_ref() == &QiCutHueCurves::default() =>
                {
                    None
                }
                QiCutEffect::HueCurves { curves } => {
                    let cache_key = serde_json::to_string(&(curves, acescct_working_space))
                        .map_err(|error| QiCutRenderError::Media(error.to_string()))?;
                    let path = lut_paths.hue_curves.get(&cache_key).ok_or_else(|| {
                        QiCutRenderError::InvalidEffect {
                            clip_id: clip.id.clone(),
                            message: "hue curve LUT was not prepared for rendering".to_owned(),
                        }
                    })?;
                    Some(format!(
                        "lut3d=file='{}':interp=tetrahedral",
                        qicut_escape_filter_option(&path.to_string_lossy())
                    ))
                }
                QiCutEffect::ColorMatch { slope, offset, .. } => {
                    let channel = |input: &str, index: usize| {
                        format!(
                            "clip({input}*{}+255*{},0,255)",
                            qicut_decimal(slope[index]),
                            qicut_decimal(offset[index]),
                        )
                    };
                    Some(qicut_geq_rgb_filter(
                        &channel("r(X,Y)", 0),
                        &channel("g(X,Y)", 1),
                        &channel("b(X,Y)", 2),
                    ))
                }
                QiCutEffect::Lut3d { lut_id } | QiCutEffect::ColorOutputTransform { lut_id } => {
                    let path = lut_paths.lut3d.get(lut_id).ok_or_else(|| {
                        QiCutRenderError::InvalidEffect {
                            clip_id: clip.id.clone(),
                            message: format!("3D LUT {lut_id} was not prepared for rendering"),
                        }
                    })?;
                    Some(qicut_render_lut3d_filter(path))
                }
                QiCutEffect::ColorInputTransform { .. } => None,
            }
        };
        if let Some(filter) = filter {
            filters.push(QiCutVisualFilter::Chain(filter));
        }
    }
    if use_default_output_transform && !default_output_transform_inserted {
        qicut_append_default_output_transform_filter(&clip.id, lut_paths, &mut filters)?;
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
            inset: false,
            inset_expression: None,
            render_shadow_only: false,
            offset_x_expression: "0".to_owned(),
            offset_y_expression: "0".to_owned(),
            spread_expression: "0".to_owned(),
            max_spread_px: 0,
            sigma_px: qicut_scalar_track_initial(track, clip.animation_offset_us),
            red_expression: "255".to_owned(),
            green_expression: "255".to_owned(),
            blue_expression: "255".to_owned(),
            alpha_expression: "0.85".to_owned(),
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
    for track in drop_shadow_tracks.iter().skip(drop_shadow_index).flatten() {
        if !glow_padding_inserted {
            filters.push(QiCutVisualFilter::Chain(format!(
                "format=rgba,pad={render_width}:{render_height}:{glow_padding}:{glow_padding}:color=black@0"
            )));
            glow_padding_inserted = true;
        }
        filters.push(qicut_animated_drop_shadow_filter(
            track,
            QiCutAnimatedDropShadowContext {
                time: &effect_time,
                animation_offset_us: clip.animation_offset_us,
                duration_us: filter_timing.duration_us,
                frame_rate: filter_timing.frame_rate,
                object_id: &clip.id,
                max_commands: filter_command_budget,
                inset: false,
                render_shadow_only: false,
                width: render_width,
                height: render_height,
            },
        )?);
    }
    filters.extend(
        qicut_animated_filter_tracks(&clip.animations, &effect_time, &visual.effects)
            .into_iter()
            .map(QiCutVisualFilter::Chain),
    );
    filters.push(QiCutVisualFilter::Chain("format=rgba".to_owned()));
    if let Some(mask) = visual.mask {
        let mask_expressions = qicut_mask_expressions(
            &mask,
            &clip.animations,
            &effect_time,
            QiCutAnimatedProperty::MaskCornerRadiiPercent,
        );
        filters.push(QiCutVisualFilter::Chain(qicut_mask_filter(
            &mask,
            width,
            height,
            glow_padding,
            &mask_expressions,
        )));
        if let Some(stroke) = &visual.mask_stroke
            && let Some(filter) = qicut_mask_stroke_filter(
                &mask,
                stroke,
                width,
                height,
                glow_padding,
                &mask_expressions,
            )
        {
            filters.push(QiCutVisualFilter::Chain(filter));
        }
    }
    if visual.border_radius_percent.is_some()
        || qicut_animated_filter_track(&clip.animations, QiCutAnimatedProperty::BorderRadiusPercent)
            .is_some()
    {
        let radius_mask = qicut_border_radius_mask(visual.border_radius_percent);
        let expressions = qicut_mask_expressions(
            &radius_mask,
            &clip.animations,
            &effect_time,
            QiCutAnimatedProperty::BorderRadiusPercent,
        );
        filters.push(QiCutVisualFilter::Chain(qicut_mask_filter(
            &radius_mask,
            width,
            height,
            glow_padding,
            &expressions,
        )));
    }
    if let Some(mask_fade) = visual.mask_fade
        && let Some(filter) = qicut_mask_fade_filter(&mask_fade, width, height, glow_padding)
    {
        filters.push(QiCutVisualFilter::Chain(filter));
    }
    let custom_mask_animation = clip
        .animations
        .iter()
        .find(|animation| animation.property == QiCutAnimatedProperty::CustomMaskCss);
    let custom_mask_animation_time = effect_time.replace('t', "T");
    let animated_custom_mask = custom_mask_animation
        .map(|track| {
            qicut_custom_mask_css_animation_filter(
                track,
                width,
                height,
                glow_padding,
                &custom_mask_animation_time,
            )
        })
        .transpose()
        .map_err(|message| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message,
        })?
        .flatten();
    if let Some(filter) = animated_custom_mask {
        filters.push(QiCutVisualFilter::Chain(filter));
    } else if let Some(mask) = visual.custom_mask_css.as_ref() {
        let filter = qicut_custom_mask_visual_filter(
            mask,
            &clip.id,
            width,
            height,
            glow_padding,
            lut_paths.custom_mask_images,
            lut_paths.custom_mask_temp_dir,
        )
        .map_err(|message| QiCutRenderError::InvalidEffect {
            clip_id: clip.id.clone(),
            message,
        })?;
        filters.push(filter);
    }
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
    let mut overlay_x = qicut_overlay_coordinate(
        position_x.as_deref(),
        visual.x_px - f64::from(glow_padding),
        rotation_offset_x,
        anchor_offset.as_ref().map(|(x, _)| x.as_str()),
    );
    let mut overlay_y = qicut_overlay_coordinate(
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
            &format!("(T+{})", qicut_seconds(clip.animation_offset_us)),
            QiCutAnimationComponent::Scalar,
        )
    });
    let fade_expression = qicut_clip_visual_fade_expression(clip)?;
    let opacity_expression = match (animated_opacity, fade_expression.as_deref()) {
        (Some(opacity), Some(fade)) => Some(format!("({opacity})*({fade})")),
        (Some(opacity), None) => Some(opacity),
        (None, Some(fade)) => Some(format!("{}*({fade})", qicut_decimal(visual.opacity))),
        (None, None) => None,
    };
    if let Some(opacity) = opacity_expression {
        filters.push(QiCutVisualFilter::Chain(qicut_escape_filter_expression(
            &format!("geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='alpha(X,Y)*({opacity})'",),
        )));
    } else if visual.opacity < 1.0 {
        filters.push(QiCutVisualFilter::Chain(format!(
            "colorchannelmixer=aa={:.6}",
            visual.opacity
        )));
    }
    if qicut_has_3d_transform(visual.transform_3d, &clip.animations) {
        let perspective = qicut_perspective_filter(
            &clip.id,
            visual.transform_3d,
            &clip.animations,
            visual.x_px,
            visual.y_px,
            visual.anchor,
            width,
            height,
            sequence.width,
            sequence.height,
            &position_time,
            &transform_time,
        )?;
        filters.push(QiCutVisualFilter::Perspective3d {
            width: sequence.width,
            height: sequence.height,
            duration: qicut_seconds(filter_timing.duration_us),
            x: overlay_x,
            y: overlay_y,
            filter: perspective,
        });
        overlay_x = "0".to_owned();
        overlay_y = "0".to_owned();
    }
    Ok(QiCutVisualGeometry {
        filters,
        overlay_x,
        overlay_y,
    })
}

fn qicut_has_3d_transform(transform: QiCutTransform3d, animations: &[QiCutAnimationTrack]) -> bool {
    transform.translate_z_px.abs() > f64::EPSILON
        || transform.perspective_strength > f64::EPSILON
        || transform.rotate_x_deg.abs() > f64::EPSILON
        || transform.rotate_y_deg.abs() > f64::EPSILON
        || animations.iter().any(|track| {
            !track.keyframes.is_empty()
                && matches!(
                    track.property,
                    QiCutAnimatedProperty::DepthPx
                        | QiCutAnimatedProperty::PerspectiveStrength
                        | QiCutAnimatedProperty::RotationXDeg
                        | QiCutAnimatedProperty::RotationYDeg
                )
        })
}

#[allow(clippy::too_many_arguments)]
fn qicut_perspective_filter(
    id: &str,
    transform_3d: QiCutTransform3d,
    animations: &[QiCutAnimationTrack],
    visual_x_px: f64,
    visual_y_px: f64,
    anchor: QiCutTransformAnchor,
    width: u32,
    height: u32,
    stage_width: u32,
    stage_height: u32,
    position_time: &str,
    transform_time: &str,
) -> Result<String, QiCutRenderError> {
    let position_track = animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Position);
    let anchor_track = animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Anchor);
    let anchor_x_track = animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::AnchorX && !track.keyframes.is_empty()
    });
    let anchor_y_track = animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::AnchorY && !track.keyframes.is_empty()
    });
    let position_x = position_track
        .and_then(|track| {
            qicut_animation_expression(track, position_time, QiCutAnimationComponent::X)
        })
        .unwrap_or_else(|| qicut_decimal(visual_x_px));
    let position_y = position_track
        .and_then(|track| {
            qicut_animation_expression(track, position_time, QiCutAnimationComponent::Y)
        })
        .unwrap_or_else(|| qicut_decimal(visual_y_px));
    let anchor_x = anchor_x_track
        .and_then(|track| {
            qicut_animation_expression(track, transform_time, QiCutAnimationComponent::Scalar)
        })
        .or_else(|| {
            anchor_track.and_then(|track| {
                qicut_animation_expression(track, transform_time, QiCutAnimationComponent::X)
            })
        })
        .unwrap_or_else(|| qicut_decimal(anchor.x_offset_px));
    let anchor_y = anchor_y_track
        .and_then(|track| {
            qicut_animation_expression(track, transform_time, QiCutAnimationComponent::Scalar)
        })
        .or_else(|| {
            anchor_track.and_then(|track| {
                qicut_animation_expression(track, transform_time, QiCutAnimationComponent::Y)
            })
        })
        .unwrap_or_else(|| qicut_decimal(anchor.y_offset_px));
    let pivot_x = format!(
        "({position_x})+{}+({anchor_x})",
        qicut_decimal(f64::from(width) / 2.0)
    );
    let pivot_y = format!(
        "({position_y})+{}+({anchor_y})",
        qicut_decimal(f64::from(height) / 2.0)
    );

    let position_x_bounds =
        qicut_vector_track_bounds(position_track, QiCutAnimationComponent::X, visual_x_px);
    let position_y_bounds =
        qicut_vector_track_bounds(position_track, QiCutAnimationComponent::Y, visual_y_px);
    let anchor_x_bounds = anchor_x_track.map_or_else(
        || qicut_vector_track_bounds(anchor_track, QiCutAnimationComponent::X, anchor.x_offset_px),
        |track| qicut_scalar_track_bounds(Some(track), anchor.x_offset_px),
    );
    let anchor_y_bounds = anchor_y_track.map_or_else(
        || qicut_vector_track_bounds(anchor_track, QiCutAnimationComponent::Y, anchor.y_offset_px),
        |track| qicut_scalar_track_bounds(Some(track), anchor.y_offset_px),
    );
    let pivot_x_bounds = (
        position_x_bounds.0 + f64::from(width) / 2.0 + anchor_x_bounds.0,
        position_x_bounds.1 + f64::from(width) / 2.0 + anchor_x_bounds.1,
    );
    let pivot_y_bounds = (
        position_y_bounds.0 + f64::from(height) / 2.0 + anchor_y_bounds.0,
        position_y_bounds.1 + f64::from(height) / 2.0 + anchor_y_bounds.1,
    );
    let stage_radius_x = [
        pivot_x_bounds.0.abs(),
        pivot_x_bounds.1.abs(),
        (f64::from(stage_width) - pivot_x_bounds.0).abs(),
        (f64::from(stage_width) - pivot_x_bounds.1).abs(),
    ]
    .into_iter()
    .fold(0.0_f64, f64::max);
    let stage_radius_y = [
        pivot_y_bounds.0.abs(),
        pivot_y_bounds.1.abs(),
        (f64::from(stage_height) - pivot_y_bounds.0).abs(),
        (f64::from(stage_height) - pivot_y_bounds.1).abs(),
    ]
    .into_iter()
    .fold(0.0_f64, f64::max);
    let stage_radius = stage_radius_x.hypot(stage_radius_y);

    let depth_track = animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::DepthPx);
    let perspective_strength_track = animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::PerspectiveStrength);
    let depth_bound = depth_track.map_or(transform_3d.translate_z_px.abs(), |track| {
        qicut_scalar_track_abs_max(track)
    });
    let stage_camera_distance = f64::from(stage_width) * 1.38889;
    let local_perspective_strength = perspective_strength_track
        .map(qicut_scalar_track_abs_max)
        .unwrap_or(transform_3d.perspective_strength);
    let uses_local_perspective = local_perspective_strength > f64::EPSILON;
    let uses_stage_perspective = transform_3d.projection == QiCutTransformProjection::Perspective;
    let uses_perspective = uses_local_perspective || uses_stage_perspective;
    let local_camera_distance = if local_perspective_strength > f64::EPSILON {
        1.0 / local_perspective_strength
    } else {
        f64::INFINITY
    };
    let rotation_x_track = animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::RotationXDeg);
    let rotation_y_track = animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::RotationYDeg);
    let rotates_x = rotation_x_track.is_some() || transform_3d.rotate_x_deg.abs() > f64::EPSILON;
    let rotates_y = rotation_y_track.is_some() || transform_3d.rotate_y_deg.abs() > f64::EPSILON;
    let local_x_extent =
        f64::from(width) / 2.0 + anchor_x_bounds.0.abs().max(anchor_x_bounds.1.abs());
    let local_y_extent =
        f64::from(height) / 2.0 + anchor_y_bounds.0.abs().max(anchor_y_bounds.1.abs());
    let local_rotated_depth_bound = match (rotates_x, rotates_y) {
        (true, true) => local_x_extent + local_y_extent,
        (true, false) => local_y_extent,
        (false, true) => local_x_extent,
        (false, false) => 0.0,
    };
    let (camera_distance, nearest_camera_plane, near_plane_margin) = if uses_local_perspective {
        (
            local_camera_distance,
            local_camera_distance - depth_bound - local_rotated_depth_bound,
            0.01,
        )
    } else {
        (
            stage_camera_distance,
            stage_camera_distance - depth_bound - stage_radius,
            0.1,
        )
    };
    let stage_pixels = u64::from(stage_width) * u64::from(stage_height);
    let near_plane_violation = uses_perspective
        && (!nearest_camera_plane.is_finite()
            || nearest_camera_plane <= camera_distance * near_plane_margin);
    let stage_size_violation = stage_pixels > QICUT_RENDER_MAX_3D_STAGE_PIXELS;
    if near_plane_violation || stage_size_violation {
        return Err(QiCutRenderError::InvalidEffect {
            clip_id: id.to_owned(),
            message: if stage_size_violation {
                "3D transform stage exceeds the 128 megapixel render limit".to_owned()
            } else {
                "3D transform crosses or approaches the OpenFilm camera plane; reduce depth, anchor distance, or clip placement".to_owned()
            },
        });
    }

    let perspective_strength = perspective_strength_track
        .and_then(|track| {
            qicut_animation_expression(track, transform_time, QiCutAnimationComponent::Scalar)
        })
        .unwrap_or_else(|| qicut_decimal(transform_3d.perspective_strength));
    let depth = depth_track
        .and_then(|track| {
            qicut_animation_expression(track, transform_time, QiCutAnimationComponent::Scalar)
        })
        .unwrap_or_else(|| qicut_decimal(transform_3d.translate_z_px));
    let rotation_x = rotation_x_track
        .and_then(|track| {
            qicut_animation_expression(track, transform_time, QiCutAnimationComponent::Scalar)
        })
        .unwrap_or_else(|| qicut_decimal(transform_3d.rotate_x_deg));
    let rotation_y = rotation_y_track
        .and_then(|track| {
            qicut_animation_expression(track, transform_time, QiCutAnimationComponent::Scalar)
        })
        .unwrap_or_else(|| qicut_decimal(transform_3d.rotate_y_deg));
    let rx = format!("({rotation_x})*PI/180");
    let ry = format!("({rotation_y})*PI/180");
    let sin_x = format!("sin({rx})");
    let cos_x = format!("cos({rx})");
    let sin_y = format!("sin({ry})");
    let cos_y = format!("cos({ry})");
    let camera_x = if uses_local_perspective {
        pivot_x.clone()
    } else {
        qicut_decimal(f64::from(stage_width) / 2.0)
    };
    let camera_y = if uses_local_perspective {
        pivot_y.clone()
    } else {
        qicut_decimal(f64::from(stage_height) / 2.0)
    };
    let camera = qicut_decimal(stage_camera_distance);

    let destination = |x: u32, y: u32, horizontal: bool| {
        let dx = format!("({x}-({pivot_x}))");
        let dy = format!("({y}-({pivot_y}))");
        let rotated_x = format!("({cos_y})*({dx})");
        let rotated_y = format!("({cos_x})*({dy})+({sin_x})*({sin_y})*({dx})");
        let rotated_z = format!("({sin_x})*({dy})-({cos_x})*({sin_y})*({dx})");
        let (pivot, offset, center) = if horizontal {
            (&pivot_x, &rotated_x, &camera_x)
        } else {
            (&pivot_y, &rotated_y, &camera_y)
        };
        let point = format!("(({pivot})+({offset})-({center}))");
        if uses_perspective {
            if uses_local_perspective {
                let denominator = format!("(1-({perspective_strength})*(({depth})+({rotated_z})))");
                qicut_escape_filter_expression(&format!("({center})+({point})/({denominator})"))
            } else {
                let denominator = format!("({camera}-({depth})-({rotated_z}))");
                qicut_escape_filter_expression(&format!(
                    "({center})+({camera})*({point})/({denominator})"
                ))
            }
        } else {
            qicut_escape_filter_expression(&format!("({center})+({point})"))
        }
    };
    let x0 = destination(0, 0, true);
    let y0 = destination(0, 0, false);
    let x1 = destination(stage_width, 0, true);
    let y1 = destination(stage_width, 0, false);
    let x2 = destination(0, stage_height, true);
    let y2 = destination(0, stage_height, false);
    let x3 = destination(stage_width, stage_height, true);
    let y3 = destination(stage_width, stage_height, false);
    Ok(format!(
        "perspective=x0='{x0}':y0='{y0}':x1='{x1}':y1='{y1}':x2='{x2}':y2='{y2}':x3='{x3}':y3='{y3}':sense=destination:eval=frame:interpolation=cubic"
    ))
}

fn qicut_vector_track_bounds(
    track: Option<&QiCutAnimationTrack>,
    component: QiCutAnimationComponent,
    default: f64,
) -> (f64, f64) {
    let bounds = track
        .into_iter()
        .flat_map(|track| &track.keyframes)
        .filter_map(|frame| match (&frame.value, component) {
            (QiCutValue::Vector2 { x, .. }, QiCutAnimationComponent::X) => Some(*x),
            (QiCutValue::Vector2 { y, .. }, QiCutAnimationComponent::Y) => Some(*y),
            _ => None,
        })
        .fold(None, |bounds: Option<(f64, f64)>, value| {
            Some(bounds.map_or((value, value), |(minimum, maximum)| {
                (minimum.min(value), maximum.max(value))
            }))
        });
    bounds.unwrap_or((default, default))
}

fn qicut_scalar_track_bounds(track: Option<&QiCutAnimationTrack>, default: f64) -> (f64, f64) {
    track
        .into_iter()
        .flat_map(|track| &track.keyframes)
        .filter_map(|frame| match &frame.value {
            QiCutValue::Scalar { value } => Some(*value),
            _ => None,
        })
        .fold(None, |bounds: Option<(f64, f64)>, value| {
            Some(bounds.map_or((value, value), |(minimum, maximum)| {
                (minimum.min(value), maximum.max(value))
            }))
        })
        .unwrap_or((default, default))
}

fn qicut_scalar_track_abs_max(track: &QiCutAnimationTrack) -> f64 {
    track
        .keyframes
        .iter()
        .filter_map(|keyframe| match &keyframe.value {
            QiCutValue::Scalar { value } => Some(value.abs()),
            _ => None,
        })
        .fold(0.0_f64, f64::max)
}

fn qicut_clip_visual_fade_expression(clip: &QiCutClip) -> Result<Option<String>, QiCutRenderError> {
    if clip.visual_fade_in_us == 0 && clip.visual_fade_out_us == 0 {
        return Ok(None);
    }
    let origin_duration_us = if clip.visual_fade_origin_duration_us == 0 {
        clip.timeline_duration_us()
            .ok_or_else(|| QiCutRenderError::InvalidEffect {
                clip_id: clip.id.clone(),
                message: "visual fade has an invalid clip duration".to_owned(),
            })?
    } else {
        clip.visual_fade_origin_duration_us
    };
    let local_time = format!("(T+{})", qicut_seconds(clip.visual_fade_offset_us));
    let mut factors = Vec::with_capacity(2);
    if clip.visual_fade_in_us > 0 {
        let fade_in = qicut_seconds(clip.visual_fade_in_us);
        factors.push(format!(
            "if(lt({local_time},{fade_in}),max(0,{local_time}/{fade_in}),1)"
        ));
    }
    if clip.visual_fade_out_us > 0 {
        let fade_out_start = origin_duration_us.saturating_sub(clip.visual_fade_out_us);
        let fade_out_start = qicut_seconds(fade_out_start);
        let fade_out = qicut_seconds(clip.visual_fade_out_us);
        factors.push(format!(
            "if(gt({local_time},{fade_out_start}),max(0,({fade_out_start}+{fade_out}-{local_time})/{fade_out}),1)"
        ));
    }
    Ok(Some(factors.join("*")))
}

fn qicut_visual_filter_graph(
    source_label: &str,
    input_chain: &str,
    filters: &[QiCutVisualFilter],
    output_chain: &str,
    output_label: &str,
    graph_id: &str,
    frame_rate: &str,
) -> Result<String, QiCutRenderError> {
    let mut graph = if input_chain.is_empty() {
        format!("{source_label}null")
    } else {
        format!("{source_label}{input_chain}")
    };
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
            QiCutVisualFilter::CustomMaskImage { path } => {
                let id = format!("{graph_id}_mask_image_{step_index}");
                let source = format!("{id}_source");
                let source_alpha = format!("{id}_source_alpha");
                let image_alpha = format!("{id}_image_alpha");
                let combined_alpha = format!("{id}_combined_alpha");
                let output = format!("{id}_out");
                if let Some(label) = active_label.take() {
                    graph.push_str(&format!(
                        ";[{label}]format=rgba,split=2[{source}][{source_alpha}]"
                    ));
                } else {
                    graph.push_str(&format!(",format=rgba,split=2[{source}][{source_alpha}]"));
                }
                graph.push_str(&format!(
                    ";movie=filename='{}':loop=2147483647,setpts=PTS-STARTPTS,fps={frame_rate},format=gray[{image_alpha}];[{source_alpha}]alphaextract,format=gray[{source_alpha}_gray];[{source_alpha}_gray][{image_alpha}]blend=all_mode=multiply:all_opacity=1,format=gray[{combined_alpha}];[{source}][{combined_alpha}]alphamerge,format=rgba[{output}]",
                    qicut_escape_filter_option(&path.to_string_lossy())
                ));
                active_label = Some(output);
            }
            QiCutVisualFilter::CustomMaskCssLayers { layers } => {
                if layers.is_empty() {
                    continue;
                }
                let id = format!("{graph_id}_mask_css_{step_index}");
                let source = format!("{id}_source");
                let source_alpha = format!("{id}_source_alpha");
                let base_alpha_input = format!("{id}_base_alpha_input");
                let base_alpha = format!("{id}_base_alpha");
                let combined_alpha = format!("{id}_combined_alpha");
                let output = format!("{id}_out");
                if let Some(label) = active_label.take() {
                    graph.push_str(&format!(
                        ";[{label}]format=rgba,split=2[{source}][{source_alpha}]"
                    ));
                } else {
                    graph.push_str(&format!(",format=rgba,split=2[{source}][{source_alpha}]"));
                }
                let gradient_sources = layers
                    .iter()
                    .enumerate()
                    .filter(|(_, layer)| {
                        matches!(
                            &layer.coverage,
                            QiCutRenderCustomMaskLayerCoverage::Gradient(_)
                        )
                    })
                    .map(|(index, _)| format!("{id}_gradient_source_{index}"))
                    .collect::<Vec<_>>();
                let mut split_outputs = vec![base_alpha_input.clone()];
                split_outputs.extend(gradient_sources.iter().cloned());
                graph.push_str(&format!(
                    ";[{source_alpha}]split={}{}",
                    split_outputs.len(),
                    split_outputs
                        .iter()
                        .map(|label| format!("[{label}]"))
                        .collect::<String>()
                ));
                graph.push_str(&format!(
                    ";[{base_alpha_input}]alphaextract,format=gray[{base_alpha}]"
                ));
                let mut gradient_sources = gradient_sources.into_iter();
                let mut mask_labels = Vec::with_capacity(layers.len());
                for (layer_index, layer) in layers.iter().enumerate() {
                    let mask_label = format!("{id}_layer_{layer_index}");
                    match &layer.coverage {
                        QiCutRenderCustomMaskLayerCoverage::Image(path) => {
                            graph.push_str(&format!(
                                ";movie=filename='{}':loop=2147483647,setpts=PTS-STARTPTS,fps={frame_rate},format=gray[{mask_label}]",
                                qicut_escape_filter_option(&path.to_string_lossy())
                            ));
                        }
                        QiCutRenderCustomMaskLayerCoverage::Gradient(coverage) => {
                            let gradient_source = gradient_sources.next().ok_or_else(|| {
                                QiCutRenderError::Media(
                                    "custom CSS mask gradient input was not prepared".to_owned(),
                                )
                            })?;
                            let coverage = qicut_escape_filter_option(coverage);
                            graph.push_str(&format!(
                                ";[{gradient_source}]format=gray,geq=lum_expr='255*({coverage})'[{mask_label}]"
                            ));
                        }
                    }
                    mask_labels.push(mask_label);
                }
                let mut destination = mask_labels.last().cloned().ok_or_else(|| {
                    QiCutRenderError::Media("custom CSS mask has no compositing layers".to_owned())
                })?;
                for layer_index in (0..layers.len().saturating_sub(1)).rev() {
                    let source_layer = &mask_labels[layer_index];
                    let next = format!("{id}_composite_{layer_index}");
                    let expression = match layers[layer_index].composite {
                        QiCutMaskComposite::Add => "A+B*(1-A/255)",
                        QiCutMaskComposite::Intersect => "A*B/255",
                        QiCutMaskComposite::Subtract => "A*(1-B/255)",
                        QiCutMaskComposite::Exclude => "A*(1-B/255)+B*(1-A/255)",
                    };
                    graph.push_str(&format!(
                        ";[{source_layer}][{destination}]blend=all_expr='{expression}'[{next}]"
                    ));
                    destination = next;
                }
                graph.push_str(&format!(
                    ";[{base_alpha}][{destination}]blend=all_mode=multiply:all_opacity=1,format=gray[{combined_alpha}];[{source}][{combined_alpha}]alphamerge,format=rgba[{output}]"
                ));
                active_label = Some(output);
            }
            QiCutVisualFilter::OpenFilmChromaKey {
                color,
                tolerance,
                softness,
                edge,
                shrink,
                despill,
            } => {
                let id = format!("{graph_id}_openfilm_key_{step_index}");
                let source = format!("{id}_source");
                let work = format!("{id}_work");
                let original_alpha = format!("{id}_original_alpha");
                let raw = format!("{id}_raw");
                let refined = format!("{id}_refined");
                let color_source = format!("{id}_color");
                let decontaminated = format!("{id}_decontaminated");
                let spill_output = format!("{id}_spill");
                let matte_source = format!("{id}_matte_source");
                let matte = format!("{id}_matte");
                let alpha_product = format!("{id}_alpha_product");
                let output = format!("{id}_out");
                if let Some(label) = active_label.take() {
                    graph.push_str(&format!(";[{label}]format=rgba,split=2[{source}][{work}]"));
                } else {
                    graph.push_str(&format!(",format=rgba,split=2[{source}][{work}]"));
                }
                let raw_filter = qicut_openfilm_raw_chroma_filter(color, *tolerance, *softness);
                graph.push_str(&format!(
                    ";[{source}]alphaextract,format=gray[{original_alpha}];[{work}]{raw_filter}[{raw}]"
                ));
                let mut color_label;
                if *despill > 0.0 {
                    let unmix_filter = qicut_openfilm_unmix_filter(*edge, *shrink, *despill);
                    graph.push_str(&format!(";[{raw}]{unmix_filter}[{decontaminated}]"));
                    color_label = decontaminated;
                } else {
                    let matte_filter = qicut_openfilm_refined_matte_filter(*edge, *shrink);
                    graph.push_str(&format!(";[{raw}]{matte_filter}[{refined}]"));
                    color_label = refined;
                }
                if let Some(spill_filter) = qicut_openfilm_green_spill_filter(color, *despill) {
                    graph.push_str(&format!(";[{color_label}]{spill_filter}[{spill_output}]"));
                    color_label = spill_output;
                }
                graph.push_str(&format!(
                    ";[{color_label}]split=2[{color_source}][{matte_source}];[{matte_source}]alphaextract,format=gray[{matte}];[{original_alpha}][{matte}]blend=all_mode=multiply:all_opacity=1,format=gray[{alpha_product}];[{color_source}][{alpha_product}]alphamerge[{output}]"
                ));
                active_label = Some(output);
            }
            QiCutVisualFilter::Perspective3d {
                width,
                height,
                duration,
                x,
                y,
                filter,
            } => {
                let source = format!("{graph_id}_perspective_source_{step_index}");
                let background = format!("{graph_id}_perspective_background_{step_index}");
                let staged = format!("{graph_id}_perspective_stage_{step_index}");
                let output = format!("{graph_id}_perspective_out_{step_index}");
                if let Some(label) = active_label.take() {
                    graph.push_str(&format!(";[{label}]format=rgba[{source}]"));
                } else {
                    graph.push_str(&format!(",format=rgba[{source}]"));
                }
                graph.push_str(&format!(
                    ";color=c=black@0:s={width}x{height}:r={frame_rate}:d={duration},format=rgba[{background}];[{background}][{source}]overlay=x={x}:y={y}:eval=frame:eof_action=pass:shortest=1:format=auto[{staged}];[{staged}]{filter}[{output}]"
                ));
                active_label = Some(output);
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
                inset,
                inset_expression,
                render_shadow_only,
                offset_x_expression,
                offset_y_expression,
                spread_expression,
                max_spread_px,
                sigma_px,
                red_expression,
                green_expression,
                blue_expression,
                alpha_expression,
                commands,
                width,
                height,
            } => {
                // CSS box shadows need a blurred alpha mask composited against their source shape.
                let dynamic_inset = inset_expression.as_deref();
                let id = format!("{graph_id}_glow_{step_index}");
                let source = format!("{id}_source");
                let alpha_source = format!("{id}_alpha_source");
                let alpha_clip_source = format!("{id}_alpha_clip_source");
                let alpha_label = format!("{id}_alpha");
                let color_source = format!("{id}_color");
                let unshifted_shadow = format!("{id}_unshifted_shadow");
                let output = format!("{id}_out");
                let animated_blur =
                    qicut_runtime_gblur_filter(&format!("{id}_blur"), *sigma_px, commands);
                let shadow_red = qicut_escape_filter_expression("r(X,Y)");
                let shadow_green = qicut_escape_filter_expression("g(X,Y)");
                let shadow_blue = qicut_escape_filter_expression("b(X,Y)");
                let shadow_alpha = qicut_escape_filter_expression("alpha(X,Y)");
                let red_expression = qicut_escape_filter_expression(red_expression);
                let green_expression = qicut_escape_filter_expression(green_expression);
                let blue_expression = qicut_escape_filter_expression(blue_expression);
                let alpha_expression = qicut_escape_filter_expression(alpha_expression);
                let offset_x_expression = qicut_escape_filter_expression(offset_x_expression);
                let offset_y_expression = qicut_escape_filter_expression(offset_y_expression);
                let spread_expression = qicut_escape_filter_expression(spread_expression);
                if let Some(label) = active_label.take() {
                    if dynamic_inset.is_some() || *inset {
                        if *render_shadow_only {
                            graph.push_str(&format!(
                                ";[{label}]format=rgba,split=2[{alpha_source}][{alpha_clip_source}]"
                            ));
                        } else {
                            graph.push_str(&format!(
                                ";[{label}]format=rgba,split=3[{source}][{alpha_source}][{alpha_clip_source}]"
                            ));
                        }
                    } else {
                        graph.push_str(&format!(
                            ";[{label}]format=rgba,split=2[{source}][{alpha_source}]"
                        ));
                    }
                } else {
                    if dynamic_inset.is_some() || *inset {
                        if *render_shadow_only {
                            graph.push_str(&format!(
                                ",format=rgba,split=2[{alpha_source}][{alpha_clip_source}]"
                            ));
                        } else {
                            graph.push_str(&format!(
                                ",format=rgba,split=3[{source}][{alpha_source}][{alpha_clip_source}]"
                            ));
                        }
                    } else {
                        graph.push_str(&format!(",format=rgba,split=2[{source}][{alpha_source}]"));
                    }
                }
                let complement = if let Some(mode) = dynamic_inset {
                    let expression = qicut_escape_filter_expression(&format!(
                        "if(gte(({mode}),0.5),255-lum(X,Y),lum(X,Y))"
                    ));
                    format!(",geq=lum='{expression}'")
                } else if *inset {
                    ",negate=components=y".to_owned()
                } else {
                    String::new()
                };
                if *max_spread_px > 0 {
                    let kernel_size = max_spread_px.saturating_mul(2).saturating_add(1);
                    let kernel_center = max_spread_px;
                    let positive_kernel_expression = format!(
                        "(lte((X-{kernel_center})*(X-{kernel_center})+(Y-{kernel_center})*(Y-{kernel_center})\\,({spread_expression})*({spread_expression}))*gte(({spread_expression})\\,0)+eq(X\\,{kernel_center})*eq(Y\\,{kernel_center})*lt(({spread_expression})\\,0))*255"
                    );
                    let negative_kernel_expression = format!(
                        "(lte((X-{kernel_center})*(X-{kernel_center})+(Y-{kernel_center})*(Y-{kernel_center})\\,({spread_expression})*({spread_expression}))*lt(({spread_expression})\\,0)+eq(X\\,{kernel_center})*eq(Y\\,{kernel_center})*gte(({spread_expression})\\,0))*255"
                    );
                    let positive_kernel = format!("{id}_spread_positive_kernel");
                    let negative_kernel = format!("{id}_spread_negative_kernel");
                    let dilated_alpha = format!("{id}_spread_dilated_alpha");
                    graph.push_str(&format!(
                        ";[{alpha_source}]alphaextract,format=gray{complement}[{id}_alpha_unspread];color=c=black:s={kernel_size}x{kernel_size}:r={frame_rate},format=gray,geq=lum='{positive_kernel_expression}'[{positive_kernel}];color=c=black:s={kernel_size}x{kernel_size}:r={frame_rate},format=gray,geq=lum='{negative_kernel_expression}'[{negative_kernel}];[{id}_alpha_unspread][{positive_kernel}]morpho=mode=dilate:planes=1[{dilated_alpha}];[{dilated_alpha}][{negative_kernel}]morpho=mode=erode:planes=1,{animated_blur}[{alpha_label}]"
                    ));
                } else {
                    graph.push_str(&format!(
                        ";[{alpha_source}]alphaextract,format=gray{complement},{animated_blur}[{alpha_label}]"
                    ));
                }
                graph.push_str(&format!(
                    ";color=c=white:s={width}x{height}:r={frame_rate},format=rgb24,geq=r='{red_expression}':g='{green_expression}':b='{blue_expression}'[{color_source}];[{color_source}][{alpha_label}]alphamerge,geq=r='{shadow_red}':g='{shadow_green}':b='{shadow_blue}':a='{shadow_alpha}*({alpha_expression})'[{unshifted_shadow}]"
                ));
                if let Some(mode) = dynamic_inset {
                    let transparent = format!("{id}_transparent");
                    let shifted = format!("{id}_shifted");
                    let shifted_alpha_input = format!("{id}_shifted_alpha_input");
                    let shifted_rgb_input = format!("{id}_shifted_rgb_input");
                    let shifted_alpha = format!("{id}_shifted_alpha");
                    let source_alpha = format!("{id}_source_alpha");
                    let shifted_rgb = format!("{id}_shifted_rgb");
                    let clipped_alpha = format!("{id}_clipped_alpha");
                    let shadow = format!("{id}_shadow");
                    let clip_expression = qicut_escape_filter_expression(&format!(
                        "A*if(gte(({mode}),0.5),B,255)/255"
                    ));
                    graph.push_str(&format!(
                        ";color=c=black@0:s={width}x{height}:r={frame_rate},format=rgba[{transparent}];[{transparent}][{unshifted_shadow}]overlay=x='{offset_x_expression}':y='{offset_y_expression}':eval=frame:eof_action=pass:shortest=1:format=auto[{shifted}];[{shifted}]split=2[{shifted_alpha_input}][{shifted_rgb_input}];[{shifted_alpha_input}]alphaextract,format=gray[{shifted_alpha}];[{alpha_clip_source}]alphaextract,format=gray[{source_alpha}];[{shifted_alpha}][{source_alpha}]blend=all_expr='{clip_expression}':eval=frame:shortest=1[{clipped_alpha}];[{shifted_rgb_input}]format=rgb24[{shifted_rgb}];[{shifted_rgb}][{clipped_alpha}]alphamerge,format=rgba[{shadow}]"
                    ));
                    if *render_shadow_only {
                        graph.push_str(&format!(";[{shadow}]null[{output}]"));
                    } else {
                        graph.push_str(&format!(
                            ";[{source}][{shadow}]overlay=x=0:y=0:eof_action=pass:shortest=1:format=auto[{output}]"
                        ));
                    }
                } else if *inset {
                    let transparent = format!("{id}_transparent");
                    let shifted = format!("{id}_shifted");
                    let shifted_alpha_input = format!("{id}_shifted_alpha_input");
                    let shifted_rgb_input = format!("{id}_shifted_rgb_input");
                    let shifted_alpha = format!("{id}_shifted_alpha");
                    let source_alpha = format!("{id}_source_alpha");
                    let shifted_rgb = format!("{id}_shifted_rgb");
                    let clipped_alpha = format!("{id}_clipped_alpha");
                    let shadow = format!("{id}_shadow");
                    graph.push_str(&format!(
                        ";color=c=black@0:s={width}x{height}:r={frame_rate},format=rgba[{transparent}];[{transparent}][{unshifted_shadow}]overlay=x='{offset_x_expression}':y='{offset_y_expression}':eval=frame:eof_action=pass:shortest=1:format=auto[{shifted}];[{shifted}]split=2[{shifted_alpha_input}][{shifted_rgb_input}];[{shifted_alpha_input}]alphaextract,format=gray[{shifted_alpha}];[{alpha_clip_source}]alphaextract,format=gray[{source_alpha}];[{shifted_alpha}][{source_alpha}]blend=all_expr='A*B/255':shortest=1[{clipped_alpha}];[{shifted_rgb_input}]format=rgb24[{shifted_rgb}];[{shifted_rgb}][{clipped_alpha}]alphamerge,format=rgba[{shadow}]"
                    ));
                    if *render_shadow_only {
                        graph.push_str(&format!(";[{shadow}]null[{output}]"));
                    } else {
                        graph.push_str(&format!(
                            ";[{source}][{shadow}]overlay=x=0:y=0:eof_action=pass:shortest=1:format=auto[{output}]"
                        ));
                    }
                } else {
                    graph.push_str(&format!(
                        ";[{unshifted_shadow}][{source}]overlay=x='{offset_x_expression}':y='{offset_y_expression}':eval=frame:eof_action=pass:shortest=1:format=auto[{output}]"
                    ));
                }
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
    graph.push(';');
    Ok(graph)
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

fn qicut_static_shadow_padding(
    effects: &[QiCutEffect],
    animated_glow_max: f64,
    animated_drop_shadow_tracks: &[Option<&QiCutAnimationTrack>; 72],
) -> u32 {
    let mut has_glow_effect = false;
    let mut drop_shadow_index = 0_usize;
    let mut shadow_padding = 0.0_f64;
    for effect in effects {
        match effect {
            QiCutEffect::CssGlow { sigma_px } => {
                has_glow_effect = true;
                shadow_padding += sigma_px.max(animated_glow_max) * 4.0;
            }
            QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px,
                ..
            } => {
                let static_padding =
                    offset_x_px.abs().max(offset_y_px.abs()) + spread_px.abs() + sigma_px * 4.0;
                shadow_padding += animated_drop_shadow_tracks
                    .get(drop_shadow_index)
                    .copied()
                    .flatten()
                    .map(|track| qicut_drop_shadow_track_padding(track).max(static_padding))
                    .unwrap_or(static_padding);
                drop_shadow_index += 1;
            }
            _ => {}
        }
    }
    shadow_padding += animated_drop_shadow_tracks
        .iter()
        .skip(drop_shadow_index)
        .flatten()
        .map(|track| qicut_drop_shadow_track_padding(track))
        .sum::<f64>();
    let unbound_animated_glow = if has_glow_effect {
        0.0
    } else {
        animated_glow_max * 4.0
    };
    (shadow_padding + unbound_animated_glow).ceil() as u32
}

fn qicut_animated_filter_track(
    animations: &[QiCutAnimationTrack],
    property: QiCutAnimatedProperty,
) -> Option<&QiCutAnimationTrack> {
    animations
        .iter()
        .find(|track| track.property == property && !track.keyframes.is_empty())
}

fn qicut_animated_drop_shadow_tracks(
    animations: &[QiCutAnimationTrack],
) -> [Option<&QiCutAnimationTrack>; 72] {
    std::array::from_fn(|index| {
        QiCutAnimatedProperty::drop_shadow_at(index)
            .and_then(|property| qicut_animated_filter_track(animations, property))
    })
}

fn qicut_mask_expressions(
    mask: &QiCutMask,
    animations: &[QiCutAnimationTrack],
    time: &str,
    corner_property: QiCutAnimatedProperty,
) -> QiCutMaskExpressions {
    // Mask geometry is evaluated by geq, whose timestamp variable is T.
    let geq_time = time.replace('t', "T");
    let time = geq_time.as_str();
    let value =
        |property: QiCutAnimatedProperty, component: QiCutAnimationComponent, default: f64| {
            qicut_animated_filter_track(animations, property)
                .and_then(|track| qicut_animation_expression(track, time, component))
                .unwrap_or_else(|| qicut_decimal(default))
        };
    let corner_track = qicut_animated_filter_track(animations, corner_property);
    let corner_value = |component: QiCutAnimationComponent, default: f64| {
        corner_track
            .and_then(|track| qicut_animation_expression(track, time, component))
            .unwrap_or_else(|| qicut_decimal(default))
    };
    let corner_radii_percent = corner_track
        .map(|_| {
            let defaults = mask.corner_radii_percent.unwrap_or_default();
            QiCutCornerRadiiExpressions {
                top_left: QiCutCornerRadiusExpressions {
                    x_percent: corner_value(
                        QiCutAnimationComponent::CornerTopLeftX,
                        defaults.top_left.x_percent,
                    ),
                    y_percent: corner_value(
                        QiCutAnimationComponent::CornerTopLeftY,
                        defaults.top_left.y_percent,
                    ),
                },
                top_right: QiCutCornerRadiusExpressions {
                    x_percent: corner_value(
                        QiCutAnimationComponent::CornerTopRightX,
                        defaults.top_right.x_percent,
                    ),
                    y_percent: corner_value(
                        QiCutAnimationComponent::CornerTopRightY,
                        defaults.top_right.y_percent,
                    ),
                },
                bottom_right: QiCutCornerRadiusExpressions {
                    x_percent: corner_value(
                        QiCutAnimationComponent::CornerBottomRightX,
                        defaults.bottom_right.x_percent,
                    ),
                    y_percent: corner_value(
                        QiCutAnimationComponent::CornerBottomRightY,
                        defaults.bottom_right.y_percent,
                    ),
                },
                bottom_left: QiCutCornerRadiusExpressions {
                    x_percent: corner_value(
                        QiCutAnimationComponent::CornerBottomLeftX,
                        defaults.bottom_left.x_percent,
                    ),
                    y_percent: corner_value(
                        QiCutAnimationComponent::CornerBottomLeftY,
                        defaults.bottom_left.y_percent,
                    ),
                },
            }
        })
        .or_else(|| {
            mask.corner_radii_percent
                .map(|corners| QiCutCornerRadiiExpressions {
                    top_left: QiCutCornerRadiusExpressions {
                        x_percent: qicut_decimal(corners.top_left.x_percent),
                        y_percent: qicut_decimal(corners.top_left.y_percent),
                    },
                    top_right: QiCutCornerRadiusExpressions {
                        x_percent: qicut_decimal(corners.top_right.x_percent),
                        y_percent: qicut_decimal(corners.top_right.y_percent),
                    },
                    bottom_right: QiCutCornerRadiusExpressions {
                        x_percent: qicut_decimal(corners.bottom_right.x_percent),
                        y_percent: qicut_decimal(corners.bottom_right.y_percent),
                    },
                    bottom_left: QiCutCornerRadiusExpressions {
                        x_percent: qicut_decimal(corners.bottom_left.x_percent),
                        y_percent: qicut_decimal(corners.bottom_left.y_percent),
                    },
                })
        });
    QiCutMaskExpressions {
        x_percent: value(
            QiCutAnimatedProperty::MaskPosition,
            QiCutAnimationComponent::X,
            mask.x_percent,
        ),
        y_percent: value(
            QiCutAnimatedProperty::MaskPosition,
            QiCutAnimationComponent::Y,
            mask.y_percent,
        ),
        width_percent: value(
            QiCutAnimatedProperty::MaskSize,
            QiCutAnimationComponent::X,
            mask.width_percent,
        ),
        height_percent: value(
            QiCutAnimatedProperty::MaskSize,
            QiCutAnimationComponent::Y,
            mask.height_percent,
        ),
        rotation_deg: value(
            QiCutAnimatedProperty::MaskRotationDeg,
            QiCutAnimationComponent::Scalar,
            mask.rotation_deg,
        ),
        feather_percent: value(
            QiCutAnimatedProperty::MaskFeatherPercent,
            QiCutAnimationComponent::Scalar,
            mask.feather_percent,
        ),
        radius_percent: value(
            QiCutAnimatedProperty::MaskRadiusPercent,
            QiCutAnimationComponent::Scalar,
            mask.radius_percent,
        ),
        corner_radii_percent,
    }
}

fn qicut_border_radius_mask(corner_radii_percent: Option<QiCutCornerRadii>) -> QiCutMask {
    QiCutMask {
        shape: qicut_project::QiCutMaskShape::Rect,
        x_percent: 50.0,
        y_percent: 50.0,
        width_percent: 100.0,
        height_percent: 100.0,
        radius_percent: 0.0,
        corner_radii_percent,
        ..QiCutMask::default()
    }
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

fn qicut_shadow_color_channel(color: &str, byte_offset: usize) -> f64 {
    color
        .get(byte_offset..byte_offset.saturating_add(2))
        .and_then(|channel| u8::from_str_radix(channel, 16).ok())
        .map_or(0.0, f64::from)
}

fn qicut_drop_shadow_track_sigma(track: &QiCutAnimationTrack, time_us: u64) -> f64 {
    track
        .sample(time_us)
        .and_then(|value| {
            qicut_animation_component_value(&value, QiCutAnimationComponent::DropShadowSigma)
        })
        .unwrap_or(0.0)
}

fn qicut_drop_shadow_track_padding(track: &QiCutAnimationTrack) -> f64 {
    track
        .keyframes
        .iter()
        .filter_map(|keyframe| match &keyframe.value {
            QiCutValue::DropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px,
                ..
            } => Some(offset_x_px.abs().max(offset_y_px.abs()) + spread_px.abs() + sigma_px * 4.0),
            _ => None,
        })
        .fold(0.0_f64, f64::max)
}

fn qicut_static_drop_shadow_max_spread(spread_px: f64) -> u32 {
    spread_px.abs().ceil().clamp(0.0, 256.0) as u32
}

fn qicut_drop_shadow_track_max_spread(track: &QiCutAnimationTrack) -> u32 {
    track
        .keyframes
        .iter()
        .filter_map(|keyframe| match &keyframe.value {
            QiCutValue::DropShadow { spread_px, .. } => Some(*spread_px),
            _ => None,
        })
        .map(qicut_static_drop_shadow_max_spread)
        .max()
        .unwrap_or(0)
}

fn qicut_filter_animation_commands(
    track: &QiCutAnimationTrack,
    animation_offset_us: u64,
    duration_us: u64,
    frame_rate: QiCutRational,
    object_id: &str,
    max_commands: u128,
) -> Result<Vec<(String, f64)>, QiCutRenderError> {
    qicut_filter_animation_component_commands(
        track,
        QiCutAnimationComponent::Scalar,
        animation_offset_us,
        duration_us,
        frame_rate,
        object_id,
        max_commands,
    )
}

fn qicut_filter_animation_component_commands(
    track: &QiCutAnimationTrack,
    component: QiCutAnimationComponent,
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
    let initial = track
        .sample(animation_offset_us)
        .and_then(|value| qicut_animation_component_value(&value, component))
        .unwrap_or(0.0);
    let mut previous = qicut_decimal(initial);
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
        let value = track
            .sample(animation_time_us)
            .and_then(|value| qicut_animation_component_value(&value, component))
            .unwrap_or(0.0);
        let formatted_value = qicut_decimal(value);
        if formatted_value != previous {
            commands.push((qicut_seconds(frame_delta_us), value));
            previous = formatted_value;
        }
    }
    Ok(commands)
}

fn qicut_animated_drop_shadow_filter(
    track: &QiCutAnimationTrack,
    context: QiCutAnimatedDropShadowContext<'_>,
) -> Result<QiCutVisualFilter, QiCutRenderError> {
    let QiCutAnimatedDropShadowContext {
        time,
        animation_offset_us,
        duration_us,
        frame_rate,
        object_id,
        max_commands,
        inset,
        render_shadow_only,
        width,
        height,
    } = context;
    let expression = |component| {
        qicut_animation_expression(track, time, component).unwrap_or_else(|| "0".to_owned())
    };
    let geq_time = time.replace('t', "T");
    let geq_expression = |component| {
        qicut_animation_expression(track, &geq_time, component).unwrap_or_else(|| "0".to_owned())
    };
    let sigma_px = qicut_drop_shadow_track_sigma(track, animation_offset_us);
    let spread_expression = geq_expression(QiCutAnimationComponent::DropShadowSpread);
    let commands = qicut_filter_animation_component_commands(
        track,
        QiCutAnimationComponent::DropShadowSigma,
        animation_offset_us,
        duration_us,
        frame_rate,
        object_id,
        max_commands,
    )?;
    Ok(QiCutVisualFilter::CssGlow {
        inset,
        inset_expression: None,
        render_shadow_only,
        offset_x_expression: expression(QiCutAnimationComponent::DropShadowOffsetX),
        offset_y_expression: expression(QiCutAnimationComponent::DropShadowOffsetY),
        spread_expression,
        max_spread_px: qicut_drop_shadow_track_max_spread(track),
        sigma_px,
        red_expression: geq_expression(QiCutAnimationComponent::DropShadowRed),
        green_expression: geq_expression(QiCutAnimationComponent::DropShadowGreen),
        blue_expression: geq_expression(QiCutAnimationComponent::DropShadowBlue),
        alpha_expression: geq_expression(QiCutAnimationComponent::DropShadowAlpha),
        commands,
        width,
        height,
    })
}

fn qicut_animated_drop_shadow_filters(
    track: &QiCutAnimationTrack,
    context: QiCutAnimatedDropShadowContext<'_>,
) -> Result<Vec<QiCutVisualFilter>, QiCutRenderError> {
    let inset_changes = track
        .keyframes
        .first()
        .and_then(|first| match &first.value {
            QiCutValue::DropShadow { inset, .. } => Some(*inset),
            _ => None,
        })
        .is_some_and(|first| {
            track.keyframes.iter().any(|keyframe| {
                matches!(&keyframe.value, QiCutValue::DropShadow { inset, .. } if *inset != first)
            })
        });
    let inset = if inset_changes {
        context.inset
    } else {
        track
            .sample(context.animation_offset_us)
            .and_then(|value| match value {
                QiCutValue::DropShadow { inset, .. } => Some(inset),
                _ => None,
            })
            .unwrap_or(context.inset)
    };
    let mut filter = qicut_animated_drop_shadow_filter(
        track,
        QiCutAnimatedDropShadowContext { inset, ..context },
    )?;
    if inset_changes {
        let geq_time = context.time.replace('t', "T");
        let mode =
            qicut_animation_expression(track, &geq_time, QiCutAnimationComponent::DropShadowInset)
                .unwrap_or_else(|| if context.inset { "1" } else { "0" }.to_owned());
        if let QiCutVisualFilter::CssGlow {
            inset_expression, ..
        } = &mut filter
        {
            *inset_expression = Some(mode);
        }
    }
    Ok(vec![filter])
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
        QiCutEffect::FilterSepia { .. } => QiCutAnimatedProperty::FilterSepia,
        QiCutEffect::FilterInvert { .. } => QiCutAnimatedProperty::FilterInvert,
        _ => return None,
    };
    let track = animations.iter().find(|track| track.property == property)?;
    let geq_time = time.replace('t', "T");
    let value = qicut_animation_expression(track, &geq_time, QiCutAnimationComponent::Scalar)?;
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
                    | QiCutAnimatedProperty::FilterSepia
                    | QiCutAnimatedProperty::FilterInvert
            ) || effects
                .iter()
                .any(|effect| qicut_filter_property_for_effect(effect) == Some(track.property))
            {
                return None;
            }
            let geq_time = time.replace('t', "T");
            let value =
                qicut_animation_expression(track, &geq_time, QiCutAnimationComponent::Scalar)?;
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
        QiCutAnimatedProperty::FilterSepia => {
            let red_to_green = format!("(0.349*({value}))");
            let red_to_blue = format!("(0.272*({value}))");
            let green_to_red = format!("(0.769*({value}))");
            let green_to_blue = format!("(0.534*({value}))");
            let blue_to_red = format!("(0.189*({value}))");
            let blue_to_green = format!("(0.168*({value}))");
            qicut_geq_rgb_filter(
                &format!(
                    "clip({red}*(1-0.607*({value}))+{green}*{green_to_red}+{blue}*{blue_to_red},0,255)"
                ),
                &format!(
                    "clip({red}*{red_to_green}+{green}*(1-0.314*({value}))+{blue}*{blue_to_green},0,255)"
                ),
                &format!(
                    "clip({red}*{red_to_blue}+{green}*{green_to_blue}+{blue}*(1-0.869*({value})),0,255)"
                ),
            )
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
        "geq=r='{}':g='{}':b='{}':a='{}'",
        qicut_escape_filter_expression(red),
        qicut_escape_filter_expression(green),
        qicut_escape_filter_expression(blue),
        qicut_escape_filter_expression("alpha(X,Y)"),
    )
}

fn qicut_clip_crop_filter(crop: QiCutCrop, width: u32, height: u32) -> String {
    let left = qicut_decimal(f64::from(width) * crop.left_percent / 100.0);
    let right = qicut_decimal(f64::from(width) * (1.0 - crop.right_percent / 100.0));
    let top = qicut_decimal(f64::from(height) * crop.top_percent / 100.0);
    let bottom = qicut_decimal(f64::from(height) * (1.0 - crop.bottom_percent / 100.0));
    let red = qicut_escape_filter_expression("r(X,Y)");
    let green = qicut_escape_filter_expression("g(X,Y)");
    let blue = qicut_escape_filter_expression("b(X,Y)");
    let alpha = qicut_escape_filter_expression("alpha(X,Y)");
    format!(
        "geq=r='{red}':g='{green}':b='{blue}':a='{alpha}*max(0,min(X+1,{right})-max(X,{left}))*max(0,min(Y+1,{bottom})-max(Y,{top}))'"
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
    let red = qicut_escape_filter_expression("r(X,Y)");
    let green = qicut_escape_filter_expression("g(X,Y)");
    let blue = qicut_escape_filter_expression("b(X,Y)");
    let alpha = qicut_escape_filter_expression("alpha(X,Y)");
    format!(
        "geq=r='{red}':g='{green}':b='{blue}':a='{alpha}*max(0,min(X+1,{right})-max(X,{left}))*max(0,min(Y+1,{bottom})-max(Y,{top}))'"
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QiCutAnimationComponent {
    X,
    Y,
    Scalar,
    DropShadowOffsetX,
    DropShadowOffsetY,
    DropShadowSigma,
    DropShadowSpread,
    DropShadowRed,
    DropShadowGreen,
    DropShadowBlue,
    DropShadowAlpha,
    DropShadowInset,
    ColorPremultipliedRed,
    ColorPremultipliedGreen,
    ColorPremultipliedBlue,
    ColorAlpha,
    CornerTopLeftX,
    CornerTopLeftY,
    CornerTopRightX,
    CornerTopRightY,
    CornerBottomRightX,
    CornerBottomRightY,
    CornerBottomLeftX,
    CornerBottomLeftY,
}

fn qicut_animation_expression(
    track: &QiCutAnimationTrack,
    time: &str,
    component: QiCutAnimationComponent,
) -> Option<String> {
    let value = |value: &QiCutValue| {
        qicut_animation_component_value(value, component).map(|number| {
            if matches!(
                component,
                QiCutAnimationComponent::Scalar
                    | QiCutAnimationComponent::ColorPremultipliedRed
                    | QiCutAnimationComponent::ColorPremultipliedGreen
                    | QiCutAnimationComponent::ColorPremultipliedBlue
                    | QiCutAnimationComponent::ColorAlpha
            ) {
                format!("{number:.8}")
            } else {
                qicut_decimal(number)
            }
        })
    };
    let first = track.keyframes.first()?;
    let fallback = value(&track.keyframes.last()?.value)?;
    let mut branches = Vec::new();
    for pair in track.keyframes.windows(2) {
        let left = &pair[0];
        let right = &pair[1];
        let left_value = value(&left.value)?;
        let right_value = value(&right.value)?;
        let segment = if left_value == right_value {
            left_value.clone()
        } else {
            match left.easing {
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
            }
        };
        branches.push((qicut_seconds(right.at_us), segment));
    }
    let expression = qicut_balanced_expression(time, &branches, &fallback);
    let expression = format!(
        "if(lt({time},{}),{first_value},{expression})",
        qicut_seconds(first.at_us),
        first_value = value(&first.value)?,
    );
    Some(match (track.property, component) {
        (QiCutAnimatedProperty::Opacity, QiCutAnimationComponent::Scalar) => {
            format!("max(0,min(1,({expression})))")
        }
        (QiCutAnimatedProperty::AudioGain, QiCutAnimationComponent::Scalar) => {
            format!("max(0,min(100,({expression})))")
        }
        (QiCutAnimatedProperty::AudioPan, QiCutAnimationComponent::Scalar) => {
            format!("max(-1,min(1,({expression})))")
        }
        _ => expression,
    })
}

// FFmpeg's expression parser has a finite nesting depth. Balanced branches keep
// long imported animation tracks usable while preserving their time boundaries.
fn qicut_balanced_expression(time: &str, branches: &[(String, String)], fallback: &str) -> String {
    if branches.is_empty() {
        return fallback.to_owned();
    }
    let middle = branches.len() / 2;
    let (boundary, segment) = &branches[middle];
    let left = if middle == 0 {
        segment.clone()
    } else {
        qicut_balanced_expression(time, &branches[..middle], segment)
    };
    let right = qicut_balanced_expression(time, &branches[middle + 1..], fallback);
    format!("if(lt({time},{boundary}),{left},{right})")
}

fn qicut_animation_component_value(
    value: &QiCutValue,
    component: QiCutAnimationComponent,
) -> Option<f64> {
    let text_color = match value {
        QiCutValue::Color { value } => qicut_css_color_rgba(value),
        _ => None,
    };
    match (component, value) {
        (QiCutAnimationComponent::X, QiCutValue::Vector2 { x, .. }) => Some(*x),
        (QiCutAnimationComponent::Y, QiCutValue::Vector2 { y, .. }) => Some(*y),
        (QiCutAnimationComponent::Scalar, QiCutValue::Scalar { value }) => Some(*value),
        (
            QiCutAnimationComponent::DropShadowOffsetX,
            QiCutValue::DropShadow { offset_x_px, .. },
        ) => Some(*offset_x_px),
        (
            QiCutAnimationComponent::DropShadowOffsetY,
            QiCutValue::DropShadow { offset_y_px, .. },
        ) => Some(*offset_y_px),
        (QiCutAnimationComponent::DropShadowSigma, QiCutValue::DropShadow { sigma_px, .. }) => {
            Some(*sigma_px)
        }
        (QiCutAnimationComponent::DropShadowSpread, QiCutValue::DropShadow { spread_px, .. }) => {
            Some(*spread_px)
        }
        (QiCutAnimationComponent::DropShadowRed, QiCutValue::DropShadow { red, .. }) => Some(*red),
        (QiCutAnimationComponent::DropShadowGreen, QiCutValue::DropShadow { green, .. }) => {
            Some(*green)
        }
        (QiCutAnimationComponent::DropShadowBlue, QiCutValue::DropShadow { blue, .. }) => {
            Some(*blue)
        }
        (QiCutAnimationComponent::DropShadowAlpha, QiCutValue::DropShadow { alpha, .. }) => {
            Some(*alpha)
        }
        (QiCutAnimationComponent::DropShadowInset, QiCutValue::DropShadow { inset, .. }) => {
            Some(if *inset { 1.0 } else { 0.0 })
        }
        (QiCutAnimationComponent::ColorPremultipliedRed, QiCutValue::Color { .. }) => {
            text_color.map(|[red, _, _, alpha]| f64::from(red) * f64::from(alpha) / 65_025.0)
        }
        (QiCutAnimationComponent::ColorPremultipliedGreen, QiCutValue::Color { .. }) => {
            text_color.map(|[_, green, _, alpha]| f64::from(green) * f64::from(alpha) / 65_025.0)
        }
        (QiCutAnimationComponent::ColorPremultipliedBlue, QiCutValue::Color { .. }) => {
            text_color.map(|[_, _, blue, alpha]| f64::from(blue) * f64::from(alpha) / 65_025.0)
        }
        (QiCutAnimationComponent::ColorAlpha, QiCutValue::Color { .. }) => {
            text_color.map(|[_, _, _, alpha]| f64::from(alpha) / 255.0)
        }
        (QiCutAnimationComponent::CornerTopLeftX, QiCutValue::CornerRadii { value }) => {
            Some(value.top_left.x_percent)
        }
        (QiCutAnimationComponent::CornerTopLeftY, QiCutValue::CornerRadii { value }) => {
            Some(value.top_left.y_percent)
        }
        (QiCutAnimationComponent::CornerTopRightX, QiCutValue::CornerRadii { value }) => {
            Some(value.top_right.x_percent)
        }
        (QiCutAnimationComponent::CornerTopRightY, QiCutValue::CornerRadii { value }) => {
            Some(value.top_right.y_percent)
        }
        (QiCutAnimationComponent::CornerBottomRightX, QiCutValue::CornerRadii { value }) => {
            Some(value.bottom_right.x_percent)
        }
        (QiCutAnimationComponent::CornerBottomRightY, QiCutValue::CornerRadii { value }) => {
            Some(value.bottom_right.y_percent)
        }
        (QiCutAnimationComponent::CornerBottomLeftX, QiCutValue::CornerRadii { value }) => {
            Some(value.bottom_left.x_percent)
        }
        (QiCutAnimationComponent::CornerBottomLeftY, QiCutValue::CornerRadii { value }) => {
            Some(value.bottom_left.y_percent)
        }
        _ => None,
    }
}

fn qicut_text_color_filter_options(
    track: Option<&QiCutAnimationTrack>,
    time: &str,
) -> Option<String> {
    let track = track.filter(|track| !track.keyframes.is_empty())?;
    let red =
        qicut_animation_expression(track, time, QiCutAnimationComponent::ColorPremultipliedRed)?;
    let green = qicut_animation_expression(
        track,
        time,
        QiCutAnimationComponent::ColorPremultipliedGreen,
    )?;
    let blue =
        qicut_animation_expression(track, time, QiCutAnimationComponent::ColorPremultipliedBlue)?;
    let alpha = qicut_animation_expression(track, time, QiCutAnimationComponent::ColorAlpha)?;
    let channel = |value: &str| {
        format!("%{{eif:clip((({value})/max(({alpha}),0.000001))*255+0.5,0,255):x:2}}")
    };
    let color = format!(
        "0x{}{}{}%{{eif:clip(({alpha})*255+0.5,0,255):x:2}}",
        channel(&red),
        channel(&green),
        channel(&blue),
    );
    Some(format!(
        "fontcolor_expr='{}'",
        qicut_escape_filter_option(&color)
    ))
}

fn qicut_bezier_easing_expression(progress: &str, curve: QiCutBezierCurve) -> String {
    const SEGMENTS: u32 = 32;
    let mut branches = Vec::new();
    for index in 0..SEGMENTS {
        let start = f64::from(index) / f64::from(SEGMENTS);
        let end = f64::from(index + 1) / f64::from(SEGMENTS);
        let start_value = curve.sample(start);
        let end_value = curve.sample(end);
        let segment = format!(
            "({start_value:.8}+({end_value:.8}-{start_value:.8})*(({progress}-{start:.8})/{span:.8}))",
            span = end - start,
        );
        branches.push((format!("{end:.8}"), segment));
    }
    qicut_balanced_expression(progress, &branches, &format!("{:.8}", curve.sample(1.0)))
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
    let anchor_x_track = animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::AnchorX && !track.keyframes.is_empty()
    });
    let anchor_y_track = animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::AnchorY && !track.keyframes.is_empty()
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
    let anchor_x = anchor_x_track
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::Scalar))
        .or_else(|| {
            anchor_track.and_then(|track| {
                qicut_animation_expression(track, time, QiCutAnimationComponent::X)
            })
        })
        .unwrap_or_else(|| qicut_decimal(anchor.x_offset_px));
    let anchor_y = anchor_y_track
        .and_then(|track| qicut_animation_expression(track, time, QiCutAnimationComponent::Scalar))
        .or_else(|| {
            anchor_track.and_then(|track| {
                qicut_animation_expression(track, time, QiCutAnimationComponent::Y)
            })
        })
        .unwrap_or_else(|| qicut_decimal(anchor.y_offset_px));
    if anchor_track.is_none()
        && anchor_x_track.is_none()
        && anchor_y_track.is_none()
        && anchor.x_offset_px == 0.0
        && anchor.y_offset_px == 0.0
    {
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

fn qicut_chroma_key_number(value: f64) -> String {
    let mut formatted = format!("{value:.9}");
    while formatted.contains('.') && formatted.ends_with('0') {
        let _ = formatted.pop();
    }
    if formatted.ends_with('.') {
        let _ = formatted.pop();
    }
    if formatted == "-0" {
        "0".to_owned()
    } else {
        formatted
    }
}

fn qicut_openfilm_key_rgb(color: &str) -> [f64; 3] {
    let channel = |offset: usize| {
        color
            .get(offset..offset + 2)
            .and_then(|value| u8::from_str_radix(value, 16).ok())
            .map_or(0.0, |value| f64::from(value) / 255.0)
    };
    [channel(0), channel(2), channel(4)]
}

fn qicut_openfilm_raw_chroma_alpha(
    x: &str,
    y: &str,
    key: [f64; 3],
    tolerance: f64,
    softness: f64,
) -> String {
    let key_luma = 0.2126 * key[0] + 0.7152 * key[1] + 0.0722 * key[2];
    let red = format!("r({x},{y})");
    let green = format!("g({x},{y})");
    let blue = format!("b({x},{y})");
    let chroma_blue = format!(
        "((-0.2126*{red}-0.7152*{green}+0.9278*{blue})/255-{})",
        qicut_chroma_key_number(key[2] - key_luma),
    );
    let chroma_red = format!(
        "((0.7874*{red}-0.7152*{green}-0.0722*{blue})/255-{})",
        qicut_chroma_key_number(key[0] - key_luma),
    );
    let distance = format!("sqrt(pow({chroma_blue},2)+pow({chroma_red},2))");
    let low = qicut_chroma_key_number(tolerance * 0.9);
    let high = qicut_chroma_key_number(tolerance * 0.9 + 0.005 + softness * 0.45);
    let amount = format!("clip((({distance})-({low}))/(({high})-({low})),0,1)");
    format!("({amount})*({amount})*(3-2*({amount}))")
}

fn qicut_openfilm_raw_chroma_filter(color: &str, tolerance: f64, softness: f64) -> String {
    let key = qicut_openfilm_key_rgb(color);
    let alpha = qicut_openfilm_raw_chroma_alpha("X", "Y", key, tolerance, softness);
    format!(
        "geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='255*({})':interpolation=bilinear",
        qicut_escape_filter_expression(&alpha),
    )
}

fn qicut_openfilm_sample_coordinates(dx: i32, dy: i32, radius: &str) -> (String, String) {
    (
        format!("clip(X+({dx})*({radius}),0,W-1)"),
        format!("clip(Y+({dy})*({radius}),0,H-1)"),
    )
}

fn qicut_openfilm_refined_matte_expression(edge: f64, shrink: f64) -> String {
    let base = "(alpha(X,Y)/255)".to_owned();
    let mut matte = base.clone();
    if edge > 0.0 {
        let radius = qicut_chroma_key_number(0.25 + edge * 1.75);
        let mut weighted_alpha = base.clone();
        let mut total_weight = "1".to_owned();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let (x, y) = qicut_openfilm_sample_coordinates(dx, dy, &radius);
                let neighbor = format!("(alpha({x},{y})/255)");
                let difference_red = format!("((r({x},{y})-r(X,Y))/255)");
                let difference_green = format!("((g({x},{y})-g(X,Y))/255)");
                let difference_blue = format!("((b({x},{y})-b(X,Y))/255)");
                let spatial_distance = dx * dx + dy * dy;
                let weight = format!(
                    "exp(-55*(pow({difference_red},2)+pow({difference_green},2)+pow({difference_blue},2))-0.35*{spatial_distance})"
                );
                weighted_alpha = format!("({weighted_alpha}+({neighbor})*({weight}))");
                total_weight = format!("({total_weight}+({weight}))");
            }
        }
        let edge = qicut_chroma_key_number(edge);
        matte = format!("((1-({edge}))*({base})+({edge})*(({weighted_alpha})/({total_weight})))");
    }
    if shrink != 0.0 {
        let mut samples = vec![base.clone()];
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let radius = qicut_chroma_key_number(0.25 + edge * 1.75);
                let (x, y) = qicut_openfilm_sample_coordinates(dx, dy, &radius);
                samples.push(format!("(alpha({x},{y})/255)"));
            }
        }
        let target = if shrink > 0.0 {
            samples
                .into_iter()
                .reduce(|left, right| format!("min({left},{right})"))
                .unwrap_or_else(|| base.clone())
        } else {
            samples
                .into_iter()
                .reduce(|left, right| format!("max({left},{right})"))
                .unwrap_or_else(|| base.clone())
        };
        let amount = qicut_chroma_key_number(shrink.abs());
        matte = format!("((1-({amount}))*({matte})+({amount})*({target}))");
    }
    matte
}

fn qicut_openfilm_unmix_channel_expression(
    channel: &str,
    edge: f64,
    shrink: f64,
    despill: f64,
) -> String {
    let matte = qicut_openfilm_refined_matte_expression(edge, shrink);
    let mut background_weights = Vec::with_capacity(9);
    let mut background_channels = Vec::with_capacity(9);
    for dx in -1..=1 {
        for dy in -1..=1 {
            let (x, y) = qicut_openfilm_sample_coordinates(dx, dy, "6");
            let alpha = format!("(alpha({x},{y})/255)");
            let weight = format!("pow(1-({alpha}),6)");
            background_channels.push(format!("(({channel}({x},{y})/255)*({weight}))"));
            background_weights.push(weight);
        }
    }
    let background_weight = format!("({})", background_weights.join("+"));
    let background = format!(
        "(({})/max({background_weight},0.000001))",
        background_channels.join("+")
    );
    let source = format!("({channel}(X,Y)/255)");
    let foreground =
        format!("clip((({source}-(1-({matte}))*({background}))/max(({matte}),0.15)),0,1)");
    let amount = qicut_chroma_key_number(despill);
    let smoothstep = format!("clip((({matte})-0.7)/0.3,0,1)");
    let mix = format!("({amount}*(1-({smoothstep})*({smoothstep})*(3-2*({smoothstep}))))");
    format!(
        "255*if(gt({background_weight},0.1)*gt(({matte}),0.015)*lt(({matte}),0.985),({source})*(1-({mix}))+({foreground})*({mix}),{source})"
    )
}

fn qicut_openfilm_refined_matte_filter(edge: f64, shrink: f64) -> String {
    let matte = qicut_openfilm_refined_matte_expression(edge, shrink);
    format!(
        "geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='255*({})':interpolation=bilinear,format=rgba",
        qicut_escape_filter_expression(&matte),
    )
}

fn qicut_openfilm_unmix_filter(edge: f64, shrink: f64, despill: f64) -> String {
    let matte = qicut_openfilm_refined_matte_expression(edge, shrink);
    let red = qicut_openfilm_unmix_channel_expression("r", edge, shrink, despill);
    let green = qicut_openfilm_unmix_channel_expression("g", edge, shrink, despill);
    let blue = qicut_openfilm_unmix_channel_expression("b", edge, shrink, despill);
    format!(
        "geq=r='{}':g='{}':b='{}':a='255*({})':interpolation=bilinear,format=rgba",
        qicut_escape_filter_expression(&red),
        qicut_escape_filter_expression(&green),
        qicut_escape_filter_expression(&blue),
        qicut_escape_filter_expression(&matte),
    )
}

fn qicut_openfilm_green_spill_filter(color: &str, despill: f64) -> Option<String> {
    let [key_red, key_green, key_blue] = qicut_openfilm_key_rgb(color);
    let key_green_excess = (key_green - key_red.max(key_blue)).max(0.0);
    if key_green_excess < 0.1 || despill == 0.0 {
        return None;
    }
    let green = format!(
        "clip(g(X,Y)-max(0,g(X,Y)-max(r(X,Y),b(X,Y)))*{},0,255)",
        qicut_chroma_key_number(despill),
    );
    Some(format!(
        "geq=r='r(X,Y)':g='{}':b='b(X,Y)':a='alpha(X,Y)':interpolation=bilinear",
        qicut_escape_filter_expression(&green),
    ))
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

fn qicut_loudness_measurement_meets_target(
    measurement: QiCutLoudnessMeasurement,
    target_lufs: f64,
) -> bool {
    measurement
        .integrated_lufs
        .is_some_and(|value| (value - target_lufs).abs() <= 0.5)
        && measurement
            .true_peak_dbfs
            .is_some_and(|value| value <= -1.0)
}

fn qicut_render_range_input_is_valid(from_us: Option<u64>, to_us: Option<u64>) -> bool {
    match (from_us, to_us) {
        (None, None) => true,
        (Some(from_us), Some(to_us)) => from_us < to_us,
        _ => false,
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

fn qicut_prepare_filter_graph(
    caption_ass: &[String],
    mut filter_graph: String,
    output_directory: &Path,
) -> Result<(Vec<NamedTempFile>, NamedTempFile), QiCutRenderError> {
    let caption_files = caption_ass
        .iter()
        .enumerate()
        .map(|(caption_index, ass)| {
            let mut file = Builder::new()
                .prefix("QiCut-caption-")
                .suffix(".ass")
                .tempfile()?;
            file.write_all(ass.as_bytes())?;
            file.as_file().sync_all()?;
            let filename = file
                .path()
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    QiCutRenderError::Media(
                        "temporary caption filename is not valid UTF-8".to_owned(),
                    )
                })?;
            filter_graph = filter_graph.replace(
                &format!("{QICUT_CAPTION_FILE_TOKEN_PREFIX}{caption_index}"),
                filename,
            );
            Ok(file)
        })
        .collect::<Result<Vec<_>, QiCutRenderError>>()?;
    let mut filter_file = NamedTempFile::new_in(output_directory)?;
    filter_file.write_all(filter_graph.as_bytes())?;
    filter_file.as_file().sync_all()?;
    Ok((caption_files, filter_file))
}

fn qicut_valid_video_output(
    output_relative_path: &str,
    alpha: bool,
    codec: QiCutRenderVideoCodec,
) -> bool {
    let expected_extension = format!(".{}", codec.output_extension(alpha));
    output_relative_path
        .to_ascii_lowercase()
        .ends_with(&expected_extension)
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

fn qicut_clip_source_time_at_timeline(clip: &QiCutClip, time_us: u64) -> Option<u64> {
    let clip_duration_us = clip.timeline_duration_us()?;
    let clip_end_us = clip.start_us.checked_add(clip_duration_us)?;
    if !(clip.start_us..clip_end_us).contains(&time_us) {
        return None;
    }
    let timeline_offset_us = time_us.checked_sub(clip.start_us)?;
    let source_offset_us = u128::from(timeline_offset_us)
        .checked_mul(u128::from(clip.playback_rate.numerator))?
        .checked_div(u128::from(clip.playback_rate.denominator))?;
    let source_time_us = clip
        .source_in_us
        .checked_add(u64::try_from(source_offset_us).ok()?)?;
    Some(source_time_us.min(clip.source_out_us.checked_sub(1)?))
}

fn qicut_video_cutout_preview_model(
    model: QiCutVideoCutoutModel,
) -> qicut_vision::QiCutVisionVideoModel {
    match model {
        QiCutVideoCutoutModel::PersonFast => qicut_vision::QiCutVisionVideoModel::PersonFast,
        QiCutVideoCutoutModel::Portrait => qicut_vision::QiCutVisionVideoModel::Portrait,
        QiCutVideoCutoutModel::Subject => qicut_vision::QiCutVisionVideoModel::Subject,
        QiCutVideoCutoutModel::VitMatte => qicut_vision::QiCutVisionVideoModel::VitMatte,
    }
}

fn qicut_face_retouch_settings(
    effect: &QiCutEffect,
) -> Option<qicut_vision::QiCutVisionFaceRetouchSettings> {
    let QiCutEffect::FaceRetouch {
        smooth,
        light,
        warm,
        rosy,
        detail,
        even,
        blemish,
        highlights,
        dark_circles,
        eye_bright,
        teeth,
        slim,
        jaw,
        chin,
        eyes,
        nose,
        lip,
        blush,
        shadow,
        quality,
        protect_glasses,
        lip_color,
        blush_color,
        shadow_color,
        texture_retention,
    } = effect
    else {
        return None;
    };
    Some(qicut_vision::QiCutVisionFaceRetouchSettings {
        smooth: *smooth as f32,
        light: *light as f32,
        warm: *warm as f32,
        rosy: *rosy as f32,
        detail: *detail as f32,
        even: *even as f32,
        blemish: *blemish as f32,
        highlights: *highlights as f32,
        dark_circles: *dark_circles as f32,
        eye_bright: *eye_bright as f32,
        teeth: *teeth as f32,
        slim: *slim as f32,
        jaw: *jaw as f32,
        chin: *chin as f32,
        eyes: *eyes as f32,
        nose: *nose as f32,
        lip: *lip as f32,
        blush: *blush as f32,
        shadow: *shadow as f32,
        quality: *quality as f32,
        protect_glasses: *protect_glasses as f32,
        lip_color: qicut_vision::qicut_face_retouch_color_rgb(lip_color)?,
        blush_color: qicut_vision::qicut_face_retouch_color_rgb(blush_color)?,
        shadow_color: qicut_vision::qicut_face_retouch_color_rgb(shadow_color)?,
        texture_retention: *texture_retention as f32,
    })
}

fn qicut_clip_animation_time(clip: &QiCutClip, timeline_time_us: u64) -> u64 {
    clip.animation_offset_us
        .saturating_add(timeline_time_us.saturating_sub(clip.start_us))
}

fn qicut_face_retouch_settings_at(
    effect: &QiCutEffect,
    animations: &[QiCutAnimationTrack],
    animation_time_us: u64,
) -> Option<qicut_vision::QiCutVisionFaceRetouchSettings> {
    let mut sampled_effect = effect.clone();
    for track in animations {
        match track.property {
            QiCutAnimatedProperty::FaceRetouch { parameter } => {
                let Some(QiCutValue::Scalar { value }) = track.sample(animation_time_us) else {
                    continue;
                };
                if !parameter.set_value(&mut sampled_effect, value) {
                    return None;
                }
            }
            QiCutAnimatedProperty::FaceRetouchColor { pigment } => {
                let Some(QiCutValue::Color { value }) = track.sample(animation_time_us) else {
                    continue;
                };
                if !pigment.set_value(&mut sampled_effect, &value) {
                    return None;
                }
            }
            _ => continue,
        }
    }
    qicut_face_retouch_settings(&sampled_effect)
}

#[cfg(test)]
mod qicut_expression_regression_tests {
    use super::{qicut_balanced_expression, qicut_escape_filter_option};

    #[test]
    fn qicut_long_tracks_have_bounded_expression_depth() {
        let branches = (0..1024)
            .map(|index| (index.to_string(), format!("value_{index}")))
            .collect::<Vec<_>>();
        let expression = qicut_balanced_expression("t", &branches, "last");
        let mut depth = 0_i32;
        let mut maximum = 0;
        for character in expression.chars() {
            match character {
                '(' => {
                    depth += 1;
                    maximum = maximum.max(depth);
                }
                ')' => depth -= 1,
                _ => {}
            }
        }
        assert_eq!(depth, 0);
        assert!(maximum <= 24, "expression depth {maximum}");
        assert!(expression.contains("last"));
    }

    #[test]
    fn qicut_css_short_colors_are_accepted_by_ffmpeg() {
        assert_eq!(qicut_escape_filter_option("#abc"), "#aabbcc");
        assert_eq!(qicut_escape_filter_option("#abcd"), "#aabbccdd");
        assert_eq!(qicut_escape_filter_option("#123456"), "#123456");
    }
}
