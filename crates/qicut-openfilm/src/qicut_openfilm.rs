//! OpenFilm film.html migration into a native QiCut sequence.
//!
//! This importer intentionally never executes source scripts or page iframes. It converts the
//! interoperable timeline subset (media elements, timing, basic geometry, supported visual
//! keyframes, track state, and audio gain) and returns explicit diagnostics for web-only behavior
//! that needs a native rewrite.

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
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAsset, QiCutAssetKind, QiCutBezierCurve,
    QiCutBlendMode, QiCutClip, QiCutClipSource, QiCutClipVisual, QiCutCrop, QiCutDiagnostic,
    QiCutEasing, QiCutEffect, QiCutKeyframe, QiCutObjectFit, QiCutProject, QiCutRational,
    QiCutTrack, QiCutTrackKind, QiCutValue, qicut_parse_webvtt,
};
use serde_json::Value;
use thiserror::Error;

const QICUT_OPENFILM_MAX_BYTES: u64 = 16 * 1024 * 1024;
const QICUT_OPENFILM_MAX_CSS_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_MAX_OVERRIDES_BYTES: usize = 1024 * 1024;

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
    section_stack: Vec<usize>,
    element_stack: Vec<String>,
    style_text: String,
    raw_text_target: Option<QiCutRawTextTarget>,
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
struct QiCutCssKeyframes {
    name: String,
    tracks: Vec<QiCutCssPropertyKeyframes>,
}

#[derive(Clone, Copy)]
struct QiCutCssAnimationTiming {
    easing: QiCutEasing,
    bezier: Option<QiCutBezierCurve>,
}

struct QiCutCssAnimationContext<'a> {
    keyframes: &'a [QiCutCssKeyframes],
    clip_duration_us: u64,
    base_dimensions: (u32, u32),
    base_visual: &'a QiCutClipVisual,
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
        let mut scan = qicut_scan_openfilm_html(&html);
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
        let sequence = project
            .sequences
            .first_mut()
            .expect("QiCutProject::empty always creates a main sequence");
        sequence.width = scan.width.unwrap_or(1920);
        sequence.height = scan.height.unwrap_or(1080);
        sequence.tracks.clear();

        let mut assets = Vec::<QiCutAsset>::new();
        let mut asset_indices = HashMap::<String, usize>::new();
        let mut media_infos = HashMap::<String, QiCutMediaInfo>::new();
        let mut used_ids = BTreeSet::new();
        used_ids.insert(project.project_id.clone());
        used_ids.insert(sequence.id.clone());
        let mut imported_clip_count = 0_usize;
        let mut skipped_element_count = 0_usize;

        for element in scan.elements.clone() {
            let Some(section_index) = element.section_index else {
                skipped_element_count += 1;
                continue;
            };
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
            let visual = if asset_kind == QiCutAssetKind::Audio {
                QiCutClipVisual::default()
            } else {
                qicut_parse_clip_visual(&element, &css_rules, &mut scan.diagnostics)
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
            if asset_kind != QiCutAssetKind::Audio && parsed_fades != (0, 0) {
                qicut_push_diagnostic(
                    &mut scan.diagnostics,
                    "visual_fade_not_imported",
                    element.line,
                    "The clip-level fade is applied to available audio; its picture-opacity envelope is not yet represented by QiCut.",
                );
            }
            let base_visual_dimensions = qicut_openfilm_visual_dimensions(
                &visual,
                sequence.width,
                sequence.height,
                info.video_streams.first().and_then(|stream| stream.width),
                info.video_streams.first().and_then(|stream| stream.height),
            );
            let animations = if asset_kind == QiCutAssetKind::Audio {
                Vec::new()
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
                audio_fade_in_us,
                audio_fade_out_us,
                audio_fade_origin_duration_us: if audio_fade_in_us > 0 || audio_fade_out_us > 0 {
                    clip_duration_us
                } else {
                    0
                },
                audio_fade_offset_us: 0,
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
                let mut captions = match qicut_parse_webvtt(&webvtt) {
                    Ok(captions) => captions,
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
                for (cue_index, cue) in captions.iter_mut().enumerate() {
                    cue.id = qicut_unique_id(
                        "caption",
                        &format!("{section_index}_{caption_index}_{cue_index}"),
                        &mut used_ids,
                    );
                }
                let id = qicut_unique_id(
                    "track",
                    &format!("{section_index}_captions_{caption_index}"),
                    &mut used_ids,
                );
                sequence.tracks.push(QiCutTrack {
                    id,
                    name: format!("{base_name} · Captions"),
                    kind: QiCutTrackKind::Captions,
                    enabled: !hidden,
                    muted,
                    locked,
                    clips: Vec::new(),
                    captions,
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
}

impl TokenSink for QiCutOpenFilmTokenSink {
    type Handle = ();

    fn process_token(&self, token: Token, line_number: u64) -> TokenSinkResult<Self::Handle> {
        let mut scan = self.scan.borrow_mut();
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name = tag.name.to_string();
                let attrs = qicut_html_attributes(&tag);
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
                    if section_index.is_none() {
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "media_outside_track",
                            line_number,
                            format!(
                                "<{name}> is outside an OpenFilm <section> and was not imported."
                            ),
                        );
                    } else {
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
                    return TokenSinkResult::RawData(states::ScriptData);
                }
                if !tag.self_closing && !qicut_is_html_void(&name) {
                    scan.element_stack.push(name);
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
                }
            }
            Token::CharacterTokens(text) => match scan.raw_text_target {
                Some(QiCutRawTextTarget::Style) => scan.style_text.push_str(&text),
                Some(QiCutRawTextTarget::Script) | None => {}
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

fn qicut_scan_openfilm_html(html: &str) -> QiCutOpenFilmScan {
    let sink = QiCutOpenFilmTokenSink {
        scan: RefCell::new(QiCutOpenFilmScan::default()),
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
                        "CSS selector {selector} does not target an imported media clip; its styles were not converted."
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
            output.push(b' ');
            index += 2;
            while index < bytes.len() {
                if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    index += 2;
                    break;
                }
                if matches!(bytes[index], b'\n' | b'\r') {
                    output.push(bytes[index]);
                }
                index += 1;
            }
        } else {
            output.push(byte);
            index += 1;
        }
    }
    String::from_utf8(output).expect("copying UTF-8 bytes preserves valid text")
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
        let mut tracks = Vec::<QiCutCssPropertyKeyframes>::new();
        let mut invalid_properties = Vec::<QiCutAnimatedProperty>::new();
        for (selectors, declarations) in qicut_css_blocks(body) {
            let declarations = qicut_parse_css_declarations(declarations);
            for (property, _) in declarations.iter().filter(|(property, _)| {
                !matches!(
                    property.as_str(),
                    "translate"
                        | "scale"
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
        if !tracks.is_empty() {
            parsed_keyframes.push(QiCutCssKeyframes {
                name: name.to_owned(),
                tracks,
            });
        }
    }
    parsed_keyframes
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
    if value == "linear" {
        return Some(QiCutCssAnimationTiming {
            easing: QiCutEasing::Linear,
            bezier: None,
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
) -> Vec<QiCutAnimationTrack> {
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
        return Vec::new();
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
    tracks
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
                    Ok((name, duration, delay, easing, fill)) => {
                        animation_name = Some(name);
                        duration_us = Some(duration);
                        delay_us = Some(delay);
                        timing = Some(easing);
                        fill_mode = Some(fill);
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
                        "animation timing must be linear, ease, ease-in/out/in-out, or a bounded cubic-bezier".to_owned(),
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
                if value.trim().parse::<f64>().ok() != Some(1.0) {
                    unsupported = Some("only one animation iteration is converted".to_owned());
                }
            }
            "animation-direction" => {
                has_animation = true;
                if !value.trim().eq_ignore_ascii_case("normal") {
                    unsupported = Some("only normal animation direction is converted".to_owned());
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
    let animation_end_us = delay_us.checked_add(duration_us);
    if animation_end_us.is_none_or(|end| end > context.clip_duration_us) {
        unsupported.get_or_insert_with(|| {
            "animation delay plus duration exceeds the media clip duration".to_owned()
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
    let mut converted_tracks = Vec::new();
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
        let mut converted = Vec::with_capacity(frames.len());
        for frame in &frames {
            let at_us =
                delay_us.saturating_add((frame.progress * duration_us as f64).round() as u64);
            if converted
                .last()
                .is_some_and(|last: &QiCutKeyframe| last.at_us >= at_us)
            {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "keyframe offsets collapse at the media clip time resolution",
                );
                converted.clear();
                break;
            }
            let value = match (css_track.property, &frame.value) {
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
                        converted.clear();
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
                        converted.clear();
                        break;
                    }
                    QiCutValue::Vector2 { x, y }
                }
                (_, value) => value.clone(),
            };
            converted.push(QiCutKeyframe {
                at_us,
                value,
                easing: timing.easing,
                bezier: timing.bezier,
            });
        }
        if converted.len() >= 2 {
            converted_tracks.push(QiCutAnimationTrack {
                property: css_track.property,
                keyframes: converted,
            });
        }
    }
    converted_tracks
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
) -> Result<(String, u64, u64, QiCutCssAnimationTiming, String), String> {
    let mut name = None;
    let mut duration = None;
    let mut delay = None;
    let mut timing = None;
    let mut fill = None;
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
        } else if token.eq_ignore_ascii_case("normal") || token.eq_ignore_ascii_case("running") {
        } else if token.eq_ignore_ascii_case("infinite")
            || token.eq_ignore_ascii_case("alternate")
            || token.eq_ignore_ascii_case("alternate-reverse")
            || token.eq_ignore_ascii_case("reverse")
            || token.eq_ignore_ascii_case("paused")
        {
            return Err(
                "only one normal-direction, running animation iteration is converted".to_owned(),
            );
        } else if token.parse::<f64>().is_ok() {
            if token.parse::<f64>().ok() != Some(1.0) {
                return Err("only one animation iteration is converted".to_owned());
            }
        } else if token.to_ascii_lowercase().starts_with("steps(") {
            return Err(
                "steps() animation timing is not represented by native keyframes".to_owned(),
            );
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
    Ok((
        name,
        duration,
        delay.unwrap_or(0),
        timing,
        fill.unwrap_or_else(|| "none".to_owned()),
    ))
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

fn qicut_parse_css_glow(
    arguments: &str,
    declarations: &[(String, String)],
) -> Result<QiCutEffect, String> {
    let tokens = qicut_css_whitespace_tokens(arguments);
    if tokens.len() != 4
        || qicut_parse_css_length(tokens[0])? != 0.0
        || qicut_parse_css_length(tokens[1])? != 0.0
    {
        return Err("only centered OpenFilm white drop-shadow glow is supported".to_owned());
    }
    let sigma_px = qicut_css_resolve_filter_value(tokens[2], "--fx-glow", "0px", declarations)
        .and_then(|value| qicut_parse_css_length(&value))?;
    let color = tokens[3]
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if !matches!(
        color.as_str(),
        "rgb(255255255/0.85)" | "rgba(255,255,255,0.85)"
    ) {
        return Err("OpenFilm glow must use its white 85% shadow color".to_owned());
    }
    if !(0.0..=64.0).contains(&sigma_px) {
        return Err("OpenFilm glow radius must be within 0..=64 px".to_owned());
    }
    Ok(QiCutEffect::CssGlow { sigma_px })
}

fn qicut_parse_css_filter_animation_value(
    property: QiCutAnimatedProperty,
    value: &str,
) -> Result<f64, String> {
    match property {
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
            "drop-shadow" => qicut_parse_css_glow(arguments, declarations),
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
) -> QiCutClipVisual {
    let declarations = qicut_css_element_declarations(element, rules);
    let filter_value = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "filter")
        .map(|(_, value)| value.clone());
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
            "overflow" | "margin" | "padding" | "border" | "border-radius" | "background"
            | "color" | "font" | "object-position" => {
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
            _ => qicut_css_warning(
                diagnostics,
                element,
                property,
                "property is outside the supported static media style subset",
            ),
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
