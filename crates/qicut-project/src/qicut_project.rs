//! QiCut's versioned, browser-free video project model.
//!
//! This crate owns versioned project data, validation, and bounded static color-transform import.
//! It performs no project filesystem, UI, or media-frame rendering work.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod qicut_canvas;
pub use qicut_canvas::*;
#[path = "qicut_color_transform.rs"]
mod qicut_color_transform;
pub use qicut_color_transform::qicut_convert_ctf_lut_to_cube;
#[path = "QiCutCaptionStyle.rs"]
mod qicut_caption_style;
pub use qicut_caption_style::{
    QICUT_CAPTION_VISUAL_STYLE_MARKER, QiCutCaptionVisualStyle,
    qicut_caption_visual_style_from_styles, qicut_update_caption_visual_styles,
};

pub const QICUT_PRODUCT_MARKER: &str = "QiCut";
pub const QICUT_FORMAT_ID: &str = "qicut.project";
pub const QICUT_SCHEMA_VERSION: u32 = 1;
pub const QICUT_REVIEW_REPLY_LIMIT: usize = 1_000;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutProject {
    pub format_id: String,
    pub schema_version: u32,
    pub project_id: String,
    pub name: String,
    pub revision: u64,
    pub assets: Vec<QiCutAsset>,
    /// Imported, validated 3D color lookup tables stored under the project media folder.
    #[serde(default)]
    pub luts: Vec<QiCutLut>,
    pub sequences: Vec<QiCutSequence>,
    pub compositions: Vec<QiCutComposition>,
    /// Native project boards for notes, media, groups, generation briefs, and editing order.
    #[serde(default = "qicut_default_canvas_boards")]
    pub canvases: Vec<QiCutCanvasBoard>,
    /// Persistent review notes anchored to a sequence and optional frame region.
    #[serde(default)]
    pub review_annotations: Vec<QiCutReviewAnnotation>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutAsset {
    pub id: String,
    pub relative_path: String,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
    /// Optional origin and license metadata retained when a library/provider asset is taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<QiCutAssetProvenance>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutAssetProvenance {
    pub source: String,
    pub license: Option<String>,
    pub attribution: Option<String>,
    /// Structured prompt, provider, model, and generation options for AI-created media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<QiCutAssetGeneration>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutAssetGeneration {
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parameters: std::collections::BTreeMap<String, String>,
}

impl QiCutAssetGeneration {
    pub fn validate(&self) -> Result<(), String> {
        if self.provider.trim().is_empty()
            || self.provider.chars().count() > 128
            || self.provider.chars().any(char::is_control)
        {
            return Err("generation provider must contain 1-128 printable characters".to_owned());
        }
        if self.model.as_ref().is_some_and(|model| {
            model.trim().is_empty()
                || model.chars().count() > 256
                || model.chars().any(char::is_control)
        }) {
            return Err("generation model must contain 1-256 printable characters".to_owned());
        }
        if self.prompt.as_ref().is_some_and(|prompt| {
            prompt.trim().is_empty()
                || prompt.chars().count() > 8192
                || prompt.chars().any(|character| {
                    character.is_control() && !matches!(character, '\n' | '\r' | '\t')
                })
        }) {
            return Err("generation prompt must contain 1-8192 characters".to_owned());
        }
        if self.parameters.len() > 32
            || self.parameters.iter().any(|(name, value)| {
                name.trim().is_empty()
                    || name.len() > 64
                    || !name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                    || value.chars().count() > 8192
                    || value.chars().any(|character| {
                        character.is_control() && !matches!(character, '\n' | '\r' | '\t')
                    })
            })
        {
            return Err(
                "generation parameters must have at most 32 bounded, printable entries".to_owned(),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutLut {
    pub id: String,
    pub title: Option<String>,
    /// Original import format; absent in older manifests or text-only registrations.
    #[serde(default)]
    pub source_format: Option<QiCutLutSourceFormat>,
    /// QiCut-managed `.cube` file, relative to the project manifest.
    pub relative_path: String,
    pub size: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutLutSourceFormat {
    Cube,
    Ctf,
    Clf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QiCutCubeLutMetadata {
    pub title: Option<String>,
    pub size: u32,
}

const QICUT_CUBE_LUT_MAX_BYTES: usize = 128 * 1024 * 1024;
const QICUT_CUBE_LUT_MAX_EDGE: u32 = 129;

/// Validate a bounded 3D `.cube` LUT and return its title and edge size.
/// 1D LUTs, unknown directives, incomplete tables, and non-finite values are rejected.
pub fn qicut_parse_cube_lut(input: &str) -> Result<QiCutCubeLutMetadata, String> {
    if input.len() > QICUT_CUBE_LUT_MAX_BYTES {
        return Err(format!(
            "3D LUT exceeds the {} byte limit",
            QICUT_CUBE_LUT_MAX_BYTES
        ));
    }
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut title = None;
    let mut size = None;
    let mut domain_min = [0.0_f64; 3];
    let mut domain_max = [1.0_f64; 3];
    let mut domain_min_seen = false;
    let mut domain_max_seen = false;
    let mut entries = 0_u32;
    let mut reading_entries = false;

    for (line_index, raw_line) in input.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.split_whitespace();
        let directive = words.next().unwrap_or_default();
        match directive.to_ascii_uppercase().as_str() {
            "TITLE" => {
                let value = line[directive.len()..].trim();
                let Some(value) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
                    return Err(format!(
                        "3D LUT line {} has an invalid TITLE directive",
                        line_index + 1
                    ));
                };
                if value.is_empty() || value.chars().count() > 128 || value.contains('\0') {
                    return Err("3D LUT title must contain 1-128 characters".to_owned());
                }
                if title.replace(value.to_owned()).is_some() {
                    return Err("3D LUT may contain only one TITLE directive".to_owned());
                }
            }
            "LUT_1D_SIZE" => {
                return Err("Only 3D .cube LUTs are supported".to_owned());
            }
            "LUT_3D_SIZE" => {
                if reading_entries || size.is_some() {
                    return Err(format!(
                        "3D LUT line {} has a duplicate or late LUT_3D_SIZE directive",
                        line_index + 1
                    ));
                }
                let value = words
                    .next()
                    .and_then(|value| value.parse::<u32>().ok())
                    .ok_or_else(|| {
                        format!("3D LUT line {} has an invalid edge size", line_index + 1)
                    })?;
                if words.next().is_some() || !(2..=QICUT_CUBE_LUT_MAX_EDGE).contains(&value) {
                    return Err(format!(
                        "3D LUT edge size must be from 2 to {QICUT_CUBE_LUT_MAX_EDGE}"
                    ));
                }
                size = Some(value);
            }
            "DOMAIN_MIN" | "DOMAIN_MAX" => {
                if reading_entries {
                    return Err(format!(
                        "3D LUT line {} places a domain directive after table data",
                        line_index + 1
                    ));
                }
                let is_minimum = directive.eq_ignore_ascii_case("DOMAIN_MIN");
                let seen = if is_minimum {
                    &mut domain_min_seen
                } else {
                    &mut domain_max_seen
                };
                if *seen {
                    return Err(format!(
                        "3D LUT line {} repeats a domain directive",
                        line_index + 1
                    ));
                }
                *seen = true;
                let mut coordinates = [0.0_f64; 3];
                for coordinate in &mut coordinates {
                    *coordinate = words
                        .next()
                        .and_then(|value| value.parse::<f64>().ok())
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| {
                            format!("3D LUT line {} has invalid domain values", line_index + 1)
                        })?;
                }
                if words.next().is_some() {
                    return Err(format!(
                        "3D LUT line {} has extra domain values",
                        line_index + 1
                    ));
                }
                if is_minimum {
                    domain_min = coordinates;
                } else {
                    domain_max = coordinates;
                }
            }
            _ => {
                let edge = size.ok_or_else(|| {
                    format!(
                        "3D LUT line {} must declare LUT_3D_SIZE before table data",
                        line_index + 1
                    )
                })?;
                reading_entries = true;
                for _ in 0..3 {
                    let value = words
                        .next()
                        .and_then(|value| value.parse::<f64>().ok())
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| {
                            format!("3D LUT line {} has invalid RGB data", line_index + 1)
                        })?;
                    if value.abs() > 1_000_000.0 {
                        return Err(format!(
                            "3D LUT line {} contains an out-of-range RGB value",
                            line_index + 1
                        ));
                    }
                }
                if words.next().is_some() {
                    return Err(format!(
                        "3D LUT line {} must contain exactly three RGB values",
                        line_index + 1
                    ));
                }
                entries = entries.saturating_add(1);
                if entries > edge.saturating_pow(3) {
                    return Err(
                        "3D LUT has more RGB entries than its declared edge size".to_owned()
                    );
                }
            }
        }
    }

    let size = size.ok_or_else(|| "3D LUT is missing LUT_3D_SIZE".to_owned())?;
    if domain_min
        .iter()
        .zip(domain_max)
        .any(|(minimum, maximum)| maximum <= *minimum)
    {
        return Err("3D LUT DOMAIN_MAX values must be greater than DOMAIN_MIN".to_owned());
    }
    if entries != size.saturating_pow(3) {
        return Err(format!(
            "3D LUT declares edge size {size} but has {entries} of {} required RGB entries",
            size.saturating_pow(3)
        ));
    }
    Ok(QiCutCubeLutMetadata { title, size })
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutAssetKind {
    Video,
    Audio,
    Image,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutSequence {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: QiCutRational,
    pub audio_sample_rate: u32,
    pub tracks: Vec<QiCutTrack>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTrack {
    pub id: String,
    pub name: String,
    pub kind: QiCutTrackKind,
    #[serde(default = "qicut_track_enabled_default")]
    pub enabled: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub locked: bool,
    pub clips: Vec<QiCutClip>,
    /// Timed text cues for a native caption lane. Older manifests omit this field.
    #[serde(default)]
    pub captions: Vec<QiCutCaptionCue>,
    /// WebVTT header and metadata kept with this caption lane for round-trip export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caption_notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caption_regions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caption_styles: Vec<String>,
}

fn qicut_track_enabled_default() -> bool {
    true
}

fn qicut_default_canvas_boards() -> Vec<QiCutCanvasBoard> {
    vec![QiCutCanvasBoard::empty("canvas_main", "Canvas 1")]
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTrackKind {
    Video,
    Audio,
    Overlay,
    Captions,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutCaptionCue {
    pub id: String,
    /// Source WebVTT cue identifier used by `::cue(#id)` styles; separate from QiCut's global identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webvtt_id: Option<String>,
    pub start_us: u64,
    pub end_us: u64,
    pub text: String,
    /// WebVTT cue placement settings such as `line`, `position`, `size`, and `align`.
    #[serde(default)]
    pub settings: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutWebVttDocument {
    pub header: Option<String>,
    pub notes: Vec<String>,
    pub regions: Vec<String>,
    pub styles: Vec<String>,
    pub cues: Vec<QiCutCaptionCue>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutReviewAnnotation {
    pub id: String,
    pub sequence_id: String,
    /// Point in integer microseconds; zero is the sequence start.
    pub start_us: u64,
    /// Optional exclusive end time for a range annotation.
    pub end_us: Option<u64>,
    /// Optional normalized frame rectangle with origin at the upper-left.
    pub region: Option<QiCutReviewRegion>,
    pub body: String,
    pub author: Option<String>,
    pub resolved: bool,
    /// Replies form an ordered thread attached to this review annotation.
    #[serde(default)]
    pub replies: Vec<QiCutReviewReply>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutReviewReply {
    pub id: String,
    pub body: String,
    pub author: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutReviewRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

const QICUT_WEBVTT_MAX_BYTES: usize = 1_048_576;
const QICUT_WEBVTT_MAX_CUES: usize = 20_000;
const QICUT_CAPTION_MAX_TEXT_CHARS: usize = 16_384;
const QICUT_WEBVTT_MAX_METADATA_BLOCKS: usize = 256;
const QICUT_WEBVTT_MAX_STYLE_BYTES: usize = 65_536;
const QICUT_WEBVTT_MAX_SMALL_BLOCK_BYTES: usize = 4_096;

/// Parse WebVTT cues and preserve their source identifier and file-level metadata blocks.
pub fn qicut_parse_webvtt(input: &str) -> Result<Vec<QiCutCaptionCue>, String> {
    Ok(qicut_parse_webvtt_document(input)?.cues)
}

pub fn qicut_parse_webvtt_document(input: &str) -> Result<QiCutWebVttDocument, String> {
    if input.len() > QICUT_WEBVTT_MAX_BYTES {
        return Err(format!(
            "WebVTT input exceeds the {} byte limit",
            QICUT_WEBVTT_MAX_BYTES
        ));
    }
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut lines = input.lines();
    let header = lines.next().unwrap_or_default().trim_end();
    if !header.starts_with("WEBVTT")
        || header
            .as_bytes()
            .get(6)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
    {
        return Err("WebVTT must begin with a WEBVTT header".to_owned());
    }

    let mut header_lines = vec![header.to_owned()];
    let mut line_number = 1_usize;
    for header_line in lines.by_ref() {
        line_number += 1;
        if header_line.trim().is_empty() {
            break;
        }
        header_lines.push(header_line.to_owned());
    }
    let header = header_lines.join("\n");
    if header.len() > 4_096
        || header.chars().any(|character| {
            character == '\0' || (character.is_control() && character != '\n' && character != '\t')
        })
    {
        return Err("WebVTT header is invalid or exceeds 4096 bytes".to_owned());
    }
    let mut document = QiCutWebVttDocument {
        header: Some(header),
        ..QiCutWebVttDocument::default()
    };
    while let Some(line) = lines.next() {
        line_number += 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let metadata_kind = ["NOTE", "STYLE", "REGION"].into_iter().find(|block| {
            trimmed == *block
                || trimmed
                    .strip_prefix(block)
                    .is_some_and(|rest| rest.chars().next().is_some_and(char::is_whitespace))
        });
        if let Some(metadata_kind) = metadata_kind {
            let mut block_lines = vec![line.to_owned()];
            for metadata_line in lines.by_ref() {
                line_number += 1;
                if metadata_line.trim().is_empty() {
                    break;
                }
                block_lines.push(metadata_line.to_owned());
            }
            match metadata_kind {
                "NOTE" => document.notes.push(block_lines.join("\n")),
                "REGION" => document.regions.push(
                    block_lines
                        .into_iter()
                        .skip(1)
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                "STYLE" => document.styles.push(
                    block_lines
                        .into_iter()
                        .skip(1)
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                _ => return Err("unsupported WebVTT metadata block".to_owned()),
            }
            continue;
        }

        let (webvtt_id, timing) = if trimmed.contains("-->") {
            (None, trimmed)
        } else {
            let identifier = trimmed.to_owned();
            line_number += 1;
            let timing = lines
                .next()
                .map(str::trim)
                .filter(|candidate| candidate.contains("-->"))
                .ok_or_else(|| format!("expected a cue timing line near line {line_number}"))?;
            if identifier.is_empty()
                || identifier.len() > 512
                || identifier.chars().any(char::is_control)
            {
                return Err(format!(
                    "invalid WebVTT cue identifier near line {line_number}"
                ));
            }
            (Some(identifier), timing)
        };
        let (start, end_and_settings) = timing
            .split_once("-->")
            .ok_or_else(|| format!("invalid cue timing near line {line_number}"))?;
        let start_us = qicut_parse_webvtt_timestamp(start.trim())
            .map_err(|error| format!("line {line_number}: {error}"))?;
        let mut end_tokens = end_and_settings.split_ascii_whitespace();
        let end_token = end_tokens
            .next()
            .ok_or_else(|| format!("missing cue end time near line {line_number}"))?;
        let settings = end_tokens.collect::<Vec<_>>().join(" ");
        qicut_validate_webvtt_cue_settings(&settings)
            .map_err(|error| format!("line {line_number}: {error}"))?;
        let end_us = qicut_parse_webvtt_timestamp(end_token)
            .map_err(|error| format!("line {line_number}: {error}"))?;
        if end_us <= start_us {
            return Err(format!(
                "cue end time must be after its start near line {line_number}"
            ));
        }

        let mut text_lines = Vec::new();
        for cue_line in lines.by_ref() {
            line_number += 1;
            if cue_line.trim().is_empty() {
                break;
            }
            text_lines.push(cue_line);
        }
        let text = text_lines.join("\n");
        if text.trim().is_empty() {
            return Err(format!("caption text is empty near line {line_number}"));
        }
        if text.chars().count() > QICUT_CAPTION_MAX_TEXT_CHARS
            || text.chars().any(|character| {
                character == '\0'
                    || (character.is_control() && character != '\n' && character != '\t')
            })
        {
            return Err(format!(
                "caption text is invalid or too long near line {line_number}"
            ));
        }
        let index = document.cues.len() + 1;
        document.cues.push(QiCutCaptionCue {
            id: format!("caption_{index:06}"),
            webvtt_id,
            start_us,
            end_us,
            text,
            settings,
        });
        if document.cues.len() > QICUT_WEBVTT_MAX_CUES {
            return Err(format!(
                "WebVTT contains more than {QICUT_WEBVTT_MAX_CUES} cues"
            ));
        }
    }
    if document.cues.is_empty() {
        return Err("WebVTT contains no caption cues".to_owned());
    }
    if document.notes.len() > QICUT_WEBVTT_MAX_METADATA_BLOCKS
        || document.regions.len() > QICUT_WEBVTT_MAX_METADATA_BLOCKS
        || document.styles.len() > QICUT_WEBVTT_MAX_METADATA_BLOCKS
    {
        return Err("WebVTT contains too many metadata blocks".to_owned());
    }
    if document
        .notes
        .iter()
        .any(|block| block.len() > QICUT_WEBVTT_MAX_SMALL_BLOCK_BYTES)
        || document
            .regions
            .iter()
            .any(|block| block.len() > QICUT_WEBVTT_MAX_SMALL_BLOCK_BYTES)
        || document
            .styles
            .iter()
            .any(|block| block.len() > QICUT_WEBVTT_MAX_STYLE_BYTES)
    {
        return Err("WebVTT metadata block exceeds its size limit".to_owned());
    }
    Ok(document)
}

/// Serialize native cues as deterministic WebVTT with millisecond time precision.
pub fn qicut_format_webvtt(cues: &[QiCutCaptionCue]) -> String {
    qicut_format_webvtt_document(&QiCutWebVttDocument {
        cues: cues.to_vec(),
        ..QiCutWebVttDocument::default()
    })
}

pub fn qicut_format_webvtt_document(document: &QiCutWebVttDocument) -> String {
    let header = document
        .header
        .as_deref()
        .filter(|header| {
            header.starts_with("WEBVTT")
                && header.len() <= 4_096
                && !header.contains("\n\n")
                && !header.chars().any(|character| {
                    character == '\0'
                        || (character.is_control() && character != '\n' && character != '\t')
                })
        })
        .unwrap_or("WEBVTT");
    let mut output = String::new();
    output.push_str(header);
    output.push_str("\n\n");
    for (kind, blocks) in [
        ("", document.notes.as_slice()),
        ("REGION", document.regions.as_slice()),
        ("STYLE", document.styles.as_slice()),
    ] {
        for block in blocks {
            if kind.is_empty() {
                if !block.starts_with("NOTE") || block.contains("\n\n") {
                    continue;
                }
                output.push_str(block);
            } else {
                if block.contains("\n\n") {
                    continue;
                }
                output.push_str(kind);
                output.push('\n');
                output.push_str(block);
            }
            output.push_str("\n\n");
        }
    }
    let mut ordered = document.cues.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| {
        (left.start_us, left.end_us, &left.id).cmp(&(right.start_us, right.end_us, &right.id))
    });
    for cue in ordered {
        let start_ms = cue.start_us / 1_000;
        let mut end_ms = cue.end_us / 1_000 + u64::from(cue.end_us % 1_000 != 0);
        if end_ms <= start_ms {
            end_ms = start_ms.saturating_add(1);
        }
        let webvtt_id = cue
            .webvtt_id
            .as_deref()
            .filter(|value| {
                !value.trim().is_empty()
                    && value.len() <= 512
                    && !value.chars().any(char::is_control)
            })
            .unwrap_or(&cue.id);
        output.push_str(webvtt_id);
        output.push('\n');
        output.push_str(&qicut_format_webvtt_timestamp(start_ms));
        output.push_str(" --> ");
        output.push_str(&qicut_format_webvtt_timestamp(end_ms));
        if !cue.settings.is_empty() {
            output.push(' ');
            output.push_str(&cue.settings);
        }
        output.push('\n');
        output.push_str(&cue.text.replace("\r\n", "\n").replace('\r', "\n"));
        output.push_str("\n\n");
    }
    output
}

/// Validate the bounded, token-based WebVTT cue settings stored in a QiCut project.
/// Known placement values are checked; forward-compatible unknown settings are retained when
/// they use the WebVTT token alphabet, so import/export does not silently discard extensions.
pub fn qicut_validate_webvtt_cue_settings(settings: &str) -> Result<(), String> {
    if settings.len() > 1_024 || settings.chars().any(char::is_control) {
        return Err("WebVTT cue settings exceed 1024 bytes or contain invalid spacing".to_owned());
    }
    if settings.is_empty() {
        return Ok(());
    }
    for token in settings.split_ascii_whitespace() {
        let (name, value) = token
            .split_once(':')
            .ok_or_else(|| format!("invalid WebVTT cue setting: {token}"))?;
        if name.is_empty()
            || value.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.%,".contains(&byte))
        {
            return Err(format!("invalid WebVTT cue setting: {token}"));
        }
        let valid = match name {
            "align" => matches!(value, "start" | "center" | "end" | "left" | "right"),
            "vertical" => matches!(value, "rl" | "lr"),
            "size" => qicut_webvtt_percentage(value),
            "position" => {
                let (percentage, align) = value
                    .split_once(',')
                    .map_or((value, None), |(percentage, align)| {
                        (percentage, Some(align))
                    });
                qicut_webvtt_percentage(percentage)
                    && align
                        .is_none_or(|align| matches!(align, "line-left" | "center" | "line-right"))
            }
            "line" => {
                let (line, align) = value
                    .split_once(',')
                    .map_or((value, None), |(line, align)| (line, Some(align)));
                let valid_line = line == "auto"
                    || (line.ends_with('%') && qicut_webvtt_percentage(line))
                    || line
                        .strip_prefix('-')
                        .unwrap_or(line)
                        .bytes()
                        .all(|byte| byte.is_ascii_digit())
                        && line.bytes().any(|byte| byte.is_ascii_digit());
                valid_line && align.is_none_or(|align| matches!(align, "start" | "center" | "end"))
            }
            "region" => value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
            _ => true,
        };
        if !valid {
            return Err(format!(
                "unsupported value for WebVTT cue setting {name}: {value}"
            ));
        }
    }
    Ok(())
}

fn qicut_webvtt_percentage(value: &str) -> bool {
    value
        .strip_suffix('%')
        .and_then(|number| number.parse::<f64>().ok())
        .is_some_and(|number| number.is_finite() && (0.0..=100.0).contains(&number))
}

/// Return a stable, project-safe cue ID derived from its captions track and one-based ordinal.
pub fn qicut_caption_cue_id(track_id: &str, one_based_index: usize) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in track_id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("caption_{hash:016x}_{one_based_index:06}")
}

fn qicut_parse_webvtt_timestamp(value: &str) -> Result<u64, String> {
    let (whole, milliseconds) = value
        .split_once('.')
        .ok_or_else(|| format!("invalid WebVTT timestamp: {value}"))?;
    if milliseconds.len() != 3 || !milliseconds.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "timestamp milliseconds must have three digits: {value}"
        ));
    }
    let components = whole
        .split(':')
        .map(|component| {
            component
                .parse::<u64>()
                .map_err(|_| format!("invalid WebVTT timestamp: {value}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (hours, minutes, seconds) = match components.as_slice() {
        [minutes, seconds] if *seconds < 60 => (0, *minutes, *seconds),
        [hours, minutes, seconds] if *minutes < 60 && *seconds < 60 => (*hours, *minutes, *seconds),
        _ => return Err(format!("invalid WebVTT timestamp: {value}")),
    };
    hours
        .checked_mul(3_600_000_000)
        .and_then(|time| time.checked_add(minutes.checked_mul(60_000_000)?))
        .and_then(|time| time.checked_add(seconds.checked_mul(1_000_000)?))
        .and_then(|time| time.checked_add(milliseconds.parse::<u64>().ok()? * 1_000))
        .ok_or_else(|| format!("WebVTT timestamp exceeds the supported range: {value}"))
}

fn qicut_format_webvtt_timestamp(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutClip {
    pub id: String,
    pub source: QiCutClipSource,
    pub start_us: u64,
    pub source_in_us: u64,
    pub source_out_us: u64,
    pub playback_rate: QiCutRational,
    #[serde(default = "qicut_clip_enabled_default")]
    pub enabled: bool,
    #[serde(default = "qicut_clip_default_audio_gain")]
    pub audio_gain: f64,
    /// Stereo balance/pan from full left (-1) through center (0) to full right (1).
    #[serde(default = "qicut_clip_default_audio_pan")]
    pub audio_pan: f64,
    #[serde(default)]
    pub audio_fade_in_us: u64,
    #[serde(default)]
    pub audio_fade_out_us: u64,
    /// Original clip-local envelope duration retained when a clip is split.
    #[serde(default)]
    pub audio_fade_origin_duration_us: u64,
    /// Local start of this split segment in the original audio fade envelope.
    #[serde(default)]
    pub audio_fade_offset_us: u64,
    /// Picture opacity fade-in duration on the original timeline, in microseconds.
    #[serde(default)]
    pub visual_fade_in_us: u64,
    /// Picture opacity fade-out duration on the original timeline, in microseconds.
    #[serde(default)]
    pub visual_fade_out_us: u64,
    /// Original clip-local picture envelope duration retained when a clip is split.
    #[serde(default)]
    pub visual_fade_origin_duration_us: u64,
    /// Local start of this split segment in the original picture fade envelope.
    #[serde(default)]
    pub visual_fade_offset_us: u64,
    #[serde(default)]
    pub visual: QiCutClipVisual,
    #[serde(default)]
    pub animations: Vec<QiCutAnimationTrack>,
    /// Composition-local timeline offset retained when a keyed clip is split.
    #[serde(default)]
    pub animation_offset_us: u64,
}

fn qicut_clip_enabled_default() -> bool {
    true
}

fn qicut_clip_default_audio_gain() -> f64 {
    1.0
}

fn qicut_clip_default_audio_pan() -> f64 {
    0.0
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutClipVisual {
    pub x_px: f64,
    pub y_px: f64,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub rotation_deg: f64,
    /// Pixel offset from the fitted box center used as the 2D rotation/scale anchor.
    #[serde(default)]
    pub anchor: QiCutTransformAnchor,
    pub opacity: f64,
    pub fit: QiCutObjectFit,
    /// CSS `clip-path: inset(...)` crop, in top/right/bottom/left percentages.
    #[serde(default)]
    pub crop: QiCutCrop,
    /// Optional native mask, evaluated after clip effects in the shared renderer.
    #[serde(default)]
    pub mask: Option<QiCutMask>,
    /// Optional four-edge CSS-style alpha fade, multiplied with the geometric mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_fade: Option<QiCutMaskFade>,
    /// Optional OpenFilm-style outline composited along the mask boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_stroke: Option<QiCutMaskStroke>,
    /// OpenFilm-compatible CSS blend mode. Older manifests default to `normal`.
    #[serde(default)]
    pub blend_mode: QiCutBlendMode,
    /// OpenFilm-style basic clip grade. Older QiCut manifests omit this and load neutral values.
    #[serde(default)]
    pub color_adjust: QiCutColorAdjust,
    /// OpenFilm ACEScct log wheels for shadows, midtones, and highlights. Older manifests load neutral wheels.
    #[serde(default)]
    pub color_wheels: Box<QiCutColorWheels>,
    #[serde(default)]
    pub effects: Vec<QiCutEffect>,
}

/// Seven basic clip-color controls shared by the native inspector, render graph, and MCP API.
/// Values and neutral points follow OpenFilm's inspector contract; the current renderer maps them
/// into FFmpeg's SDR filters rather than OpenFilm's ACEScct/OCIO transform chain.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutColorAdjust {
    /// -100..100; negative is cooler, positive is warmer.
    pub temperature: f64,
    /// -100..100; negative is green, positive is magenta.
    pub tint: f64,
    /// -4..4 exposure stops.
    pub exposure: f64,
    /// -100..100.
    pub contrast: f64,
    /// -100..100.
    pub highlights: f64,
    /// -100..100.
    pub shadows: f64,
    /// -100..100; -100 is monochrome.
    pub saturation: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutColorWheel {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    /// The OpenFilm wheel ring's shared highlight/shadow amount.
    pub master: f64,
}

impl Default for QiCutColorWheel {
    fn default() -> Self {
        Self {
            red: 1.0,
            green: 1.0,
            blue: 1.0,
            master: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutColorWheels {
    pub shadows: QiCutColorWheel,
    pub midtones: QiCutColorWheel,
    pub highlights: QiCutColorWheel,
}

impl Default for QiCutColorAdjust {
    fn default() -> Self {
        Self {
            temperature: 0.0,
            tint: 0.0,
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            saturation: 0.0,
        }
    }
}

/// OpenFilm's eight OpenColorIO grading hue curves. The first five are exposed by its layer adjust API;
/// the remaining three are retained so project automation can round-trip the complete grading operation.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutHueCurves {
    pub hue_hue: Vec<[f64; 2]>,
    pub hue_sat: Vec<[f64; 2]>,
    pub hue_lum: Vec<[f64; 2]>,
    pub lum_sat: Vec<[f64; 2]>,
    pub sat_sat: Vec<[f64; 2]>,
    pub lum_lum: Vec<[f64; 2]>,
    pub sat_lum: Vec<[f64; 2]>,
    pub hue_fx: Vec<[f64; 2]>,
}

impl Default for QiCutHueCurves {
    fn default() -> Self {
        let sixths = (0..6)
            .map(|index| f64::from(index as f32 / 6.0))
            .collect::<Vec<_>>();
        Self {
            hue_hue: sixths.iter().map(|value| [*value, *value]).collect(),
            hue_sat: sixths.iter().map(|value| [*value, 1.0]).collect(),
            hue_lum: sixths.iter().map(|value| [*value, 1.0]).collect(),
            lum_sat: vec![[0.0, 1.0], [0.5, 1.0], [1.0, 1.0]],
            sat_sat: vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]],
            lum_lum: vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]],
            sat_lum: vec![[0.0, 1.0], [0.5, 1.0], [1.0, 1.0]],
            hue_fx: sixths.iter().map(|value| [*value, 0.0]).collect(),
        }
    }
}

impl QiCutHueCurves {
    pub fn qicut_identity() -> Self {
        Self::default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QiCutEffect {
    Brightness {
        value: f64,
    },
    Contrast {
        value: f64,
    },
    Saturation {
        value: f64,
    },
    Gamma {
        value: f64,
    },
    Hue {
        degrees: f64,
    },
    BoxBlur {
        radius_px: f64,
    },
    GaussianBlur {
        sigma_px: f64,
    },
    CssGlow {
        sigma_px: f64,
    },
    /// CSS filter drop-shadow with explicit pixel geometry and sRGB color.
    CssDropShadow {
        offset_x_px: f64,
        offset_y_px: f64,
        sigma_px: f64,
        /// Six hexadecimal RGB digits without a prefix.
        color: String,
        alpha: f64,
    },
    FilterBrightness {
        factor: f64,
    },
    FilterContrast {
        factor: f64,
    },
    FilterSaturation {
        factor: f64,
    },
    FilterGrayscale {
        amount: f64,
    },
    FilterInvert {
        amount: f64,
    },
    /// YUV chroma-key transparency applied by the shared preview/export renderer.
    ChromaKey {
        /// Six hexadecimal RGB digits without a prefix, such as `00FF00`.
        color: String,
        /// Color-distance threshold from 0.00001 through 1.0.
        similarity: f64,
        /// Softness of the key boundary from 0 through 1.
        blend: f64,
    },
    /// OpenFilm's four monotone RGB tone curves. Coordinates are normalized to 0..1.
    RgbCurves {
        master: Vec<[f64; 2]>,
        red: Vec<[f64; 2]>,
        green: Vec<[f64; 2]>,
        blue: Vec<[f64; 2]>,
    },
    /// OpenFilm's eight HSY grading curves, fitted as OpenColorIO hue B-splines in ACEScct.
    HueCurves {
        curves: Box<QiCutHueCurves>,
    },
    Lut3d {
        lut_id: String,
    },
}

impl QiCutEffect {
    pub fn qicut_identity_rgb_curves() -> Self {
        let identity = || vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]];
        Self::RgbCurves {
            master: identity(),
            red: identity(),
            green: identity(),
            blue: identity(),
        }
    }

    pub fn qicut_identity_hue_curves() -> Self {
        Self::HueCurves {
            curves: Box::new(QiCutHueCurves::qicut_identity()),
        }
    }
}

impl Default for QiCutClipVisual {
    fn default() -> Self {
        Self {
            x_px: 0.0,
            y_px: 0.0,
            width_px: None,
            height_px: None,
            rotation_deg: 0.0,
            anchor: QiCutTransformAnchor::default(),
            opacity: 1.0,
            fit: QiCutObjectFit::Contain,
            crop: QiCutCrop::default(),
            mask: None,
            mask_fade: None,
            mask_stroke: None,
            blend_mode: QiCutBlendMode::Normal,
            color_adjust: QiCutColorAdjust::default(),
            color_wheels: Box::default(),
            effects: Vec::new(),
        }
    }
}

/// Rectangular inset crop expressed as percentages of the fitted clip box.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutCrop {
    pub top_percent: f64,
    pub right_percent: f64,
    pub bottom_percent: f64,
    pub left_percent: f64,
}

/// A static OpenFilm-style mask drawn in the fitted clip or layer box.
/// Position and size use box percentages; feather and corner radius use the box's shorter side.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutMask {
    pub shape: QiCutMaskShape,
    pub x_percent: f64,
    pub y_percent: f64,
    pub width_percent: f64,
    pub height_percent: f64,
    pub rotation_deg: f64,
    pub feather_percent: f64,
    pub radius_percent: f64,
    pub invert: bool,
}

impl Default for QiCutMask {
    fn default() -> Self {
        Self {
            shape: QiCutMaskShape::Ellipse,
            x_percent: 50.0,
            y_percent: 50.0,
            width_percent: 50.0,
            height_percent: 50.0,
            rotation_deg: 0.0,
            feather_percent: 0.0,
            radius_percent: 0.0,
            invert: false,
        }
    }
}

/// Shape families supported by OpenFilm's static clip mask model.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutMaskShape {
    Linear,
    Mirror,
    #[default]
    Ellipse,
    Rect,
    Star,
    Heart,
}

/// Static fade-in/fade-out coverage at the fitted box edges, matching OpenFilm's mask-based fade control.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutMaskFade {
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
    pub left: bool,
    /// 0.5..=50 percent of the corresponding box axis.
    pub size_percent: f64,
}

/// Position of a static outline relative to the visible edge of a mask.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutMaskStrokePosition {
    Inside,
    #[default]
    Center,
    Outside,
}

/// Static colored stroke following a geometric mask boundary.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutMaskStroke {
    /// Width as a percentage of the fitted box's shorter side.
    pub width_percent: f64,
    /// Normalized sRGB hex color in #RRGGBB or #RRGGBBAA form.
    pub color: String,
    pub position: QiCutMaskStrokePosition,
}

impl Default for QiCutMaskStroke {
    fn default() -> Self {
        Self {
            width_percent: 1.0,
            color: "#FFFFFFFF".to_owned(),
            position: QiCutMaskStrokePosition::Center,
        }
    }
}

impl Default for QiCutMaskFade {
    fn default() -> Self {
        Self {
            top: false,
            right: false,
            bottom: false,
            left: false,
            size_percent: 15.0,
        }
    }
}

/// 2D transform anchor offset from the center of a fitted clip or composition-layer box.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutTransformAnchor {
    pub x_offset_px: f64,
    pub y_offset_px: f64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutObjectFit {
    #[default]
    Contain,
    Cover,
    Fill,
}

/// OpenFilm CSS `mix-blend-mode` values supported by the project format.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum QiCutBlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    PlusLighter,
    ColorDodge,
    ColorBurn,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl QiCutBlendMode {
    pub const ALL: [Self; 17] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Darken,
        Self::Lighten,
        Self::PlusLighter,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::SoftLight,
        Self::HardLight,
        Self::Difference,
        Self::Exclusion,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
    ];

    pub const fn as_css_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Multiply => "multiply",
            Self::Screen => "screen",
            Self::Overlay => "overlay",
            Self::Darken => "darken",
            Self::Lighten => "lighten",
            Self::PlusLighter => "plus-lighter",
            Self::ColorDodge => "color-dodge",
            Self::ColorBurn => "color-burn",
            Self::SoftLight => "soft-light",
            Self::HardLight => "hard-light",
            Self::Difference => "difference",
            Self::Exclusion => "exclusion",
            Self::Hue => "hue",
            Self::Saturation => "saturation",
            Self::Color => "color",
            Self::Luminosity => "luminosity",
        }
    }

    /// Whether the mode can be computed independently for each color channel.
    pub const fn is_separable(self) -> bool {
        !matches!(
            self,
            Self::Hue | Self::Saturation | Self::Color | Self::Luminosity
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QiCutClipSource {
    Asset { asset_id: String },
    Composition { composition_id: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutComposition {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub duration_us: u64,
    pub layers: Vec<QiCutLayer>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutLayer {
    pub id: String,
    pub name: String,
    pub content: QiCutLayerContent,
    #[serde(default)]
    pub visual: QiCutLayerVisual,
    pub animations: Vec<QiCutAnimationTrack>,
    /// Optional OpenFilm-style split text animation. Older project files omit this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_animation: Option<QiCutTextAnimation>,
}

/// Static transform and fit settings for one composition layer.
///
/// Older QiCut manifests omit this value; they retain the original full-frame defaults.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutLayerVisual {
    pub x_px: f64,
    pub y_px: f64,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub rotation_deg: f64,
    /// Pixel offset from the fitted box center used as the 2D rotation/scale anchor.
    #[serde(default)]
    pub anchor: QiCutTransformAnchor,
    pub opacity: f64,
    pub fit: QiCutObjectFit,
    /// CSS `clip-path: inset(...)` crop, in top/right/bottom/left percentages.
    #[serde(default)]
    pub crop: QiCutCrop,
    /// Optional native mask, evaluated in the shared composition renderer.
    #[serde(default)]
    pub mask: Option<QiCutMask>,
    /// Optional four-edge CSS-style alpha fade, multiplied with the geometric mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_fade: Option<QiCutMaskFade>,
    /// Optional OpenFilm-style outline composited along the mask boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_stroke: Option<QiCutMaskStroke>,
    /// OpenFilm-compatible CSS blend mode. Older manifests default to `normal`.
    #[serde(default)]
    pub blend_mode: QiCutBlendMode,
}

impl Default for QiCutLayerVisual {
    fn default() -> Self {
        Self {
            x_px: 0.0,
            y_px: 0.0,
            width_px: None,
            height_px: None,
            rotation_deg: 0.0,
            anchor: QiCutTransformAnchor::default(),
            opacity: 1.0,
            fit: QiCutObjectFit::Contain,
            crop: QiCutCrop::default(),
            mask: None,
            mask_fade: None,
            mask_stroke: None,
            blend_mode: QiCutBlendMode::Normal,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QiCutLayerContent {
    Text {
        text: String,
        font_family: String,
        font_size_px: f64,
        color: String,
    },
    Shape {
        shape: QiCutShape,
        fill: String,
    },
    Asset {
        asset_id: String,
    },
    Composition {
        composition_id: String,
    },
}

/// Deterministic per-unit text reveal supported by native text layers.
///
/// The split configuration is intentionally independent of CSS/DOM selectors so it can be
/// serialized, edited through MCP, and rendered identically in preview and export.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutTextAnimation {
    pub split: QiCutTextSplit,
    pub preset: QiCutTextPreset,
    /// Per-unit animation duration in integer microseconds; zero selects the preset default.
    #[serde(default)]
    pub duration_us: u64,
    /// Composition-local start time in integer microseconds.
    pub start_us: u64,
    /// Delay between split units in integer microseconds.
    /// Optional per-unit delay; omission selects the OpenFilm preset default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stagger_us: Option<u64>,
    pub order: QiCutTextOrder,
    pub direction: QiCutTextDirection,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextSplit {
    Character,
    Word,
    Line,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextPreset {
    Fade,
    Rise,
    Pop,
    Blur,
    Typewriter,
    Drop,
}

impl QiCutTextPreset {
    /// Default duration for one animated text part, matching OpenFilm Studio's presets.
    pub const fn default_duration_us(self) -> u64 {
        match self {
            Self::Fade | Self::Rise | Self::Drop => 500_000,
            Self::Pop => 450_000,
            Self::Blur => 600_000,
            Self::Typewriter => 10_000,
        }
    }

    /// Default delay between units, matching OpenFilm Studio's presets.
    pub const fn default_stagger_us(self) -> u64 {
        match self {
            Self::Typewriter => 60_000,
            Self::Fade | Self::Rise | Self::Pop | Self::Blur | Self::Drop => 40_000,
        }
    }
}

/// One text run and, when animated, its stable zero-based split-unit index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QiCutTextUnit {
    pub text: String,
    pub animation_index: Option<usize>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextOrder {
    Forward,
    Reverse,
    Center,
    Random,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextDirection {
    In,
    Out,
}

/// Maximum number of independently scheduled text units accepted per layer.
pub const QICUT_TEXT_ANIMATION_UNIT_LIMIT: usize = 2_048;
pub const QICUT_TEXT_ANIMATION_DURATION_LIMIT_US: u64 = 60_000_000;

impl QiCutTextAnimation {
    /// Return the exact text state at composition-local time.
    pub fn sample(&self, text: &str, layer_id: &str, time_us: u64) -> String {
        let start_times = self.unit_start_times(text, layer_id);
        self.split_units(text)
            .into_iter()
            .filter_map(|unit| match unit.animation_index {
                Some(index) => (start_times.get(index).is_some_and(|start_us| {
                    self.unit_progress_at_start(*start_us, time_us) >= 1.0
                }))
                .then_some(unit.text),
                None => Some(unit.text),
            })
            .collect()
    }

    /// Return the number of independently scheduled units in the target text.
    pub fn unit_count(&self, text: &str) -> usize {
        self.split_units(text)
            .iter()
            .filter(|unit| unit.animation_index.is_some())
            .count()
    }

    /// Return split runs while preserving unanimated whitespace in the original layout.
    pub fn split_units(&self, text: &str) -> Vec<QiCutTextUnit> {
        qicut_split_text(text, self.split)
    }

    /// Return the scheduled start time for one split-unit index.
    pub fn unit_start_us(&self, text: &str, layer_id: &str, unit_index: usize) -> Option<u64> {
        self.unit_start_times(text, layer_id)
            .get(unit_index)
            .copied()
    }

    /// Return one composition-clock start time per split unit in text order.
    pub fn unit_start_times(&self, text: &str, layer_id: &str) -> Vec<u64> {
        let unit_count = self.unit_count(text);
        let order = qicut_text_animation_order(self.order, unit_count, layer_id);
        let stagger_us = self.resolved_stagger_us();
        let mut start_times = vec![self.start_us; unit_count];
        for (turn, unit_index) in order.into_iter().enumerate() {
            start_times[unit_index] = self
                .start_us
                .saturating_add((turn as u64).saturating_mul(stagger_us));
        }
        start_times
    }

    /// Return the defaulted duration for one text part.
    pub fn resolved_duration_us(&self) -> u64 {
        if self.duration_us == 0 {
            self.preset.default_duration_us()
        } else {
            self.duration_us
        }
    }

    /// Return the configured or preset-default delay between text units.
    pub fn resolved_stagger_us(&self) -> u64 {
        self.stagger_us
            .unwrap_or_else(|| self.preset.default_stagger_us())
    }

    /// Return the entry visibility for one unit in 0..=1.
    pub fn unit_progress(
        &self,
        text: &str,
        layer_id: &str,
        unit_index: usize,
        time_us: u64,
    ) -> f64 {
        let Some(start_us) = self.unit_start_us(text, layer_id, unit_index) else {
            return 0.0;
        };
        self.unit_progress_at_start(start_us, time_us)
    }

    /// Return the entry visibility for one unit in 0..=1 when its start time is known.
    pub fn unit_progress_at_start(&self, start_us: u64, time_us: u64) -> f64 {
        let duration_us = self.resolved_duration_us();
        let linear_progress = if time_us < start_us {
            0.0
        } else if duration_us == 0 || time_us.saturating_sub(start_us) >= duration_us {
            1.0
        } else {
            (time_us - start_us) as f64 / duration_us as f64
        };
        if self.preset == QiCutTextPreset::Typewriter {
            return match self.direction {
                QiCutTextDirection::In => {
                    if linear_progress >= 1.0 {
                        1.0
                    } else {
                        0.0
                    }
                }
                QiCutTextDirection::Out => {
                    if linear_progress < 1.0 {
                        1.0
                    } else {
                        0.0
                    }
                }
            };
        }
        match self.direction {
            QiCutTextDirection::In => qicut_text_ease_out(linear_progress),
            QiCutTextDirection::Out => qicut_text_ease_out(1.0 - linear_progress),
        }
    }
}

fn qicut_text_ease_out(progress: f64) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    let mut parameter = progress;
    for _ in 0..6 {
        let parameter_squared = parameter * parameter;
        let x = 1.74 * parameter_squared - 0.74 * parameter_squared * parameter;
        let derivative = 3.48 * parameter - 2.22 * parameter_squared;
        if derivative > f64::EPSILON {
            parameter = (parameter - (x - progress) / derivative).clamp(0.0, 1.0);
        }
    }
    3.0 * parameter * parameter - 2.0 * parameter * parameter * parameter
}

fn qicut_split_text(text: &str, split: QiCutTextSplit) -> Vec<QiCutTextUnit> {
    match split {
        QiCutTextSplit::Character => {
            let mut units = Vec::new();
            let mut animation_index = 0;
            for grapheme in qicut_text_graphemes(text) {
                if grapheme.chars().all(char::is_whitespace) {
                    qicut_push_static_text_unit(&mut units, grapheme);
                } else {
                    units.push(QiCutTextUnit {
                        text: grapheme,
                        animation_index: Some(animation_index),
                    });
                    animation_index += 1;
                }
            }
            units
        }
        QiCutTextSplit::Line => {
            let mut units = Vec::new();
            let mut animation_index = 0;
            for line in text.split_inclusive('\n') {
                let (content, newline) = line
                    .strip_suffix('\n')
                    .map_or((line, ""), |content| (content, "\n"));
                if content.chars().any(|character| !character.is_whitespace()) {
                    units.push(QiCutTextUnit {
                        text: content.to_owned(),
                        animation_index: Some(animation_index),
                    });
                    animation_index += 1;
                } else if !content.is_empty() {
                    qicut_push_static_text_unit(&mut units, content.to_owned());
                }
                if !newline.is_empty() {
                    qicut_push_static_text_unit(&mut units, newline.to_owned());
                }
            }
            units
        }
        QiCutTextSplit::Word => qicut_text_words(text),
    }
}

fn qicut_text_words(text: &str) -> Vec<QiCutTextUnit> {
    let graphemes = qicut_text_graphemes(text);
    let mut units = Vec::new();
    let mut current = String::new();
    let mut animation_index = 0;

    for grapheme in graphemes {
        let Some(first) = grapheme.chars().next() else {
            continue;
        };
        if first.is_whitespace() {
            if !current.is_empty() {
                units.push(QiCutTextUnit {
                    text: std::mem::take(&mut current),
                    animation_index: Some(animation_index),
                });
                animation_index += 1;
            }
            qicut_push_static_text_unit(&mut units, grapheme);
            continue;
        }
        current.push_str(&grapheme);
    }
    if !current.is_empty() {
        units.push(QiCutTextUnit {
            text: current,
            animation_index: Some(animation_index),
        });
    }
    units
}

fn qicut_push_static_text_unit(units: &mut Vec<QiCutTextUnit>, text: String) {
    if let Some(previous) = units.last_mut()
        && previous.animation_index.is_none()
    {
        previous.text.push_str(&text);
        return;
    }
    units.push(QiCutTextUnit {
        text,
        animation_index: None,
    });
}

fn qicut_text_graphemes(text: &str) -> Vec<String> {
    let mut graphemes: Vec<String> = Vec::new();
    let mut join_next = false;
    let mut regional_indicator_pending = false;
    for character in text.chars() {
        if let Some(last) = graphemes.last_mut()
            && (join_next
                || character == '\u{200d}'
                || qicut_is_combining_mark(character)
                || qicut_is_variation_selector(character)
                || qicut_is_emoji_modifier(character)
                || (qicut_is_regional_indicator(character) && regional_indicator_pending))
        {
            last.push(character);
            join_next = character == '\u{200d}';
            regional_indicator_pending = false;
            continue;
        }
        graphemes.push(character.to_string());
        join_next = character == '\u{200d}';
        regional_indicator_pending = qicut_is_regional_indicator(character);
    }
    graphemes
}

fn qicut_text_animation_order(order: QiCutTextOrder, count: usize, _layer_id: &str) -> Vec<usize> {
    let mut indexes: Vec<usize> = (0..count).collect();
    match order {
        QiCutTextOrder::Forward => {}
        QiCutTextOrder::Reverse => indexes.reverse(),
        QiCutTextOrder::Center => {
            let center_twice = count.saturating_sub(1);
            indexes.sort_by_key(|index| (index.saturating_mul(2).abs_diff(center_twice), *index));
        }
        QiCutTextOrder::Random => {
            let mut seed = 0x2545_f491_u32 ^ count as u32;
            for upper in (1..indexes.len()).rev() {
                seed = (seed ^ (seed >> 15))
                    .wrapping_mul(0x2c1b_3c6d)
                    .wrapping_add(0x297a_2d39);
                indexes.swap(upper, (seed as usize) % (upper + 1));
            }
        }
    }
    indexes
}

fn qicut_is_combining_mark(character: char) -> bool {
    matches!(character as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF..=0x05C7 |
        0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED | 0x0711 |
        0x0730..=0x074A | 0x07A6..=0x07B0 | 0x07EB..=0x07F3 | 0x0816..=0x082D |
        0x0859..=0x085B | 0x08D3..=0x0903 | 0x093A..=0x094F | 0x0951..=0x0957 |
        0x0962..=0x0963 | 0x0981..=0x0983 | 0x09BC..=0x09CD | 0x0A01..=0x0A03 |
        0x0A3C..=0x0A4D | 0x0ABC..=0x0ACD | 0x0B01..=0x0B03 | 0x0B3C..=0x0B4D |
        0x0C00..=0x0C04 | 0x0C3E..=0x0C56 | 0x0D00..=0x0D03 | 0x0D3B..=0x0D4D |
        0x0E31..=0x0E4E | 0x0EB1..=0x0ECD | 0x0F18..=0x0FBC | 0x102B..=0x103E |
        0x1056..=0x1059 | 0x135D..=0x135F | 0x1712..=0x1715 | 0x1732..=0x1734 |
        0x1752..=0x1753 | 0x1772..=0x1773 | 0x17B4..=0x17D3 | 0x180B..=0x180F |
        0x1885..=0x1886 | 0x18A9 | 0x1920..=0x193B | 0x1A17..=0x1A1B | 0x1AB0..=0x1AFF |
        0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

fn qicut_is_variation_selector(character: char) -> bool {
    matches!(character as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

fn qicut_is_emoji_modifier(character: char) -> bool {
    matches!(character as u32, 0x1F3FB..=0x1F3FF)
}

fn qicut_is_regional_indicator(character: char) -> bool {
    matches!(character as u32, 0x1F1E6..=0x1F1FF)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutShape {
    Rectangle,
    Ellipse,
    Line,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutAnimationTrack {
    pub property: QiCutAnimatedProperty,
    pub keyframes: Vec<QiCutKeyframe>,
}

impl QiCutAnimationTrack {
    /// Evaluate a keyframe track at composition-local time.
    ///
    /// Sampling is deterministic and does not mutate the stored keyframes. Before the
    /// first keyframe and after the last, the nearest endpoint value is held.
    pub fn sample(&self, time_us: u64) -> Option<QiCutValue> {
        let first = self.keyframes.first()?;
        let upper_index = self
            .keyframes
            .partition_point(|keyframe| keyframe.at_us <= time_us);
        if upper_index == 0 {
            return Some(first.value.clone());
        }
        if upper_index >= self.keyframes.len() {
            return self.keyframes.last().map(|keyframe| keyframe.value.clone());
        }

        let left = &self.keyframes[upper_index - 1];
        let right = &self.keyframes[upper_index];
        if left.easing == QiCutEasing::Hold {
            return Some(left.value.clone());
        }
        let span = right.at_us.checked_sub(left.at_us)?;
        if span == 0 {
            return Some(right.value.clone());
        }
        let mut amount = (time_us - left.at_us) as f64 / span as f64;
        if left.easing == QiCutEasing::Bezier {
            amount = left.bezier.unwrap_or_default().sample(amount);
        }

        match (&left.value, &right.value) {
            (
                QiCutValue::Vector2 {
                    x: left_x,
                    y: left_y,
                },
                QiCutValue::Vector2 {
                    x: right_x,
                    y: right_y,
                },
            ) => Some(QiCutValue::Vector2 {
                x: left_x + (right_x - left_x) * amount,
                y: left_y + (right_y - left_y) * amount,
            }),
            (
                QiCutValue::Scalar { value: left_value },
                QiCutValue::Scalar { value: right_value },
            ) => Some(QiCutValue::Scalar {
                value: left_value + (right_value - left_value) * amount,
            }),
            (QiCutValue::Text { value: left_value }, QiCutValue::Text { value: right_value }) => {
                Some(QiCutValue::Text {
                    value: (if time_us >= right.at_us {
                        right_value
                    } else {
                        left_value
                    })
                    .clone(),
                })
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutAnimatedProperty {
    Position,
    Scale,
    Anchor,
    RotationDeg,
    Opacity,
    MaskPosition,
    MaskSize,
    MaskRotationDeg,
    MaskFeatherPercent,
    MaskRadiusPercent,
    FilterBrightness,
    FilterContrast,
    FilterSaturation,
    FilterHueDeg,
    FilterGrayscale,
    FilterInvert,
    FilterBlurPx,
    FilterGlowPx,
    Text,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutKeyframe {
    pub at_us: u64,
    pub value: QiCutValue,
    pub easing: QiCutEasing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bezier: Option<QiCutBezierCurve>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutBezierCurve {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

impl Default for QiCutBezierCurve {
    fn default() -> Self {
        Self {
            x1: 1.0 / 3.0,
            y1: 0.0,
            x2: 2.0 / 3.0,
            y2: 1.0,
        }
    }
}

impl QiCutBezierCurve {
    fn is_valid(self) -> bool {
        (0.0..=1.0).contains(&self.x1)
            && (0.0..=1.0).contains(&self.y1)
            && (0.0..=1.0).contains(&self.x2)
            && (0.0..=1.0).contains(&self.y2)
    }

    /// Evaluate the cubic Bézier easing curve for normalized time in `0..=1`.
    pub fn sample(self, progress: f64) -> f64 {
        let mut lower = 0.0;
        let mut upper = 1.0;
        for _ in 0..24 {
            let parameter = (lower + upper) * 0.5;
            if qicut_cubic_bezier_coordinate(parameter, self.x1, self.x2) < progress {
                lower = parameter;
            } else {
                upper = parameter;
            }
        }
        qicut_cubic_bezier_coordinate((lower + upper) * 0.5, self.y1, self.y2)
    }
}

fn qicut_cubic_bezier_coordinate(parameter: f64, first_control: f64, second_control: f64) -> f64 {
    let inverse = 1.0 - parameter;
    3.0 * inverse * inverse * parameter * first_control
        + 3.0 * inverse * parameter * parameter * second_control
        + parameter * parameter * parameter
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QiCutValue {
    Vector2 { x: f64, y: f64 },
    Scalar { value: f64 },
    Text { value: String },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutEasing {
    Hold,
    Linear,
    Bezier,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutRational {
    pub numerator: u32,
    pub denominator: u32,
}

impl QiCutRational {
    pub const ONE: Self = Self {
        numerator: 1,
        denominator: 1,
    };

    pub fn is_valid(self) -> bool {
        self.numerator > 0 && self.denominator > 0
    }

    /// OpenFilm video and sound clips allow playback rates from 0.1× through 100×.
    pub fn is_valid_playback_rate(self) -> bool {
        self.is_valid()
            && u64::from(self.numerator) * 10 >= u64::from(self.denominator)
            && u64::from(self.numerator) <= u64::from(self.denominator) * 100
    }
}

/// Move to the adjacent frame on a sequence's rational frame grid.
/// `direction` must be -1 for the previous frame or 1 for the next frame.
pub fn qicut_step_frame_time_us(
    frame_rate: QiCutRational,
    duration_us: u64,
    current_us: u64,
    direction: i8,
) -> Result<u64, String> {
    if !frame_rate.is_valid() {
        return Err("Sequence frame rate is invalid".to_owned());
    }
    if duration_us == 0 || current_us > duration_us {
        return Err("Frame step time is outside the sequence".to_owned());
    }
    if !matches!(direction, -1 | 1) {
        return Err("Frame step direction must be -1 or 1".to_owned());
    }

    let frames_denominator = u128::from(frame_rate.denominator) * 1_000_000;
    let frames_numerator = u128::from(frame_rate.numerator);
    let max_frame = (u128::from(duration_us - 1) * frames_numerator) / frames_denominator;
    let adjacent_frame = if current_us == duration_us {
        if direction < 0 {
            max_frame
        } else {
            return Err("Already at the last frame".to_owned());
        }
    } else {
        let current_scaled = u128::from(current_us) * frames_numerator;
        let current_frame = current_scaled / frames_denominator;
        let is_on_frame = current_scaled % frames_denominator == 0;
        if direction < 0 {
            if is_on_frame {
                current_frame.saturating_sub(1)
            } else {
                current_frame
            }
        } else {
            current_frame.saturating_add(1)
        }
    };
    if adjacent_frame > max_frame {
        return Err(if direction < 0 {
            "Already at the first frame"
        } else {
            "Already at the last frame"
        }
        .to_owned());
    }

    let frame_time =
        (adjacent_frame * frames_denominator + frames_numerator / 2) / frames_numerator;
    let frame_time = u64::try_from(frame_time)
        .map_err(|_| "Frame step time exceeds the supported project range".to_owned())?
        .min(duration_us - 1);
    if frame_time == current_us {
        return Err(if direction < 0 {
            "Already at the first frame"
        } else {
            "Already at the last frame"
        }
        .to_owned());
    }
    Ok(frame_time)
}

impl QiCutClip {
    /// Duration on the sequence timeline, rounded up to the next microsecond.
    pub fn timeline_duration_us(&self) -> Option<u64> {
        if !self.playback_rate.is_valid_playback_rate() || self.source_out_us <= self.source_in_us {
            return None;
        }

        let source_duration = self.source_out_us.checked_sub(self.source_in_us)?;
        let scaled = u128::from(source_duration) * u128::from(self.playback_rate.denominator);
        let duration = scaled.div_ceil(u128::from(self.playback_rate.numerator));
        u64::try_from(duration).ok()
    }
}

/// Return the nearest timestamp on a rational frame grid.
fn qicut_nearest_frame_time_us(frame_rate: QiCutRational, time_us: u64) -> Option<u64> {
    if !frame_rate.is_valid() {
        return None;
    }
    let frame_numerator = u128::from(frame_rate.numerator);
    let frame_denominator = u128::from(frame_rate.denominator).checked_mul(1_000_000)?;
    let scaled_time = u128::from(time_us).checked_mul(frame_numerator)?;
    let frame_index = scaled_time
        .checked_add(frame_denominator / 2)?
        .checked_div(frame_denominator)?;
    let frame_time = frame_index
        .checked_mul(frame_denominator)?
        .checked_add(frame_numerator / 2)?
        .checked_div(frame_numerator)?;
    u64::try_from(frame_time).ok()
}

/// Snap a clip's proposed start to nearby sequence frame, clip, or caption boundaries.
/// Both the moving clip's start and end edge are considered; the nearest target wins, with
/// the earlier timestamp as a stable tie-breaker. The result is `None` when no target falls
/// within `tolerance_us` or the clip has no valid timeline duration.
pub fn qicut_snap_clip_start(
    sequence: &QiCutSequence,
    moving_clip_id: &str,
    proposed_start_us: u64,
    tolerance_us: u64,
) -> Option<u64> {
    qicut_snap_clip_start_excluding(
        sequence,
        moving_clip_id,
        &BTreeSet::new(),
        proposed_start_us,
        tolerance_us,
    )
}

/// Snap a clip start while ignoring other clips that are moving as one selection.
pub fn qicut_snap_clip_start_excluding(
    sequence: &QiCutSequence,
    moving_clip_id: &str,
    excluded_clip_ids: &BTreeSet<String>,
    proposed_start_us: u64,
    tolerance_us: u64,
) -> Option<u64> {
    let moving_clip = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == moving_clip_id)?;
    let moving_duration_us = moving_clip.timeline_duration_us()?;
    let mut targets = vec![0_u64];
    if let Some(frame_start_us) =
        qicut_nearest_frame_time_us(sequence.frame_rate, proposed_start_us)
    {
        targets.push(frame_start_us);
    }
    if let Some(frame_end_us) = proposed_start_us
        .checked_add(moving_duration_us)
        .and_then(|end_us| qicut_nearest_frame_time_us(sequence.frame_rate, end_us))
        .and_then(|end_us| end_us.checked_sub(moving_duration_us))
    {
        targets.push(frame_end_us);
    }
    for clip in sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.id != moving_clip_id && !excluded_clip_ids.contains(&clip.id))
    {
        let Some(end_us) = clip
            .timeline_duration_us()
            .and_then(|duration_us| clip.start_us.checked_add(duration_us))
        else {
            continue;
        };
        targets.extend([Some(clip.start_us), Some(end_us)].into_iter().flatten());
        targets.extend(
            [
                clip.start_us.checked_sub(moving_duration_us),
                end_us.checked_sub(moving_duration_us),
            ]
            .into_iter()
            .flatten(),
        );
    }
    for cue in sequence.tracks.iter().flat_map(|track| &track.captions) {
        targets.extend([Some(cue.start_us), Some(cue.end_us)].into_iter().flatten());
        targets.extend(
            [
                cue.start_us.checked_sub(moving_duration_us),
                cue.end_us.checked_sub(moving_duration_us),
            ]
            .into_iter()
            .flatten(),
        );
    }
    targets
        .into_iter()
        .map(|target_us| (proposed_start_us.abs_diff(target_us), target_us))
        .filter(|(distance_us, _)| *distance_us <= tolerance_us)
        .min()
        .map(|(_, target_us)| target_us)
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutDiagnostic {
    pub code: String,
    pub path: String,
    pub message: String,
}

impl QiCutProject {
    pub fn empty(project_id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            format_id: QICUT_FORMAT_ID.to_owned(),
            schema_version: QICUT_SCHEMA_VERSION,
            project_id: project_id.into(),
            name: name.into(),
            revision: 0,
            assets: Vec::new(),
            luts: Vec::new(),
            sequences: vec![QiCutSequence {
                id: "sequence_main".to_owned(),
                name: "Main".to_owned(),
                width: 1920,
                height: 1080,
                frame_rate: QiCutRational {
                    numerator: 30,
                    denominator: 1,
                },
                audio_sample_rate: 48_000,
                tracks: vec![
                    QiCutTrack {
                        id: "track_video_1".to_owned(),
                        name: "Video 1".to_owned(),
                        kind: QiCutTrackKind::Video,
                        enabled: true,
                        muted: false,
                        locked: false,
                        clips: Vec::new(),
                        captions: Vec::new(),
                        caption_header: None,
                        caption_language: None,
                        caption_label: None,
                        caption_notes: Vec::new(),
                        caption_regions: Vec::new(),
                        caption_styles: Vec::new(),
                    },
                    QiCutTrack {
                        id: "track_audio_1".to_owned(),
                        name: "Audio 1".to_owned(),
                        kind: QiCutTrackKind::Audio,
                        enabled: true,
                        muted: false,
                        locked: false,
                        clips: Vec::new(),
                        captions: Vec::new(),
                        caption_header: None,
                        caption_language: None,
                        caption_label: None,
                        caption_notes: Vec::new(),
                        caption_regions: Vec::new(),
                        caption_styles: Vec::new(),
                    },
                ],
            }],
            compositions: Vec::new(),
            canvases: vec![QiCutCanvasBoard::empty("canvas_main", "Canvas 1")],
            review_annotations: Vec::new(),
        }
    }

    pub fn diagnostics(&self) -> Vec<QiCutDiagnostic> {
        let mut diagnostics = Vec::new();
        let mut ids = BTreeSet::new();

        if self.format_id != QICUT_FORMAT_ID {
            push_diagnostic(
                &mut diagnostics,
                "unsupported_format",
                "format_id",
                "The manifest is not a QiCut project.",
            );
        }
        if self.schema_version != QICUT_SCHEMA_VERSION {
            push_diagnostic(
                &mut diagnostics,
                "unsupported_schema_version",
                "schema_version",
                "This QiCut build cannot read the project schema version.",
            );
        }
        claim_id(&self.project_id, "project_id", &mut ids, &mut diagnostics);
        if self.name.trim().is_empty() {
            push_diagnostic(
                &mut diagnostics,
                "empty_name",
                "name",
                "Project name is empty.",
            );
        }
        if self.sequences.is_empty() {
            push_diagnostic(
                &mut diagnostics,
                "missing_sequence",
                "sequences",
                "A project must contain at least one sequence.",
            );
        }

        for (index, asset) in self.assets.iter().enumerate() {
            let path = format!("assets[{index}]");
            claim_id(&asset.id, &format!("{path}.id"), &mut ids, &mut diagnostics);
            if !is_safe_relative_path(&asset.relative_path) {
                push_diagnostic(
                    &mut diagnostics,
                    "unsafe_asset_path",
                    &format!("{path}.relative_path"),
                    "Asset paths must be relative and may not contain traversal, root, or drive components.",
                );
            }
            if asset.provenance.as_ref().is_some_and(|provenance| {
                provenance.source.trim().is_empty()
                    || provenance.source.chars().count() > 2048
                    || provenance.source.chars().any(char::is_control)
                    || provenance.license.as_ref().is_some_and(|license| {
                        license.trim().is_empty()
                            || license.chars().count() > 128
                            || license.chars().any(char::is_control)
                    })
                    || provenance.attribution.as_ref().is_some_and(|attribution| {
                        attribution.chars().count() > 512
                            || attribution.chars().any(char::is_control)
                    })
                    || provenance
                        .generation
                        .as_ref()
                        .is_some_and(|generation| generation.validate().is_err())
            }) {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_asset_provenance",
                    &format!("{path}.provenance"),
                    "Asset provenance must use bounded, non-empty source and license metadata without control characters.",
                );
            }
        }

        for (index, lut) in self.luts.iter().enumerate() {
            let path = format!("luts[{index}]");
            claim_id(&lut.id, &format!("{path}.id"), &mut ids, &mut diagnostics);
            let valid_path = is_safe_relative_path(&lut.relative_path)
                && lut.relative_path.starts_with("media/luts/")
                && lut.relative_path.to_ascii_lowercase().ends_with(".cube");
            if !valid_path {
                push_diagnostic(
                    &mut diagnostics,
                    "unsafe_lut_path",
                    &format!("{path}.relative_path"),
                    "3D LUTs must use a safe QiCut-managed project path under media/luts/ with a .cube extension.",
                );
            }
            if !(2..=QICUT_CUBE_LUT_MAX_EDGE).contains(&lut.size)
                || lut
                    .title
                    .as_ref()
                    .is_some_and(|title| title.trim().is_empty() || title.chars().count() > 128)
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_lut_metadata",
                    &path,
                    "3D LUT metadata must contain a 2-129 edge size and an optional title of at most 128 characters.",
                );
            }
        }

        for (sequence_index, sequence) in self.sequences.iter().enumerate() {
            let sequence_path = format!("sequences[{sequence_index}]");
            claim_id(
                &sequence.id,
                &format!("{sequence_path}.id"),
                &mut ids,
                &mut diagnostics,
            );
            if sequence.name.trim().is_empty() || sequence.name.chars().count() > 128 {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_sequence_name",
                    &format!("{sequence_path}.name"),
                    "Sequence names must contain non-whitespace text and be at most 128 characters long.",
                );
            }
            if sequence.tracks.is_empty() {
                push_diagnostic(
                    &mut diagnostics,
                    "missing_track",
                    &format!("{sequence_path}.tracks"),
                    "A sequence must contain at least one track.",
                );
            }
            if sequence.width == 0
                || sequence.height == 0
                || sequence.width > 16_384
                || sequence.height > 16_384
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_dimensions",
                    &sequence_path,
                    "Sequence dimensions must be between 1 and 16384 pixels.",
                );
            }
            if !sequence.frame_rate.is_valid() {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_frame_rate",
                    &format!("{sequence_path}.frame_rate"),
                    "Frame rate numerator and denominator must both be positive.",
                );
            }
            if !(8_000..=192_000).contains(&sequence.audio_sample_rate) {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_sample_rate",
                    &format!("{sequence_path}.audio_sample_rate"),
                    "Audio sample rate must be between 8000 and 192000 Hz.",
                );
            }

            for (track_index, track) in sequence.tracks.iter().enumerate() {
                let track_path = format!("{sequence_path}.tracks[{track_index}]");
                claim_id(
                    &track.id,
                    &format!("{track_path}.id"),
                    &mut ids,
                    &mut diagnostics,
                );
                if track.name.trim().is_empty() || track.name.chars().count() > 128 {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_track_name",
                        &format!("{track_path}.name"),
                        "Track names must contain non-whitespace text and be at most 128 characters long.",
                    );
                }
                if track.kind != QiCutTrackKind::Captions && !track.captions.is_empty() {
                    push_diagnostic(
                        &mut diagnostics,
                        "captions_on_non_caption_track",
                        &format!("{track_path}.captions"),
                        "Timed caption cues must belong to a captions track.",
                    );
                }
                let has_caption_metadata = track.caption_header.is_some()
                    || track.caption_language.is_some()
                    || track.caption_label.is_some()
                    || !track.caption_notes.is_empty()
                    || !track.caption_regions.is_empty()
                    || !track.caption_styles.is_empty();
                if track.kind != QiCutTrackKind::Captions && has_caption_metadata {
                    push_diagnostic(
                        &mut diagnostics,
                        "caption_metadata_on_non_caption_track",
                        &format!("{track_path}.caption_header"),
                        "WebVTT metadata must belong to a captions track.",
                    );
                }
                let metadata_is_valid = track.caption_header.as_ref().is_none_or(|header| {
                    header.starts_with("WEBVTT")
                        && header.len() <= 4_096
                        && !header.contains("\n\n")
                        && !header.chars().any(|character| {
                            character == '\0'
                                || (character.is_control()
                                    && character != '\n'
                                    && character != '\t')
                        })
                }) && [
                    track.caption_language.as_deref(),
                    track.caption_label.as_deref(),
                ]
                .into_iter()
                .flatten()
                .all(|value| {
                    !value.trim().is_empty()
                        && value.chars().count() <= 256
                        && !value.chars().any(char::is_control)
                }) && track.caption_notes.len()
                    <= QICUT_WEBVTT_MAX_METADATA_BLOCKS
                    && track.caption_regions.len() <= QICUT_WEBVTT_MAX_METADATA_BLOCKS
                    && track.caption_styles.len() <= QICUT_WEBVTT_MAX_METADATA_BLOCKS
                    && track.caption_notes.iter().all(|block| {
                        block.starts_with("NOTE")
                            && block.len() <= QICUT_WEBVTT_MAX_SMALL_BLOCK_BYTES
                            && !block.contains("\n\n")
                            && !block.chars().any(|character| {
                                character == '\0'
                                    || (character.is_control()
                                        && character != '\n'
                                        && character != '\t')
                            })
                    })
                    && track.caption_regions.iter().all(|block| {
                        block.len() <= QICUT_WEBVTT_MAX_SMALL_BLOCK_BYTES
                            && !block.contains("\n\n")
                            && !block.chars().any(|character| {
                                character == '\0'
                                    || (character.is_control()
                                        && character != '\n'
                                        && character != '\t')
                            })
                    })
                    && track.caption_styles.iter().all(|block| {
                        block.len() <= QICUT_WEBVTT_MAX_STYLE_BYTES
                            && !block.contains("\n\n")
                            && !block.chars().any(|character| {
                                character == '\0'
                                    || (character.is_control()
                                        && character != '\n'
                                        && character != '\t')
                            })
                    });
                if !metadata_is_valid {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_caption_metadata",
                        &format!("{track_path}.caption_metadata"),
                        "WebVTT metadata must stay within its size limits and cannot contain control characters or injected blocks.",
                    );
                }
                if track.kind == QiCutTrackKind::Captions && !track.clips.is_empty() {
                    push_diagnostic(
                        &mut diagnostics,
                        "clips_on_caption_track",
                        &format!("{track_path}.clips"),
                        "Caption tracks contain timed cues, not media clips.",
                    );
                }
                for (caption_index, caption) in track.captions.iter().enumerate() {
                    let caption_path = format!("{track_path}.captions[{caption_index}]");
                    claim_id(
                        &caption.id,
                        &format!("{caption_path}.id"),
                        &mut ids,
                        &mut diagnostics,
                    );
                    if caption.end_us <= caption.start_us
                        || caption.text.trim().is_empty()
                        || caption.text.chars().count() > QICUT_CAPTION_MAX_TEXT_CHARS
                        || caption.text.chars().any(|character| {
                            character == '\0'
                                || (character.is_control()
                                    && character != '\n'
                                    && character != '\t')
                        })
                        || caption.webvtt_id.as_ref().is_some_and(|identifier| {
                            identifier.is_empty()
                                || identifier.len() > 512
                                || identifier.chars().any(char::is_control)
                        })
                        || qicut_validate_webvtt_cue_settings(&caption.settings).is_err()
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "invalid_caption_cue",
                            &caption_path,
                            "Caption cues need a positive time range and valid non-empty text no longer than 16384 characters.",
                        );
                    }
                }
                for (clip_index, clip) in track.clips.iter().enumerate() {
                    let clip_path = format!("{track_path}.clips[{clip_index}]");
                    claim_id(
                        &clip.id,
                        &format!("{clip_path}.id"),
                        &mut ids,
                        &mut diagnostics,
                    );
                    if !clip.visual.x_px.is_finite()
                        || !clip.visual.y_px.is_finite()
                        || clip.visual.x_px.abs() > 65_536.0
                        || clip.visual.y_px.abs() > 65_536.0
                        || !clip.visual.rotation_deg.is_finite()
                        || clip.visual.rotation_deg.abs() > 36_000.0
                        || !clip.visual.opacity.is_finite()
                        || !(0.0..=1.0).contains(&clip.visual.opacity)
                        || !qicut_transform_anchor_is_valid(clip.visual.anchor)
                        || clip
                            .visual
                            .width_px
                            .is_some_and(|width| width == 0 || width > 16_384)
                        || clip
                            .visual
                            .height_px
                            .is_some_and(|height| height == 0 || height > 16_384)
                        || !qicut_crop_is_valid(clip.visual.crop)
                        || !clip.visual.mask.as_ref().is_none_or(qicut_mask_is_valid)
                        || !clip
                            .visual
                            .mask_fade
                            .as_ref()
                            .is_none_or(qicut_mask_fade_is_valid)
                        || !clip.visual.mask_stroke.as_ref().is_none_or(|stroke| {
                            clip.visual.mask.is_some() && qicut_mask_stroke_is_valid(stroke)
                        })
                        || !clip.audio_gain.is_finite()
                        || !(0.0..=100.0).contains(&clip.audio_gain)
                        || !clip.audio_pan.is_finite()
                        || !(-1.0..=1.0).contains(&clip.audio_pan)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "invalid_clip_visual",
                            &format!("{clip_path}.visual"),
                            "Clip position, dimensions, rotation, transform anchor, opacity, crop, audio gain, or audio pan is outside the supported range.",
                        );
                    }
                    if clip.visual.effects.len() > 64 {
                        push_diagnostic(
                            &mut diagnostics,
                            "clip_effect_limit_exceeded",
                            &format!("{clip_path}.visual.effects"),
                            "A clip may contain at most 64 ordered effects.",
                        );
                    }
                    for (effect_index, effect) in clip.visual.effects.iter().enumerate() {
                        if !qicut_effect_is_valid(effect) {
                            push_diagnostic(
                                &mut diagnostics,
                                "invalid_clip_effect",
                                &format!("{clip_path}.visual.effects[{effect_index}]"),
                                "Clip effect parameters must be finite and within the documented QiCut ranges.",
                            );
                        }
                        if let QiCutEffect::Lut3d { lut_id } = effect
                            && !self.luts.iter().any(|lut| lut.id == *lut_id)
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "missing_clip_lut",
                                &format!("{clip_path}.visual.effects[{effect_index}].lut_id"),
                                "A 3D LUT effect must reference a registered project LUT.",
                            );
                        }
                    }
                    if !qicut_color_adjust_is_valid(&clip.visual.color_adjust) {
                        push_diagnostic(
                            &mut diagnostics,
                            "invalid_clip_color_adjust",
                            &format!("{clip_path}.visual.color_adjust"),
                            "Color adjustment values must be finite and within the documented QiCut/OpenFilm ranges.",
                        );
                    }
                    if !qicut_color_wheels_are_valid(&clip.visual.color_wheels) {
                        push_diagnostic(
                            &mut diagnostics,
                            "invalid_clip_color_wheels",
                            &format!("{clip_path}.visual.color_wheels"),
                            "Color wheel gains must be finite and within the documented OpenFilm zone ranges.",
                        );
                    }
                    match clip.timeline_duration_us() {
                        Some(duration) if clip.start_us.checked_add(duration).is_some() => {
                            let fade_origin = if clip.audio_fade_origin_duration_us == 0 {
                                duration
                            } else {
                                clip.audio_fade_origin_duration_us
                            };
                            let fade_end = clip
                                .audio_fade_offset_us
                                .checked_add(duration)
                                .is_some_and(|end| end <= fade_origin);
                            if clip.audio_fade_in_us > fade_origin
                                || clip.audio_fade_out_us > fade_origin
                                || !fade_end
                                || (clip.audio_fade_origin_duration_us == 0
                                    && clip.audio_fade_offset_us != 0)
                            {
                                push_diagnostic(
                                    &mut diagnostics,
                                    "audio_fade_exceeds_clip",
                                    &clip_path,
                                    "Audio fades and split offsets must remain within the original clip timeline duration.",
                                );
                            }
                            let visual_fade_origin = if clip.visual_fade_origin_duration_us == 0 {
                                duration
                            } else {
                                clip.visual_fade_origin_duration_us
                            };
                            let visual_fade_end = clip
                                .visual_fade_offset_us
                                .checked_add(duration)
                                .is_some_and(|end| end <= visual_fade_origin);
                            if clip.visual_fade_in_us > visual_fade_origin
                                || clip.visual_fade_out_us > visual_fade_origin
                                || !visual_fade_end
                                || (clip.visual_fade_origin_duration_us == 0
                                    && clip.visual_fade_offset_us != 0)
                            {
                                push_diagnostic(
                                    &mut diagnostics,
                                    "visual_fade_exceeds_clip",
                                    &clip_path,
                                    "Picture fades and split offsets must remain within the original clip timeline duration.",
                                );
                            }
                        }
                        Some(_) => push_diagnostic(
                            &mut diagnostics,
                            "timeline_range_overflow",
                            &clip_path,
                            "Clip timeline start plus duration exceeds the supported time range.",
                        ),
                        None => push_diagnostic(
                            &mut diagnostics,
                            "invalid_clip_range",
                            &clip_path,
                            "Source out must be after source in and playback rate must be between 0.1× and 100×.",
                        ),
                    }
                    match clip
                        .timeline_duration_us()
                        .and_then(|duration| clip.animation_offset_us.checked_add(duration))
                    {
                        Some(animation_end_us) => validate_clip_animations(
                            &clip.animations,
                            animation_end_us,
                            track.kind,
                            clip.visual.mask,
                            &clip_path,
                            &mut diagnostics,
                        ),
                        None if !clip.animations.is_empty() => push_diagnostic(
                            &mut diagnostics,
                            "clip_animation_time_overflow",
                            &format!("{clip_path}.animation_offset_us"),
                            "Clip animation offset plus duration exceeds the supported time range.",
                        ),
                        None => {}
                    }
                    match &clip.source {
                        QiCutClipSource::Asset { asset_id } => {
                            match self.assets.iter().find(|asset| asset.id == *asset_id) {
                                Some(asset) => {
                                    if asset
                                        .duration_us
                                        .is_some_and(|duration| clip.source_out_us > duration)
                                    {
                                        push_diagnostic(
                                            &mut diagnostics,
                                            "clip_exceeds_asset_duration",
                                            &format!("{clip_path}.source_out_us"),
                                            "Clip source out exceeds the registered asset duration.",
                                        );
                                    }
                                }
                                None => push_diagnostic(
                                    &mut diagnostics,
                                    "missing_asset",
                                    &format!("{clip_path}.source.asset_id"),
                                    "The referenced asset is not registered in the project.",
                                ),
                            }
                        }
                        QiCutClipSource::Composition { composition_id } => {
                            match self
                                .compositions
                                .iter()
                                .find(|item| item.id == *composition_id)
                            {
                                Some(composition) => {
                                    if clip.source_out_us > composition.duration_us {
                                        push_diagnostic(
                                            &mut diagnostics,
                                            "clip_exceeds_composition_duration",
                                            &format!("{clip_path}.source_out_us"),
                                            "Clip source out exceeds the referenced composition duration.",
                                        );
                                    }
                                }
                                None => push_diagnostic(
                                    &mut diagnostics,
                                    "missing_composition",
                                    &format!("{clip_path}.source.composition_id"),
                                    "The referenced composition does not exist.",
                                ),
                            }
                        }
                    }
                }
            }
        }

        for (composition_index, composition) in self.compositions.iter().enumerate() {
            let composition_path = format!("compositions[{composition_index}]");
            claim_id(
                &composition.id,
                &format!("{composition_path}.id"),
                &mut ids,
                &mut diagnostics,
            );
            if composition.width == 0
                || composition.height == 0
                || composition.width > 16_384
                || composition.height > 16_384
                || composition.duration_us == 0
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_composition_bounds",
                    &composition_path,
                    "Composition dimensions and duration must be positive and within supported bounds.",
                );
            }
            for (layer_index, layer) in composition.layers.iter().enumerate() {
                let layer_path = format!("{composition_path}.layers[{layer_index}]");
                claim_id(
                    &layer.id,
                    &format!("{layer_path}.id"),
                    &mut ids,
                    &mut diagnostics,
                );
                validate_layer_content(&layer.content, &layer_path, self, &mut diagnostics);
                if !qicut_layer_visual_is_valid(&layer.visual) {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_layer_visual",
                        &format!("{layer_path}.visual"),
                        "Layer position and rotation must be finite, opacity must be between 0 and 1, optional dimensions must be within 1..=16384, and crop insets must be finite percentages within -100..=100.",
                    );
                }
                for (animation_index, animation) in layer.animations.iter().enumerate() {
                    let animation_path = format!("{layer_path}.animations[{animation_index}]");
                    if layer.animations[..animation_index]
                        .iter()
                        .any(|existing| existing.property == animation.property)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "duplicate_animation_property",
                            &animation_path,
                            "A layer may contain only one animation track per property.",
                        );
                    }
                    if animation.property == QiCutAnimatedProperty::Text
                        && !matches!(&layer.content, QiCutLayerContent::Text { .. })
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_animation_on_non_text_layer",
                            &animation_path,
                            "The text property can only be animated on a text layer.",
                        );
                    }
                    if qicut_is_mask_animation(animation.property) && layer.visual.mask.is_none() {
                        push_diagnostic(
                            &mut diagnostics,
                            "mask_animation_without_mask",
                            &animation_path,
                            "Mask parameter keyframes require a geometric layer mask.",
                        );
                    }
                    if let Some(mask) = layer.visual.mask
                        && qicut_is_mask_animation(animation.property)
                        && !qicut_mask_animation_supports_shape(animation.property, mask.shape)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "mask_animation_incompatible_with_shape",
                            &animation_path,
                            "Ellipse masks cannot rotate, feather keyframes do not apply to star/heart masks, and corner radius keyframes require a rectangle mask.",
                        );
                    }
                    let mut previous_time = None;
                    for (keyframe_index, keyframe) in animation.keyframes.iter().enumerate() {
                        let keyframe_path = format!("{animation_path}.keyframes[{keyframe_index}]");
                        if keyframe.at_us > composition.duration_us {
                            push_diagnostic(
                                &mut diagnostics,
                                "keyframe_out_of_range",
                                &format!("{keyframe_path}.at_us"),
                                "Keyframe time exceeds the composition duration.",
                            );
                        }
                        if previous_time.is_some_and(|time| keyframe.at_us <= time) {
                            push_diagnostic(
                                &mut diagnostics,
                                "keyframes_not_strictly_ordered",
                                &keyframe_path,
                                "Keyframes must be ordered by strictly increasing time.",
                            );
                        }
                        previous_time = Some(keyframe.at_us);
                        validate_keyframe_value(
                            animation.property,
                            &keyframe.value,
                            &keyframe_path,
                            &mut diagnostics,
                        );
                        validate_keyframe_easing(keyframe, &keyframe_path, &mut diagnostics);
                    }
                }
                if let Some(text_animation) = &layer.text_animation {
                    let animation_path = format!("{layer_path}.text_animation");
                    if !matches!(&layer.content, QiCutLayerContent::Text { .. }) {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_split_animation_on_non_text_layer",
                            &animation_path,
                            "A split text animation can only be used with a native text layer.",
                        );
                    }
                    if layer
                        .animations
                        .iter()
                        .any(|animation| animation.property == QiCutAnimatedProperty::Text)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "conflicting_text_animations",
                            &animation_path,
                            "A split text animation and text-value keyframes cannot be active on the same layer.",
                        );
                    }
                    if let QiCutLayerContent::Text { text, .. } = &layer.content {
                        let unit_count = text_animation.unit_count(text);
                        if unit_count > QICUT_TEXT_ANIMATION_UNIT_LIMIT {
                            push_diagnostic(
                                &mut diagnostics,
                                "text_animation_unit_limit_exceeded",
                                &animation_path,
                                "A split text animation may schedule at most 2048 text units.",
                            );
                        }
                        if text_animation.start_us >= composition.duration_us && unit_count > 0 {
                            push_diagnostic(
                                &mut diagnostics,
                                "text_animation_start_out_of_range",
                                &format!("{animation_path}.start_us"),
                                "A split text animation must start before the composition ends.",
                            );
                        }
                    }
                    let stagger_us = text_animation.resolved_stagger_us();
                    if stagger_us > 60_000_000 {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_animation_stagger_out_of_range",
                            &format!("{animation_path}.stagger_us"),
                            "Text-unit stagger must be no greater than 60 seconds.",
                        );
                    }
                    if text_animation.duration_us > QICUT_TEXT_ANIMATION_DURATION_LIMIT_US {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_animation_duration_out_of_range",
                            &format!("{animation_path}.duration_us"),
                            "A split text unit must animate for no more than 60 seconds.",
                        );
                    }
                    let unit_count = match &layer.content {
                        QiCutLayerContent::Text { text, .. } => text_animation.unit_count(text),
                        _ => 0,
                    };
                    if unit_count > 0 {
                        let last_turn = (unit_count - 1) as u64;
                        let schedule_fits = last_turn
                            .checked_mul(stagger_us)
                            .and_then(|offset| text_animation.start_us.checked_add(offset))
                            .and_then(|start| {
                                start.checked_add(text_animation.resolved_duration_us())
                            })
                            .is_some();
                        if !schedule_fits {
                            push_diagnostic(
                                &mut diagnostics,
                                "text_animation_schedule_overflow",
                                &animation_path,
                                "Text-unit start, stagger, and duration must fit the integer microsecond timeline.",
                            );
                        }
                    }
                }
            }
        }

        if self.review_annotations.len() > 100_000 {
            push_diagnostic(
                &mut diagnostics,
                "review_annotation_limit_exceeded",
                "review_annotations",
                "A project may contain at most 100000 review annotations.",
            );
        }
        for (annotation_index, annotation) in self.review_annotations.iter().enumerate() {
            let annotation_path = format!("review_annotations[{annotation_index}]");
            claim_id(
                &annotation.id,
                &format!("{annotation_path}.id"),
                &mut ids,
                &mut diagnostics,
            );
            if !self
                .sequences
                .iter()
                .any(|sequence| sequence.id == annotation.sequence_id)
            {
                push_diagnostic(
                    &mut diagnostics,
                    "missing_review_sequence",
                    &format!("{annotation_path}.sequence_id"),
                    "Review annotations must reference an existing sequence.",
                );
            }
            let invalid_time = annotation
                .end_us
                .is_some_and(|end_us| end_us <= annotation.start_us);
            let invalid_body = annotation.body.trim().is_empty()
                || annotation.body.chars().count() > QICUT_CAPTION_MAX_TEXT_CHARS
                || annotation.body.chars().any(|character| {
                    character == '\0'
                        || (character.is_control() && character != '\n' && character != '\t')
                });
            let invalid_author = annotation.author.as_ref().is_some_and(|author| {
                author.chars().count() > 128 || author.chars().any(char::is_control)
            });
            let invalid_region = annotation.region.is_some_and(|region| {
                !region.x.is_finite()
                    || !region.y.is_finite()
                    || !region.width.is_finite()
                    || !region.height.is_finite()
                    || region.x < 0.0
                    || region.y < 0.0
                    || region.width <= 0.0
                    || region.height <= 0.0
                    || region.x + region.width > 1.0
                    || region.y + region.height > 1.0
            });
            if invalid_time || invalid_body || invalid_author || invalid_region {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_review_annotation",
                    &annotation_path,
                    "Review notes need valid text, a positive optional time range, an optional author up to 128 characters, and an in-bounds normalized frame region.",
                );
            }
            if annotation.replies.len() > QICUT_REVIEW_REPLY_LIMIT {
                push_diagnostic(
                    &mut diagnostics,
                    "review_reply_limit_exceeded",
                    &format!("{annotation_path}.replies"),
                    "A review annotation may contain at most 1000 replies.",
                );
            }
            for (reply_index, reply) in annotation.replies.iter().enumerate() {
                let reply_path = format!("{annotation_path}.replies[{reply_index}]");
                claim_id(
                    &reply.id,
                    &format!("{reply_path}.id"),
                    &mut ids,
                    &mut diagnostics,
                );
                let invalid_reply_body = reply.body.trim().is_empty()
                    || reply.body.chars().count() > QICUT_CAPTION_MAX_TEXT_CHARS
                    || reply.body.chars().any(|character| {
                        character == '\0'
                            || (character.is_control() && character != '\n' && character != '\t')
                    });
                let invalid_reply_author = reply.author.as_ref().is_some_and(|author| {
                    author.chars().count() > 128 || author.chars().any(char::is_control)
                });
                if invalid_reply_body || invalid_reply_author {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_review_reply",
                        &reply_path,
                        "Review replies need valid text and an optional author up to 128 characters.",
                    );
                }
            }
        }

        if self.canvases.len() > QICUT_CANVAS_BOARD_LIMIT {
            push_diagnostic(
                &mut diagnostics,
                "canvas_board_limit_exceeded",
                "canvases",
                "A project may contain at most 100 Canvas boards.",
            );
        }
        let available_assets = self
            .assets
            .iter()
            .map(|asset| asset.id.as_str())
            .collect::<BTreeSet<_>>();
        for (board_index, board) in self.canvases.iter().enumerate() {
            let board_path = format!("canvases[{board_index}]");
            claim_id(
                &board.id,
                &format!("{board_path}.id"),
                &mut ids,
                &mut diagnostics,
            );
            for (node_index, node) in board.nodes.iter().enumerate() {
                claim_id(
                    &node.id,
                    &format!("{board_path}.nodes[{node_index}].id"),
                    &mut ids,
                    &mut diagnostics,
                );
                for asset_id in qicut_canvas_node_asset_ids(&node.kind) {
                    if !available_assets.contains(asset_id) {
                        push_diagnostic(
                            &mut diagnostics,
                            "missing_canvas_asset",
                            &format!("{board_path}.nodes[{node_index}]"),
                            &format!("Canvas node references unregistered QiCut asset {asset_id}."),
                        );
                    }
                }
            }
            for (edge_index, edge) in board.edges.iter().enumerate() {
                claim_id(
                    &edge.id,
                    &format!("{board_path}.edges[{edge_index}].id"),
                    &mut ids,
                    &mut diagnostics,
                );
            }
            for canvas_diagnostic in board.diagnostics() {
                push_diagnostic(
                    &mut diagnostics,
                    &canvas_diagnostic.code,
                    &format!("{board_path}.{}", canvas_diagnostic.path),
                    &canvas_diagnostic.message,
                );
            }
        }
        diagnostics
    }

    pub fn is_valid(&self) -> bool {
        self.diagnostics().is_empty()
    }
}

fn validate_layer_content(
    content: &QiCutLayerContent,
    path: &str,
    project: &QiCutProject,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    match content {
        QiCutLayerContent::Text {
            text,
            font_family,
            font_size_px,
            color,
        } => {
            if font_family.trim().is_empty()
                || font_family.chars().any(char::is_control)
                || font_family.len() > 256
                || text.len() > 16_384
                || text.contains('\0')
                || !font_size_px.is_finite()
                || *font_size_px <= 0.0
                || *font_size_px > 16_384.0
            {
                push_diagnostic(
                    diagnostics,
                    "invalid_text_style",
                    path,
                    "Text layers need a bounded font family and text value, and a font size within 0..=16384 px.",
                );
            }
            if !qicut_color_is_valid(color) {
                push_diagnostic(
                    diagnostics,
                    "invalid_layer_color",
                    &format!("{path}.content.color"),
                    "Text color must be a standard color name or a 3/4/6/8 digit hexadecimal color.",
                );
            }
        }
        QiCutLayerContent::Asset { asset_id } => {
            if !project.assets.iter().any(|asset| asset.id == *asset_id) {
                push_diagnostic(
                    diagnostics,
                    "missing_asset",
                    &format!("{path}.content.asset_id"),
                    "The referenced asset is not registered in the project.",
                );
            }
        }
        QiCutLayerContent::Composition { composition_id } => {
            if !project
                .compositions
                .iter()
                .any(|item| item.id == *composition_id)
            {
                push_diagnostic(
                    diagnostics,
                    "missing_composition",
                    &format!("{path}.content.composition_id"),
                    "The referenced composition does not exist.",
                );
            }
        }
        QiCutLayerContent::Shape { fill, .. } => {
            if !qicut_color_is_valid(fill) {
                push_diagnostic(
                    diagnostics,
                    "invalid_layer_color",
                    &format!("{path}.content.fill"),
                    "Shape fill must be a standard color name or a 3/4/6/8 digit hexadecimal color.",
                );
            }
        }
    }
}

fn qicut_color_is_valid(color: &str) -> bool {
    if let Some(hex) = color.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    !color.is_empty() && color.len() <= 32 && color.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn qicut_layer_visual_is_valid(visual: &QiCutLayerVisual) -> bool {
    visual.x_px.is_finite()
        && visual.y_px.is_finite()
        && visual.rotation_deg.is_finite()
        && visual.opacity.is_finite()
        && (0.0..=1.0).contains(&visual.opacity)
        && visual
            .width_px
            .is_none_or(|dimension| (1..=16_384).contains(&dimension))
        && visual
            .height_px
            .is_none_or(|dimension| (1..=16_384).contains(&dimension))
        && qicut_crop_is_valid(visual.crop)
        && visual.mask.as_ref().is_none_or(qicut_mask_is_valid)
        && visual
            .mask_fade
            .as_ref()
            .is_none_or(qicut_mask_fade_is_valid)
        && visual
            .mask_stroke
            .as_ref()
            .is_none_or(|stroke| visual.mask.is_some() && qicut_mask_stroke_is_valid(stroke))
        && qicut_transform_anchor_is_valid(visual.anchor)
}

fn qicut_mask_fade_is_valid(fade: &QiCutMaskFade) -> bool {
    (fade.top || fade.right || fade.bottom || fade.left)
        && fade.size_percent.is_finite()
        && (0.5..=50.0).contains(&fade.size_percent)
}

fn qicut_mask_stroke_is_valid(stroke: &QiCutMaskStroke) -> bool {
    stroke.width_percent.is_finite()
        && (0.0..=100_000.0).contains(&stroke.width_percent)
        && matches!(stroke.color.len(), 7 | 9)
        && stroke.color.starts_with('#')
        && stroke.color[1..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
}

fn qicut_mask_is_valid(mask: &QiCutMask) -> bool {
    let sized_shape = matches!(
        mask.shape,
        QiCutMaskShape::Ellipse
            | QiCutMaskShape::Rect
            | QiCutMaskShape::Star
            | QiCutMaskShape::Heart
    );
    mask.x_percent.is_finite()
        && (-500.0..=600.0).contains(&mask.x_percent)
        && mask.y_percent.is_finite()
        && (-500.0..=600.0).contains(&mask.y_percent)
        && mask.width_percent.is_finite()
        && (if sized_shape {
            (0.5..=1000.0).contains(&mask.width_percent)
        } else {
            (0.0..=1000.0).contains(&mask.width_percent)
        })
        && mask.height_percent.is_finite()
        && (if sized_shape || mask.shape == QiCutMaskShape::Mirror {
            (0.5..=1000.0).contains(&mask.height_percent)
        } else {
            (0.0..=1000.0).contains(&mask.height_percent)
        })
        && mask.rotation_deg.is_finite()
        && (-180.0..=180.0).contains(&mask.rotation_deg)
        && (mask.shape != QiCutMaskShape::Ellipse || mask.rotation_deg == 0.0)
        && mask.feather_percent.is_finite()
        && (0.0..=100.0).contains(&mask.feather_percent)
        && (!matches!(mask.shape, QiCutMaskShape::Star | QiCutMaskShape::Heart)
            || mask.feather_percent == 0.0)
        && mask.radius_percent.is_finite()
        && (0.0..=100.0).contains(&mask.radius_percent)
}

fn qicut_crop_is_valid(crop: QiCutCrop) -> bool {
    [
        crop.top_percent,
        crop.right_percent,
        crop.bottom_percent,
        crop.left_percent,
    ]
    .into_iter()
    .all(|percent| percent.is_finite() && (-100.0..=100.0).contains(&percent))
}

fn qicut_transform_anchor_is_valid(anchor: QiCutTransformAnchor) -> bool {
    [anchor.x_offset_px, anchor.y_offset_px]
        .into_iter()
        .all(|offset| offset.is_finite() && (-65_536.0..=65_536.0).contains(&offset))
}

fn qicut_effect_is_valid(effect: &QiCutEffect) -> bool {
    match effect {
        QiCutEffect::Brightness { value } => value.is_finite() && (-1.0..=1.0).contains(value),
        QiCutEffect::Contrast { value } => value.is_finite() && (0.0..=4.0).contains(value),
        QiCutEffect::Saturation { value } => value.is_finite() && (0.0..=3.0).contains(value),
        QiCutEffect::Gamma { value } => value.is_finite() && (0.1..=10.0).contains(value),
        QiCutEffect::Hue { degrees } => degrees.is_finite() && (-360.0..=360.0).contains(degrees),
        QiCutEffect::BoxBlur { radius_px } => {
            radius_px.is_finite() && (0.0..=64.0).contains(radius_px)
        }
        QiCutEffect::GaussianBlur { sigma_px } => {
            sigma_px.is_finite() && (0.0..=64.0).contains(sigma_px)
        }
        QiCutEffect::CssGlow { sigma_px } => {
            sigma_px.is_finite() && (0.0..=64.0).contains(sigma_px)
        }
        QiCutEffect::CssDropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            color,
            alpha,
        } => {
            offset_x_px.is_finite()
                && (-4096.0..=4096.0).contains(offset_x_px)
                && offset_y_px.is_finite()
                && (-4096.0..=4096.0).contains(offset_y_px)
                && sigma_px.is_finite()
                && (0.0..=64.0).contains(sigma_px)
                && color.len() == 6
                && color.bytes().all(|byte| byte.is_ascii_hexdigit())
                && alpha.is_finite()
                && (0.0..=1.0).contains(alpha)
        }
        QiCutEffect::FilterBrightness { factor } | QiCutEffect::FilterContrast { factor } => {
            factor.is_finite() && (0.0..=4.0).contains(factor)
        }
        QiCutEffect::FilterSaturation { factor } => {
            factor.is_finite() && (0.0..=3.0).contains(factor)
        }
        QiCutEffect::FilterGrayscale { amount } | QiCutEffect::FilterInvert { amount } => {
            amount.is_finite() && (0.0..=1.0).contains(amount)
        }
        QiCutEffect::ChromaKey {
            color,
            similarity,
            blend,
        } => {
            color.len() == 6
                && color.bytes().all(|byte| byte.is_ascii_hexdigit())
                && similarity.is_finite()
                && (0.00001..=1.0).contains(similarity)
                && blend.is_finite()
                && (0.0..=1.0).contains(blend)
        }
        QiCutEffect::RgbCurves {
            master,
            red,
            green,
            blue,
        } => [master, red, green, blue]
            .into_iter()
            .all(|curve| qicut_rgb_curve_is_valid(curve)),
        QiCutEffect::HueCurves { curves } => qicut_hue_curves_are_valid(curves),
        QiCutEffect::Lut3d { lut_id } => {
            !lut_id.is_empty()
                && lut_id.len() <= 64
                && lut_id.bytes().all(|character| {
                    character.is_ascii_alphanumeric() || b"_-".contains(&character)
                })
        }
    }
}

fn qicut_hue_curves_are_valid(curves: &QiCutHueCurves) -> bool {
    let entries = [
        (&curves.hue_hue, -4.0, 4.0, true),
        (&curves.hue_sat, 0.0, 4.0, false),
        (&curves.hue_lum, 0.0, 4.0, false),
        (&curves.lum_sat, 0.0, 4.0, false),
        (&curves.sat_sat, 0.0, 4.0, true),
        (&curves.lum_lum, -4.0, 4.0, true),
        (&curves.sat_lum, 0.0, 4.0, false),
        (&curves.hue_fx, -1.0, 1.0, false),
    ];
    let total_points = entries
        .iter()
        .map(|(points, ..)| points.len())
        .sum::<usize>();
    // Four periodic curves gain two seam points before fitting; a 56-point input cap keeps the
    // worst-case fitted knot count within OpenColorIO's 120-knot grading-op limit.
    (2 * 8..=56).contains(&total_points)
        && entries
            .iter()
            .all(|(points, minimum_y, maximum_y, monotone)| {
                (2..=32).contains(&points.len())
                    && points.iter().enumerate().all(|(index, point)| {
                        point[0].is_finite()
                            && (0.0..=1.0).contains(&point[0])
                            && point[1].is_finite()
                            && (*minimum_y..=*maximum_y).contains(&point[1])
                            && (index == 0
                                || (point[0] > points[index - 1][0]
                                    && (!monotone || point[1] >= points[index - 1][1])))
                    })
            })
        && curves.hue_hue.first().is_some_and(|point| point[0] >= 0.0)
        && curves.hue_hue.last().is_some_and(|point| point[0] <= 1.0)
        && curves.hue_hue.first().is_some_and(|first| {
            curves
                .hue_hue
                .last()
                .is_some_and(|last| last[1] - 1.0 <= first[1])
        })
}

fn qicut_rgb_curve_is_valid(points: &[[f64; 2]]) -> bool {
    if !(2..=32).contains(&points.len())
        || points.first().is_none_or(|point| point[0] != 0.0)
        || points.last().is_none_or(|point| point[0] != 1.0)
    {
        return false;
    }
    points.iter().enumerate().all(|(index, point)| {
        point
            .iter()
            .all(|coordinate| coordinate.is_finite() && (0.0..=1.0).contains(coordinate))
            && (index == 0
                || (point[0] > points[index - 1][0] && point[1] >= points[index - 1][1] && {
                    let left = points[index - 1][0] as f32;
                    let right = point[0] as f32;
                    let midpoint = left + (right - left) * 0.5;
                    left < midpoint && midpoint < right
                }))
    })
}

fn qicut_color_adjust_is_valid(adjust: &QiCutColorAdjust) -> bool {
    adjust.temperature.is_finite()
        && (-100.0..=100.0).contains(&adjust.temperature)
        && adjust.tint.is_finite()
        && (-100.0..=100.0).contains(&adjust.tint)
        && adjust.exposure.is_finite()
        && (-4.0..=4.0).contains(&adjust.exposure)
        && adjust.contrast.is_finite()
        && (-100.0..=100.0).contains(&adjust.contrast)
        && adjust.highlights.is_finite()
        && (-100.0..=100.0).contains(&adjust.highlights)
        && adjust.shadows.is_finite()
        && (-100.0..=100.0).contains(&adjust.shadows)
        && adjust.saturation.is_finite()
        && (-100.0..=100.0).contains(&adjust.saturation)
}

fn qicut_color_wheels_are_valid(wheels: &QiCutColorWheels) -> bool {
    qicut_color_wheel_is_valid(wheels.shadows, 0.2, 1.8)
        && qicut_color_wheel_is_valid(wheels.midtones, 0.1, 1.9)
        && qicut_color_wheel_is_valid(wheels.highlights, 0.2, 1.8)
}

fn qicut_color_wheel_is_valid(wheel: QiCutColorWheel, minimum: f64, maximum: f64) -> bool {
    [wheel.red, wheel.green, wheel.blue, wheel.master]
        .into_iter()
        .all(|gain| gain.is_finite() && (minimum..=maximum).contains(&gain))
}

fn validate_keyframe_value(
    property: QiCutAnimatedProperty,
    value: &QiCutValue,
    path: &str,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    let matches = match (property, value) {
        (QiCutAnimatedProperty::Position, QiCutValue::Vector2 { x, y }) => {
            x.is_finite() && y.is_finite()
        }
        (QiCutAnimatedProperty::Scale, QiCutValue::Vector2 { x, y }) => {
            x.is_finite() && y.is_finite() && *x > 0.0 && *y > 0.0
        }
        (QiCutAnimatedProperty::Anchor, QiCutValue::Vector2 { x, y }) => {
            x.is_finite() && y.is_finite() && x.abs() <= 65_536.0 && y.abs() <= 65_536.0
        }
        (QiCutAnimatedProperty::RotationDeg, QiCutValue::Scalar { value })
        | (QiCutAnimatedProperty::Opacity, QiCutValue::Scalar { value }) => {
            value.is_finite()
                && (property != QiCutAnimatedProperty::Opacity || (0.0..=1.0).contains(value))
        }
        (QiCutAnimatedProperty::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            x.is_finite()
                && y.is_finite()
                && (-500.0..=600.0).contains(x)
                && (-500.0..=600.0).contains(y)
        }
        (QiCutAnimatedProperty::MaskSize, QiCutValue::Vector2 { x, y }) => {
            x.is_finite()
                && y.is_finite()
                && (0.5..=1000.0).contains(x)
                && (0.5..=1000.0).contains(y)
        }
        (QiCutAnimatedProperty::MaskRotationDeg, QiCutValue::Scalar { value }) => {
            value.is_finite() && (-180.0..=180.0).contains(value)
        }
        (QiCutAnimatedProperty::MaskFeatherPercent, QiCutValue::Scalar { value })
        | (QiCutAnimatedProperty::MaskRadiusPercent, QiCutValue::Scalar { value }) => {
            value.is_finite() && (0.0..=100.0).contains(value)
        }
        (QiCutAnimatedProperty::FilterBrightness, QiCutValue::Scalar { value })
        | (QiCutAnimatedProperty::FilterContrast, QiCutValue::Scalar { value }) => {
            value.is_finite() && (0.0..=4.0).contains(value)
        }
        (QiCutAnimatedProperty::FilterSaturation, QiCutValue::Scalar { value }) => {
            value.is_finite() && (0.0..=3.0).contains(value)
        }
        (QiCutAnimatedProperty::FilterHueDeg, QiCutValue::Scalar { value }) => {
            value.is_finite() && (-36_000.0..=36_000.0).contains(value)
        }
        (QiCutAnimatedProperty::FilterGrayscale, QiCutValue::Scalar { value })
        | (QiCutAnimatedProperty::FilterInvert, QiCutValue::Scalar { value }) => {
            value.is_finite() && (0.0..=1.0).contains(value)
        }
        (QiCutAnimatedProperty::FilterGlowPx, QiCutValue::Scalar { value }) => {
            value.is_finite() && (0.0..=64.0).contains(value)
        }
        (QiCutAnimatedProperty::FilterBlurPx, QiCutValue::Scalar { value }) => {
            value.is_finite() && (0.0..=64.0).contains(value)
        }
        (QiCutAnimatedProperty::Text, QiCutValue::Text { value }) => {
            value.len() <= 16_384 && !value.contains('\0')
        }
        _ => false,
    };
    if !matches {
        push_diagnostic(
            diagnostics,
            "keyframe_value_type_mismatch",
            path,
            "Keyframe value type or range does not match the animated property.",
        );
    }
}

fn validate_keyframe_easing(
    keyframe: &QiCutKeyframe,
    path: &str,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    match (keyframe.easing, keyframe.bezier) {
        (QiCutEasing::Bezier, Some(curve)) if !curve.is_valid() => push_diagnostic(
            diagnostics,
            "invalid_keyframe_bezier",
            &format!("{path}.bezier"),
            "Bezier control points must contain finite x and y coordinates within 0..=1.",
        ),
        (QiCutEasing::Bezier, _) | (_, None) => {}
        (_, Some(_)) => push_diagnostic(
            diagnostics,
            "bezier_controls_without_bezier_easing",
            &format!("{path}.bezier"),
            "Bezier control points can only be set when keyframe easing is bezier.",
        ),
    }
}

fn validate_clip_animations(
    animations: &[QiCutAnimationTrack],
    animation_end_us: u64,
    track_kind: QiCutTrackKind,
    mask: Option<QiCutMask>,
    clip_path: &str,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    for (animation_index, animation) in animations.iter().enumerate() {
        let path = format!("{clip_path}.animations[{animation_index}]");
        if animations[..animation_index]
            .iter()
            .any(|existing| existing.property == animation.property)
        {
            push_diagnostic(
                diagnostics,
                "duplicate_animation_property",
                &path,
                "A clip may contain only one animation track per property.",
            );
        }
        let is_visual_track = matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay);
        if !is_visual_track
            || !matches!(
                animation.property,
                QiCutAnimatedProperty::Position
                    | QiCutAnimatedProperty::Scale
                    | QiCutAnimatedProperty::Anchor
                    | QiCutAnimatedProperty::RotationDeg
                    | QiCutAnimatedProperty::Opacity
                    | QiCutAnimatedProperty::MaskPosition
                    | QiCutAnimatedProperty::MaskSize
                    | QiCutAnimatedProperty::MaskRotationDeg
                    | QiCutAnimatedProperty::MaskFeatherPercent
                    | QiCutAnimatedProperty::MaskRadiusPercent
                    | QiCutAnimatedProperty::FilterBrightness
                    | QiCutAnimatedProperty::FilterContrast
                    | QiCutAnimatedProperty::FilterSaturation
                    | QiCutAnimatedProperty::FilterHueDeg
                    | QiCutAnimatedProperty::FilterGrayscale
                    | QiCutAnimatedProperty::FilterInvert
                    | QiCutAnimatedProperty::FilterBlurPx
                    | QiCutAnimatedProperty::FilterGlowPx
            )
        {
            push_diagnostic(
                diagnostics,
                "unsupported_clip_animation_property",
                &path,
                "Video and overlay clips support transform, opacity, and CSS filter keyframes.",
            );
        }
        if qicut_is_mask_animation(animation.property) && mask.is_none() {
            push_diagnostic(
                diagnostics,
                "mask_animation_without_mask",
                &path,
                "Mask parameter keyframes require a geometric clip mask.",
            );
        }
        if mask.is_some_and(|mask| {
            qicut_is_mask_animation(animation.property)
                && !qicut_mask_animation_supports_shape(animation.property, mask.shape)
        }) {
            push_diagnostic(
                diagnostics,
                "mask_animation_incompatible_with_shape",
                &path,
                "Ellipse masks cannot rotate, feather keyframes do not apply to star/heart masks, and corner radius keyframes require a rectangle mask.",
            );
        }
        let mut previous_time = None;
        for (keyframe_index, keyframe) in animation.keyframes.iter().enumerate() {
            let keyframe_path = format!("{path}.keyframes[{keyframe_index}]");
            if keyframe.at_us > animation_end_us {
                push_diagnostic(
                    diagnostics,
                    "keyframe_out_of_range",
                    &format!("{keyframe_path}.at_us"),
                    "Keyframe time exceeds the clip animation range.",
                );
            }
            if previous_time.is_some_and(|time| keyframe.at_us <= time) {
                push_diagnostic(
                    diagnostics,
                    "keyframes_not_strictly_ordered",
                    &keyframe_path,
                    "Keyframes must be ordered by strictly increasing time.",
                );
            }
            previous_time = Some(keyframe.at_us);
            validate_keyframe_value(
                animation.property,
                &keyframe.value,
                &keyframe_path,
                diagnostics,
            );
            validate_keyframe_easing(keyframe, &keyframe_path, diagnostics);
        }
    }
}

fn qicut_is_mask_animation(property: QiCutAnimatedProperty) -> bool {
    matches!(
        property,
        QiCutAnimatedProperty::MaskPosition
            | QiCutAnimatedProperty::MaskSize
            | QiCutAnimatedProperty::MaskRotationDeg
            | QiCutAnimatedProperty::MaskFeatherPercent
            | QiCutAnimatedProperty::MaskRadiusPercent
    )
}

fn qicut_mask_animation_supports_shape(
    property: QiCutAnimatedProperty,
    shape: QiCutMaskShape,
) -> bool {
    match property {
        QiCutAnimatedProperty::MaskRotationDeg => shape != QiCutMaskShape::Ellipse,
        QiCutAnimatedProperty::MaskFeatherPercent => {
            !matches!(shape, QiCutMaskShape::Star | QiCutMaskShape::Heart)
        }
        QiCutAnimatedProperty::MaskRadiusPercent => shape == QiCutMaskShape::Rect,
        _ => true,
    }
}

fn claim_id(
    id: &str,
    path: &str,
    ids: &mut BTreeSet<String>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    let valid = !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'));
    if !valid {
        push_diagnostic(
            diagnostics,
            "invalid_id",
            path,
            "IDs must contain 1-128 ASCII letters, digits, periods, underscores, or hyphens.",
        );
    } else if !ids.insert(id.to_owned()) {
        push_diagnostic(
            diagnostics,
            "duplicate_id",
            path,
            "ID is not unique in this project.",
        );
    }
}

fn is_safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && path
            .split('/')
            .all(|component| !component.is_empty() && component != "." && component != "..")
}

fn push_diagnostic(diagnostics: &mut Vec<QiCutDiagnostic>, code: &str, path: &str, message: &str) {
    diagnostics.push(QiCutDiagnostic {
        code: code.to_owned(),
        path: path.to_owned(),
        message: message.to_owned(),
    });
}
