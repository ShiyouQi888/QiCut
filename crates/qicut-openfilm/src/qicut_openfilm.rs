//! OpenFilm film.html migration into a native QiCut sequence.
//!
//! This importer intentionally never executes source scripts or uses a web runtime. It converts
//! the interoperable timeline subset and a bounded static HTML page subset into native QiCut
//! clips, compositions, and layers, with explicit diagnostics for behavior that needs a rewrite.

#[path = "QiCutOpenFilmMask.rs"]
mod qicut_openfilm_mask;
#[path = "QiCutOpenFilmShadow.rs"]
mod qicut_openfilm_shadow;

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

use html5ever::{
    tendril::StrTendril,
    tokenizer::{
        BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
        states,
    },
};
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe};
use qicut_openfilm_mask::qicut_parse_openfilm_mask_css;
use qicut_openfilm_shadow::qicut_parse_css_drop_shadow;
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAsset, QiCutAssetKind, QiCutBezierCurve,
    QiCutBlendMode, QiCutClip, QiCutClipSource, QiCutClipVisual, QiCutComposition, QiCutCrop,
    QiCutDiagnostic, QiCutEasing, QiCutEffect, QiCutKeyframe, QiCutLayer, QiCutLayerContent,
    QiCutLayerVisual, QiCutMask, QiCutMaskShape, QiCutObjectFit, QiCutProject, QiCutRational,
    QiCutShape, QiCutTextAnimation, QiCutTextDirection, QiCutTextOrder, QiCutTextPreset,
    QiCutTextSplit, QiCutTrack, QiCutTrackKind, QiCutValue, qicut_parse_webvtt_document,
};
use serde_json::Value;
use thiserror::Error;

const QICUT_OPENFILM_MAX_BYTES: u64 = 16 * 1024 * 1024;
const QICUT_OPENFILM_MAX_CSS_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_MAX_CSS_RULES: usize = 1_024;
const QICUT_OPENFILM_MAX_OVERRIDES_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_MAX_PAGE_LAYERS: usize = 4_096;
const QICUT_OPENFILM_MAX_PAGE_NODES: usize = 10_000;
const QICUT_OPENFILM_MAX_SCRIPT_METADATA_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS: usize = 256;
const QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES: usize = 16_384;
const QICUT_OPENFILM_MAX_STEPS_PER_SEGMENT: usize = 16_384;

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmImporter {
    media_probe: QiCutMediaProbe,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmImportResult {
    pub project: QiCutProject,
    pub diagnostics: Vec<QiCutDiagnostic>,
    pub imported_clip_count: usize,
    pub skipped_element_count: usize,
}

#[derive(Debug, Error)]
pub enum QiCutOpenFilmError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("film.html exceeds the {QICUT_OPENFILM_MAX_BYTES} byte import limit")]
    FilmTooLarge,
    #[error("film.html must be an existing file")]
    InvalidFilmPath,
    #[error("project ID and name must not be empty")]
    InvalidProjectIdentity,
}

#[derive(Clone, Copy)]
enum QiCutRawTextTarget {
    Style,
    Script,
}

#[derive(Default)]
struct QiCutOpenFilmScan {
    sections: Vec<QiCutOpenFilmSection>,
    elements: Vec<QiCutOpenFilmElement>,
    nodes: Vec<QiCutOpenFilmNode>,
    section_stack: Vec<usize>,
    element_stack: Vec<String>,
    node_stack: Vec<Option<usize>>,
    style_text: String,
    script_text: String,
    script_text_truncated: bool,
    raw_text_target: Option<QiCutRawTextTarget>,
    capture_nodes: bool,
    width: Option<u32>,
    height: Option<u32>,
    diagnostics: Vec<QiCutDiagnostic>,
}

#[derive(Clone, Default)]
struct QiCutOpenFilmSection {
    attrs: HashMap<String, String>,
    line: u64,
    visual_clips: Vec<QiCutClip>,
    audio_clips: Vec<QiCutClip>,
    caption_tracks: Vec<QiCutOpenFilmCaptionTrack>,
}

#[derive(Clone)]
struct QiCutOpenFilmCaptionTrack {
    attrs: HashMap<String, String>,
    line: u64,
}

#[derive(Clone)]
struct QiCutOpenFilmElement {
    tag: String,
    attrs: HashMap<String, String>,
    section_index: Option<usize>,
    line: u64,
}

#[derive(Clone)]
struct QiCutOpenFilmNode {
    element: QiCutOpenFilmElement,
    parent: Option<usize>,
    text: String,
    replacement_text: Option<String>,
    translate_x_px: f64,
    translate_y_px: f64,
    scale: f64,
    rotation_deg: f64,
    text_animation: Option<QiCutTextAnimation>,
}

struct QiCutStaticPageSource {
    relative_path: String,
    path: PathBuf,
    scan: QiCutOpenFilmScan,
}

#[derive(Clone, Copy, Default)]
struct QiCutStaticPageMetadata {
    duration_us: Option<u64>,
    width: Option<u32>,
    height: Option<u32>,
}

struct QiCutPageImportContext<'a> {
    root: &'a Path,
    page: QiCutStaticPageSource,
    page_duration_us: u64,
    clip_duration_us: u64,
    raw_overrides: Option<&'a str>,
    fallback_dimensions: (u32, u32),
    line: u64,
    used_ids: &'a mut BTreeSet<String>,
    assets: &'a mut Vec<QiCutAsset>,
    asset_indices: &'a mut HashMap<String, usize>,
    media_infos: &'a mut HashMap<String, QiCutMediaInfo>,
}

struct QiCutOpenFilmTokenSink {
    scan: RefCell<QiCutOpenFilmScan>,
}

#[derive(Clone)]
struct QiCutCssRule {
    selector: String,
    declarations: Vec<(String, String)>,
}

#[derive(Clone)]
struct QiCutCssPropertyKeyframes {
    property: QiCutAnimatedProperty,
    relative_to_base: bool,
    frames: Vec<QiCutCssPropertyKeyframe>,
}

#[derive(Clone)]
struct QiCutCssPropertyKeyframe {
    progress: f64,
    value: QiCutValue,
}

#[derive(Clone)]
struct QiCutCssMaskKeyTrack {
    property: QiCutAnimatedProperty,
    frames: Vec<QiCutCssMaskKeyframe>,
}

#[derive(Clone)]
struct QiCutCssMaskKeyframe {
    time_seconds: f64,
    value: QiCutValue,
    timing: QiCutCssAnimationTiming,
}

#[derive(Clone)]
struct QiCutCssKeyframes {
    name: String,
    tracks: Vec<QiCutCssPropertyKeyframes>,
    mask_tracks: Vec<QiCutCssMaskKeyTrack>,
}

#[derive(Clone, Copy)]
struct QiCutCssAnimationTiming {
    easing: QiCutEasing,
    bezier: Option<QiCutBezierCurve>,
    steps: Option<QiCutCssSteps>,
}

#[derive(Clone, Copy)]
struct QiCutCssSteps {
    count: usize,
    jump_start: bool,
}

#[derive(Clone)]
struct QiCutCssResolvedAnimationKeyframe {
    progress: f64,
    value: QiCutValue,
    timing: QiCutCssAnimationTiming,
}

struct QiCutCssAnimationSpec {
    name: String,
    duration_us: u64,
    delay_us: u64,
    timing: QiCutCssAnimationTiming,
    fill_mode: String,
    iteration_count: usize,
    direction: QiCutCssAnimationDirection,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QiCutCssAnimationDirection {
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}

impl QiCutCssAnimationDirection {
    fn reverses_iteration(self, iteration: usize) -> bool {
        match self {
            Self::Normal => false,
            Self::Reverse => true,
            Self::Alternate => !iteration.is_multiple_of(2),
            Self::AlternateReverse => iteration.is_multiple_of(2),
        }
    }
}

struct QiCutCssAnimationContext<'a> {
    keyframes: &'a [QiCutCssKeyframes],
    clip_duration_us: u64,
    base_dimensions: (u32, u32),
    base_visual: &'a QiCutClipVisual,
}

#[derive(Default)]
struct QiCutCssVisualAnimations {
    tracks: Vec<QiCutAnimationTrack>,
    requires_rectangular_mask: bool,
}

impl QiCutOpenFilmImporter {
    pub fn new(media_probe: QiCutMediaProbe) -> Self {
        Self { media_probe }
    }

    pub fn from_environment() -> Self {
        Self::new(QiCutMediaProbe::from_environment())
    }

    pub async fn import_file(
        &self,
        film_path: impl AsRef<Path>,
        project_id: impl Into<String>,
        project_name: impl Into<String>,
    ) -> Result<QiCutOpenFilmImportResult, QiCutOpenFilmError> {
        let film_path =
            fs::canonicalize(film_path).map_err(|_| QiCutOpenFilmError::InvalidFilmPath)?;
        if !film_path.is_file()
            || film_path.file_name().and_then(|name| name.to_str()) != Some("film.html")
        {
            return Err(QiCutOpenFilmError::InvalidFilmPath);
        }
        let metadata = fs::metadata(&film_path)?;
        if metadata.len() > QICUT_OPENFILM_MAX_BYTES {
            return Err(QiCutOpenFilmError::FilmTooLarge);
        }
        let html = fs::read_to_string(&film_path)?;
        let mut scan = qicut_scan_openfilm_html(&html, false);
        let project_id = project_id.into();
        let project_name = project_name.into();
        if project_id.trim().is_empty() || project_name.trim().is_empty() {
            return Err(QiCutOpenFilmError::InvalidProjectIdentity);
        }
        let css_text = if scan.style_text.len() > QICUT_OPENFILM_MAX_CSS_BYTES {
            qicut_push_diagnostic(
                &mut scan.diagnostics,
                "css_stylesheet_too_large",
                1,
                "The OpenFilm stylesheet exceeds the 1 MiB native CSS conversion limit; CSS styling was not imported.",
            );
            String::new()
        } else {
            qicut_strip_css_comments(&scan.style_text)
        };
        let css_rules = qicut_parse_css(&css_text, &scan.elements, &mut scan.diagnostics);
        let css_keyframes = qicut_parse_css_keyframes(
            &css_text,
            scan.width.unwrap_or(1920),
            scan.height.unwrap_or(1080),
            &mut scan.diagnostics,
        );
        let root = film_path
            .parent()
            .ok_or(QiCutOpenFilmError::InvalidFilmPath)?;
        let mut project = QiCutProject::empty(project_id, project_name);
        let (sequence_id, sequence_width, sequence_height) = {
            let sequence = project
                .sequences
                .first_mut()
                .expect("QiCutProject::empty always creates a main sequence");
            sequence.width = scan.width.unwrap_or(1920);
            sequence.height = scan.height.unwrap_or(1080);
            sequence.tracks.clear();
            (sequence.id.clone(), sequence.width, sequence.height)
        };

        let mut assets = Vec::<QiCutAsset>::new();
        let mut asset_indices = HashMap::<String, usize>::new();
        let mut media_infos = HashMap::<String, QiCutMediaInfo>::new();
        let mut used_ids = BTreeSet::new();
        used_ids.insert(project.project_id.clone());
        used_ids.insert(sequence_id);
        let mut imported_clip_count = 0_usize;
        let mut skipped_element_count = 0_usize;

        for element in scan.elements.clone() {
            let Some(section_index) = element.section_index else {
                skipped_element_count += 1;
                continue;
            };
            if element.tag == "iframe" {
                let Some(source) = element.attrs.get("src") else {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "missing_page_source",
                        element.line,
                        "OpenFilm page clip has no src attribute.",
                    );
                    continue;
                };
                let page = match qicut_load_static_page(root, source) {
                    Ok(page) => page,
                    Err(message) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "static_page_source_unavailable",
                            element.line,
                            message,
                        );
                        continue;
                    }
                };
                let metadata = qicut_static_page_metadata(
                    &page.scan.script_text,
                    page.scan.script_text_truncated,
                );
                let (source_in_us, source_out_us) = match qicut_parse_page_media_range(
                    source,
                    metadata.duration_us,
                ) {
                    Ok(range) => range,
                    Err(message) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "page_duration_required",
                            element.line,
                            format!(
                                "Static page import needs #t=in,out or a literal window.film.duration: {message}"
                            ),
                        );
                        continue;
                    }
                };
                let start_us = match qicut_parse_seconds(
                    element.attrs.get("at").map(String::as_str).unwrap_or("0"),
                ) {
                    Ok(time) => time,
                    Err(message) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "invalid_clip_start",
                            element.line,
                            message,
                        );
                        continue;
                    }
                };
                let playback_rate = match qicut_parse_rate(
                    element
                        .attrs
                        .get("speed")
                        .map(String::as_str)
                        .unwrap_or("1"),
                ) {
                    Ok(rate) => rate,
                    Err(message) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "invalid_playback_rate",
                            element.line,
                            message,
                        );
                        continue;
                    }
                };
                let clip_duration_us = u64::try_from(
                    (u128::from(source_out_us - source_in_us)
                        * u128::from(playback_rate.denominator))
                    .div_ceil(u128::from(playback_rate.numerator)),
                )
                .unwrap_or(u64::MAX);
                let (composition, (page_fades, mut page_diagnostics)) = match self
                    .qicut_build_static_page_composition(QiCutPageImportContext {
                        root,
                        page,
                        page_duration_us: source_out_us,
                        clip_duration_us,
                        raw_overrides: element.attrs.get("overrides").map(String::as_str),
                        fallback_dimensions: (sequence_width, sequence_height),
                        line: element.line,
                        used_ids: &mut used_ids,
                        assets: &mut assets,
                        asset_indices: &mut asset_indices,
                        media_infos: &mut media_infos,
                    })
                    .await
                {
                    Ok(result) => result,
                    Err(message) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "static_page_import_failed",
                            element.line,
                            message,
                        );
                        continue;
                    }
                };
                scan.diagnostics.append(&mut page_diagnostics);
                let (visual_fade_in_us, visual_fade_out_us) = page_fades;
                let mut visual = qicut_parse_clip_visual(
                    &element,
                    &css_rules,
                    &mut scan.diagnostics,
                    (composition.width, composition.height),
                    None,
                    None,
                );
                let visual_dimensions = qicut_openfilm_visual_dimensions(
                    &visual,
                    sequence_width,
                    sequence_height,
                    Some(composition.width),
                    Some(composition.height),
                );
                let animation_result = qicut_parse_css_visual_animations(
                    &element,
                    &css_rules,
                    &css_keyframes,
                    clip_duration_us,
                    visual_dimensions,
                    &visual,
                    &mut scan.diagnostics,
                );
                qicut_css_install_radius_mask(
                    &mut visual.mask,
                    animation_result.requires_rectangular_mask,
                );
                let animations = animation_result.tracks;
                let clip_id = qicut_unique_id(
                    "clip",
                    element
                        .attrs
                        .get("id")
                        .map(String::as_str)
                        .unwrap_or("page"),
                    &mut used_ids,
                );
                let clip = QiCutClip {
                    id: clip_id,
                    source: QiCutClipSource::Composition {
                        composition_id: composition.id.clone(),
                    },
                    start_us,
                    source_in_us,
                    source_out_us,
                    playback_rate,
                    enabled: !element.attrs.contains_key("disabled"),
                    audio_gain: 1.0,
                    audio_pan: 0.0,
                    audio_fade_in_us: 0,
                    audio_fade_out_us: 0,
                    audio_fade_origin_duration_us: 0,
                    audio_fade_offset_us: 0,
                    visual_fade_in_us,
                    visual_fade_out_us,
                    visual_fade_origin_duration_us: if visual_fade_in_us > 0
                        || visual_fade_out_us > 0
                    {
                        clip_duration_us
                    } else {
                        0
                    },
                    visual_fade_offset_us: 0,
                    visual,
                    animations,
                    animation_offset_us: 0,
                };
                project.compositions.push(composition);
                scan.sections[section_index].visual_clips.push(clip);
                imported_clip_count += 1;
                continue;
            }
            if !matches!(element.tag.as_str(), "video" | "img" | "audio") {
                skipped_element_count += 1;
                qicut_push_diagnostic(
                    &mut scan.diagnostics,
                    "unsupported_openfilm_element",
                    element.line,
                    format!(
                        "<{}> is not converted by the native media importer.",
                        element.tag
                    ),
                );
                continue;
            }
            let Some(source) = element.attrs.get("src") else {
                skipped_element_count += 1;
                qicut_push_diagnostic(
                    &mut scan.diagnostics,
                    "missing_media_source",
                    element.line,
                    format!("<{}> has no src attribute.", element.tag),
                );
                continue;
            };
            let (relative_path, absolute_path) = match qicut_resolve_openfilm_media(root, source) {
                Ok(path) => path,
                Err(message) => {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "unsupported_media_source",
                        element.line,
                        message,
                    );
                    continue;
                }
            };
            let asset_kind = match element.tag.as_str() {
                "video" => QiCutAssetKind::Video,
                "audio" => QiCutAssetKind::Audio,
                "img" => QiCutAssetKind::Image,
                _ => unreachable!(),
            };
            let asset_key = format!("{relative_path}:{asset_kind:?}");
            let asset_index = if let Some(index) = asset_indices.get(&asset_key).copied() {
                index
            } else {
                let media = match self.media_probe.probe_file(&absolute_path).await {
                    Ok(media) => media,
                    Err(error) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "media_probe_failed",
                            element.line,
                            format!("Could not inspect {relative_path}: {error}"),
                        );
                        continue;
                    }
                };
                let has_expected_stream = match asset_kind {
                    QiCutAssetKind::Video | QiCutAssetKind::Image => {
                        !media.video_streams.is_empty()
                    }
                    QiCutAssetKind::Audio => !media.audio_streams.is_empty(),
                };
                if !has_expected_stream {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "media_kind_mismatch",
                        element.line,
                        format!(
                            "{relative_path} has no stream compatible with <{}>.",
                            element.tag
                        ),
                    );
                    continue;
                }
                let asset_id =
                    qicut_unique_id("asset", &(assets.len() + 1).to_string(), &mut used_ids);
                let index = assets.len();
                assets.push(QiCutAsset {
                    id: asset_id,
                    relative_path: relative_path.clone(),
                    kind: asset_kind,
                    duration_us: media.duration_us.filter(|duration| *duration > 0),
                    provenance: None,
                });
                asset_indices.insert(asset_key.clone(), index);
                media_infos.insert(asset_key.clone(), media);
                index
            };
            let asset = &assets[asset_index];
            let info = media_infos
                .get(&asset_key)
                .expect("media info is stored with each new asset");
            let (source_in_us, source_out_us) = match qicut_parse_media_range(
                source,
                info.duration_us.filter(|duration| *duration > 0),
                asset_kind == QiCutAssetKind::Image,
            ) {
                Ok(range) => range,
                Err(message) => {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "invalid_media_range",
                        element.line,
                        message,
                    );
                    continue;
                }
            };
            let start_us = match qicut_parse_seconds(
                element.attrs.get("at").map(String::as_str).unwrap_or("0"),
            ) {
                Ok(time) => time,
                Err(message) => {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "invalid_clip_start",
                        element.line,
                        message,
                    );
                    continue;
                }
            };
            let playback_rate = match qicut_parse_rate(
                element
                    .attrs
                    .get("speed")
                    .map(String::as_str)
                    .unwrap_or("1"),
            ) {
                Ok(rate) => rate,
                Err(message) => {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "invalid_playback_rate",
                        element.line,
                        message,
                    );
                    continue;
                }
            };
            let audio_gain = match qicut_parse_audio_gain(&element.attrs) {
                Ok(gain) => gain,
                Err(message) => {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "invalid_audio_gain",
                        element.line,
                        message,
                    );
                    continue;
                }
            };
            let mut visual = if asset_kind == QiCutAssetKind::Audio {
                QiCutClipVisual::default()
            } else {
                qicut_parse_clip_visual(
                    &element,
                    &css_rules,
                    &mut scan.diagnostics,
                    (sequence_width, sequence_height),
                    info.video_streams.first().and_then(|stream| stream.width),
                    info.video_streams.first().and_then(|stream| stream.height),
                )
            };
            let clip_duration_us = u64::try_from(
                (u128::from(source_out_us - source_in_us) * u128::from(playback_rate.denominator))
                    .div_ceil(u128::from(playback_rate.numerator)),
            )
            .unwrap_or(u64::MAX);
            let parsed_fades = element
                .attrs
                .get("overrides")
                .map(|overrides| {
                    qicut_parse_openfilm_clip_fades(
                        overrides,
                        clip_duration_us,
                        element.line,
                        &mut scan.diagnostics,
                    )
                })
                .unwrap_or((0, 0));
            let (audio_fade_in_us, audio_fade_out_us) =
                if matches!(asset_kind, QiCutAssetKind::Audio | QiCutAssetKind::Video) {
                    parsed_fades
                } else {
                    (0, 0)
                };
            let (visual_fade_in_us, visual_fade_out_us) = if asset_kind != QiCutAssetKind::Audio {
                parsed_fades
            } else {
                (0, 0)
            };
            let base_visual_dimensions = qicut_openfilm_visual_dimensions(
                &visual,
                sequence_width,
                sequence_height,
                info.video_streams.first().and_then(|stream| stream.width),
                info.video_streams.first().and_then(|stream| stream.height),
            );
            let animation_result = if asset_kind == QiCutAssetKind::Audio {
                QiCutCssVisualAnimations::default()
            } else {
                qicut_parse_css_visual_animations(
                    &element,
                    &css_rules,
                    &css_keyframes,
                    clip_duration_us,
                    base_visual_dimensions,
                    &visual,
                    &mut scan.diagnostics,
                )
            };
            qicut_css_install_radius_mask(
                &mut visual.mask,
                animation_result.requires_rectangular_mask,
            );
            let animations = animation_result.tracks;
            let raw_id = element.attrs.get("id").map(String::as_str).unwrap_or("");
            let clip_id = qicut_unique_id("clip", raw_id, &mut used_ids);
            let clip = QiCutClip {
                id: clip_id,
                source: QiCutClipSource::Asset {
                    asset_id: asset.id.clone(),
                },
                start_us,
                source_in_us,
                source_out_us,
                playback_rate,
                enabled: !element.attrs.contains_key("disabled"),
                audio_gain,
                audio_pan: 0.0,
                audio_fade_in_us,
                audio_fade_out_us,
                audio_fade_origin_duration_us: if audio_fade_in_us > 0 || audio_fade_out_us > 0 {
                    clip_duration_us
                } else {
                    0
                },
                audio_fade_offset_us: 0,
                visual_fade_in_us,
                visual_fade_out_us,
                visual_fade_origin_duration_us: if visual_fade_in_us > 0 || visual_fade_out_us > 0 {
                    clip_duration_us
                } else {
                    0
                },
                visual_fade_offset_us: 0,
                visual,
                animations,
                animation_offset_us: 0,
            };
            let section = &mut scan.sections[section_index];
            if asset_kind == QiCutAssetKind::Audio {
                section.audio_clips.push(clip);
            } else {
                section.visual_clips.push(clip);
            }
            imported_clip_count += 1;
            if element.attrs.contains_key("muted") && asset_kind == QiCutAssetKind::Video {
                qicut_push_diagnostic(
                    &mut scan.diagnostics,
                    "video_audio_muted",
                    element.line,
                    "The clip's video is imported, but its embedded audio is muted only when audio_gain is zero.",
                );
            }
        }

        let sequence = project
            .sequences
            .first_mut()
            .expect("QiCutProject::empty always creates a main sequence");
        let mut track_number = 0_usize;
        for (section_index, section) in scan.sections.iter_mut().enumerate() {
            if section.visual_clips.is_empty()
                && section.audio_clips.is_empty()
                && section.caption_tracks.is_empty()
            {
                qicut_push_diagnostic(
                    &mut scan.diagnostics,
                    "empty_openfilm_track",
                    section.line,
                    "An empty OpenFilm section has no supported media or caption tracks to convert.",
                );
                continue;
            }
            let hidden = section.attrs.contains_key("hidden");
            let muted = section.attrs.contains_key("muted");
            let locked = section.attrs.contains_key("locked");
            let base_name = section
                .attrs
                .get("id")
                .or_else(|| section.attrs.get("title"))
                .cloned()
                .unwrap_or_else(|| format!("Track {}", section_index + 1));
            if !section.visual_clips.is_empty() {
                track_number += 1;
                let id =
                    qicut_unique_id("track", &format!("{section_index}_visual"), &mut used_ids);
                sequence.tracks.push(QiCutTrack {
                    id,
                    name: format!("{base_name} · Video"),
                    kind: QiCutTrackKind::Video,
                    enabled: !hidden,
                    muted,
                    locked,
                    clips: std::mem::take(&mut section.visual_clips),
                    captions: Vec::new(),
                    caption_header: None,
                    caption_language: None,
                    caption_label: None,
                    caption_notes: Vec::new(),
                    caption_regions: Vec::new(),
                    caption_styles: Vec::new(),
                });
            }
            if !section.audio_clips.is_empty() {
                track_number += 1;
                let id = qicut_unique_id("track", &format!("{section_index}_audio"), &mut used_ids);
                sequence.tracks.push(QiCutTrack {
                    id,
                    name: format!("{base_name} · Audio"),
                    kind: QiCutTrackKind::Audio,
                    enabled: !hidden,
                    muted,
                    locked,
                    clips: std::mem::take(&mut section.audio_clips),
                    captions: Vec::new(),
                    caption_header: None,
                    caption_language: None,
                    caption_label: None,
                    caption_notes: Vec::new(),
                    caption_regions: Vec::new(),
                    caption_styles: Vec::new(),
                });
            }
            for (caption_index, caption_track) in std::mem::take(&mut section.caption_tracks)
                .into_iter()
                .enumerate()
            {
                let Some(source) = caption_track.attrs.get("src") else {
                    skipped_element_count += 1;
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "missing_caption_source",
                        caption_track.line,
                        "OpenFilm caption track has no local WebVTT src attribute.",
                    );
                    continue;
                };
                let (_, caption_path) = match qicut_resolve_openfilm_media(root, source) {
                    Ok(path) => path,
                    Err(message) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "unsupported_caption_source",
                            caption_track.line,
                            message,
                        );
                        continue;
                    }
                };
                let webvtt = match fs::File::open(&caption_path).and_then(|file| {
                    let mut webvtt = String::new();
                    file.take(1_048_577).read_to_string(&mut webvtt)?;
                    Ok(webvtt)
                }) {
                    Ok(webvtt) if webvtt.len() <= 1_048_576 => webvtt,
                    Ok(_) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "caption_file_too_large",
                            caption_track.line,
                            "OpenFilm WebVTT sources are limited to 1 MiB.",
                        );
                        continue;
                    }
                    Err(error) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "caption_source_unavailable",
                            caption_track.line,
                            format!("Could not decode OpenFilm WebVTT source: {error}"),
                        );
                        continue;
                    }
                };
                let mut document = match qicut_parse_webvtt_document(&webvtt) {
                    Ok(document) => document,
                    Err(message) => {
                        skipped_element_count += 1;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "invalid_openfilm_webvtt",
                            caption_track.line,
                            message,
                        );
                        continue;
                    }
                };
                for (cue_index, cue) in document.cues.iter_mut().enumerate() {
                    cue.id = qicut_unique_id(
                        "caption",
                        &format!("{section_index}_{caption_index}_{cue_index}"),
                        &mut used_ids,
                    );
                }
                let caption_language = caption_track.attrs.get("srclang").cloned();
                let caption_label = caption_track.attrs.get("label").cloned();
                let id = qicut_unique_id(
                    "track",
                    &format!("{section_index}_captions_{caption_index}"),
                    &mut used_ids,
                );
                sequence.tracks.push(QiCutTrack {
                    id,
                    name: caption_label
                        .as_ref()
                        .map_or_else(|| format!("{base_name} · Captions"), |label| label.clone()),
                    kind: QiCutTrackKind::Captions,
                    enabled: !hidden,
                    muted,
                    locked,
                    clips: Vec::new(),
                    captions: document.cues,
                    caption_header: document.header,
                    caption_language,
                    caption_label,
                    caption_notes: document.notes,
                    caption_regions: document.regions,
                    caption_styles: document.styles,
                });
                track_number += 1;
            }
        }
        if track_number == 0 {
            qicut_push_diagnostic(
                &mut scan.diagnostics,
                "no_native_media_clips",
                1,
                "No supported media clips or WebVTT caption tracks were imported.",
            );
        }
        project.assets = assets;

        Ok(QiCutOpenFilmImportResult {
            project,
            diagnostics: scan.diagnostics,
            imported_clip_count,
            skipped_element_count,
        })
    }

    async fn qicut_build_static_page_composition(
        &self,
        context: QiCutPageImportContext<'_>,
    ) -> Result<(QiCutComposition, ((u64, u64), Vec<QiCutDiagnostic>)), String> {
        let QiCutPageImportContext {
            root,
            page: page_source,
            page_duration_us,
            clip_duration_us,
            raw_overrides,
            fallback_dimensions,
            line,
            used_ids,
            assets,
            asset_indices,
            media_infos,
        } = context;
        let (fallback_width, fallback_height) = fallback_dimensions;
        let page_relative_path = page_source.relative_path;
        let page_path = page_source.path;
        let mut page = page_source.scan;
        let page_metadata =
            qicut_static_page_metadata(&page.script_text, page.script_text_truncated);
        let page_width = page.width.or(page_metadata.width).unwrap_or(fallback_width);
        let page_height = page
            .height
            .or(page_metadata.height)
            .unwrap_or(fallback_height);
        if page.script_text_truncated {
            qicut_push_diagnostic(
                &mut page.diagnostics,
                "static_page_script_metadata_too_large",
                1,
                "Inline scripts exceeded the 1 MiB metadata scan limit; use an explicit #t=in,out page range and meta viewport dimensions.",
            );
        }
        if page.style_text.len() > QICUT_OPENFILM_MAX_CSS_BYTES {
            qicut_push_diagnostic(
                &mut page.diagnostics,
                "css_stylesheet_too_large",
                1,
                "The page stylesheet exceeds the 1 MiB native CSS conversion limit; page styles were not imported.",
            );
            page.style_text.clear();
        }
        let css_text = qicut_strip_css_comments(&page.style_text);
        let page_elements = page
            .nodes
            .iter()
            .map(|node| node.element.clone())
            .collect::<Vec<_>>();
        let css_rules = qicut_parse_css(&css_text, &page_elements, &mut page.diagnostics);
        let css_keyframes =
            qicut_parse_css_keyframes(&css_text, page_width, page_height, &mut page.diagnostics);
        let page_dir = page_path
            .parent()
            .ok_or_else(|| "page source has no parent directory".to_owned())?;
        let composition_id = qicut_unique_id(
            "composition",
            &format!("page_{}", page_relative_path),
            used_ids,
        );
        let (fade, mut override_diagnostics) = qicut_apply_page_overrides(
            raw_overrides,
            &mut page.nodes,
            page_duration_us,
            clip_duration_us,
            line,
        );
        let mut layers = Vec::new();
        let mut child_count = vec![0_usize; page.nodes.len()];
        for node in &page.nodes {
            if let Some(parent) = node.parent
                && let Some(count) = child_count.get_mut(parent)
            {
                *count += 1;
            }
        }
        for (node_index, node) in page.nodes.iter().enumerate() {
            if layers.len() >= QICUT_OPENFILM_MAX_PAGE_LAYERS {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "page_layer_limit_reached",
                    node.element.line,
                    "Static page conversion is limited to 4096 native composition layers.",
                );
                break;
            }
            let element = &node.element;
            if matches!(
                element.tag.as_str(),
                "html" | "head" | "body" | "style" | "script" | "meta" | "title" | "br"
            ) {
                continue;
            }
            if element.tag == "link" {
                if element.attrs.contains_key("href") {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "external_page_stylesheet_not_imported",
                        element.line,
                        "External page stylesheets are not loaded; move required CSS into the page's inline style block.",
                    );
                }
                continue;
            }
            if matches!(
                element.tag.as_str(),
                "canvas" | "iframe" | "video" | "audio" | "svg" | "object" | "embed"
            ) {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "dynamic_page_element_not_imported",
                    element.line,
                    format!(
                        "Page <{}> needs runtime or vector drawing and was not converted to a static native layer.",
                        element.tag
                    ),
                );
                continue;
            }
            let declarations = qicut_css_element_declarations(element, &css_rules);
            let display = qicut_page_css_value(&declarations, "display");
            let visibility = qicut_page_css_value(&declarations, "visibility");
            if display.is_some_and(|value| value.eq_ignore_ascii_case("none"))
                || visibility.is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
            {
                continue;
            }
            let has_text = node
                .replacement_text
                .as_deref()
                .unwrap_or(node.text.as_str())
                .trim()
                .chars()
                .next()
                .is_some();
            let has_background = qicut_page_css_value(&declarations, "background-color")
                .or_else(|| qicut_page_css_value(&declarations, "background"))
                .is_some_and(|value| !value.eq_ignore_ascii_case("transparent"));
            let is_image = element.tag == "img";
            if !has_text && !has_background && !is_image {
                continue;
            }
            if has_text && child_count[node_index] > 0 {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "nested_page_text_not_imported",
                    element.line,
                    "Nested inline page content is outside the static importer subset; put the text on a positioned leaf element.",
                );
                continue;
            }
            let (mut layer_visual, mut clip_visual) = match qicut_parse_page_layer_visual(
                element,
                &declarations,
                (page_width, page_height),
                &mut page.diagnostics,
            ) {
                Ok(visual) => visual,
                Err(message) => {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_layout_not_imported",
                        element.line,
                        message,
                    );
                    continue;
                }
            };
            if qicut_page_has_unsupported_ancestor_effects(node_index, &page.nodes, &css_rules) {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "nested_page_effects_not_imported",
                    element.line,
                    "This page layer is inside an offset, transformed, or composited CSS ancestor; its layout needs a native rewrite.",
                );
                continue;
            }
            layer_visual.x_px += node.translate_x_px;
            layer_visual.y_px += node.translate_y_px;
            layer_visual.rotation_deg += node.rotation_deg;
            if (node.scale - 1.0).abs() > f64::EPSILON {
                layer_visual.width_px = layer_visual.width_px.map(|value| {
                    (f64::from(value) * node.scale).round().clamp(1.0, 16_384.0) as u32
                });
                layer_visual.height_px = layer_visual.height_px.map(|value| {
                    (f64::from(value) * node.scale).round().clamp(1.0, 16_384.0) as u32
                });
            }
            clip_visual.x_px = layer_visual.x_px;
            clip_visual.y_px = layer_visual.y_px;
            clip_visual.width_px = layer_visual.width_px;
            clip_visual.height_px = layer_visual.height_px;
            clip_visual.rotation_deg = layer_visual.rotation_deg;
            clip_visual.opacity = layer_visual.opacity;
            clip_visual.mask = layer_visual.mask;
            clip_visual.mask_fade = layer_visual.mask_fade;
            clip_visual.mask_stroke = layer_visual.mask_stroke.clone();
            if has_background && layer_visual.opacity < 1.0 && (has_text || is_image) {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "page_group_opacity_approximated",
                    element.line,
                    "A node with both content and a background is represented by separate native layers; its CSS group opacity can differ where those layers overlap.",
                );
            }
            let layer_animation_result = qicut_parse_css_visual_animations(
                element,
                &css_rules,
                &css_keyframes,
                page_duration_us,
                (
                    layer_visual.width_px.unwrap_or(page_width),
                    layer_visual.height_px.unwrap_or(page_height),
                ),
                &clip_visual,
                &mut page.diagnostics,
            );
            qicut_css_install_radius_mask(
                &mut layer_visual.mask,
                layer_animation_result.requires_rectangular_mask,
            );
            qicut_css_install_radius_mask(
                &mut clip_visual.mask,
                layer_animation_result.requires_rectangular_mask,
            );
            let layer_animations = layer_animation_result.tracks;
            let content = if is_image {
                let Some(image_source) = element.attrs.get("src") else {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_image_source_missing",
                        element.line,
                        "A static page image has no local src attribute.",
                    );
                    continue;
                };
                let (page_relative_image, image_path) =
                    match qicut_resolve_openfilm_media(page_dir, image_source) {
                        Ok(value) => value,
                        Err(message) => {
                            qicut_push_diagnostic(
                                &mut page.diagnostics,
                                "page_image_source_unsupported",
                                element.line,
                                message,
                            );
                            continue;
                        }
                    };
                let project_relative_image = image_path
                    .strip_prefix(root)
                    .map_err(|_| "page image resolves outside the OpenFilm project".to_owned())?
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                let _ = page_relative_image;
                let asset_key = format!("{project_relative_image}:{:?}", QiCutAssetKind::Image);
                let asset_index = if let Some(index) = asset_indices.get(&asset_key).copied() {
                    index
                } else {
                    let media = match self.media_probe.probe_file(&image_path).await {
                        Ok(media) => media,
                        Err(error) => {
                            qicut_push_diagnostic(
                                &mut page.diagnostics,
                                "page_image_probe_failed",
                                element.line,
                                format!("Could not inspect {project_relative_image}: {error}"),
                            );
                            continue;
                        }
                    };
                    if media.video_streams.is_empty() {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_image_kind_mismatch",
                            element.line,
                            format!("{project_relative_image} is not a supported visual image."),
                        );
                        continue;
                    }
                    let id = qicut_unique_id(
                        "asset",
                        &format!("page_{project_relative_image}"),
                        used_ids,
                    );
                    let index = assets.len();
                    assets.push(QiCutAsset {
                        id,
                        relative_path: project_relative_image,
                        kind: QiCutAssetKind::Image,
                        duration_us: media.duration_us.filter(|duration| *duration > 0),
                        provenance: None,
                    });
                    asset_indices.insert(asset_key.clone(), index);
                    media_infos.insert(asset_key, media);
                    index
                };
                QiCutLayerContent::Asset {
                    asset_id: assets[asset_index].id.clone(),
                }
            } else {
                let mut text_value = node
                    .replacement_text
                    .as_deref()
                    .unwrap_or(node.text.as_str())
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let replacement_animation = node.text_animation.clone();
                if has_background {
                    let fill = qicut_page_css_value(&declarations, "background-color")
                        .or_else(|| qicut_page_css_value(&declarations, "background"))
                        .unwrap_or("transparent");
                    if qicut_page_color_is_valid(fill) {
                        let id = qicut_unique_id(
                            "layer",
                            &format!("page_{node_index}_background"),
                            used_ids,
                        );
                        layers.push(QiCutLayer {
                            id,
                            name: format!("{} background", element.tag),
                            content: QiCutLayerContent::Shape {
                                shape: QiCutShape::Rectangle,
                                fill: fill.to_owned(),
                            },
                            visual: layer_visual.clone(),
                            animations: layer_animations.clone(),
                            text_animation: None,
                        });
                    } else {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_background_not_imported",
                            element.line,
                            "Only a simple solid CSS color can be converted as a page background.",
                        );
                    }
                }
                if text_value.len() > 16_384 {
                    let mut boundary = 16_384;
                    while !text_value.is_char_boundary(boundary) {
                        boundary -= 1;
                    }
                    text_value.truncate(boundary);
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_text_truncated",
                        element.line,
                        "Page text exceeded QiCut's 16384-byte layer limit and was truncated.",
                    );
                }
                if !text_value.is_empty() {
                    let color = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_rules,
                        &declarations,
                        "color",
                    )
                    .unwrap_or_else(|| "black".to_owned());
                    let font_family = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_rules,
                        &declarations,
                        "font-family",
                    )
                    .as_deref()
                    .map(qicut_page_font_family)
                    .unwrap_or_else(|| "Times New Roman".to_owned());
                    let font_size_px = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_rules,
                        &declarations,
                        "font-size",
                    )
                    .and_then(|value| qicut_parse_css_length(&value).ok())
                    .filter(|value| (1.0..=16_384.0).contains(value))
                    .unwrap_or(32.0);
                    if qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_rules,
                        &declarations,
                        "font-size",
                    )
                    .is_some_and(|value| qicut_parse_css_length(&value).is_err())
                    {
                        qicut_css_warning(
                            &mut page.diagnostics,
                            element,
                            "font-size",
                            "relative font sizes are not represented by the static page model",
                        );
                    }
                    if !qicut_page_color_is_valid(&color) {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_text_color_not_imported",
                            element.line,
                            "Only standard CSS color names and hexadecimal colors are supported for page text.",
                        );
                    } else {
                        let id =
                            qicut_unique_id("layer", &format!("page_{node_index}_text"), used_ids);
                        layers.push(QiCutLayer {
                            id,
                            name: element
                                .attrs
                                .get("id")
                                .cloned()
                                .unwrap_or_else(|| format!("{} text", element.tag)),
                            content: QiCutLayerContent::Text {
                                text: std::mem::take(&mut text_value),
                                font_family,
                                font_size_px,
                                color,
                            },
                            visual: layer_visual,
                            animations: layer_animations,
                            text_animation: replacement_animation,
                        });
                    }
                }
                continue;
            };
            if is_image {
                if has_background {
                    let fill = qicut_page_css_value(&declarations, "background-color")
                        .or_else(|| qicut_page_css_value(&declarations, "background"))
                        .unwrap_or("transparent");
                    if qicut_page_color_is_valid(fill) {
                        let id = qicut_unique_id(
                            "layer",
                            &format!("page_{node_index}_background"),
                            used_ids,
                        );
                        layers.push(QiCutLayer {
                            id,
                            name: format!("{} background", element.tag),
                            content: QiCutLayerContent::Shape {
                                shape: QiCutShape::Rectangle,
                                fill: fill.to_owned(),
                            },
                            visual: layer_visual.clone(),
                            animations: layer_animations.clone(),
                            text_animation: None,
                        });
                    } else {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_background_not_imported",
                            element.line,
                            "Only a simple solid CSS color can be converted as a page background.",
                        );
                    }
                }
                let id = qicut_unique_id("layer", &format!("page_{node_index}_image"), used_ids);
                layers.push(QiCutLayer {
                    id,
                    name: element
                        .attrs
                        .get("id")
                        .cloned()
                        .unwrap_or_else(|| "Page image".to_owned()),
                    content,
                    visual: layer_visual,
                    animations: layer_animations,
                    text_animation: None,
                });
            }
        }
        if layers.is_empty() {
            qicut_push_diagnostic(
                &mut page.diagnostics,
                "page_has_no_static_layers",
                1,
                "No statically positioned text, solid backgrounds, or local images were convertible on this page.",
            );
        }
        let composition = QiCutComposition {
            id: composition_id,
            name: page_relative_path.clone(),
            width: page_width,
            height: page_height,
            duration_us: page_duration_us,
            layers,
        };
        let mut diagnostics = page.diagnostics;
        diagnostics.append(&mut override_diagnostics);
        let display_path = page_path
            .strip_prefix(root)
            .map(|path| {
                path.components()
                    .map(|component| component.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_else(|_| page_relative_path.clone());
        for diagnostic in &mut diagnostics {
            diagnostic.path = diagnostic
                .path
                .replace("film.html:", &format!("{display_path}:"));
        }
        Ok((composition, (fade, diagnostics)))
    }
}

fn qicut_apply_page_overrides(
    raw_overrides: Option<&str>,
    nodes: &mut [QiCutOpenFilmNode],
    page_duration_us: u64,
    clip_duration_us: u64,
    line: u64,
) -> ((u64, u64), Vec<QiCutDiagnostic>) {
    let Some(raw_overrides) = raw_overrides else {
        return ((0, 0), Vec::new());
    };
    let mut diagnostics = Vec::new();
    if raw_overrides.len() > QICUT_OPENFILM_MAX_OVERRIDES_BYTES {
        qicut_push_diagnostic(
            &mut diagnostics,
            "openfilm_overrides_too_large",
            line,
            "Studio overrides exceed QiCut's 1 MiB static page import limit.",
        );
        return ((0, 0), diagnostics);
    }
    let value: Value = match serde_json::from_str(raw_overrides) {
        Ok(value) => value,
        Err(error) => {
            qicut_push_diagnostic(
                &mut diagnostics,
                "invalid_openfilm_overrides_json",
                line,
                format!("Studio overrides are not valid JSON: {error}"),
            );
            return ((0, 0), diagnostics);
        }
    };
    let Some(entries) = value.as_array() else {
        qicut_push_diagnostic(
            &mut diagnostics,
            "invalid_openfilm_overrides_shape",
            line,
            "Studio overrides must be a JSON list.",
        );
        return ((0, 0), diagnostics);
    };
    if entries.len() > 200 {
        qicut_push_diagnostic(
            &mut diagnostics,
            "openfilm_override_limit_reached",
            line,
            "At most 200 Studio override entries can be converted per clip.",
        );
    }
    let mut clip_entries = Vec::new();
    for (entry_index, entry) in entries.iter().take(200).enumerate() {
        let Some(object) = entry.as_object() else {
            qicut_push_diagnostic(
                &mut diagnostics,
                "invalid_openfilm_override_entry",
                line,
                format!("Studio override {entry_index} is not an object."),
            );
            continue;
        };
        let Some(selector) = object.get("at") else {
            clip_entries.push(entry.clone());
            continue;
        };
        let Some(selector) = selector.as_str() else {
            qicut_push_diagnostic(
                &mut diagnostics,
                "invalid_page_override_selector",
                line,
                format!("Page override {entry_index} has a non-string selector."),
            );
            continue;
        };
        if selector.is_empty()
            || selector.chars().any(|character| {
                character.is_whitespace() || matches!(character, '>' | '+' | '~' | ':' | '[' | ']')
            })
        {
            qicut_push_diagnostic(
                &mut diagnostics,
                "complex_page_override_selector",
                line,
                format!(
                    "Page override selector {selector} is outside QiCut's simple selector subset."
                ),
            );
            continue;
        }
        let mut matching = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| qicut_css_selector_matches(selector, &node.element))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if let Some(number) = object.get("n") {
            let Some(number) = number
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
            else {
                qicut_push_diagnostic(
                    &mut diagnostics,
                    "invalid_page_override_index",
                    line,
                    format!(
                        "Page override {entry_index} has an invalid one-based n selector index."
                    ),
                );
                continue;
            };
            if number == 0 {
                qicut_push_diagnostic(
                    &mut diagnostics,
                    "invalid_page_override_index",
                    line,
                    format!("Page override {entry_index} uses n=0; selector indexes begin at 1."),
                );
                continue;
            }
            matching = matching.into_iter().nth(number - 1).into_iter().collect();
        }
        if matching.is_empty() {
            qicut_push_diagnostic(
                &mut diagnostics,
                "page_override_target_missing",
                line,
                format!("Page override selector {selector} did not match a page element."),
            );
            continue;
        }
        for node_index in matching {
            let node = &mut nodes[node_index];
            for (field, field_value) in object {
                match field.as_str() {
                    "at" | "n" | "lock" => {}
                    "style" => {
                        let Some(styles) = field_value.as_object() else {
                            qicut_push_diagnostic(
                                &mut diagnostics,
                                "invalid_page_override_style",
                                line,
                                format!("Page override {entry_index} style must be an object."),
                            );
                            continue;
                        };
                        let declarations = styles
                            .iter()
                            .filter_map(|(property, value)| {
                                let css_property = qicut_page_css_property_name(property);
                                let css_value = match value {
                                    Value::String(value) => value.clone(),
                                    Value::Number(value) => value.to_string(),
                                    _ => {
                                        qicut_push_diagnostic(
                                            &mut diagnostics,
                                            "invalid_page_override_style_value",
                                            line,
                                            format!("Page style override `{property}` must be a string or number."),
                                        );
                                        return None;
                                    }
                                };
                                Some(format!("{css_property}:{css_value}"))
                            })
                            .collect::<Vec<_>>()
                            .join(";");
                        let style = node.element.attrs.entry("style".to_owned()).or_default();
                        if !style.is_empty() {
                            style.push(';');
                        }
                        style.push_str(&declarations);
                    }
                    "text" => match field_value.as_str() {
                        Some(text) => node.replacement_text = Some(text.to_owned()),
                        None => qicut_push_diagnostic(
                            &mut diagnostics,
                            "invalid_page_override_text",
                            line,
                            format!("Page override {entry_index} text must be a string."),
                        ),
                    },
                    "t" => {
                        let Some(values) =
                            field_value.as_array().filter(|values| values.len() == 2)
                        else {
                            qicut_push_diagnostic(
                                &mut diagnostics,
                                "invalid_page_override_translate",
                                line,
                                format!(
                                    "Page override {entry_index} t must be a [x,y] pixel pair."
                                ),
                            );
                            continue;
                        };
                        let values = values.iter().map(Value::as_f64).collect::<Option<Vec<_>>>();
                        if let Some(values) = values.filter(|values| {
                            values
                                .iter()
                                .all(|value| value.is_finite() && value.abs() <= 65_536.0)
                        }) {
                            node.translate_x_px = values[0];
                            node.translate_y_px = values[1];
                        } else {
                            qicut_push_diagnostic(
                                &mut diagnostics,
                                "invalid_page_override_translate",
                                line,
                                format!(
                                    "Page override {entry_index} t values must be finite pixels within ±65536."
                                ),
                            );
                        }
                    }
                    "s" => match field_value.as_f64() {
                        Some(scale) if scale.is_finite() && (0.01..=100.0).contains(&scale) => {
                            node.scale = scale;
                        }
                        _ => qicut_push_diagnostic(
                            &mut diagnostics,
                            "invalid_page_override_scale",
                            line,
                            format!("Page override {entry_index} s must be between 0.01 and 100."),
                        ),
                    },
                    "r" => match field_value.as_f64() {
                        Some(rotation) if rotation.is_finite() && rotation.abs() <= 36_000.0 => {
                            node.rotation_deg = rotation;
                        }
                        _ => qicut_push_diagnostic(
                            &mut diagnostics,
                            "invalid_page_override_rotation",
                            line,
                            format!(
                                "Page override {entry_index} r must be finite degrees within ±36000."
                            ),
                        ),
                    },
                    "split" => match qicut_parse_page_text_animation(field_value, page_duration_us)
                    {
                        Ok(animation) => node.text_animation = Some(animation),
                        Err(message) => qicut_push_diagnostic(
                            &mut diagnostics,
                            "page_text_split_not_imported",
                            line,
                            format!(
                                "Page override {entry_index} split was not converted: {message}"
                            ),
                        ),
                    },
                    "fade" => qicut_push_diagnostic(
                        &mut diagnostics,
                        "page_selector_fade_unsupported",
                        line,
                        "OpenFilm fade is a clip-level override; selector-level fades are not defined.",
                    ),
                    _ => qicut_push_diagnostic(
                        &mut diagnostics,
                        "unsupported_page_override_field",
                        line,
                        format!(
                            "Page selector override field `{field}` is not represented by native layers."
                        ),
                    ),
                }
            }
        }
    }
    let fade = if clip_entries.is_empty() {
        (0, 0)
    } else {
        match serde_json::to_string(&clip_entries) {
            Ok(clip_overrides) => qicut_parse_openfilm_clip_fades(
                &clip_overrides,
                clip_duration_us,
                line,
                &mut diagnostics,
            ),
            Err(error) => {
                qicut_push_diagnostic(
                    &mut diagnostics,
                    "invalid_openfilm_overrides_json",
                    line,
                    format!("Clip overrides could not be serialized: {error}"),
                );
                (0, 0)
            }
        }
    };
    (fade, diagnostics)
}

fn qicut_parse_page_text_animation(
    value: &Value,
    page_duration_us: u64,
) -> Result<QiCutTextAnimation, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "split must be an object".to_owned())?;
    let split = match object.get("by").and_then(Value::as_str) {
        Some("char") => QiCutTextSplit::Character,
        Some("word") => QiCutTextSplit::Word,
        Some("line") => QiCutTextSplit::Line,
        _ => return Err("by must be char, word, or line".to_owned()),
    };
    let animation = object
        .get("animation")
        .and_then(Value::as_str)
        .ok_or_else(|| "animation must name a native text preset".to_owned())?;
    let mut words = animation.split_ascii_whitespace();
    let preset_name = words.next().unwrap_or_default().to_ascii_lowercase();
    let preset = match preset_name.as_str() {
        "fade" => QiCutTextPreset::Fade,
        "rise" => QiCutTextPreset::Rise,
        "pop" => QiCutTextPreset::Pop,
        "blur" => QiCutTextPreset::Blur,
        "typewriter" => QiCutTextPreset::Typewriter,
        "drop" => QiCutTextPreset::Drop,
        _ => {
            return Err("animation must use fade, rise, pop, blur, typewriter, or drop".to_owned());
        }
    };
    let duration_us = match words.next() {
        Some(value) => qicut_parse_page_time(value)?,
        None => preset.default_duration_us(),
    };
    let start_us = object
        .get("start")
        .and_then(Value::as_f64)
        .map(|seconds| qicut_seconds_from_number(seconds, "split start"))
        .transpose()?
        .unwrap_or(0);
    let stagger_us = object
        .get("stagger")
        .and_then(Value::as_f64)
        .map(|seconds| qicut_seconds_from_number(seconds, "split stagger"))
        .transpose()?
        .unwrap_or_else(|| preset.default_stagger_us());
    if duration_us > 60_000_000 || stagger_us > 60_000_000 {
        return Err("duration and stagger must not exceed 60 seconds".to_owned());
    }
    if start_us >= page_duration_us {
        return Err("start must be before the page clip's composition end".to_owned());
    }
    let order = match object.get("order").and_then(Value::as_str) {
        None | Some("forward") => QiCutTextOrder::Forward,
        Some("reverse") => QiCutTextOrder::Reverse,
        Some("center") => QiCutTextOrder::Center,
        Some("random") => QiCutTextOrder::Random,
        _ => return Err("order must be forward, reverse, center, or random".to_owned()),
    };
    Ok(QiCutTextAnimation {
        split,
        preset,
        duration_us,
        start_us,
        stagger_us: Some(stagger_us),
        order,
        direction: QiCutTextDirection::In,
    })
}

fn qicut_parse_page_time(value: &str) -> Result<u64, String> {
    let seconds = if let Some(milliseconds) = value.strip_suffix("ms") {
        milliseconds
            .trim()
            .parse::<f64>()
            .map_err(|_| "animation time must be numeric".to_owned())?
            / 1_000.0
    } else if let Some(seconds) = value.strip_suffix('s') {
        seconds
            .trim()
            .parse::<f64>()
            .map_err(|_| "animation time must be numeric".to_owned())?
    } else {
        return Err("animation time must use s or ms".to_owned());
    };
    qicut_seconds_from_number(seconds, "animation time")
}

fn qicut_seconds_from_number(seconds: f64, label: &str) -> Result<u64, String> {
    if !seconds.is_finite() || seconds < 0.0 || seconds > (u64::MAX / 1_000_000) as f64 {
        return Err(format!(
            "{label} must be a bounded non-negative time in seconds"
        ));
    }
    Ok((seconds * 1_000_000.0).round() as u64)
}

fn qicut_page_css_property_name(property: &str) -> String {
    let mut result = String::with_capacity(property.len() + 4);
    for character in property.chars() {
        if character.is_ascii_uppercase() {
            result.push('-');
            result.push(character.to_ascii_lowercase());
        } else {
            result.push(character);
        }
    }
    result
}

fn qicut_page_css_value<'a>(declarations: &'a [(String, String)], name: &str) -> Option<&'a str> {
    declarations
        .iter()
        .rev()
        .find(|(property, _)| property.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn qicut_page_inherited_css_value(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    rules: &[QiCutCssRule],
    declarations: &[(String, String)],
    property: &str,
) -> Option<String> {
    if let Some(value) = qicut_page_css_value(declarations, property) {
        return Some(value.to_owned());
    }
    let mut parent = nodes.get(node_index)?.parent;
    while let Some(index) = parent {
        let node = nodes.get(index)?;
        let inherited = qicut_css_element_declarations(&node.element, rules);
        if let Some(value) = qicut_page_css_value(&inherited, property) {
            return Some(value.to_owned());
        }
        parent = node.parent;
    }
    None
}

fn qicut_page_has_unsupported_ancestor_effects(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    rules: &[QiCutCssRule],
) -> bool {
    let mut parent = nodes.get(node_index).and_then(|node| node.parent);
    while let Some(index) = parent {
        let Some(node) = nodes.get(index) else {
            return true;
        };
        let declarations = qicut_css_element_declarations(&node.element, rules);
        let positioned = qicut_page_css_value(&declarations, "position")
            .is_some_and(|value| !value.eq_ignore_ascii_case("static"));
        if positioned {
            let has_offset = ["left", "top", "right", "bottom"]
                .into_iter()
                .filter_map(|property| qicut_page_css_value(&declarations, property))
                .any(|value| {
                    qicut_parse_css_length(value).map_or(true, |length| length.abs() > f64::EPSILON)
                });
            let has_box_offset = ["padding", "border", "margin", "transform"]
                .into_iter()
                .any(|property| {
                    qicut_page_css_value(&declarations, property)
                        .is_some_and(|value| !matches!(value.trim(), "0" | "0px" | "none"))
                });
            if has_offset || has_box_offset {
                return true;
            }
        }
        let has_compositing_effect = [
            ("opacity", "1"),
            ("transform", "none"),
            ("filter", "none"),
            ("clip-path", "none"),
            ("mix-blend-mode", "normal"),
        ]
        .into_iter()
        .any(|(property, default)| {
            qicut_page_css_value(&declarations, property)
                .is_some_and(|value| !value.trim().eq_ignore_ascii_case(default))
        });
        if has_compositing_effect {
            return true;
        }
        parent = node.parent;
    }
    false
}

fn qicut_page_color_is_valid(color: &str) -> bool {
    if let Some(hex) = color.trim().strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    !color.is_empty() && color.len() <= 32 && color.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn qicut_page_font_family(value: &str) -> String {
    let first = value.split(',').next().unwrap_or("Times New Roman").trim();
    let first = first.trim_matches(['\'', '"']);
    if first.is_empty() || first.len() > 256 || first.chars().any(char::is_control) {
        "Times New Roman".to_owned()
    } else {
        first.to_owned()
    }
}

fn qicut_parse_page_layer_visual(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    viewport_dimensions: (u32, u32),
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Result<(QiCutLayerVisual, QiCutClipVisual), String> {
    let position = qicut_page_css_value(declarations, "position").ok_or_else(|| {
        "page nodes need position:absolute or position:fixed for static layout conversion"
            .to_owned()
    })?;
    if !matches!(position.to_ascii_lowercase().as_str(), "absolute" | "fixed") {
        return Err(
            "page nodes need position:absolute or position:fixed for static layout conversion"
                .to_owned(),
        );
    }
    let required_length = |property: &str| {
        qicut_page_css_value(declarations, property)
            .ok_or_else(|| format!("page node is missing an explicit {property} pixel value"))
            .and_then(qicut_parse_css_length)
    };
    let x_px = required_length("left")?;
    let y_px = required_length("top")?;
    let width_px = qicut_parse_css_dimension(
        qicut_page_css_value(declarations, "width")
            .ok_or_else(|| "page node is missing an explicit width pixel value".to_owned())?,
    )?;
    let height_px = qicut_parse_css_dimension(
        qicut_page_css_value(declarations, "height")
            .ok_or_else(|| "page node is missing an explicit height pixel value".to_owned())?,
    )?;
    let mut visual = QiCutLayerVisual {
        x_px,
        y_px,
        width_px: Some(width_px),
        height_px: Some(height_px),
        ..QiCutLayerVisual::default()
    };
    let opacity = qicut_page_css_value(declarations, "opacity").unwrap_or("1");
    visual.opacity = opacity
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
        .ok_or_else(|| "page opacity must be between 0 and 1".to_owned())?;
    if let Some(rotation) = qicut_page_css_value(declarations, "rotate") {
        visual.rotation_deg = qicut_parse_css_rotation(rotation)?;
    }
    if let Some(crop) = qicut_page_css_value(declarations, "clip-path") {
        visual.crop = qicut_parse_css_crop(crop)?;
    }
    let mask_box = (width_px, height_px);
    match qicut_mask_from_css_declarations(
        declarations,
        qicut_page_css_value(declarations, "filter"),
        mask_box,
    ) {
        Ok(mask) => {
            if let Some(mask) = mask {
                visual.mask = mask.mask;
                visual.mask_fade = mask.fade;
                visual.mask_stroke = mask.stroke;
            }
        }
        Err(message) => qicut_css_warning(diagnostics, element, "mask-image", &message),
    }
    if let Some(value) = qicut_page_css_value(declarations, "border-radius") {
        match qicut_parse_css_uniform_border_radius(
            value,
            (width_px, height_px),
            viewport_dimensions,
        ) {
            Ok(Some(radius_mask)) => {
                match qicut_merge_css_border_radius(&mut visual.mask, radius_mask) {
                    Ok(()) => {}
                    Err(()) => qicut_css_warning(
                        diagnostics,
                        element,
                        "border-radius",
                        "rounded corners cannot be combined with a separate geometric mask in the native mask model",
                    ),
                }
            }
            Ok(None) => {}
            Err(message) => qicut_css_warning(diagnostics, element, "border-radius", &message),
        }
    }
    if let Some(blend_mode) = qicut_page_css_value(declarations, "mix-blend-mode") {
        visual.blend_mode = qicut_parse_css_blend_mode(blend_mode).ok_or_else(|| {
            "page mix-blend-mode is outside QiCut's supported CSS blend modes".to_owned()
        })?;
    }
    for (property, anchor) in [
        ("--fx-ax", &mut visual.anchor.x_offset_px),
        ("--fx-ay", &mut visual.anchor.y_offset_px),
    ] {
        if let Some(value) = qicut_page_css_value(declarations, property) {
            *anchor = qicut_parse_css_length(value)?;
            if anchor.abs() > 65_536.0 {
                return Err(format!("{property} must be within -65536..=65536 px"));
            }
        }
    }
    if let Some(fit) = qicut_page_css_value(declarations, "object-fit") {
        visual.fit = match fit.to_ascii_lowercase().as_str() {
            "contain" => QiCutObjectFit::Contain,
            "cover" => QiCutObjectFit::Cover,
            "fill" => QiCutObjectFit::Fill,
            _ => return Err("page object-fit must be contain, cover, or fill".to_owned()),
        };
    }
    for (property, value) in declarations {
        let unsupported = match property.as_str() {
            "position" => !matches!(value.as_str(), "absolute" | "fixed"),
            "display" => !matches!(value.as_str(), "none" | "block" | "inline" | "inline-block"),
            "visibility" => !matches!(value.as_str(), "visible" | "hidden"),
            "z-index" => !value.eq_ignore_ascii_case("auto"),
            "transform" | "right" | "bottom" | "margin" | "padding" | "border" | "text-align"
            | "font-weight" | "font-style" | "line-height" | "letter-spacing" | "text-shadow"
            | "box-shadow" | "overflow" | "white-space" | "font" | "filter" | "object-position"
            | "background-image" => true,
            "left"
            | "top"
            | "width"
            | "height"
            | "opacity"
            | "rotate"
            | "clip-path"
            | "border-radius"
            | "mask-image"
            | "mask-composite"
            | "-webkit-mask-image"
            | "-webkit-mask-composite"
            | "mix-blend-mode"
            | "object-fit"
            | "background"
            | "background-color"
            | "color"
            | "font-family"
            | "font-size"
            | "animation"
            | "animation-name"
            | "animation-duration"
            | "animation-timing-function"
            | "animation-fill-mode"
            | "animation-delay"
            | "animation-iteration-count"
            | "animation-direction"
            | "animation-play-state"
            | "--fx-ax"
            | "--fx-ay" => false,
            _ => true,
        };
        if unsupported {
            qicut_css_warning(
                diagnostics,
                element,
                property,
                "this page layout or text styling is not represented by the native layer model",
            );
        }
    }
    let clip_visual = QiCutClipVisual {
        x_px: visual.x_px,
        y_px: visual.y_px,
        width_px: visual.width_px,
        height_px: visual.height_px,
        rotation_deg: visual.rotation_deg,
        anchor: visual.anchor,
        opacity: visual.opacity,
        fit: visual.fit,
        crop: visual.crop,
        blend_mode: visual.blend_mode,
        ..QiCutClipVisual::default()
    };
    Ok((visual, clip_visual))
}

fn qicut_parse_css_uniform_border_radius(
    value: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<Option<QiCutMask>, String> {
    let values = qicut_css_whitespace_tokens(value);
    let [value] = values.as_slice() else {
        return Err("only one uniform border-radius value is converted".to_owned());
    };
    let value = value.trim().to_ascii_lowercase();
    let mut radius_px = if let Some(percent) = value.strip_suffix('%') {
        if box_dimensions.0 != box_dimensions.1 {
            return Err(
                "percentage border-radius creates elliptical corners on a non-square box"
                    .to_owned(),
            );
        }
        let percent = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "border-radius percentage must be numeric".to_owned())?;
        if !percent.is_finite() || percent < 0.0 {
            return Err("border-radius must be a finite non-negative value".to_owned());
        }
        f64::from(box_dimensions.0) * percent / 100.0
    } else {
        let viewport_length = if let Some(number) = value.strip_suffix("vmin") {
            Some((
                number,
                f64::from(viewport_dimensions.0.min(viewport_dimensions.1)) / 100.0,
            ))
        } else if let Some(number) = value.strip_suffix("vmax") {
            Some((
                number,
                f64::from(viewport_dimensions.0.max(viewport_dimensions.1)) / 100.0,
            ))
        } else if let Some(number) = value.strip_suffix("vw") {
            Some((number, f64::from(viewport_dimensions.0) / 100.0))
        } else {
            value
                .strip_suffix("vh")
                .map(|number| (number, f64::from(viewport_dimensions.1) / 100.0))
        };
        match viewport_length {
            Some((number, scale)) => {
                let number = number
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| "border-radius viewport length must be numeric".to_owned())?;
                number * scale
            }
            None => qicut_parse_css_length(&value)?,
        }
    };
    if !radius_px.is_finite() || radius_px < 0.0 {
        return Err("border-radius must be a finite non-negative value".to_owned());
    }
    let short_side = f64::from(box_dimensions.0.min(box_dimensions.1));
    radius_px = radius_px.min(short_side / 2.0);
    if radius_px == 0.0 {
        return Ok(None);
    }
    let radius_percent = radius_px / short_side * 100.0;
    let mask = QiCutMask {
        shape: QiCutMaskShape::Rect,
        x_percent: 50.0,
        y_percent: 50.0,
        width_percent: 100.0,
        height_percent: 100.0,
        radius_percent,
        ..QiCutMask::default()
    };
    Ok(Some(mask))
}

fn qicut_merge_css_border_radius(
    visual_mask: &mut Option<QiCutMask>,
    radius_mask: QiCutMask,
) -> Result<(), ()> {
    match *visual_mask {
        None => *visual_mask = Some(radius_mask),
        Some(mut mask) if qicut_is_full_css_rect_mask(&mask) => {
            mask.radius_percent = mask.radius_percent.max(radius_mask.radius_percent);
            *visual_mask = Some(mask);
        }
        Some(_) => return Err(()),
    }
    Ok(())
}

fn qicut_css_install_radius_mask(mask: &mut Option<QiCutMask>, required: bool) {
    if required && mask.is_none() {
        *mask = Some(QiCutMask {
            shape: QiCutMaskShape::Rect,
            x_percent: 50.0,
            y_percent: 50.0,
            width_percent: 100.0,
            height_percent: 100.0,
            ..QiCutMask::default()
        });
    }
}

fn qicut_is_full_css_rect_mask(mask: &QiCutMask) -> bool {
    mask.shape == QiCutMaskShape::Rect
        && (mask.x_percent - 50.0).abs() <= f64::EPSILON
        && (mask.y_percent - 50.0).abs() <= f64::EPSILON
        && (mask.width_percent - 100.0).abs() <= f64::EPSILON
        && (mask.height_percent - 100.0).abs() <= f64::EPSILON
        && mask.rotation_deg.abs() <= f64::EPSILON
        && mask.feather_percent.abs() <= f64::EPSILON
        && !mask.invert
}

impl TokenSink for QiCutOpenFilmTokenSink {
    type Handle = ();

    fn process_token(&self, token: Token, line_number: u64) -> TokenSinkResult<Self::Handle> {
        let mut scan = self.scan.borrow_mut();
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name = tag.name.to_string();
                let attrs = qicut_html_attributes(&tag);
                let node_index =
                    if scan.capture_nodes && scan.nodes.len() < QICUT_OPENFILM_MAX_PAGE_NODES {
                        let node_index = scan.nodes.len();
                        let parent = scan.node_stack.last().copied().flatten();
                        scan.nodes.push(QiCutOpenFilmNode {
                            element: QiCutOpenFilmElement {
                                tag: name.clone(),
                                attrs: attrs.clone(),
                                section_index: None,
                                line: line_number,
                            },
                            parent,
                            text: String::new(),
                            replacement_text: None,
                            translate_x_px: 0.0,
                            translate_y_px: 0.0,
                            scale: 1.0,
                            rotation_deg: 0.0,
                            text_animation: None,
                        });
                        Some(node_index)
                    } else {
                        if scan.capture_nodes
                            && scan.nodes.len() == QICUT_OPENFILM_MAX_PAGE_NODES
                            && !scan
                                .diagnostics
                                .iter()
                                .any(|diagnostic| diagnostic.code == "page_node_limit_reached")
                        {
                            qicut_push_diagnostic(
                                &mut scan.diagnostics,
                                "page_node_limit_reached",
                                line_number,
                                "Static page conversion is limited to 10000 DOM nodes.",
                            );
                        }
                        None
                    };
                if tag.had_duplicate_attributes {
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "duplicate_html_attributes",
                        line_number,
                        format!(
                            "<{name}> contains duplicate attributes; the first value was used."
                        ),
                    );
                }
                if name == "section" {
                    let index = scan.sections.len();
                    scan.sections.push(QiCutOpenFilmSection {
                        attrs: attrs.clone(),
                        line: line_number,
                        ..QiCutOpenFilmSection::default()
                    });
                    scan.section_stack.push(index);
                } else if name == "meta"
                    && attrs
                        .get("name")
                        .is_some_and(|value| value.eq_ignore_ascii_case("viewport"))
                {
                    if let Some(content) = attrs.get("content") {
                        let values = content
                            .split(',')
                            .filter_map(|item| item.trim().split_once('='))
                            .map(|(key, value)| {
                                (key.trim().to_ascii_lowercase(), value.trim().to_owned())
                            })
                            .collect::<HashMap<_, _>>();
                        scan.width = values
                            .get("width")
                            .and_then(|value| value.parse::<u32>().ok());
                        scan.height = values
                            .get("height")
                            .and_then(|value| value.parse::<u32>().ok());
                    }
                } else if matches!(name.as_str(), "video" | "img" | "audio" | "iframe") {
                    let section_index = scan.section_stack.last().copied();
                    if section_index.is_none() && !scan.capture_nodes {
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "media_outside_track",
                            line_number,
                            format!(
                                "<{name}> is outside an OpenFilm <section> and was not imported."
                            ),
                        );
                    } else if section_index.is_some() {
                        scan.elements.push(QiCutOpenFilmElement {
                            tag: name.clone(),
                            attrs: attrs.clone(),
                            section_index,
                            line: line_number,
                        });
                    }
                } else if name == "track"
                    && attrs
                        .get("kind")
                        .is_some_and(|kind| matches!(kind.as_str(), "captions" | "subtitles"))
                {
                    if let Some(section_index) = scan.section_stack.last().copied() {
                        scan.sections[section_index].caption_tracks.push(
                            QiCutOpenFilmCaptionTrack {
                                attrs: attrs.clone(),
                                line: line_number,
                            },
                        );
                    } else {
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "caption_outside_track",
                            line_number,
                            "OpenFilm WebVTT caption track is outside an OpenFilm section and was not imported.",
                        );
                    }
                }

                if name == "style" {
                    scan.raw_text_target = Some(QiCutRawTextTarget::Style);
                    scan.element_stack.push(name);
                    scan.node_stack.push(node_index);
                    return TokenSinkResult::RawData(states::Rawtext);
                }
                if name == "script" {
                    scan.raw_text_target = Some(QiCutRawTextTarget::Script);
                    qicut_push_diagnostic(
                        &mut scan.diagnostics,
                        "film_script_not_executed",
                        line_number,
                        "Scripts are never executed during native import; rewrite dynamic page or canvas behavior as QiCut-native layers/animations.",
                    );
                    scan.element_stack.push(name);
                    scan.node_stack.push(node_index);
                    return TokenSinkResult::RawData(states::ScriptData);
                }
                if !tag.self_closing && !qicut_is_html_void(&name) {
                    scan.element_stack.push(name);
                    scan.node_stack.push(node_index);
                }
            }
            Token::TagToken(tag) if tag.kind == TagKind::EndTag => {
                let name = tag.name.to_string();
                if matches!(name.as_str(), "style" | "script") {
                    scan.raw_text_target = None;
                }
                if name == "section" {
                    scan.section_stack.pop();
                }
                if let Some(index) = scan.element_stack.iter().rposition(|item| item == &name) {
                    scan.element_stack.truncate(index);
                    scan.node_stack.truncate(index);
                }
            }
            Token::CharacterTokens(text) => match scan.raw_text_target {
                Some(QiCutRawTextTarget::Style) => scan.style_text.push_str(&text),
                Some(QiCutRawTextTarget::Script) => {
                    if scan.capture_nodes {
                        let remaining = QICUT_OPENFILM_MAX_SCRIPT_METADATA_BYTES
                            .saturating_sub(scan.script_text.len());
                        if text.len() <= remaining {
                            scan.script_text.push_str(&text);
                        } else {
                            scan.script_text_truncated = true;
                        }
                    }
                }
                None => {
                    if let Some(node_index) = scan.node_stack.last().copied().flatten() {
                        scan.nodes[node_index].text.push_str(&text);
                    }
                }
            },
            Token::ParseError(message) => {
                qicut_push_diagnostic(
                    &mut scan.diagnostics,
                    "html_parse_recovery",
                    line_number,
                    format!("HTML5 parser recovered from: {message}"),
                );
            }
            Token::DoctypeToken(_)
            | Token::CommentToken(_)
            | Token::NullCharacterToken
            | Token::EOFToken
            | Token::TagToken(_) => {}
        }
        TokenSinkResult::Continue
    }
}

fn qicut_scan_openfilm_html(html: &str, capture_nodes: bool) -> QiCutOpenFilmScan {
    let scan = QiCutOpenFilmScan {
        capture_nodes,
        ..QiCutOpenFilmScan::default()
    };
    let sink = QiCutOpenFilmTokenSink {
        scan: RefCell::new(scan),
    };
    let tokenizer = Tokenizer::new(
        sink,
        TokenizerOpts {
            exact_errors: true,
            ..TokenizerOpts::default()
        },
    );
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.scan.into_inner()
}

fn qicut_load_static_page(root: &Path, source: &str) -> Result<QiCutStaticPageSource, String> {
    let (relative_path, path) = qicut_resolve_openfilm_media(root, source)?;
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if !matches!(extension.to_ascii_lowercase().as_str(), "html" | "htm") {
        return Err("an iframe page source must be a local .html or .htm file".to_owned());
    }
    let metadata = fs::metadata(&path).map_err(|error| error.to_string())?;
    if metadata.len() > QICUT_OPENFILM_MAX_BYTES {
        return Err("the page exceeds QiCut's 16 MiB static import limit".to_owned());
    }
    let html = fs::read_to_string(&path).map_err(|error| error.to_string())?;
    Ok(QiCutStaticPageSource {
        relative_path,
        path,
        scan: qicut_scan_openfilm_html(&html, true),
    })
}

fn qicut_static_page_metadata(script: &str, truncated: bool) -> QiCutStaticPageMetadata {
    if truncated {
        return QiCutStaticPageMetadata::default();
    }
    let duration =
        qicut_unique_static_number(qicut_static_film_property_numbers(script, "duration"));
    let width = qicut_unique_static_number(qicut_static_film_property_numbers(script, "width"))
        .filter(|value| value.is_finite() && (1.0..=16_384.0).contains(value))
        .map(|value| value.round() as u32);
    let height = qicut_unique_static_number(qicut_static_film_property_numbers(script, "height"))
        .filter(|value| value.is_finite() && (1.0..=16_384.0).contains(value))
        .map(|value| value.round() as u32);
    QiCutStaticPageMetadata {
        duration_us: duration
            .filter(|value| value.is_finite() && *value > 0.0)
            .and_then(|value| qicut_parse_seconds(&value.to_string()).ok()),
        width,
        height,
    }
}

fn qicut_static_film_property_numbers(script: &str, property: &str) -> Vec<f64> {
    let bytes = script.as_bytes();
    let mut cursor = 0_usize;
    let mut values = Vec::new();
    while cursor < bytes.len() {
        let Some(relative) = script[cursor..].find("window.film") else {
            break;
        };
        let film_start = cursor + relative;
        cursor = film_start + "window.film".len();
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b'=') {
            continue;
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b'{') {
            continue;
        }
        let mut depth = 0_usize;
        let mut index = cursor;
        while index < bytes.len() {
            match bytes[index] {
                quote @ (b'\'' | b'"') if depth == 1 => {
                    if let Some((number, end)) =
                        qicut_static_object_number(bytes, index + 1, property)
                    {
                        values.push(number);
                        index = end;
                    } else {
                        index += 1;
                        while index < bytes.len() {
                            if bytes[index] == b'\\' {
                                index = index.saturating_add(2);
                            } else if bytes[index] == quote {
                                index += 1;
                                break;
                            } else {
                                index += 1;
                            }
                        }
                    }
                }
                b'\'' | b'"' | b'`' => {
                    let quote = bytes[index];
                    index += 1;
                    while index < bytes.len() {
                        if bytes[index] == b'\\' {
                            index = index.saturating_add(2);
                        } else if bytes[index] == quote {
                            index += 1;
                            break;
                        } else {
                            index += 1;
                        }
                    }
                }
                b'/' if bytes.get(index + 1) == Some(&b'/') => {
                    index += 2;
                    while index < bytes.len() && bytes[index] != b'\n' {
                        index += 1;
                    }
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    index += 2;
                    while index + 1 < bytes.len()
                        && !(bytes[index] == b'*' && bytes[index + 1] == b'/')
                    {
                        index += 1;
                    }
                    index = index.saturating_add(2);
                }
                b'{' => {
                    depth += 1;
                    index += 1;
                }
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        cursor = index + 1;
                        break;
                    }
                    index += 1;
                }
                _ if depth == 1 => {
                    if let Some((number, end)) = qicut_static_object_number(bytes, index, property)
                    {
                        values.push(number);
                        index = end;
                    } else {
                        index += 1;
                    }
                }
                _ => index += 1,
            }
        }
        if depth > 0 {
            break;
        }
    }
    values
}

fn qicut_static_object_number(bytes: &[u8], index: usize, property: &str) -> Option<(f64, usize)> {
    let property_bytes = property.as_bytes();
    let end = index.checked_add(property_bytes.len())?;
    if bytes.get(index..end)? != property_bytes
        || index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_')
        || end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
    {
        return None;
    }
    let mut cursor = end;
    if bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'\'' | b'"'))
    {
        cursor += 1;
    }
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b':') {
        return None;
    }
    cursor += 1;
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    let start = cursor;
    if bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'+' | b'-'))
    {
        cursor += 1;
    }
    let mut has_numeric = false;
    while cursor < bytes.len()
        && (bytes[cursor].is_ascii_digit()
            || matches!(bytes[cursor], b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        has_numeric |= bytes[cursor].is_ascii_digit();
        cursor += 1;
    }
    if !has_numeric {
        return None;
    }
    let token = std::str::from_utf8(bytes.get(start..cursor)?).ok()?;
    let number = token
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())?;
    let mut trailing = cursor;
    while trailing < bytes.len() && bytes[trailing].is_ascii_whitespace() {
        trailing += 1;
    }
    if !matches!(bytes.get(trailing), Some(b',') | Some(b'}')) {
        return None;
    }
    Some((number, cursor))
}

fn qicut_unique_static_number(values: Vec<f64>) -> Option<f64> {
    let first = *values.first()?;
    values
        .iter()
        .all(|value| (*value - first).abs() <= f64::EPSILON * first.abs().max(1.0))
        .then_some(first)
}

fn qicut_parse_page_media_range(
    source: &str,
    declared_duration_us: Option<u64>,
) -> Result<(u64, u64), String> {
    let Some((_, fragment)) = source.split_once('#') else {
        return declared_duration_us
            .filter(|duration| *duration > 0)
            .map(|duration| (0, duration))
            .ok_or_else(|| {
                "the page has no literal duration; add #t=in,out to the source".to_owned()
            });
    };
    let time_fragment = fragment
        .split('&')
        .find_map(|part| part.strip_prefix("t="))
        .ok_or_else(|| "only OpenFilm #t=in,out page fragments are supported".to_owned())?;
    let mut values = time_fragment.split(',');
    let source_in_us = qicut_parse_seconds(values.next().unwrap_or_default())?;
    let source_out_us = match values.next() {
        Some(value) if !value.is_empty() => qicut_parse_seconds(value)?,
        Some(_) | None => declared_duration_us.ok_or_else(|| {
            "the page fragment has no out point and the page declares no literal duration"
                .to_owned()
        })?,
    };
    if values.next().is_some() || source_out_us <= source_in_us {
        return Err("page fragment must have an in point and an out point after it".to_owned());
    }
    Ok((source_in_us, source_out_us))
}

fn qicut_html_attributes(tag: &Tag) -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    for attribute in &tag.attrs {
        attrs
            .entry(attribute.name.local.to_string())
            .or_insert_with(|| attribute.value.to_string());
    }
    attrs
}

fn qicut_is_html_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn qicut_parse_css(
    css: &str,
    elements: &[QiCutOpenFilmElement],
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutCssRule> {
    let mut rules = Vec::new();
    for (selector_list, declaration_text) in qicut_css_blocks(css) {
        if rules.len() >= QICUT_OPENFILM_MAX_CSS_RULES {
            qicut_push_diagnostic(
                diagnostics,
                "css_rule_limit_reached",
                1,
                "Stylesheets are limited to 1024 native selector rules.",
            );
            break;
        }
        let selector_list = selector_list.trim();
        if selector_list.is_empty() {
            continue;
        }
        if selector_list.starts_with('@') {
            if qicut_css_keyframes_name(selector_list).is_some() {
                continue;
            }
            qicut_push_diagnostic(
                diagnostics,
                "css_at_rule_not_imported",
                1,
                format!("CSS rule {selector_list} is not converted to native styling."),
            );
            continue;
        }
        for selector in qicut_css_split_top_level(selector_list, ',')
            .into_iter()
            .filter(|value| !value.is_empty())
        {
            if rules.len() >= QICUT_OPENFILM_MAX_CSS_RULES {
                qicut_push_diagnostic(
                    diagnostics,
                    "css_rule_limit_reached",
                    1,
                    "Stylesheets are limited to 1024 native selector rules.",
                );
                return rules;
            }
            if selector.chars().any(|character| {
                character.is_whitespace() || matches!(character, '>' | '+' | '~' | ':' | '[' | ']')
            }) {
                qicut_push_diagnostic(
                    diagnostics,
                    "complex_css_selector_not_imported",
                    1,
                    format!("CSS selector {selector} is outside the static clip-style subset."),
                );
                continue;
            }
            let declarations = qicut_parse_css_declarations(declaration_text);
            if !elements
                .iter()
                .any(|element| qicut_css_selector_matches(selector, element))
            {
                qicut_push_diagnostic(
                    diagnostics,
                    "css_selector_not_imported",
                    1,
                    format!(
                        "CSS selector {selector} does not target an imported element; its styles were not converted."
                    ),
                );
            }
            rules.push(QiCutCssRule {
                selector: selector.to_owned(),
                declarations,
            });
        }
    }
    rules
}

fn qicut_css_blocks(css: &str) -> Vec<(&str, &str)> {
    let mut blocks = Vec::new();
    let mut cursor = 0;
    while cursor < css.len() {
        if blocks.len() > QICUT_OPENFILM_MAX_CSS_RULES {
            break;
        }
        let Some(relative_open) = css[cursor..].find('{') else {
            break;
        };
        let open = cursor + relative_open;
        let selector = css[cursor..open].trim();
        let mut depth = 1_usize;
        let mut close = open + 1;
        let mut quote = None;
        let mut escaped = false;
        while close < css.len() && depth > 0 {
            let byte = css.as_bytes()[close];
            if let Some(quote_byte) = quote {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == quote_byte {
                    quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => quote = Some(byte),
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
            }
            close += 1;
        }
        if depth != 0 {
            break;
        }
        blocks.push((selector, &css[open + 1..close - 1]));
        cursor = close;
    }
    blocks
}

fn qicut_strip_css_comments(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    let mut quote = None;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(quote_byte) = quote {
            output.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            index += 1;
        } else if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
            output.push(byte);
            index += 1;
        } else if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            let comment_start = index;
            let content_start = index + 2;
            index += 2;
            while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                index += 1;
            }
            let content = std::str::from_utf8(&bytes[content_start..index]).unwrap_or_default();
            if content.trim_start().starts_with("mask-keys") {
                let end = (index + 2).min(bytes.len());
                output.extend_from_slice(&bytes[comment_start..end]);
                index = end;
            } else {
                output.push(b' ');
                while index < bytes.len() {
                    if matches!(bytes[index], b'\n' | b'\r') {
                        output.push(bytes[index]);
                    }
                    if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                        index += 2;
                        break;
                    }
                    index += 1;
                }
            }
        } else {
            output.push(byte);
            index += 1;
        }
    }
    String::from_utf8(output).expect("copying UTF-8 bytes preserves valid text")
}

fn qicut_parse_css_mask_keyframes(
    body: &str,
    animation_name: &str,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutCssMaskKeyTrack> {
    let mut cursor = 0;
    let mut tracks = Vec::new();
    while let Some(relative_start) = body[cursor..].find("/*") {
        let start = cursor + relative_start;
        let content_start = start + 2;
        let Some(relative_end) = body[content_start..].find("*/") else {
            break;
        };
        let end = content_start + relative_end;
        cursor = end + 2;
        let comment = body[content_start..end].trim();
        let Some(keys) = comment.strip_prefix("mask-keys") else {
            continue;
        };
        for parameter_group in keys.split(';') {
            let mut tokens = parameter_group.split_ascii_whitespace();
            let Some(parameter) = tokens.next() else {
                continue;
            };
            let (property, vector) = match parameter {
                "pos" => (QiCutAnimatedProperty::MaskPosition, true),
                "size" => (QiCutAnimatedProperty::MaskSize, true),
                "rotate" => (QiCutAnimatedProperty::MaskRotationDeg, false),
                "feather" => (QiCutAnimatedProperty::MaskFeatherPercent, false),
                "radius" => (QiCutAnimatedProperty::MaskRadiusPercent, false),
                _ => {
                    qicut_push_diagnostic(
                        diagnostics,
                        "unsupported_openfilm_mask_key_property",
                        1,
                        format!(
                            "@keyframes {animation_name} contains unknown mask key property {parameter}."
                        ),
                    );
                    continue;
                }
            };
            let mut frames = Vec::new();
            let mut invalid = false;
            for token in tokens {
                let Some((time, encoded_value)) = token.split_once('=') else {
                    invalid = true;
                    break;
                };
                let (encoded_value, easing_name) = encoded_value
                    .split_once('/')
                    .map_or((encoded_value, None), |(value, easing)| {
                        (value, Some(easing))
                    });
                let Ok(time_seconds) = time.parse::<f64>() else {
                    invalid = true;
                    break;
                };
                if !time_seconds.is_finite() || !(0.0..=86_400.0).contains(&time_seconds) {
                    invalid = true;
                    break;
                }
                let values = encoded_value
                    .split(',')
                    .map(str::parse::<f64>)
                    .collect::<Result<Vec<_>, _>>();
                let Ok(values) = values else {
                    invalid = true;
                    break;
                };
                if values.iter().any(|value| !value.is_finite())
                    || vector && values.len() != 2
                    || !vector && values.len() != 1
                {
                    invalid = true;
                    break;
                }
                let value = if vector {
                    QiCutValue::Vector2 {
                        x: values[0],
                        y: values[1],
                    }
                } else {
                    QiCutValue::Scalar { value: values[0] }
                };
                let value_is_valid = match (&property, &value) {
                    (QiCutAnimatedProperty::MaskPosition, QiCutValue::Vector2 { x, y }) => {
                        (-500.0..=600.0).contains(x) && (-500.0..=600.0).contains(y)
                    }
                    (QiCutAnimatedProperty::MaskSize, QiCutValue::Vector2 { x, y }) => {
                        (0.5..=1000.0).contains(x) && (0.5..=1000.0).contains(y)
                    }
                    (QiCutAnimatedProperty::MaskRotationDeg, QiCutValue::Scalar { value }) => {
                        (-180.0..=180.0).contains(value)
                    }
                    (
                        QiCutAnimatedProperty::MaskFeatherPercent
                        | QiCutAnimatedProperty::MaskRadiusPercent,
                        QiCutValue::Scalar { value },
                    ) => (0.0..=100.0).contains(value),
                    _ => false,
                };
                let timing = easing_name
                    .and_then(qicut_parse_css_animation_timing)
                    .or_else(|| {
                        easing_name.is_none().then_some(QiCutCssAnimationTiming {
                            easing: QiCutEasing::Linear,
                            bezier: None,
                            steps: None,
                        })
                    });
                let Some(timing) = timing.filter(|_| value_is_valid) else {
                    invalid = true;
                    break;
                };
                frames.push(QiCutCssMaskKeyframe {
                    time_seconds,
                    value,
                    timing,
                });
            }
            frames.sort_by(|left, right| left.time_seconds.total_cmp(&right.time_seconds));
            if frames.is_empty()
                || frames
                    .windows(2)
                    .any(|pair| pair[0].time_seconds >= pair[1].time_seconds)
            {
                invalid = true;
            }
            if invalid {
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_openfilm_mask_keyframes",
                    1,
                    format!(
                        "@keyframes {animation_name} has invalid or unordered {parameter} mask keys."
                    ),
                );
                continue;
            }
            tracks.push(QiCutCssMaskKeyTrack { property, frames });
        }
    }
    tracks
}

fn qicut_parse_css_keyframes(
    css: &str,
    stage_width: u32,
    stage_height: u32,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutCssKeyframes> {
    let mut parsed_keyframes = Vec::new();
    for (header, body) in qicut_css_blocks(css) {
        let Some(name) = qicut_css_keyframes_name(header) else {
            continue;
        };
        let mask_tracks = qicut_parse_css_mask_keyframes(body, name, diagnostics);
        let body_without_mask_metadata = qicut_css_strip_mask_key_comments(body);
        let mut tracks = Vec::<QiCutCssPropertyKeyframes>::new();
        let mut invalid_properties = Vec::<QiCutAnimatedProperty>::new();
        for (selectors, declarations) in qicut_css_blocks(&body_without_mask_metadata) {
            let declarations = qicut_parse_css_declarations(declarations);
            for (property, _) in declarations.iter().filter(|(property, _)| {
                !matches!(
                    property.as_str(),
                    "translate"
                        | "scale"
                        | "mask-image"
                        | "mask-composite"
                        | "-webkit-mask-image"
                        | "-webkit-mask-composite"
                        | "--fx-ax"
                        | "--fx-ay"
                        | "--fx-brightness"
                        | "--fx-contrast"
                        | "--fx-saturate"
                        | "--fx-hue"
                        | "--fx-grayscale"
                        | "--fx-invert"
                        | "rotate"
                        | "opacity"
                        | "border-radius"
                )
            }) {
                qicut_push_diagnostic(
                    diagnostics,
                    "css_keyframe_property_not_imported",
                    1,
                    if matches!(property.as_str(), "left" | "top" | "width" | "height") {
                        format!(
                            "OpenFilm keyframes cannot change clip placement or box size ({property}); animate translate or scale instead."
                        )
                    } else {
                        format!(
                            "CSS animated property {property} is not represented by the native visual keyframe importer."
                        )
                    },
                );
            }
            let parsed_values = qicut_parse_css_keyframe_values(
                &declarations,
                name,
                (stage_width, stage_height),
                diagnostics,
            );
            for selector in qicut_css_split_top_level(selectors, ',') {
                let Some(progress) = qicut_parse_css_keyframe_progress(selector) else {
                    qicut_push_diagnostic(
                        diagnostics,
                        "unsupported_css_keyframe_selector",
                        1,
                        format!(
                            "CSS keyframe selector {selector} in @keyframes {name} is not a valid from/to/percentage offset."
                        ),
                    );
                    continue;
                };
                for (property, relative_to_base, value) in &parsed_values.values {
                    qicut_css_push_keyframe(
                        &mut tracks,
                        *property,
                        *relative_to_base,
                        progress,
                        value.clone(),
                    );
                }
                invalid_properties.extend(parsed_values.invalid.iter().copied());
            }
        }
        for track in &mut tracks {
            track
                .frames
                .sort_by(|left, right| left.progress.total_cmp(&right.progress));
            let conflict = track
                .frames
                .windows(2)
                .any(|pair| pair[0].progress == pair[1].progress && pair[0].value != pair[1].value);
            if conflict {
                invalid_properties.push(track.property);
                qicut_push_diagnostic(
                    diagnostics,
                    "duplicate_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {name} defines conflicting values for {:?} at the same offset.",
                        track.property
                    ),
                );
            }
            track
                .frames
                .dedup_by(|left, right| left.progress == right.progress);
        }
        tracks.retain(|track| {
            if invalid_properties.contains(&track.property) {
                return false;
            }
            !track.frames.is_empty()
        });
        if !tracks.is_empty() || !mask_tracks.is_empty() {
            parsed_keyframes.push(QiCutCssKeyframes {
                name: name.to_owned(),
                tracks,
                mask_tracks,
            });
        }
    }
    parsed_keyframes
}

fn qicut_css_strip_mask_key_comments(css: &str) -> String {
    let mut output = String::with_capacity(css.len());
    let mut cursor = 0;
    while let Some(relative_start) = css[cursor..].find("/*") {
        let start = cursor + relative_start;
        let content_start = start + 2;
        let Some(relative_end) = css[content_start..].find("*/") else {
            break;
        };
        let end = content_start + relative_end;
        if css[content_start..end]
            .trim_start()
            .starts_with("mask-keys")
        {
            output.push_str(&css[cursor..start]);
            output.push(' ');
            cursor = end + 2;
        } else {
            output.push_str(&css[cursor..content_start]);
            cursor = content_start;
        }
    }
    output.push_str(&css[cursor..]);
    output
}

struct QiCutParsedCssKeyframeValues {
    values: Vec<(QiCutAnimatedProperty, bool, QiCutValue)>,
    invalid: Vec<QiCutAnimatedProperty>,
}

fn qicut_parse_css_keyframe_values(
    declarations: &[(String, String)],
    animation_name: &str,
    stage_dimensions: (u32, u32),
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> QiCutParsedCssKeyframeValues {
    let declaration = |property: &str| {
        declarations
            .iter()
            .rev()
            .find(|(name, _)| name == property)
            .map(|(_, value)| value.as_str())
    };
    let mut values = Vec::new();
    let mut invalid = Vec::new();
    let animated_property = QiCutAnimatedProperty::Anchor;
    let first = declaration("--fx-ax");
    let second = declaration("--fx-ay");
    match (first, second) {
        (None, None) => {}
        (Some(first), Some(second)) => {
            let parsed = qicut_parse_css_length(first)
                .and_then(|x| qicut_parse_css_length(second).map(|y| (x, y)))
                .map(|(x, y)| QiCutValue::Vector2 { x, y });
            match parsed {
                Ok(value) => values.push((animated_property, false, value)),
                Err(message) => {
                    invalid.push(animated_property);
                    qicut_push_diagnostic(
                        diagnostics,
                        "invalid_css_keyframe_value",
                        1,
                        format!(
                            "@keyframes {animation_name} has an invalid {animated_property:?} vector: {message}."
                        ),
                    );
                }
            }
        }
        _ => {
            invalid.push(animated_property);
            qicut_push_diagnostic(
                diagnostics,
                "incomplete_css_keyframe_vector",
                1,
                format!(
                    "@keyframes {animation_name} must specify both CSS components for {animated_property:?}."
                ),
            );
        }
    }
    if let Some(value) = declaration("translate") {
        match qicut_parse_css_translate(value, stage_dimensions) {
            Ok((x, y)) => values.push((
                QiCutAnimatedProperty::Position,
                true,
                QiCutValue::Vector2 { x, y },
            )),
            Err(message) => {
                invalid.push(QiCutAnimatedProperty::Position);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an invalid translate position: {message}."
                    ),
                );
            }
        }
    }
    if let Some(value) = declaration("scale") {
        match qicut_parse_css_scale(value) {
            Ok((x, y)) => values.push((
                QiCutAnimatedProperty::Scale,
                true,
                QiCutValue::Vector2 { x, y },
            )),
            Err(message) => {
                invalid.push(QiCutAnimatedProperty::Scale);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!("@keyframes {animation_name} has an invalid scale: {message}."),
                );
            }
        }
    }
    if let Some(value) = declaration("rotate") {
        match qicut_parse_css_rotation(value) {
            Ok(degrees) => values.push((
                QiCutAnimatedProperty::RotationDeg,
                false,
                QiCutValue::Scalar { value: degrees },
            )),
            Err(message) => {
                invalid.push(QiCutAnimatedProperty::RotationDeg);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an invalid RotationDeg value: {message}."
                    ),
                );
            }
        }
    }
    if let Some(value) = declaration("opacity") {
        match value.parse::<f64>() {
            Ok(opacity) if opacity.is_finite() && (0.0..=1.0).contains(&opacity) => {
                values.push((
                    QiCutAnimatedProperty::Opacity,
                    false,
                    QiCutValue::Scalar { value: opacity },
                ));
            }
            _ => {
                invalid.push(QiCutAnimatedProperty::Opacity);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!("@keyframes {animation_name} opacity must be between 0 and 1."),
                );
            }
        }
    }
    if let Some(value) = declaration("border-radius") {
        match qicut_parse_css_keyframe_border_radius(value, stage_dimensions) {
            Ok((value, relative_to_base)) => values.push((
                QiCutAnimatedProperty::MaskRadiusPercent,
                relative_to_base,
                QiCutValue::Scalar { value },
            )),
            Err(message) => {
                invalid.push(QiCutAnimatedProperty::MaskRadiusPercent);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an invalid border-radius value: {message}."
                    ),
                );
            }
        }
    }
    for (css_property, property) in [
        ("--fx-brightness", QiCutAnimatedProperty::FilterBrightness),
        ("--fx-contrast", QiCutAnimatedProperty::FilterContrast),
        ("--fx-saturate", QiCutAnimatedProperty::FilterSaturation),
        ("--fx-hue", QiCutAnimatedProperty::FilterHueDeg),
        ("--fx-grayscale", QiCutAnimatedProperty::FilterGrayscale),
        ("--fx-invert", QiCutAnimatedProperty::FilterInvert),
        ("--fx-blur", QiCutAnimatedProperty::FilterBlurPx),
        ("--fx-glow", QiCutAnimatedProperty::FilterGlowPx),
    ] {
        let Some(value) = declaration(css_property) else {
            continue;
        };
        match qicut_parse_css_filter_animation_value(property, value) {
            Ok(value) => values.push((property, false, QiCutValue::Scalar { value })),
            Err(message) => {
                invalid.push(property);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an invalid {css_property} value: {message}."
                    ),
                );
            }
        }
    }
    QiCutParsedCssKeyframeValues { values, invalid }
}

fn qicut_css_push_keyframe(
    tracks: &mut Vec<QiCutCssPropertyKeyframes>,
    property: QiCutAnimatedProperty,
    relative_to_base: bool,
    progress: f64,
    value: QiCutValue,
) {
    let frame = QiCutCssPropertyKeyframe { progress, value };
    if let Some(track) = tracks
        .iter_mut()
        .find(|track| track.property == property && track.relative_to_base == relative_to_base)
    {
        track.frames.push(frame);
    } else {
        tracks.push(QiCutCssPropertyKeyframes {
            property,
            relative_to_base,
            frames: vec![frame],
        });
    }
}

fn qicut_css_keyframes_name(header: &str) -> Option<&str> {
    let name = header
        .strip_prefix("@-webkit-keyframes")
        .or_else(|| header.strip_prefix("@keyframes"))?;
    if !name.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let name = name.trim();
    (!name.is_empty()).then_some(name)
}

fn qicut_parse_css_keyframe_progress(selector: &str) -> Option<f64> {
    let progress = match selector.trim() {
        "from" => 0.0,
        "to" => 100.0,
        value => value.strip_suffix('%')?.trim().parse::<f64>().ok()?,
    };
    (progress.is_finite() && (0.0..=100.0).contains(&progress)).then_some(progress / 100.0)
}

fn qicut_parse_css_keyframe_border_radius(
    value: &str,
    viewport_dimensions: (u32, u32),
) -> Result<(f64, bool), String> {
    let values = qicut_css_whitespace_tokens(value);
    let [value] = values.as_slice() else {
        return Err("only one uniform border-radius value is converted".to_owned());
    };
    let value = value.trim().to_ascii_lowercase();
    if let Some(percent) = value.strip_suffix('%') {
        let percent = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "border-radius percentage must be numeric".to_owned())?;
        if !percent.is_finite() || percent < 0.0 {
            return Err("border-radius percentage must be finite and non-negative".to_owned());
        }
        return Ok((percent.min(50.0), false));
    }
    let viewport_length = if let Some(number) = value.strip_suffix("vmin") {
        Some((
            number,
            f64::from(viewport_dimensions.0.min(viewport_dimensions.1)) / 100.0,
        ))
    } else if let Some(number) = value.strip_suffix("vmax") {
        Some((
            number,
            f64::from(viewport_dimensions.0.max(viewport_dimensions.1)) / 100.0,
        ))
    } else if let Some(number) = value.strip_suffix("vw") {
        Some((number, f64::from(viewport_dimensions.0) / 100.0))
    } else {
        value
            .strip_suffix("vh")
            .map(|number| (number, f64::from(viewport_dimensions.1) / 100.0))
    };
    let radius_px = match viewport_length {
        Some((number, scale)) => {
            let number = number
                .trim()
                .parse::<f64>()
                .map_err(|_| "border-radius viewport length must be numeric".to_owned())?;
            number * scale
        }
        None => qicut_parse_css_length(&value)?,
    };
    if !radius_px.is_finite() || !(0.0..=65_536.0).contains(&radius_px) {
        return Err("border-radius length must be within 0..=65536 px".to_owned());
    }
    Ok((radius_px, true))
}

fn qicut_parse_css_translate(
    value: &str,
    stage_dimensions: (u32, u32),
) -> Result<(f64, f64), String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok((0.0, 0.0));
    }
    let parts = value.split_ascii_whitespace().collect::<Vec<_>>();
    if !(1..=2).contains(&parts.len()) {
        return Err("translate accepts one or two stage-space lengths".to_owned());
    }
    let x = qicut_parse_css_stage_length(parts[0], stage_dimensions)?;
    let y = parts.get(1).map_or(Ok(0.0), |part| {
        qicut_parse_css_stage_length(part, stage_dimensions)
    })?;
    Ok((x, y))
}

fn qicut_parse_css_stage_length(value: &str, stage_dimensions: (u32, u32)) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    if value == "0" {
        return Ok(0.0);
    }
    let (number, scale) = if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("vw") {
        (number, f64::from(stage_dimensions.0) / 100.0)
    } else if let Some(number) = value.strip_suffix("vh") {
        (number, f64::from(stage_dimensions.1) / 100.0)
    } else {
        return Err("translate lengths must use px, vw, vh, or unitless zero".to_owned());
    };
    let length = number
        .trim()
        .parse::<f64>()
        .map_err(|_| "translate length must be numeric".to_owned())?
        * scale;
    if !length.is_finite() || length.abs() > 65_536.0 {
        return Err("translate length must stay within ±65536 stage pixels".to_owned());
    }
    Ok(length)
}

fn qicut_parse_css_scale(value: &str) -> Result<(f64, f64), String> {
    let parts = value.split_ascii_whitespace().collect::<Vec<_>>();
    if !(1..=2).contains(&parts.len()) {
        return Err("scale accepts one or two positive factors".to_owned());
    }
    let parse_factor = |part: &str| {
        let factor = part
            .parse::<f64>()
            .map_err(|_| "scale factors must be numeric".to_owned())?;
        if !factor.is_finite() || !(0.01..=32.0).contains(&factor) {
            return Err("scale factors must be within 0.01..=32".to_owned());
        }
        Ok(factor)
    };
    let x = parse_factor(parts[0])?;
    let y = parts.get(1).map_or(Ok(x), |part| parse_factor(part))?;
    Ok((x, y))
}

fn qicut_css_split_top_level(value: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = value.as_bytes();
    let delimiter = delimiter as u8;
    let mut start = 0;
    let mut depth = 0_u32;
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in bytes.iter().copied().enumerate() {
        if let Some(quote_byte) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth = depth.saturating_add(1),
            b')' => depth = depth.saturating_sub(1),
            _ if byte == delimiter && depth == 0 => {
                parts.push(value[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(value[start..].trim());
    parts
}

fn qicut_css_whitespace_tokens(value: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = value.as_bytes();
    let mut start = None;
    let mut depth = 0_u32;
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in bytes.iter().copied().enumerate() {
        if let Some(quote_byte) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => {
                quote = Some(byte);
                start.get_or_insert(index);
            }
            b'(' => {
                depth = depth.saturating_add(1);
                start.get_or_insert(index);
            }
            b')' => depth = depth.saturating_sub(1),
            byte if byte.is_ascii_whitespace() && depth == 0 => {
                if let Some(token_start) = start.take() {
                    tokens.push(&value[token_start..index]);
                }
            }
            _ => {
                start.get_or_insert(index);
            }
        }
    }
    if let Some(token_start) = start {
        tokens.push(&value[token_start..]);
    }
    tokens
}

fn qicut_parse_css_animation_timing(value: &str) -> Option<QiCutCssAnimationTiming> {
    let value = value.trim().to_ascii_lowercase();
    let step_timing = match value.as_str() {
        "step-start" => Some(QiCutCssSteps {
            count: 1,
            jump_start: true,
        }),
        "step-end" => Some(QiCutCssSteps {
            count: 1,
            jump_start: false,
        }),
        _ => value
            .strip_prefix("steps(")
            .and_then(|content| content.strip_suffix(')'))
            .and_then(|content| {
                let mut arguments = content.split(',').map(str::trim);
                let count = arguments.next()?.parse::<usize>().ok()?;
                let jump_start = match arguments.next().unwrap_or("end") {
                    "start" | "jump-start" => true,
                    "end" | "jump-end" => false,
                    _ => return None,
                };
                if arguments.next().is_some()
                    || !(1..=QICUT_OPENFILM_MAX_STEPS_PER_SEGMENT).contains(&count)
                {
                    return None;
                }
                Some(QiCutCssSteps { count, jump_start })
            }),
    };
    if let Some(steps) = step_timing {
        return Some(QiCutCssAnimationTiming {
            easing: QiCutEasing::Hold,
            bezier: None,
            steps: Some(steps),
        });
    }
    if value == "linear" {
        return Some(QiCutCssAnimationTiming {
            easing: QiCutEasing::Linear,
            bezier: None,
            steps: None,
        });
    }
    let curve = match value.as_str() {
        "ease" => QiCutBezierCurve {
            x1: 0.25,
            y1: 0.1,
            x2: 0.25,
            y2: 1.0,
        },
        "ease-in" => QiCutBezierCurve {
            x1: 0.42,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
        },
        "ease-out" => QiCutBezierCurve {
            x1: 0.0,
            y1: 0.0,
            x2: 0.58,
            y2: 1.0,
        },
        "ease-in-out" => QiCutBezierCurve {
            x1: 0.42,
            y1: 0.0,
            x2: 0.58,
            y2: 1.0,
        },
        _ => {
            let content = value.strip_prefix("cubic-bezier(")?.strip_suffix(')')?;
            let values = content
                .split(',')
                .map(|item| item.trim().parse::<f64>().ok())
                .collect::<Option<Vec<_>>>()?;
            if values.len() != 4 {
                return None;
            }
            QiCutBezierCurve {
                x1: values[0],
                y1: values[1],
                x2: values[2],
                y2: values[3],
            }
        }
    };
    ((0.0..=1.0).contains(&curve.x1)
        && (0.0..=1.0).contains(&curve.y1)
        && (0.0..=1.0).contains(&curve.x2)
        && (0.0..=1.0).contains(&curve.y2))
    .then_some(QiCutCssAnimationTiming {
        easing: QiCutEasing::Bezier,
        bezier: Some(curve),
        steps: None,
    })
}

fn qicut_parse_css_visual_animations(
    element: &QiCutOpenFilmElement,
    rules: &[QiCutCssRule],
    keyframes: &[QiCutCssKeyframes],
    clip_duration_us: u64,
    base_dimensions: (u32, u32),
    base_visual: &QiCutClipVisual,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> QiCutCssVisualAnimations {
    let declarations = qicut_css_element_declarations(element, rules);
    let animation_value = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "animation")
        .map(|(_, value)| value.as_str());
    let animation_list = animation_value
        .map(|value| qicut_css_split_top_level(value, ','))
        .unwrap_or_default();
    if animation_list.len() > 1
        && declarations
            .iter()
            .any(|(property, _)| property.starts_with("animation-"))
    {
        qicut_css_animation_warning(
            element,
            diagnostics,
            "multiple animation shorthands combined with animation longhands are not converted",
        );
        return QiCutCssVisualAnimations::default();
    }
    let overrides = if animation_list.is_empty() {
        vec![None]
    } else {
        animation_list.iter().copied().map(Some).collect()
    };
    let context = QiCutCssAnimationContext {
        keyframes,
        clip_duration_us,
        base_dimensions,
        base_visual,
    };
    let mut tracks = Vec::new();
    for animation_override in overrides {
        tracks.extend(qicut_parse_css_visual_animation_from_declarations(
            element,
            &declarations,
            animation_override,
            &context,
            diagnostics,
        ));
    }
    let conflicts = tracks
        .iter()
        .filter(|track| {
            tracks
                .iter()
                .filter(|other| other.property == track.property)
                .count()
                > 1
        })
        .map(|track| track.property)
        .collect::<Vec<_>>();
    if !conflicts.is_empty() {
        qicut_css_animation_warning(
            element,
            diagnostics,
            "multiple CSS animations target the same native visual property",
        );
        tracks.retain(|track| !conflicts.contains(&track.property));
    }
    let filter_value = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "filter")
        .map(|(_, value)| value.as_str());
    tracks.retain(|track| {
        if !qicut_is_css_filter_animation(track.property) {
            return true;
        }
        let referenced = filter_value
            .is_some_and(|filter| qicut_css_filter_references_property(filter, track.property));
        if !referenced {
            qicut_css_animation_warning(
                element,
                diagnostics,
                &format!(
                    "the CSS filter chain does not read the {:?} custom property",
                    track.property
                ),
            );
        }
        referenced
    });
    let mut parsed = QiCutCssVisualAnimations::default();
    for track in tracks {
        if track.property == QiCutAnimatedProperty::MaskRadiusPercent {
            let radius_mask_compatible = base_visual.mask.is_none_or(|mask| {
                mask.shape == QiCutMaskShape::Rect && qicut_is_full_css_rect_mask(&mask)
            });
            if !radius_mask_compatible {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "border-radius keyframes cannot be combined with the element's separate geometric mask",
                );
                continue;
            }
        }
        parsed.requires_rectangular_mask |=
            track.property == QiCutAnimatedProperty::MaskRadiusPercent;
        parsed.tracks.push(track);
    }
    parsed
}

fn qicut_is_css_filter_animation(property: QiCutAnimatedProperty) -> bool {
    matches!(
        property,
        QiCutAnimatedProperty::FilterBrightness
            | QiCutAnimatedProperty::FilterContrast
            | QiCutAnimatedProperty::FilterSaturation
            | QiCutAnimatedProperty::FilterHueDeg
            | QiCutAnimatedProperty::FilterGrayscale
            | QiCutAnimatedProperty::FilterInvert
            | QiCutAnimatedProperty::FilterBlurPx
            | QiCutAnimatedProperty::FilterGlowPx
    )
}

fn qicut_css_filter_references_property(filter: &str, property: QiCutAnimatedProperty) -> bool {
    let variable = match property {
        QiCutAnimatedProperty::FilterBrightness => "--fx-brightness",
        QiCutAnimatedProperty::FilterContrast => "--fx-contrast",
        QiCutAnimatedProperty::FilterSaturation => "--fx-saturate",
        QiCutAnimatedProperty::FilterHueDeg => "--fx-hue",
        QiCutAnimatedProperty::FilterGrayscale => "--fx-grayscale",
        QiCutAnimatedProperty::FilterInvert => "--fx-invert",
        QiCutAnimatedProperty::FilterBlurPx => "--fx-blur",
        QiCutAnimatedProperty::FilterGlowPx => "--fx-glow",
        _ => return false,
    };
    let normalized = filter
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    normalized.contains(&format!("var({variable}"))
}

fn qicut_parse_css_visual_animation_from_declarations(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    animation_override: Option<&str>,
    context: &QiCutCssAnimationContext<'_>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutAnimationTrack> {
    let mut animation_name = None;
    let mut duration_us = None;
    let mut delay_us = Some(0_u64);
    let mut timing = None;
    let mut fill_mode = None;
    let mut iteration_count = 1_usize;
    let mut direction = QiCutCssAnimationDirection::Normal;
    let mut has_animation = false;
    let mut unsupported = None;
    for (property, declared_value) in declarations {
        let value = if property == "animation" {
            animation_override.unwrap_or(declared_value).to_owned()
        } else {
            declared_value.clone()
        };
        match property.as_str() {
            "animation" => {
                has_animation = true;
                match qicut_parse_css_animation_shorthand(&value, context.clip_duration_us) {
                    Ok(spec) => {
                        animation_name = Some(spec.name);
                        duration_us = Some(spec.duration_us);
                        delay_us = Some(spec.delay_us);
                        timing = Some(spec.timing);
                        fill_mode = Some(spec.fill_mode);
                        iteration_count = spec.iteration_count;
                        direction = spec.direction;
                    }
                    Err(message) => unsupported = Some(message),
                }
            }
            "animation-name" => {
                has_animation = true;
                let name = value.trim().trim_matches(['"', '\'']);
                if name.is_empty() || name.eq_ignore_ascii_case("none") || name.contains(',') {
                    unsupported = Some("only one named keyframe animation is supported".to_owned());
                } else {
                    animation_name = Some(name.to_owned());
                }
            }
            "animation-duration" => {
                has_animation = true;
                match qicut_parse_css_duration(&value, context.clip_duration_us) {
                    Some(duration) => duration_us = Some(duration),
                    None => {
                        unsupported =
                            Some("animation duration must be one positive s or ms value".to_owned())
                    }
                }
            }
            "animation-timing-function" => {
                has_animation = true;
                if let Some(easing) = qicut_parse_css_animation_timing(&value) {
                    timing = Some(easing);
                } else {
                    unsupported = Some(
                        "animation timing must be linear, ease, bounded cubic-bezier, step-start, step-end, or bounded steps(n, jump-start|jump-end)".to_owned(),
                    );
                }
            }
            "animation-fill-mode" => {
                has_animation = true;
                let fill = value.trim().to_ascii_lowercase();
                if matches!(fill.as_str(), "none" | "forwards" | "both") {
                    fill_mode = Some(fill);
                } else {
                    unsupported =
                        Some("animation fill mode must be none, forwards, or both".to_owned());
                }
            }
            "animation-delay" => {
                has_animation = true;
                if let Some(delay) =
                    qicut_parse_css_animation_delay(&value, context.clip_duration_us)
                {
                    delay_us = Some(delay);
                } else {
                    unsupported = Some(
                        "animation delay must be zero or calc(var(--clip-length) - time)"
                            .to_owned(),
                    );
                }
            }
            "animation-iteration-count" => {
                has_animation = true;
                let parsed = value.trim().parse::<f64>().ok().filter(|number| {
                    number.is_finite()
                        && number.fract() == 0.0
                        && (1.0..=QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS as f64).contains(number)
                });
                if let Some(parsed) = parsed {
                    iteration_count = parsed as usize;
                } else {
                    unsupported = Some(format!(
                        "animation iteration count must be a whole number from 1 to {QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS}; infinite and fractional counts are not converted"
                    ));
                }
            }
            "animation-direction" => {
                has_animation = true;
                direction = match value.trim().to_ascii_lowercase().as_str() {
                    "normal" => QiCutCssAnimationDirection::Normal,
                    "reverse" => QiCutCssAnimationDirection::Reverse,
                    "alternate" => QiCutCssAnimationDirection::Alternate,
                    "alternate-reverse" => QiCutCssAnimationDirection::AlternateReverse,
                    _ => {
                        unsupported = Some(
                            "animation direction must be normal, reverse, alternate, or alternate-reverse"
                                .to_owned(),
                        );
                        QiCutCssAnimationDirection::Normal
                    }
                }
            }
            "animation-play-state" => {
                has_animation = true;
                if !value.trim().eq_ignore_ascii_case("running") {
                    unsupported = Some("paused CSS animations are not converted".to_owned());
                }
            }
            _ => {}
        }
    }
    if !has_animation {
        return Vec::new();
    }
    let Some(name) = animation_name else {
        unsupported.get_or_insert_with(|| "animation-name is missing".to_owned());
        qicut_css_animation_warning(
            element,
            diagnostics,
            unsupported.as_deref().unwrap_or_default(),
        );
        return Vec::new();
    };
    let Some(duration_us) = duration_us else {
        unsupported.get_or_insert_with(|| "animation-duration is missing".to_owned());
        qicut_css_animation_warning(
            element,
            diagnostics,
            unsupported.as_deref().unwrap_or_default(),
        );
        return Vec::new();
    };
    let delay_us = delay_us.unwrap_or(0);
    let timing = timing.unwrap_or_else(|| {
        qicut_parse_css_animation_timing("ease").expect("CSS ease is a built-in timing curve")
    });
    let animation_end_us = duration_us
        .checked_mul(iteration_count as u64)
        .and_then(|total_duration| delay_us.checked_add(total_duration));
    if animation_end_us.is_none_or(|end| end > context.clip_duration_us) {
        unsupported.get_or_insert_with(|| {
            "animation delay plus all iterations exceeds the media clip duration".to_owned()
        });
    }
    if delay_us > 0 && fill_mode.as_deref() != Some("both") {
        unsupported.get_or_insert_with(|| {
            "delayed animations need animation-fill-mode: both to preserve their initial value"
                .to_owned()
        });
    }
    if animation_end_us.is_some_and(|end| end < context.clip_duration_us)
        && !matches!(fill_mode.as_deref(), Some("forwards" | "both"))
    {
        unsupported.get_or_insert_with(|| {
            "animations shorter than their clip need animation-fill-mode: forwards".to_owned()
        });
    }
    if let Some(message) = unsupported {
        qicut_css_animation_warning(element, diagnostics, &message);
        return Vec::new();
    }
    let Some(definition) = context
        .keyframes
        .iter()
        .rev()
        .find(|candidate| candidate.name == name)
    else {
        let message = if context
            .keyframes
            .iter()
            .any(|candidate| candidate.name == name)
        {
            format!("@keyframes {name} contains no complete supported visual property tracks")
        } else {
            format!("@keyframes {name} was not found")
        };
        qicut_css_animation_warning(element, diagnostics, &message);
        return Vec::new();
    };
    let input_frame_count = definition
        .mask_tracks
        .iter()
        .map(|track| track.frames.len())
        .chain(
            definition
                .tracks
                .iter()
                .map(|track| track.frames.len().saturating_add(2)),
        )
        .try_fold(0_usize, usize::checked_add);
    if input_frame_count
        .and_then(|count| count.checked_mul(iteration_count))
        .is_none_or(|count| count > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES)
    {
        qicut_css_animation_warning(
            element,
            diagnostics,
            &format!(
                "expanded CSS animation exceeds the {QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES}-keyframe conversion limit"
            ),
        );
        return Vec::new();
    }
    let mut converted_tracks = Vec::new();
    let mut expanded_keyframe_total = 0_usize;
    for css_track in &definition.mask_tracks {
        let Some(mask) = context.base_visual.mask else {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "mask keyframes require a static geometric mask on the element",
            );
            continue;
        };
        if css_track.property == QiCutAnimatedProperty::MaskRotationDeg
            && mask.shape == qicut_project::QiCutMaskShape::Ellipse
            || css_track.property == QiCutAnimatedProperty::MaskRadiusPercent
                && mask.shape != qicut_project::QiCutMaskShape::Rect
            || css_track.property == QiCutAnimatedProperty::MaskFeatherPercent
                && matches!(
                    mask.shape,
                    qicut_project::QiCutMaskShape::Star | qicut_project::QiCutMaskShape::Heart
                )
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "mask keyframes include a parameter that is not supported by the static mask shape",
            );
            continue;
        }
        let mut resolved_frames = Vec::with_capacity(css_track.frames.len());
        for frame in &css_track.frames {
            let offset_us = (frame.time_seconds * 1_000_000.0).round() as u64;
            if offset_us > duration_us {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "mask keyframe time exceeds its CSS animation duration",
                );
                resolved_frames.clear();
                break;
            }
            resolved_frames.push(QiCutCssResolvedAnimationKeyframe {
                progress: offset_us as f64 / duration_us as f64,
                value: frame.value.clone(),
                timing: frame.timing,
            });
        }
        let converted = qicut_expand_css_animation_keyframes(
            &resolved_frames,
            duration_us,
            delay_us,
            iteration_count,
            direction,
            context.clip_duration_us,
        );
        match converted {
            Some(converted) if !converted.is_empty() => {
                let Some(total) = expanded_keyframe_total.checked_add(converted.len()) else {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        "expanded CSS animation keyframe count overflowed",
                    );
                    return Vec::new();
                };
                if total > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        &format!(
                            "expanded CSS animation exceeds the {QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES}-keyframe conversion limit"
                        ),
                    );
                    return Vec::new();
                }
                expanded_keyframe_total = total;
                converted_tracks.push(QiCutAnimationTrack {
                    property: css_track.property,
                    keyframes: converted,
                });
            }
            Some(_) => {}
            None => qicut_css_animation_warning(
                element,
                diagnostics,
                "mask CSS animation keyframes collapse or exceed the clip's native time range",
            ),
        }
    }
    for css_track in &definition.tracks {
        if definition
            .tracks
            .iter()
            .filter(|track| track.property == css_track.property)
            .count()
            > 1
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                &format!(
                    "@keyframes {name} combines multiple CSS sources for {:?}, which cannot be composed into one native track",
                    css_track.property
                ),
            );
            continue;
        }
        if css_track.property == QiCutAnimatedProperty::MaskRadiusPercent {
            let radius_mask_compatible = context.base_visual.mask.is_none_or(|mask| {
                mask.shape == QiCutMaskShape::Rect && qicut_is_full_css_rect_mask(&mask)
            });
            let percent_compatible = css_track.relative_to_base
                || context.base_dimensions.0 == context.base_dimensions.1;
            if !radius_mask_compatible || !percent_compatible {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    if radius_mask_compatible {
                        "percentage border-radius keyframes create elliptical corners on a non-square box"
                    } else {
                        "border-radius keyframes cannot be combined with the element's separate geometric mask"
                    },
                );
                continue;
            }
        }
        let baseline = qicut_css_visual_animation_baseline(
            css_track.property,
            css_track.relative_to_base,
            context.base_visual,
            context.base_dimensions,
        );
        let mut frames = css_track.frames.clone();
        if frames.first().is_some_and(|frame| frame.progress > 0.0) {
            frames.insert(
                0,
                QiCutCssPropertyKeyframe {
                    progress: 0.0,
                    value: baseline.clone(),
                },
            );
        }
        if frames.last().is_some_and(|frame| frame.progress < 1.0) {
            frames.push(QiCutCssPropertyKeyframe {
                progress: 1.0,
                value: baseline,
            });
        }
        let resolved_frames = frames
            .iter()
            .map(|frame| QiCutCssResolvedAnimationKeyframe {
                progress: frame.progress,
                value: frame.value.clone(),
                timing,
            })
            .collect::<Vec<_>>();
        let Some(mut converted) = qicut_expand_css_animation_keyframes(
            &resolved_frames,
            duration_us,
            delay_us,
            iteration_count,
            direction,
            context.clip_duration_us,
        ) else {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "CSS animation keyframes collapse or exceed the clip's native time range",
            );
            continue;
        };
        let mut values_valid = true;
        for keyframe in &mut converted {
            let value = match (css_track.property, &keyframe.value) {
                (QiCutAnimatedProperty::Position, QiCutValue::Vector2 { x, y })
                    if css_track.relative_to_base =>
                {
                    let x = *x + context.base_visual.x_px;
                    let y = *y + context.base_visual.y_px;
                    if x.abs() > 65_536.0 || y.abs() > 65_536.0 {
                        qicut_css_animation_warning(
                            element,
                            diagnostics,
                            "translated clip positions must remain within ±65536 stage pixels",
                        );
                        values_valid = false;
                        break;
                    }
                    QiCutValue::Vector2 { x, y }
                }
                (QiCutAnimatedProperty::Scale, QiCutValue::Vector2 { x, y })
                    if css_track.relative_to_base =>
                {
                    QiCutValue::Vector2 { x: *x, y: *y }
                }
                (QiCutAnimatedProperty::Scale, QiCutValue::Vector2 { x, y }) => {
                    let x = *x / f64::from(context.base_dimensions.0);
                    let y = *y / f64::from(context.base_dimensions.1);
                    if !(0.01..=32.0).contains(&x) || !(0.01..=32.0).contains(&y) {
                        qicut_css_animation_warning(
                            element,
                            diagnostics,
                            "CSS width/height keyframes must stay between 0.01× and 32× the static clip box",
                        );
                        values_valid = false;
                        break;
                    }
                    QiCutValue::Vector2 { x, y }
                }
                (QiCutAnimatedProperty::MaskRadiusPercent, QiCutValue::Scalar { value })
                    if css_track.relative_to_base =>
                {
                    let short_side =
                        f64::from(context.base_dimensions.0.min(context.base_dimensions.1));
                    let value = (*value).min(short_side / 2.0) / short_side * 100.0;
                    QiCutValue::Scalar { value }
                }
                (_, value) => value.clone(),
            };
            keyframe.value = value;
        }
        if values_valid && converted.len() >= 2 {
            let Some(total) = expanded_keyframe_total.checked_add(converted.len()) else {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "expanded CSS animation keyframe count overflowed",
                );
                return Vec::new();
            };
            if total > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    &format!(
                        "expanded CSS animation exceeds the {QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES}-keyframe conversion limit"
                    ),
                );
                return Vec::new();
            }
            expanded_keyframe_total = total;
            converted_tracks.push(QiCutAnimationTrack {
                property: css_track.property,
                keyframes: converted,
            });
        }
    }
    converted_tracks
}

fn qicut_expand_css_animation_keyframes(
    frames: &[QiCutCssResolvedAnimationKeyframe],
    duration_us: u64,
    delay_us: u64,
    iteration_count: usize,
    direction: QiCutCssAnimationDirection,
    clip_duration_us: u64,
) -> Option<Vec<QiCutKeyframe>> {
    let expanded_count = frames.len().checked_mul(iteration_count)?;
    if expanded_count > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
        return None;
    }
    let mut expanded = Vec::with_capacity(expanded_count);
    for iteration in 0..iteration_count {
        let reverse = direction.reverses_iteration(iteration);
        let ordered_indices = if reverse {
            (0..frames.len()).rev().collect::<Vec<_>>()
        } else {
            (0..frames.len()).collect::<Vec<_>>()
        };
        let iteration_start = delay_us.checked_add(duration_us.checked_mul(iteration as u64)?)?;
        let mut directed_frames = Vec::with_capacity(ordered_indices.len());
        for (ordered_position, frame_index) in ordered_indices.iter().copied().enumerate() {
            let frame = &frames[frame_index];
            if !frame.progress.is_finite() || !(0.0..=1.0).contains(&frame.progress) {
                return None;
            }
            let progress = if reverse {
                1.0 - frame.progress
            } else {
                frame.progress
            };
            let at_us =
                iteration_start.checked_add((progress * duration_us as f64).round() as u64)?;
            let mut at_us = at_us;
            if let Some(previous) = expanded.last() {
                let previous: &QiCutKeyframe = previous;
                if at_us < previous.at_us {
                    return None;
                }
                if at_us == previous.at_us {
                    if frame.value == previous.value {
                        continue;
                    }
                    at_us = previous.at_us.checked_add(1)?;
                }
            }
            if at_us > clip_duration_us {
                return None;
            }
            let timing = if reverse {
                ordered_indices
                    .get(ordered_position + 1)
                    .map_or(frame.timing, |next_index| frames[*next_index].timing)
            } else {
                frame.timing
            };
            let timing = if reverse {
                qicut_reverse_css_animation_timing(timing)
            } else {
                timing
            };
            directed_frames.push(QiCutCssResolvedAnimationKeyframe {
                progress,
                value: frame.value.clone(),
                timing,
            });
        }
        for frame_index in 0..directed_frames.len() {
            let frame = &directed_frames[frame_index];
            let at_us =
                iteration_start.checked_add((frame.progress * duration_us as f64).round() as u64)?;
            if let (Some(steps), Some(next)) =
                (frame.timing.steps, directed_frames.get(frame_index + 1))
            {
                qicut_push_css_animation_keyframe(
                    &mut expanded,
                    at_us,
                    frame.value.clone(),
                    QiCutEasing::Hold,
                    None,
                    clip_duration_us,
                )?;
                let next_at_us = iteration_start
                    .checked_add((next.progress * duration_us as f64).round() as u64)?;
                let interval_us = next_at_us.checked_sub(at_us)?;
                let first_step = if steps.jump_start { 0 } else { 1 };
                let final_step = if steps.jump_start {
                    steps.count - 1
                } else {
                    steps.count
                };
                for step in first_step..=final_step {
                    let ratio = if steps.jump_start {
                        (step + 1) as f64 / steps.count as f64
                    } else {
                        step as f64 / steps.count as f64
                    };
                    let offset_us = if steps.jump_start && step == 0 {
                        1
                    } else {
                        (interval_us as f64 * step as f64 / steps.count as f64).round() as u64
                    };
                    let event_at_us = at_us.checked_add(offset_us)?;
                    let (easing, bezier) = if ratio >= 1.0 {
                        (next.timing.easing, next.timing.bezier)
                    } else {
                        (QiCutEasing::Hold, None)
                    };
                    qicut_push_css_animation_keyframe(
                        &mut expanded,
                        event_at_us,
                        qicut_interpolate_css_animation_value(&frame.value, &next.value, ratio)?,
                        easing,
                        bezier,
                        clip_duration_us,
                    )?;
                }
            } else {
                qicut_push_css_animation_keyframe(
                    &mut expanded,
                    at_us,
                    frame.value.clone(),
                    frame.timing.easing,
                    frame.timing.bezier,
                    clip_duration_us,
                )?;
            }
        }
    }
    Some(expanded)
}

fn qicut_push_css_animation_keyframe(
    expanded: &mut Vec<QiCutKeyframe>,
    mut at_us: u64,
    value: QiCutValue,
    easing: QiCutEasing,
    bezier: Option<QiCutBezierCurve>,
    clip_duration_us: u64,
) -> Option<()> {
    if let Some(previous) = expanded.last_mut() {
        if at_us < previous.at_us {
            return None;
        }
        if at_us == previous.at_us {
            if value == previous.value {
                previous.easing = easing;
                previous.bezier = bezier;
                return Some(());
            }
            at_us = previous.at_us.checked_add(1)?;
        }
    }
    if at_us > clip_duration_us || expanded.len() >= QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES
    {
        return None;
    }
    expanded.push(QiCutKeyframe {
        at_us,
        value,
        easing,
        bezier,
    });
    Some(())
}

fn qicut_interpolate_css_animation_value(
    start: &QiCutValue,
    end: &QiCutValue,
    progress: f64,
) -> Option<QiCutValue> {
    if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
        return None;
    }
    let interpolate = |start: f64, end: f64| start + (end - start) * progress;
    match (start, end) {
        (QiCutValue::Scalar { value: start }, QiCutValue::Scalar { value: end }) => {
            Some(QiCutValue::Scalar {
                value: interpolate(*start, *end),
            })
        }
        (
            QiCutValue::Vector2 {
                x: start_x,
                y: start_y,
            },
            QiCutValue::Vector2 { x: end_x, y: end_y },
        ) => Some(QiCutValue::Vector2 {
            x: interpolate(*start_x, *end_x),
            y: interpolate(*start_y, *end_y),
        }),
        _ => None,
    }
}

fn qicut_reverse_css_animation_timing(timing: QiCutCssAnimationTiming) -> QiCutCssAnimationTiming {
    if let Some(steps) = timing.steps {
        return QiCutCssAnimationTiming {
            easing: QiCutEasing::Hold,
            bezier: None,
            steps: Some(QiCutCssSteps {
                count: steps.count,
                jump_start: !steps.jump_start,
            }),
        };
    }
    let Some(curve) = timing.bezier else {
        return timing;
    };
    QiCutCssAnimationTiming {
        easing: timing.easing,
        bezier: Some(QiCutBezierCurve {
            x1: 1.0 - curve.x2,
            y1: 1.0 - curve.y2,
            x2: 1.0 - curve.x1,
            y2: 1.0 - curve.y1,
        }),
        steps: None,
    }
}

fn qicut_css_visual_animation_baseline(
    property: QiCutAnimatedProperty,
    relative_to_base: bool,
    visual: &QiCutClipVisual,
    base_dimensions: (u32, u32),
) -> QiCutValue {
    match property {
        QiCutAnimatedProperty::Position if relative_to_base => {
            QiCutValue::Vector2 { x: 0.0, y: 0.0 }
        }
        QiCutAnimatedProperty::Position => QiCutValue::Vector2 {
            x: visual.x_px,
            y: visual.y_px,
        },
        QiCutAnimatedProperty::Scale if relative_to_base => QiCutValue::Vector2 { x: 1.0, y: 1.0 },
        QiCutAnimatedProperty::Scale => QiCutValue::Vector2 {
            x: f64::from(base_dimensions.0),
            y: f64::from(base_dimensions.1),
        },
        QiCutAnimatedProperty::Anchor => QiCutValue::Vector2 {
            x: visual.anchor.x_offset_px,
            y: visual.anchor.y_offset_px,
        },
        QiCutAnimatedProperty::RotationDeg => QiCutValue::Scalar {
            value: visual.rotation_deg,
        },
        QiCutAnimatedProperty::Opacity => QiCutValue::Scalar {
            value: visual.opacity,
        },
        QiCutAnimatedProperty::MaskPosition => {
            let mask = visual.mask.unwrap_or_default();
            QiCutValue::Vector2 {
                x: mask.x_percent,
                y: mask.y_percent,
            }
        }
        QiCutAnimatedProperty::MaskSize => {
            let mask = visual.mask.unwrap_or_default();
            QiCutValue::Vector2 {
                x: mask.width_percent,
                y: mask.height_percent,
            }
        }
        QiCutAnimatedProperty::MaskRotationDeg => QiCutValue::Scalar {
            value: visual.mask.unwrap_or_default().rotation_deg,
        },
        QiCutAnimatedProperty::MaskFeatherPercent => QiCutValue::Scalar {
            value: visual.mask.unwrap_or_default().feather_percent,
        },
        QiCutAnimatedProperty::MaskRadiusPercent if relative_to_base => {
            let short_side = f64::from(base_dimensions.0.min(base_dimensions.1));
            QiCutValue::Scalar {
                value: visual.mask.unwrap_or_default().radius_percent * short_side / 100.0,
            }
        }
        QiCutAnimatedProperty::MaskRadiusPercent => QiCutValue::Scalar {
            value: visual.mask.unwrap_or_default().radius_percent,
        },
        QiCutAnimatedProperty::FilterBrightness => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::FilterBrightness { factor } => Some(*factor),
                    _ => None,
                })
                .unwrap_or(1.0),
        },
        QiCutAnimatedProperty::FilterContrast => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::FilterContrast { factor } => Some(*factor),
                    _ => None,
                })
                .unwrap_or(1.0),
        },
        QiCutAnimatedProperty::FilterSaturation => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::FilterSaturation { factor } => Some(*factor),
                    _ => None,
                })
                .unwrap_or(1.0),
        },
        QiCutAnimatedProperty::FilterHueDeg => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::Hue { degrees } => Some(*degrees),
                    _ => None,
                })
                .unwrap_or(0.0),
        },
        QiCutAnimatedProperty::FilterGrayscale => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::FilterGrayscale { amount } => Some(*amount),
                    _ => None,
                })
                .unwrap_or(0.0),
        },
        QiCutAnimatedProperty::FilterInvert => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::FilterInvert { amount } => Some(*amount),
                    _ => None,
                })
                .unwrap_or(0.0),
        },
        QiCutAnimatedProperty::FilterBlurPx => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::GaussianBlur { sigma_px } => Some(*sigma_px),
                    _ => None,
                })
                .unwrap_or(0.0),
        },
        QiCutAnimatedProperty::FilterGlowPx => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::CssGlow { sigma_px } => Some(*sigma_px),
                    _ => None,
                })
                .unwrap_or(0.0),
        },
        QiCutAnimatedProperty::Text => QiCutValue::Text {
            value: String::new(),
        },
    }
}

fn qicut_openfilm_visual_dimensions(
    visual: &QiCutClipVisual,
    sequence_width: u32,
    sequence_height: u32,
    source_width: Option<u32>,
    source_height: Option<u32>,
) -> (u32, u32) {
    let source_width = source_width
        .filter(|width| *width > 0)
        .unwrap_or(sequence_width);
    let source_height = source_height
        .filter(|height| *height > 0)
        .unwrap_or(sequence_height);
    match (visual.width_px, visual.height_px) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (
            width,
            qicut_openfilm_bounded_dimension(
                f64::from(width) * f64::from(source_height) / f64::from(source_width),
            ),
        ),
        (None, Some(height)) => (
            qicut_openfilm_bounded_dimension(
                f64::from(height) * f64::from(source_width) / f64::from(source_height),
            ),
            height,
        ),
        (None, None) => (sequence_width, sequence_height),
    }
}

fn qicut_openfilm_bounded_dimension(dimension: f64) -> u32 {
    dimension.ceil().clamp(1.0, 16_384.0) as u32
}

fn qicut_parse_css_animation_shorthand(
    value: &str,
    clip_duration_us: u64,
) -> Result<QiCutCssAnimationSpec, String> {
    let mut name = None;
    let mut duration = None;
    let mut delay = None;
    let mut timing = None;
    let mut fill = None;
    let mut iteration_count = None;
    let mut direction = None;
    for token in qicut_css_whitespace_tokens(value) {
        if token.eq_ignore_ascii_case("var(--clip-length)") {
            if duration.replace(clip_duration_us).is_some() {
                return Err("animation shorthand supports one duration".to_owned());
            }
        } else if token.to_ascii_lowercase().starts_with("calc(") {
            if delay
                .replace(
                    qicut_parse_css_animation_delay(token, clip_duration_us).ok_or_else(|| {
                        "animation calc() delay must be calc(var(--clip-length) - time)".to_owned()
                    })?,
                )
                .is_some()
            {
                return Err("animation shorthand supports one delay".to_owned());
            }
        } else if let Some(time) = qicut_parse_css_time_allow_zero(token) {
            if duration.is_none() && time > 0 {
                duration = Some(time);
            } else if delay.replace(time).is_some() {
                return Err("animation shorthand supports one duration and one delay".to_owned());
            } else {
                return Err("animation shorthand duration must be positive".to_owned());
            }
        } else if let Some(parsed_timing) = qicut_parse_css_animation_timing(token) {
            if timing.replace(parsed_timing).is_some() {
                return Err("animation shorthand supports one timing function".to_owned());
            }
        } else if matches!(
            token.to_ascii_lowercase().as_str(),
            "forwards" | "both" | "none"
        ) {
            if fill.replace(token.to_ascii_lowercase()).is_some() {
                return Err("animation shorthand supports one fill mode".to_owned());
            }
        } else if token.eq_ignore_ascii_case("backwards") {
            return Err("backwards-only fill mode is not supported".to_owned());
        } else if token.eq_ignore_ascii_case("running") {
        } else if token.eq_ignore_ascii_case("normal") {
            if direction
                .replace(QiCutCssAnimationDirection::Normal)
                .is_some()
            {
                return Err("animation shorthand supports one direction".to_owned());
            }
        } else if let Some(parsed_direction) = match token.to_ascii_lowercase().as_str() {
            "reverse" => Some(QiCutCssAnimationDirection::Reverse),
            "alternate" => Some(QiCutCssAnimationDirection::Alternate),
            "alternate-reverse" => Some(QiCutCssAnimationDirection::AlternateReverse),
            _ => None,
        } {
            if direction.replace(parsed_direction).is_some() {
                return Err("animation shorthand supports one direction".to_owned());
            }
        } else if token.eq_ignore_ascii_case("infinite") || token.eq_ignore_ascii_case("paused") {
            return Err("infinite and paused CSS animations are not converted".to_owned());
        } else if token.parse::<f64>().is_ok() {
            let count = token
                .parse::<f64>()
                .ok()
                .filter(|number| {
                    number.is_finite()
                        && number.fract() == 0.0
                        && (1.0..=QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS as f64)
                            .contains(number)
                })
                .ok_or_else(|| {
                    format!(
                        "animation iteration count must be a whole number from 1 to {QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS}"
                    )
                })? as usize;
            if iteration_count.replace(count).is_some() {
                return Err("animation shorthand supports one iteration count".to_owned());
            }
        } else if token.to_ascii_lowercase().starts_with("steps(") {
            return Err("steps() must use one bounded count and jump-start or jump-end".to_owned());
        } else if name
            .replace(token.trim_matches(['"', '\'']).to_owned())
            .is_some()
        {
            return Err("only one named keyframe animation is supported".to_owned());
        }
    }
    let name = name.ok_or_else(|| "animation shorthand has no keyframe name".to_owned())?;
    if name.eq_ignore_ascii_case("none") {
        return Err("animation shorthand has no keyframe name".to_owned());
    }
    let duration = duration.ok_or_else(|| "animation shorthand has no duration".to_owned())?;
    let timing = timing.unwrap_or_else(|| {
        qicut_parse_css_animation_timing("ease").expect("CSS ease is a built-in timing curve")
    });
    Ok(QiCutCssAnimationSpec {
        name,
        duration_us: duration,
        delay_us: delay.unwrap_or(0),
        timing,
        fill_mode: fill.unwrap_or_else(|| "none".to_owned()),
        iteration_count: iteration_count.unwrap_or(1),
        direction: direction.unwrap_or(QiCutCssAnimationDirection::Normal),
    })
}

fn qicut_parse_css_animation_delay(value: &str, clip_duration_us: u64) -> Option<u64> {
    let value = value.trim();
    if value.len() >= 6
        && value
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("calc("))
        && value.ends_with(')')
    {
        let content = &value[5..value.len() - 1];
        let (base, offset) = content.split_once('-')?;
        if !base.trim().eq_ignore_ascii_case("var(--clip-length)") {
            return None;
        }
        let offset = qicut_parse_css_time_allow_zero(offset.trim())?;
        return clip_duration_us.checked_sub(offset);
    }
    qicut_parse_css_time_allow_zero(value)
}

fn qicut_parse_css_time(value: &str) -> Option<u64> {
    qicut_parse_css_time_with_zero(value, false)
}

fn qicut_parse_css_duration(value: &str, clip_duration_us: u64) -> Option<u64> {
    if value.trim().eq_ignore_ascii_case("var(--clip-length)") {
        (clip_duration_us > 0).then_some(clip_duration_us)
    } else {
        qicut_parse_css_time(value)
    }
}

fn qicut_parse_css_time_with_zero(value: &str, allow_zero: bool) -> Option<u64> {
    let value = value.trim().to_ascii_lowercase();
    let (number, multiplier) = if let Some(number) = value.strip_suffix("ms") {
        (number, 1_000.0_f64)
    } else if let Some(number) = value.strip_suffix('s') {
        (number, 1_000_000.0_f64)
    } else {
        return None;
    };
    let micros = number.trim().parse::<f64>().ok()? * multiplier;
    let minimum = if allow_zero { 0.0 } else { 1.0 };
    (micros.is_finite() && (minimum..=86_400_000_000.0).contains(&micros))
        .then_some(micros.round() as u64)
}

fn qicut_parse_css_time_allow_zero(value: &str) -> Option<u64> {
    let value = value.trim();
    if value == "0" {
        Some(0)
    } else {
        qicut_parse_css_time_with_zero(value, true)
    }
}

fn qicut_css_animation_warning(
    element: &QiCutOpenFilmElement,
    diagnostics: &mut Vec<QiCutDiagnostic>,
    message: &str,
) {
    qicut_push_diagnostic(
        diagnostics,
        "css_animation_not_imported",
        element.line,
        format!(
            "CSS visual animation on <{}> was not imported: {message}.",
            element.tag
        ),
    );
}

fn qicut_parse_css_declarations(text: &str) -> Vec<(String, String)> {
    qicut_css_split_top_level(text, ';')
        .into_iter()
        .filter_map(|declaration| declaration.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .filter(|(name, value)| !name.is_empty() && !value.is_empty())
        .collect()
}

fn qicut_css_resolve_filter_value(
    value: &str,
    variable: &str,
    fallback: &str,
    declarations: &[(String, String)],
) -> Result<String, String> {
    let value = value.trim();
    let Some(inner) = value
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("var("))
        .and_then(|_| value.get(4..))
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return Ok(value.to_owned());
    };
    let parts = qicut_css_split_top_level(inner, ',');
    if parts
        .first()
        .is_none_or(|name| !name.eq_ignore_ascii_case(variable))
    {
        return Err(format!("expected var({variable}, …) or a literal value"));
    }
    Ok(declarations
        .iter()
        .rev()
        .find(|(name, _)| name == variable)
        .map(|(_, declared)| declared.clone())
        .or_else(|| parts.get(1).map(|part| part.to_string()))
        .unwrap_or_else(|| fallback.to_owned()))
}

fn qicut_css_parse_factor(value: &str, maximum: f64) -> Result<f64, String> {
    let value = value.trim();
    let factor = if let Some(percent) = value.strip_suffix('%') {
        percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "filter amount must be a percentage or numeric factor".to_owned())?
            / 100.0
    } else {
        value
            .parse::<f64>()
            .map_err(|_| "filter amount must be a percentage or numeric factor".to_owned())?
    };
    if !factor.is_finite() || !(0.0..=maximum).contains(&factor) {
        return Err(format!("filter factor must be between 0 and {maximum}"));
    }
    Ok(factor)
}

fn qicut_css_parse_fraction(value: &str) -> Result<f64, String> {
    let value = value.trim();
    let amount = if let Some(percent) = value.strip_suffix('%') {
        percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "filter percentage must be numeric".to_owned())?
            / 100.0
    } else {
        value
            .parse::<f64>()
            .map_err(|_| "filter amount must be a percentage or number".to_owned())?
    };
    if !amount.is_finite() || !(0.0..=1.0).contains(&amount) {
        return Err("filter amount must be between 0 and 1 (0% and 100%)".to_owned());
    }
    Ok(amount)
}

fn qicut_parse_css_filter_animation_value(
    property: QiCutAnimatedProperty,
    value: &str,
) -> Result<f64, String> {
    match property {
        QiCutAnimatedProperty::MaskPosition
        | QiCutAnimatedProperty::MaskSize
        | QiCutAnimatedProperty::MaskRotationDeg
        | QiCutAnimatedProperty::MaskFeatherPercent
        | QiCutAnimatedProperty::MaskRadiusPercent => {
            Err("property is not a native CSS filter animation".to_owned())
        }
        QiCutAnimatedProperty::FilterBrightness => qicut_css_parse_factor(value, 4.0),
        QiCutAnimatedProperty::FilterContrast => qicut_css_parse_factor(value, 4.0),
        QiCutAnimatedProperty::FilterSaturation => qicut_css_parse_factor(value, 3.0),
        QiCutAnimatedProperty::FilterHueDeg => {
            let degrees = qicut_parse_css_angle(value)?;
            if degrees.abs() > 36_000.0 {
                return Err("hue angle must be within -36000..=36000 degrees".to_owned());
            }
            Ok(degrees)
        }
        QiCutAnimatedProperty::FilterGrayscale | QiCutAnimatedProperty::FilterInvert => {
            qicut_css_parse_fraction(value)
        }
        QiCutAnimatedProperty::FilterGlowPx => {
            let value = value.trim();
            let pixels = value.strip_suffix("px").map(str::trim).unwrap_or(value);
            let sigma_px = pixels
                .parse::<f64>()
                .map_err(|_| "expected a non-negative pixel length".to_owned())?;
            if !sigma_px.is_finite() || !(0.0..=64.0).contains(&sigma_px) {
                return Err("glow radius must be within 0..=64 px".to_owned());
            }
            Ok(sigma_px)
        }
        QiCutAnimatedProperty::FilterBlurPx => {
            let value = value.trim();
            let pixels = value.strip_suffix("px").map(str::trim).unwrap_or(value);
            let sigma_px = pixels
                .parse::<f64>()
                .map_err(|_| "expected a non-negative pixel length".to_owned())?;
            if !sigma_px.is_finite() || !(0.0..=64.0).contains(&sigma_px) {
                return Err("blur radius must be within 0..=64 px".to_owned());
            }
            Ok(sigma_px)
        }
        _ => Err("property is not a native CSS filter animation".to_owned()),
    }
}

fn qicut_parse_css_filter_effects(
    value: &str,
    declarations: &[(String, String)],
    element: &QiCutOpenFilmElement,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutEffect> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    let mut effects = Vec::new();
    for token in qicut_css_whitespace_tokens(value) {
        if token.to_ascii_lowercase().starts_with("url(")
            && token.to_ascii_lowercase().contains("openfilm-mask-stroke")
        {
            continue;
        }
        let Some((name, arguments)) = token.split_once('(') else {
            qicut_css_warning(
                diagnostics,
                element,
                "filter",
                "expected a supported CSS filter function",
            );
            continue;
        };
        let Some(arguments) = arguments.strip_suffix(')') else {
            qicut_css_warning(
                diagnostics,
                element,
                "filter",
                "filter function has no closing parenthesis",
            );
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let parsed = match name.as_str() {
            "blur" => qicut_css_resolve_filter_value(arguments, "--fx-blur", "0px", declarations)
                .and_then(|resolved| qicut_parse_css_length(&resolved))
                .and_then(|sigma_px| {
                    ((0.0..=64.0).contains(&sigma_px))
                        .then_some(QiCutEffect::GaussianBlur { sigma_px })
                        .ok_or_else(|| "blur radius must be within 0..=64 px".to_owned())
                }),
            "drop-shadow" => qicut_parse_css_drop_shadow(arguments, declarations),
            "brightness" => {
                qicut_css_resolve_filter_value(arguments, "--fx-brightness", "100%", declarations)
                    .and_then(|resolved| qicut_css_parse_factor(&resolved, 4.0))
                    .map(|factor| QiCutEffect::FilterBrightness { factor })
            }
            "contrast" => {
                qicut_css_resolve_filter_value(arguments, "--fx-contrast", "100%", declarations)
                    .and_then(|resolved| qicut_css_parse_factor(&resolved, 4.0))
                    .map(|factor| QiCutEffect::FilterContrast { factor })
            }
            "saturate" => {
                qicut_css_resolve_filter_value(arguments, "--fx-saturate", "100%", declarations)
                    .and_then(|resolved| qicut_css_parse_factor(&resolved, 3.0))
                    .map(|factor| QiCutEffect::FilterSaturation { factor })
            }
            "hue-rotate" => {
                qicut_css_resolve_filter_value(arguments, "--fx-hue", "0deg", declarations)
                    .and_then(|resolved| qicut_parse_css_angle(&resolved))
                    .and_then(|degrees| {
                        (-360.0..=360.0)
                            .contains(&degrees)
                            .then_some(QiCutEffect::Hue { degrees })
                            .ok_or_else(|| {
                                "hue rotation must be within -360..=360 degrees".to_owned()
                            })
                    })
            }
            "grayscale" => {
                qicut_css_resolve_filter_value(arguments, "--fx-grayscale", "0%", declarations)
                    .and_then(|resolved| qicut_css_parse_fraction(&resolved))
                    .map(|amount| QiCutEffect::FilterGrayscale { amount })
            }
            "invert" => {
                qicut_css_resolve_filter_value(arguments, "--fx-invert", "0%", declarations)
                    .and_then(|resolved| qicut_css_parse_fraction(&resolved))
                    .map(|amount| QiCutEffect::FilterInvert { amount })
            }
            _ => Err(format!(
                "CSS filter function {name} is not represented natively"
            )),
        };
        match parsed {
            Ok(effect) => effects.push(effect),
            Err(message) => qicut_css_warning(diagnostics, element, "filter", &message),
        }
    }
    effects
}

fn qicut_parse_css_blend_mode(value: &str) -> Option<QiCutBlendMode> {
    Some(match value.trim().to_ascii_lowercase().as_str() {
        "normal" => QiCutBlendMode::Normal,
        "multiply" => QiCutBlendMode::Multiply,
        "screen" => QiCutBlendMode::Screen,
        "overlay" => QiCutBlendMode::Overlay,
        "darken" => QiCutBlendMode::Darken,
        "lighten" => QiCutBlendMode::Lighten,
        "plus-lighter" => QiCutBlendMode::PlusLighter,
        "color-dodge" => QiCutBlendMode::ColorDodge,
        "color-burn" => QiCutBlendMode::ColorBurn,
        "soft-light" => QiCutBlendMode::SoftLight,
        "hard-light" => QiCutBlendMode::HardLight,
        "difference" => QiCutBlendMode::Difference,
        "exclusion" => QiCutBlendMode::Exclusion,
        "hue" => QiCutBlendMode::Hue,
        "saturation" => QiCutBlendMode::Saturation,
        "color" => QiCutBlendMode::Color,
        "luminosity" => QiCutBlendMode::Luminosity,
        _ => return None,
    })
}

fn qicut_parse_clip_visual(
    element: &QiCutOpenFilmElement,
    rules: &[QiCutCssRule],
    diagnostics: &mut Vec<QiCutDiagnostic>,
    fallback_dimensions: (u32, u32),
    source_width: Option<u32>,
    source_height: Option<u32>,
) -> QiCutClipVisual {
    let declarations = qicut_css_element_declarations(element, rules);
    let filter_value = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "filter")
        .map(|(_, value)| value.clone());
    let mut css_border_radius = None;
    let mut visual = QiCutClipVisual::default();
    for (property, value) in &declarations {
        match property.as_str() {
            "left" => match qicut_parse_css_length(value) {
                Ok(length) => visual.x_px = length,
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "top" => match qicut_parse_css_length(value) {
                Ok(length) => visual.y_px = length,
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "width" => match qicut_parse_css_dimension(value) {
                Ok(dimension) => visual.width_px = Some(dimension),
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "height" => match qicut_parse_css_dimension(value) {
                Ok(dimension) => visual.height_px = Some(dimension),
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "rotate" => match qicut_parse_css_rotation(value) {
                Ok(rotation) => visual.rotation_deg = rotation,
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "--fx-ax" | "--fx-ay" => match qicut_parse_css_length(value) {
                Ok(offset) if offset.abs() <= 65_536.0 => {
                    if property == "--fx-ax" {
                        visual.anchor.x_offset_px = offset;
                    } else {
                        visual.anchor.y_offset_px = offset;
                    }
                }
                Ok(_) => qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "transform anchor offset must be within -65536..=65536 px",
                ),
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "opacity" => match value.parse::<f64>() {
                Ok(opacity) if opacity.is_finite() && (0.0..=1.0).contains(&opacity) => {
                    visual.opacity = opacity
                }
                _ => qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "opacity must be between 0 and 1",
                ),
            },
            "object-fit" => {
                visual.fit = match value.as_str() {
                    "contain" => QiCutObjectFit::Contain,
                    "cover" => QiCutObjectFit::Cover,
                    "fill" => QiCutObjectFit::Fill,
                    _ => {
                        qicut_css_warning(
                            diagnostics,
                            element,
                            property,
                            "expected contain, cover, or fill",
                        );
                        visual.fit
                    }
                };
            }
            "clip-path" => match qicut_parse_css_crop(value) {
                Ok(crop) => visual.crop = crop,
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "border-radius" => css_border_radius = Some(value.clone()),
            "mix-blend-mode" => match qicut_parse_css_blend_mode(value) {
                Some(mode) => visual.blend_mode = mode,
                None => qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "expected a supported OpenFilm CSS blend mode",
                ),
            },
            "filter" => {}
            "--fx-blur" | "--fx-brightness" | "--fx-contrast" | "--fx-saturate"
            | "--fx-grayscale" | "--fx-invert" | "--fx-hue" | "--fx-glow" | "--fx-trim"
            | "--fx-z" | "--fx-rx" | "--fx-ry" => {}
            "position"
            | "display"
            | "animation"
            | "animation-name"
            | "animation-duration"
            | "animation-timing-function"
            | "animation-fill-mode"
            | "animation-delay"
            | "animation-iteration-count"
            | "animation-direction"
            | "animation-play-state" => {}
            "overflow" | "margin" | "padding" | "border" | "background" | "color" | "font"
            | "object-position" => {
                qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "this layout or presentation property is not represented in the native clip model",
                );
            }
            "transform" | "mask" => {
                qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "dynamic or compositing CSS requires a native QiCut rewrite",
                );
            }
            "mask-image" | "mask-composite" | "-webkit-mask-image" | "-webkit-mask-composite" => {}
            _ => qicut_css_warning(
                diagnostics,
                element,
                property,
                "property is outside the supported static media style subset",
            ),
        }
    }
    let mask_box = qicut_openfilm_visual_dimensions(
        &visual,
        fallback_dimensions.0,
        fallback_dimensions.1,
        source_width,
        source_height,
    );
    match qicut_mask_from_css_declarations(&declarations, filter_value.as_deref(), mask_box) {
        Ok(mask) => {
            if let Some(mask) = mask {
                visual.mask = mask.mask;
                visual.mask_fade = mask.fade;
                visual.mask_stroke = mask.stroke;
            }
        }
        Err(message) => qicut_css_warning(diagnostics, element, "mask-image", &message),
    }
    if let Some(value) = css_border_radius {
        match qicut_parse_css_uniform_border_radius(&value, mask_box, fallback_dimensions) {
            Ok(Some(radius_mask)) => {
                match qicut_merge_css_border_radius(&mut visual.mask, radius_mask) {
                    Ok(()) => {}
                    Err(()) => qicut_css_warning(
                        diagnostics,
                        element,
                        "border-radius",
                        "rounded corners cannot be combined with a separate geometric mask in the native mask model",
                    ),
                }
            }
            Ok(None) => {}
            Err(message) => qicut_css_warning(diagnostics, element, "border-radius", &message),
        }
    }
    if let Some(filter_value) = filter_value {
        visual.effects.extend(qicut_parse_css_filter_effects(
            &filter_value,
            &declarations,
            element,
            diagnostics,
        ));
    }
    visual
}

fn qicut_mask_from_css_declarations(
    declarations: &[(String, String)],
    filter: Option<&str>,
    dimensions: (u32, u32),
) -> Result<Option<qicut_openfilm_mask::QiCutOpenFilmMask>, String> {
    let image = qicut_page_css_value(declarations, "mask-image")
        .or_else(|| qicut_page_css_value(declarations, "-webkit-mask-image"));
    let composite = qicut_page_css_value(declarations, "mask-composite")
        .or_else(|| qicut_page_css_value(declarations, "-webkit-mask-composite"));
    qicut_parse_openfilm_mask_css(image, composite, filter, dimensions.0, dimensions.1)
}

fn qicut_css_element_declarations(
    element: &QiCutOpenFilmElement,
    rules: &[QiCutCssRule],
) -> Vec<(String, String)> {
    let mut matching_rules = Vec::new();
    for (order, rule) in rules.iter().enumerate() {
        if qicut_css_selector_matches(&rule.selector, element) {
            matching_rules.push((
                qicut_css_specificity(&rule.selector),
                order,
                &rule.declarations,
            ));
        }
    }
    matching_rules.sort_by_key(|(specificity, order, _)| (*specificity, *order));
    let mut declarations = matching_rules
        .into_iter()
        .flat_map(|(_, _, declarations)| declarations.iter().cloned())
        .collect::<Vec<_>>();
    if let Some(inline) = element.attrs.get("style") {
        declarations.extend(qicut_parse_css_declarations(inline));
    }
    declarations
}

fn qicut_parse_css_crop(value: &str) -> Result<QiCutCrop, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok(QiCutCrop::default());
    }
    if value.len() < 7
        || !value
            .get(..6)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("inset("))
        || !value.ends_with(')')
    {
        return Err("only static rectangular clip-path inset() crops are supported".to_owned());
    }
    let values = &value[6..value.len() - 1];
    if values.to_ascii_lowercase().contains("round") {
        return Err("rounded inset crop corners are not supported yet".to_owned());
    }
    let parse_percent = |token: &str| -> Result<f64, String> {
        let token = token.trim();
        let number = if token == "0" || token.eq_ignore_ascii_case("0px") {
            0.0
        } else if let Some(percent) = token.strip_suffix('%') {
            percent
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("invalid crop inset: {token}"))?
        } else {
            return Err(format!("crop inset must use percentages: {token}"));
        };
        if !number.is_finite() || !(-100.0..=100.0).contains(&number) {
            return Err("crop inset percentages must be between -100 and 100".to_owned());
        }
        Ok(number)
    };
    let parts = values.split_ascii_whitespace().collect::<Vec<_>>();
    if !(1..=4).contains(&parts.len()) {
        return Err("inset() needs one to four edge values".to_owned());
    }
    let parsed = parts
        .iter()
        .map(|part| parse_percent(part))
        .collect::<Result<Vec<_>, _>>()?;
    let (top, right, bottom, left) = match parsed.as_slice() {
        [top] => (*top, *top, *top, *top),
        [top, right] => (*top, *right, *top, *right),
        [top, right, bottom] => (*top, *right, *bottom, *right),
        [top, right, bottom, left] => (*top, *right, *bottom, *left),
        _ => return Err("inset() needs one to four edge values".to_owned()),
    };
    Ok(QiCutCrop {
        top_percent: top,
        right_percent: right,
        bottom_percent: bottom,
        left_percent: left,
    })
}

fn qicut_css_selector_matches(selector: &str, element: &QiCutOpenFilmElement) -> bool {
    if selector == "*" {
        return true;
    }
    let bytes = selector.as_bytes();
    let tag_end = bytes
        .iter()
        .position(|character| matches!(character, b'.' | b'#'))
        .unwrap_or(bytes.len());
    if tag_end > 0 && !selector[..tag_end].eq_ignore_ascii_case(&element.tag) {
        return false;
    }
    let mut index = tag_end;
    while index < bytes.len() {
        let kind = bytes[index];
        index += 1;
        let start = index;
        while index < bytes.len() && !matches!(bytes[index], b'.' | b'#') {
            index += 1;
        }
        if start == index {
            return false;
        }
        let value = &selector[start..index];
        let matches = match kind {
            b'.' => element.attrs.get("class").is_some_and(|classes| {
                classes
                    .split_ascii_whitespace()
                    .any(|candidate| candidate == value)
            }),
            b'#' => element
                .attrs
                .get("id")
                .is_some_and(|candidate| candidate == value),
            _ => false,
        };
        if !matches {
            return false;
        }
    }
    true
}

fn qicut_css_specificity(selector: &str) -> (u8, u8, u8) {
    let bytes = selector.as_bytes();
    let mut index = bytes
        .iter()
        .position(|character| matches!(character, b'.' | b'#'))
        .unwrap_or(bytes.len());
    let tag = u8::from(index > 0 && &selector[..index] != "*");
    let mut ids = 0_u8;
    let mut classes = 0_u8;
    while index < bytes.len() {
        let kind = bytes[index];
        index += 1;
        while index < bytes.len() && !matches!(bytes[index], b'.' | b'#') {
            index += 1;
        }
        match kind {
            b'.' => classes = classes.saturating_add(1),
            b'#' => ids = ids.saturating_add(1),
            _ => {}
        }
    }
    (ids, classes, tag)
}

fn qicut_css_warning(
    diagnostics: &mut Vec<QiCutDiagnostic>,
    element: &QiCutOpenFilmElement,
    property: &str,
    message: &str,
) {
    qicut_push_diagnostic(
        diagnostics,
        "css_property_not_imported",
        element.line,
        format!("CSS {property}: {message} on <{}>.", element.tag),
    );
}

fn qicut_parse_css_length(value: &str) -> Result<f64, String> {
    let raw = value.trim();
    let number = raw.strip_suffix("px").unwrap_or(raw).trim();
    if raw.ends_with('%') || raw.ends_with("vw") || raw.ends_with("vh") {
        return Err("relative CSS lengths require a native layout conversion".to_owned());
    }
    let length = number
        .parse::<f64>()
        .map_err(|_| "expected a pixel value".to_owned())?;
    if !length.is_finite() || length.abs() > 65_536.0 {
        return Err("length is outside the supported range".to_owned());
    }
    Ok(length)
}

fn qicut_parse_css_dimension(value: &str) -> Result<u32, String> {
    let dimension = qicut_parse_css_length(value)?;
    if !(1.0..=16_384.0).contains(&dimension) {
        return Err("dimension must be between 1 and 16384 px".to_owned());
    }
    Ok(dimension.round() as u32)
}

fn qicut_parse_css_rotation(value: &str) -> Result<f64, String> {
    let raw = value.trim();
    let degrees = raw
        .strip_suffix("deg")
        .ok_or_else(|| "rotation must use degrees".to_owned())?
        .trim()
        .parse::<f64>()
        .map_err(|_| "rotation must be a number of degrees".to_owned())?;
    if !degrees.is_finite() || degrees.abs() > 36_000.0 {
        return Err("rotation is outside the supported range".to_owned());
    }
    Ok(degrees)
}

fn qicut_parse_css_angle(value: &str) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    let (number, multiplier) = if let Some(number) = value.strip_suffix("deg") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("grad") {
        (number, 0.9)
    } else if let Some(number) = value.strip_suffix("turn") {
        (number, 360.0)
    } else if let Some(number) = value.strip_suffix("rad") {
        (number, 180.0 / std::f64::consts::PI)
    } else if value == "0" {
        return Ok(0.0);
    } else {
        return Err("angle must use deg, grad, rad, turn, or unitless zero".to_owned());
    };
    let degrees = number
        .trim()
        .parse::<f64>()
        .map_err(|_| "angle must be numeric".to_owned())?
        * multiplier;
    if !degrees.is_finite() || degrees.abs() > 36_000.0 {
        return Err("angle is outside the supported ±36000 degree range".to_owned());
    }
    Ok(degrees)
}

fn qicut_parse_audio_gain(attrs: &HashMap<String, String>) -> Result<f64, String> {
    if attrs.contains_key("muted") {
        return Ok(0.0);
    }
    let gain = attrs.get("volume").map_or(Ok(1.0), |value| {
        value
            .parse::<f64>()
            .map_err(|_| "volume must be numeric".to_owned())
    })?;
    if !gain.is_finite() || !(0.0..=100.0).contains(&gain) {
        return Err("volume must be between 0 and 100".to_owned());
    }
    Ok(gain)
}

fn qicut_parse_openfilm_clip_fades(
    raw_overrides: &str,
    clip_duration_us: u64,
    line: u64,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> (u64, u64) {
    if raw_overrides.len() > QICUT_OPENFILM_MAX_OVERRIDES_BYTES {
        qicut_push_diagnostic(
            diagnostics,
            "openfilm_overrides_too_large",
            line,
            "Studio overrides exceed QiCut's 1 MiB static import limit and were not converted.",
        );
        return (0, 0);
    }
    let overrides: Value = match serde_json::from_str(raw_overrides) {
        Ok(value) => value,
        Err(error) => {
            qicut_push_diagnostic(
                diagnostics,
                "invalid_openfilm_overrides_json",
                line,
                format!("Studio overrides are not valid JSON: {error}"),
            );
            return (0, 0);
        }
    };
    let Some(entries) = overrides.as_array() else {
        qicut_push_diagnostic(
            diagnostics,
            "invalid_openfilm_overrides_shape",
            line,
            "Studio overrides must be a JSON list.",
        );
        return (0, 0);
    };

    let mut clip_entry_seen = false;
    let mut clip_fade = None;
    for (entry_index, entry) in entries.iter().enumerate() {
        let Some(entry) = entry.as_object() else {
            qicut_push_diagnostic(
                diagnostics,
                "invalid_openfilm_override_entry",
                line,
                format!("Studio override {entry_index} is not an object and was skipped."),
            );
            continue;
        };
        if entry.contains_key("at") {
            qicut_push_diagnostic(
                diagnostics,
                "unsupported_selector_override",
                line,
                format!(
                    "Studio selector override {entry_index} needs a page DOM and was not converted."
                ),
            );
            continue;
        }
        if clip_entry_seen {
            qicut_push_diagnostic(
                diagnostics,
                "duplicate_clip_override",
                line,
                "OpenFilm allows at most one clip-level override; later entries were skipped.",
            );
            continue;
        }
        clip_entry_seen = true;
        for field in entry.keys().filter(|field| field.as_str() != "fade") {
            qicut_push_diagnostic(
                diagnostics,
                "unsupported_clip_override_field",
                line,
                format!("Clip-level Studio override field `{field}` was not converted."),
            );
        }
        let Some(fade) = entry.get("fade") else {
            qicut_push_diagnostic(
                diagnostics,
                "missing_clip_fade_override",
                line,
                "An OpenFilm clip-level override without `at` must contain its fade pair.",
            );
            continue;
        };
        let Some(values) = fade.as_array().filter(|values| values.len() == 2) else {
            qicut_push_diagnostic(
                diagnostics,
                "invalid_clip_fade_override",
                line,
                "OpenFilm clip fade must be a two-number [in, out] array of seconds.",
            );
            continue;
        };
        let parse_time = |value: &Value| {
            value
                .as_number()
                .map(ToString::to_string)
                .ok_or_else(|| "fade values must be finite numbers".to_owned())
                .and_then(|seconds| qicut_parse_seconds(&seconds))
        };
        let parsed = parse_time(&values[0]).and_then(|fade_in_us| {
            parse_time(&values[1]).map(|fade_out_us| (fade_in_us, fade_out_us))
        });
        match parsed {
            Ok((fade_in_us, fade_out_us)) => {
                if fade_in_us
                    .checked_add(fade_out_us)
                    .is_none_or(|fade_total| fade_total > clip_duration_us)
                {
                    qicut_push_diagnostic(
                        diagnostics,
                        "clip_fade_exceeds_duration",
                        line,
                        "OpenFilm fade-in and fade-out must fit inside the clip's timeline duration; the invalid fade was skipped.",
                    );
                } else {
                    clip_fade = Some((fade_in_us, fade_out_us));
                }
            }
            Err(message) => qicut_push_diagnostic(
                diagnostics,
                "invalid_clip_fade_override",
                line,
                format!("OpenFilm clip fade could not be converted: {message}."),
            ),
        }
    }
    clip_fade.unwrap_or((0, 0))
}

fn qicut_parse_media_range(
    source: &str,
    media_duration_us: Option<u64>,
    is_image: bool,
) -> Result<(u64, u64), String> {
    let fragment = source.split_once('#').map(|(_, fragment)| fragment);
    let time_fragment = match fragment {
        Some(fragment) => fragment
            .split('&')
            .find_map(|part| part.strip_prefix("t="))
            .ok_or_else(|| "only OpenFilm #t=in,out media fragments are supported".to_owned())?,
        None if is_image => {
            return Err("still images require an explicit #t=0,length duration".to_owned());
        }
        None => {
            return media_duration_us
                .map(|duration| (0, duration))
                .ok_or_else(|| "media duration is unknown; add a #t=in,out fragment".to_owned());
        }
    };
    let mut values = time_fragment.split(',');
    let source_in_us = qicut_parse_seconds(values.next().unwrap_or_default())?;
    let source_out_us = match values.next() {
        Some(value) if !value.is_empty() => qicut_parse_seconds(value)?,
        _ => media_duration_us.ok_or_else(|| {
            "media fragment has no out point and the source duration is unknown".to_owned()
        })?,
    };
    if values.next().is_some() || source_out_us <= source_in_us {
        return Err("media fragment must have an in point and an out point after it".to_owned());
    }
    if media_duration_us.is_some_and(|duration| source_out_us > duration) {
        return Err("media fragment out point exceeds the source duration".to_owned());
    }
    Ok((source_in_us, source_out_us))
}

fn qicut_parse_seconds(value: &str) -> Result<u64, String> {
    let seconds = value
        .trim()
        .parse::<f64>()
        .map_err(|_| "time must be a non-negative number of seconds".to_owned())?;
    if !seconds.is_finite() || seconds < 0.0 || seconds > (u64::MAX / 1_000_000) as f64 {
        return Err("time is outside the supported range".to_owned());
    }
    let milliseconds = (seconds * 1_000.0).round();
    if milliseconds > (u64::MAX / 1_000) as f64 {
        return Err("time is outside the supported range".to_owned());
    }
    (milliseconds as u64)
        .checked_mul(1_000)
        .ok_or_else(|| "time is outside the supported range".to_owned())
}

fn qicut_parse_rate(value: &str) -> Result<QiCutRational, String> {
    let speed = value
        .trim()
        .parse::<f64>()
        .map_err(|_| "speed must be a number between 0.1 and 100".to_owned())?;
    if !speed.is_finite() || !(0.1..=100.0).contains(&speed) {
        return Err("speed must be between 0.1 and 100".to_owned());
    }
    let scaled = (speed * 1_000_000.0).round() as u32;
    let divisor = qicut_gcd(scaled, 1_000_000);
    Ok(QiCutRational {
        numerator: scaled / divisor,
        denominator: 1_000_000 / divisor,
    })
}

fn qicut_gcd(mut left: u32, mut right: u32) -> u32 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left.max(1)
}

fn qicut_resolve_openfilm_media(root: &Path, source: &str) -> Result<(String, PathBuf), String> {
    let path_part = source
        .split_once('#')
        .map_or(source, |(path, _)| path)
        .split_once('?')
        .map_or_else(
            || source.split_once('#').map_or(source, |(path, _)| path),
            |(path, _)| path,
        );
    let decoded = qicut_percent_decode(path_part)?;
    let relative = Path::new(&decoded);
    if decoded.is_empty()
        || decoded.contains(':')
        || decoded.contains('\\')
        || relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("media source must be a safe project-relative local path".to_owned());
    }
    let candidate = root.join(relative);
    let canonical = fs::canonicalize(&candidate)
        .map_err(|_| format!("media file does not exist: {decoded}"))?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(
            "media source resolves outside the OpenFilm project or is not a file".to_owned(),
        );
    }
    let relative_path = canonical
        .strip_prefix(root)
        .map_err(|_| "media source resolves outside the OpenFilm project".to_owned())?
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Ok((relative_path, canonical))
}

fn qicut_percent_decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err("media source contains an incomplete percent escape".to_owned());
            }
            let high = qicut_hex(bytes[index + 1])
                .ok_or_else(|| "media source contains an invalid percent escape".to_owned())?;
            let low = qicut_hex(bytes[index + 2])
                .ok_or_else(|| "media source contains an invalid percent escape".to_owned())?;
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| "media source path is not valid UTF-8".to_owned())
}

fn qicut_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn qicut_unique_id(prefix: &str, raw: &str, used: &mut BTreeSet<String>) -> String {
    let normalized = raw
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '_' | '-') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    let base = if normalized.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix}_{normalized}")
    };
    let mut candidate = base.clone();
    let mut suffix = 2_u32;
    while !used.insert(candidate.clone()) {
        candidate = format!("{base}_{suffix}");
        suffix += 1;
    }
    candidate
}

fn qicut_push_diagnostic(
    diagnostics: &mut Vec<QiCutDiagnostic>,
    code: &str,
    line: u64,
    message: impl Into<String>,
) {
    diagnostics.push(QiCutDiagnostic {
        code: code.to_owned(),
        path: format!("film.html:{line}"),
        message: message.into(),
    });
}
