//! QiCut's versioned, browser-free video project model.
//!
//! This crate owns versioned project data, validation, and bounded static color-transform import.
//! It performs no project filesystem, UI, or media-frame rendering work.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[path = "QiCutCssColor.rs"]
mod qicut_css_color;
pub use qicut_css_color::{
    qicut_css_color_rgba, qicut_css_color_srgb_rgba, qicut_css_color_to_hex,
    qicut_css_named_color_hex, qicut_interpolate_css_color,
    qicut_interpolate_css_color_in_srgb_linear,
};

const QICUT_CUSTOM_MASK_CSS_ANIMATION_KEYFRAME_LIMIT: usize = 32;
const QICUT_CUSTOM_MASK_CSS_ANIMATION_BYTES_LIMIT: usize = 262_144;

#[path = "QiCutAssetMetadata.rs"]
mod qicut_asset_metadata;
pub use qicut_asset_metadata::QiCutAssetMetadata;

#[path = "QiCutAssetMediaProbe.rs"]
mod qicut_asset_media_probe;
pub use qicut_asset_media_probe::{
    QICUT_ASSET_MEDIA_STREAM_LIMIT, QiCutAssetAudioStream, QiCutAssetMediaProbe,
    QiCutAssetVideoStream,
};

#[path = "QiCutParticles.rs"]
mod qicut_particles;
pub use qicut_particles::*;

#[path = "QiCutCanvas.rs"]
mod qicut_canvas;
pub use qicut_canvas::*;
#[path = "QiCutCanvasMaterialLibrary.rs"]
mod qicut_canvas_material_library;
pub use qicut_canvas_material_library::{
    QiCutCanvasMaterial, QiCutCanvasMaterialKind, qicut_canvas_material,
    qicut_canvas_material_catalog,
};
#[path = "QiCutSequenceFrames.rs"]
mod qicut_sequence_frames;
pub use qicut_sequence_frames::{
    qicut_sequence_canvas_for_ratio, qicut_sequence_first_picture_size,
};
#[path = "QiCutTimelineTransitions.rs"]
mod qicut_timeline_transitions;
pub use qicut_timeline_transitions::*;
#[path = "QiCutColorTransform.rs"]
mod qicut_color_transform;
pub use qicut_color_transform::qicut_parse_openfilm_clip_color_grade_ctf as qicut_parse_qicut_clip_color_grade_ctf;
pub use qicut_color_transform::{
    QiCutClipColorGrade, QiCutColorAdjustAcescctLuts, QiCutColorGradeLayer, QiCutCtfLutBakeQuality,
    qicut_color_adjust_acescct_luts, qicut_convert_ctf_lut_to_cube,
    qicut_convert_ctf_lut_to_cube_with_quality, qicut_ctf_direct_lut3d_interpolation,
    qicut_hue_curves_acescct_cube, qicut_parse_openfilm_clip_color_grade_ctf,
    qicut_rgb_curves_acescct_cube,
};
pub use qicut_color_transform::{
    QiCutColorTransformChainEntry, QiCutColorTransformChainRole, QiCutColorTransformChainTarget,
    qicut_convert_openfilm_lut_chain_to_cube,
};
#[path = "QiCutBuiltinInputTransforms.rs"]
mod qicut_builtin_input_transforms;
pub use qicut_builtin_input_transforms::{
    QiCutBuiltinInputTransform, qicut_builtin_input_transform,
    qicut_builtin_input_transform_catalog,
};
#[path = "QiCutBuiltinOutputTransforms.rs"]
mod qicut_builtin_output_transforms;
pub use qicut_builtin_output_transforms::{
    QiCutBuiltinOutputTransform, qicut_builtin_output_transform,
    qicut_builtin_output_transform_catalog,
};
#[path = "QiCutCaptionStyle.rs"]
mod qicut_caption_style;
pub use qicut_caption_style::{
    QICUT_CAPTION_CUE_VISUAL_STYLE_MARKER, QICUT_CAPTION_VISUAL_STYLE_MARKER,
    QiCutCaptionVisualShadowLayer, QiCutCaptionVisualStyle, qicut_caption_font_stretch_percent,
    qicut_caption_visual_style_for_cue, qicut_caption_visual_style_from_styles,
    qicut_update_caption_visual_styles, qicut_update_caption_visual_styles_for_cue,
    qicut_update_caption_visual_styles_for_cues, qicut_update_caption_visual_styles_for_track,
};
#[path = "QiCutCaptionLook.rs"]
mod qicut_caption_look;
pub use qicut_caption_look::{
    QICUT_CAPTION_LOOK_MARKER, QiCutCaptionLook, QiCutCaptionLookDescriptor,
    qicut_caption_look_catalog, qicut_update_caption_look_for_cue,
    qicut_update_caption_look_for_cues, qicut_update_caption_look_styles,
};
#[path = "QiCutCaptionPlacement.rs"]
mod qicut_caption_placement;
pub use qicut_caption_placement::{
    QiCutCaptionAlignment, QiCutCaptionPlacementEdit, qicut_update_caption_cue_placement,
};
#[path = "QiCutCaptionAnimationPreset.rs"]
mod qicut_caption_animation_preset;
pub use qicut_caption_animation_preset::{
    QiCutCaptionAnimationEasing, QiCutCaptionAnimationPreset, qicut_update_caption_animation_preset,
};
#[path = "QiCutCaptionWordEffect.rs"]
mod qicut_caption_word_effect;
pub use qicut_caption_word_effect::{
    QICUT_CAPTION_WORD_EFFECT_DEFAULT_COLOR, QICUT_CAPTION_WORD_EFFECT_MARKER,
    QiCutCaptionWordEffect, qicut_auto_time_caption_words, qicut_update_caption_word_effect_styles,
};
#[path = "QiCutSubtitleImport.rs"]
mod qicut_subtitle_import;
pub use qicut_subtitle_import::qicut_parse_subtitle_document;
#[path = "QiCutOpenFilmFilter.rs"]
mod qicut_openfilm_filter;
pub use qicut_openfilm_filter::{QiCutOpenFilmFilterCurves, qicut_openfilm_filter_interpolate};
#[path = "QiCutOpenFilmFilterCtf.rs"]
mod qicut_openfilm_filter_ctf;
pub use qicut_openfilm_filter_ctf::{QiCutOpenFilmFilterCtf, qicut_parse_openfilm_filter_ctf};
#[path = "QiCutCanvasTemplates.rs"]
mod qicut_canvas_templates;
pub use qicut_canvas_templates::{
    QICUT_CANVAS_TEMPLATE_FORMAT_ID, QICUT_CANVAS_TEMPLATE_PACKAGE_MAX_BYTES,
    QICUT_CANVAS_TEMPLATE_SCHEMA_VERSION, QiCutCanvasTemplateDescriptor,
    QiCutCanvasTemplatePackage, qicut_build_canvas_template, qicut_canvas_template_catalog,
    qicut_export_canvas_template, qicut_import_canvas_template,
    qicut_sanitize_canvas_template_package, qicut_validate_canvas_template_package,
};
#[path = "QiCutSvg.rs"]
mod qicut_svg;
pub use qicut_svg::{
    QiCutVectorSvgTrimTemplate, qicut_validate_vector_svg, qicut_vector_css_gradient_stop_color,
    qicut_vector_svg_css_background_gradient, qicut_vector_svg_css_background_gradient_matches,
    qicut_vector_svg_stroke_trim_covers_all_strokes, qicut_vector_svg_stroke_trim_dash_length,
    qicut_vector_svg_stroke_trim_percent, qicut_vector_svg_supports_stroke_trim,
    qicut_vector_svg_with_stroke_trim,
};
#[path = "QiCutSvgDataUrl.rs"]
mod qicut_svg_data_url;
pub use qicut_svg_data_url::qicut_decode_css_svg_data_url;
#[path = "QiCutAnimationPresets.rs"]
mod qicut_animation_presets;
pub use qicut_animation_presets::{
    QiCutLayerAnimationPreset, QiCutLayerAnimationPresetDescriptor,
    qicut_apply_layer_animation_preset, qicut_layer_animation_preset_catalog,
};
#[path = "QiCutAnimationPropertyCatalog.rs"]
mod qicut_animation_property_catalog;
pub use qicut_animation_property_catalog::{
    QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX, QiCutAnimatedPropertyDescriptor,
    QiCutAnimatedPropertyValueRule, qicut_animated_property_catalog,
    qicut_animated_property_value_is_valid,
};
#[path = "QiCutClipMotionPresets.rs"]
mod qicut_clip_motion_presets;
pub use qicut_clip_motion_presets::{
    QiCutClipMotionPresetDescriptor, QiCutClipMotionPropertySnapshot, QiCutClipMotionSlot,
    QiCutClipMotionSlotState, qicut_apply_clip_motion_preset, qicut_clear_clip_motion_preset,
    qicut_clip_motion_preset_catalog, qicut_forget_clip_motion_properties,
    qicut_validate_clip_motion_states,
};
#[path = "QiCutTranscript.rs"]
mod qicut_transcript;
pub use qicut_transcript::{
    QICUT_TRANSCRIPT_PAGE_LIMIT, QICUT_TRANSCRIPT_RANGE_LIMIT, QICUT_TRANSCRIPT_SELECTION_LIMIT,
    QICUT_TRANSCRIPT_WORD_LIMIT, QiCutTranscriptSelection, QiCutTranscriptWord,
    qicut_transcript_page, qicut_transcript_selection_ranges,
};

pub(crate) fn qicut_is_css_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

pub(crate) fn qicut_is_project_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

pub(crate) fn qicut_caption_scope_key(caption_id: &str) -> String {
    let mut encoded_id = String::with_capacity(caption_id.len().saturating_mul(2));
    for byte in caption_id.bytes() {
        use std::fmt::Write as _;
        let _ = write!(encoded_id, "{byte:02x}");
    }
    encoded_id
}

pub(crate) fn qicut_caption_selector_id(
    track: &QiCutTrack,
    cue: &mut QiCutCaptionCue,
) -> Result<String, String> {
    match cue.webvtt_id.as_deref() {
        Some(id) if qicut_is_css_identifier(id) => {
            if track
                .captions
                .iter()
                .any(|other| other.id != cue.id && other.webvtt_id.as_deref() == Some(id))
            {
                return Err(format!(
                    "caption cue ID `{id}` is shared by another cue; assign unique WebVTT IDs before applying a cue style"
                ));
            }
            Ok(id.to_owned())
        }
        Some(_) => Err(
            "caption cue has a WebVTT ID that cannot be targeted by QiCut's supported CSS selector syntax"
                .to_owned(),
        ),
        None => {
            let hash = cue.id.as_bytes().iter().fold(
                0xcbf2_9ce4_8422_2325_u64,
                |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3),
            );
            let base_id = format!("qicutlook_{hash:016x}");
            let mut id = base_id.clone();
            let mut suffix = 0_u32;
            while track
                .captions
                .iter()
                .any(|other| other.id != cue.id && other.webvtt_id.as_deref() == Some(&id))
            {
                suffix = suffix.saturating_add(1);
                id = format!("{base_id}_{suffix}");
            }
            cue.webvtt_id = Some(id.clone());
            Ok(id)
        }
    }
}

pub const QICUT_PRODUCT_MARKER: &str = "QiCut";
pub const QICUT_FORMAT_ID: &str = "qicut.project";
pub const QICUT_SCHEMA_VERSION: u32 = 1;
pub const QICUT_REVIEW_REPLY_LIMIT: usize = 1_000;
pub const QICUT_TRANSITION_RIPPLE_CLIP_LIMIT: usize = 10_000;
pub const QICUT_TIMELINE_MARKER_LIMIT: usize = 1_000;
pub const QICUT_TIMELINE_MARKER_NAME_LIMIT: usize = 80;
pub const QICUT_COLOR_GRADE_LAYER_REFERENCE_LIMIT: usize = 64;
pub const QICUT_SHARED_COLOR_GRADE_EFFECT_LIMIT: usize = 64;
pub const QICUT_MEDIA_FOLDER_LIMIT: usize = 4_096;
pub const QICUT_MEDIA_FOLDER_DEPTH_LIMIT: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutProject {
    pub format_id: String,
    pub schema_version: u32,
    pub project_id: String,
    pub name: String,
    pub revision: u64,
    pub assets: Vec<QiCutAsset>,
    /// User-organized, hierarchical folders in the project media bin.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media_folders: Vec<QiCutMediaFolder>,
    /// Font faces imported into the project and available to composition text and captions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<QiCutProjectFont>,
    /// Imported, validated 3D color lookup tables stored under the project media folder.
    #[serde(default)]
    pub luts: Vec<QiCutLut>,
    /// Project-owned grades shared by clips through ordered IDs in each clip's visual state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_grade_layers: Vec<QiCutColorGradeLayer>,
    /// Project-wide display transform selected from the registered color transforms.
    #[serde(default)]
    pub color_management: QiCutColorManagement,
    pub sequences: Vec<QiCutSequence>,
    pub compositions: Vec<QiCutComposition>,
    /// Native project boards for notes, media, groups, generation briefs, and editing order.
    #[serde(default = "qicut_default_canvas_boards")]
    pub canvases: Vec<QiCutCanvasBoard>,
    /// Persistent review notes anchored to a sequence and optional frame region.
    #[serde(default)]
    pub review_annotations: Vec<QiCutReviewAnnotation>,
    /// Typed transition edits with enough prior-state data for safe resize/removal.
    #[serde(default)]
    pub transitions: Vec<QiCutTimelineTransition>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default)]
pub struct QiCutColorManagement {
    /// Optional ACEScct-to-display transform applied to the final composited sequence frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_transform_lut_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutAsset {
    pub id: String,
    pub relative_path: String,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
    /// Logical project-bin folder; file paths and timeline asset IDs stay stable when organized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    /// User-facing library name, notes, and tags. Older manifests omit this field.
    #[serde(default)]
    pub metadata: QiCutAssetMetadata,
    /// Absolute external source path for a project media link. Reads still require the current user's location allowlist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_source_path: Option<String>,
    /// Optional origin and license metadata retained when a library/provider asset is taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<QiCutAssetProvenance>,
    /// Probe-derived source dimensions used to match clip geometry and preview handles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_dimensions: Option<QiCutAssetDimensions>,
    /// Technical stream facts captured by FFprobe at the last successful import or relink.
    /// Linked or user-modified media may change later; callers must re-probe before relying on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_probe: Option<QiCutAssetMediaProbe>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct QiCutMediaFolder {
    /// Stable project-unique identity used by assets and MCP calls.
    pub id: String,
    /// One visible path segment; hierarchy is represented by `parent_id`.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

impl QiCutMediaFolder {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.id.len() > 128 || self.id.chars().any(char::is_control)
        {
            return Err("media folder IDs must contain 1-128 printable characters".to_owned());
        }
        if self.name.trim().is_empty()
            || self.name.chars().count() > 80
            || self.name.chars().any(|character| {
                character.is_control() || character == '/' || character == char::from(92)
            })
        {
            return Err(
                "media folder names must contain 1-80 printable characters and no path separators"
                    .to_owned(),
            );
        }
        if self.parent_id.as_ref().is_some_and(|id| {
            id.trim().is_empty() || id.len() > 128 || id.chars().any(char::is_control)
        }) {
            return Err("media folder parent IDs must be bounded printable identifiers".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutProjectFont {
    pub id: String,
    /// QiCut-managed TTF or OTF file, relative to the project manifest.
    pub relative_path: String,
    pub family: String,
    pub weight: u16,
    pub style: QiCutFontStyle,
    /// OpenFilm pages and stylesheets that declared this locally imported face.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openfilm_sources: Vec<QiCutProjectFontSource>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutProjectFontSource {
    /// Source HTML document path relative to the imported OpenFilm project root.
    pub document_path: String,
    /// Inline source document or linked stylesheet path relative to the OpenFilm project root.
    pub stylesheet_path: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutAssetDimensions {
    /// Width in source pixels reported by the media probe.
    pub width: u32,
    /// Height in source pixels reported by the media probe.
    pub height: u32,
}

impl QiCutAssetDimensions {
    pub fn is_valid(self) -> bool {
        self.width > 0 && self.height > 0
    }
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
    /// Interpolation to use when sampling this LUT. Older manifests used tetrahedral sampling.
    #[serde(default)]
    pub interpolation: QiCutLutInterpolation,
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

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutLutInterpolation {
    #[default]
    Tetrahedral,
    Trilinear,
}

impl QiCutLutInterpolation {
    pub const fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::Tetrahedral => "tetrahedral",
            Self::Trilinear => "trilinear",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QiCutCubeLutMetadata {
    pub title: Option<String>,
    pub size: u32,
}

const QICUT_CUBE_LUT_MAX_BYTES: usize = 128 * 1024 * 1024;
const QICUT_CUBE_LUT_MAX_EDGE: u32 = 129;
const QICUT_PROJECT_FONT_LIMIT: usize = 256;
const QICUT_PROJECT_FONT_SOURCE_LIMIT: usize = 256;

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
    /// Named, colored timeline moments. Kept outside film media and does not affect rendering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<QiCutTimelineMarker>,
}

#[derive(Clone, Debug, Serialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutTimelineMarker {
    pub id: String,
    pub anchor: QiCutTimelineMarkerAnchor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub color: QiCutTimelineMarkerColor,
}

/// A marker may follow a sequence timestamp or a source timestamp inside a clip.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QiCutTimelineMarkerAnchor {
    Sequence {
        time_us: u64,
    },
    Clip {
        clip_id: String,
        source_time_us: u64,
    },
}

#[derive(Deserialize)]
struct QiCutTimelineMarkerSerde {
    id: String,
    #[serde(default)]
    anchor: Option<QiCutTimelineMarkerAnchor>,
    /// Legacy project manifests stored sequence markers directly as `time_us`.
    #[serde(default)]
    time_us: Option<u64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    color: QiCutTimelineMarkerColor,
}

impl<'de> Deserialize<'de> for QiCutTimelineMarker {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let marker = <QiCutTimelineMarkerSerde as Deserialize>::deserialize(deserializer)?;
        if marker.anchor.is_none() && marker.time_us.is_none() {
            return Err(serde::de::Error::custom(
                "a timeline marker requires an anchor or legacy time_us",
            ));
        }
        Ok(marker.into())
    }
}

impl From<QiCutTimelineMarkerSerde> for QiCutTimelineMarker {
    fn from(marker: QiCutTimelineMarkerSerde) -> Self {
        Self {
            id: marker.id,
            anchor: marker
                .anchor
                .unwrap_or_else(|| QiCutTimelineMarkerAnchor::Sequence {
                    time_us: marker.time_us.unwrap_or_default(),
                }),
            name: marker.name,
            color: marker.color,
        }
    }
}

/// Map a clip-local source timestamp to its current sequence position.
/// Returns `None` when the referenced clip is missing or the marker is outside its visible source range.
pub fn qicut_timeline_marker_position_us(
    sequence: &QiCutSequence,
    marker: &QiCutTimelineMarker,
) -> Option<u64> {
    match &marker.anchor {
        QiCutTimelineMarkerAnchor::Sequence { time_us } => Some(*time_us),
        QiCutTimelineMarkerAnchor::Clip {
            clip_id,
            source_time_us,
        } => {
            let clip = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| &clip.id == clip_id)?;
            if !clip.playback_rate.is_valid_playback_rate() {
                return None;
            }
            if *source_time_us < clip.source_in_us || *source_time_us > clip.source_out_us {
                return None;
            }
            let source_delta = source_time_us.checked_sub(clip.source_in_us)?;
            let elapsed = u128::from(source_delta)
                .checked_mul(u128::from(clip.playback_rate.denominator))?
                .checked_div(u128::from(clip.playback_rate.numerator))?;
            clip.start_us.checked_add(u64::try_from(elapsed).ok()?)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTimelineMarkerColor {
    #[default]
    Blue,
    Green,
    Yellow,
    Orange,
    Red,
    Purple,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutAudioRole {
    Voice,
    Music,
    Sfx,
    Footage,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTrack {
    pub id: String,
    pub name: String,
    pub kind: QiCutTrackKind,
    /// Optional source-level override used by voice/music/SFX/footage stem exports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_role_override: Option<QiCutAudioRole>,
    #[serde(default = "qicut_track_enabled_default")]
    pub enabled: bool,
    #[serde(default)]
    pub muted: bool,
    /// Linear gain multiplier applied to every rendered audio stream on this track.
    #[serde(
        default = "qicut_track_audio_gain_default",
        skip_serializing_if = "qicut_track_audio_gain_is_unity"
    )]
    pub audio_gain: f64,
    /// Stereo balance applied after clip pan, bounded to -1 (left) through 1 (right).
    #[serde(default, skip_serializing_if = "qicut_track_audio_pan_is_center")]
    pub audio_pan: f64,
    #[serde(default)]
    pub locked: bool,
    /// Whether the native timeline row is shown at its compact height.
    #[serde(default, skip_serializing_if = "qicut_track_not_collapsed")]
    pub collapsed: bool,
    /// Optional timeline row height in logical pixels. `None` uses QiCut's kind-aware default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_height_px: Option<u16>,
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

fn qicut_track_audio_gain_default() -> f64 {
    1.0
}

fn qicut_track_audio_gain_is_unity(gain: &f64) -> bool {
    (*gain - 1.0).abs() < f64::EPSILON
}

fn qicut_track_audio_pan_is_center(pan: &f64) -> bool {
    pan.abs() < f64::EPSILON
}

fn qicut_track_not_collapsed(collapsed: &bool) -> bool {
    !collapsed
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

pub const QICUT_TRACK_HEIGHT_MIN_PX: u16 = 28;
pub const QICUT_TRACK_HEIGHT_MAX_PX: u16 = 160;
pub const QICUT_TRACK_HEIGHT_DEFAULT_PX: u16 = 52;
pub const QICUT_MAIN_VIDEO_TRACK_HEIGHT_MIN_PX: u16 = 52;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTrackHeightPreset {
    Small,
    Medium,
    Large,
}

impl QiCutTrack {
    pub fn timeline_height_px(&self, _track_index: usize) -> u16 {
        if self.collapsed {
            QICUT_TRACK_HEIGHT_MIN_PX
        } else {
            self.timeline_height_px
                .unwrap_or(QICUT_TRACK_HEIGHT_DEFAULT_PX)
        }
    }

    pub fn height_for_preset(&self, track_index: usize, preset: QiCutTrackHeightPreset) -> u16 {
        let height = match (self.kind, preset) {
            (QiCutTrackKind::Video, QiCutTrackHeightPreset::Small) => 36,
            (QiCutTrackKind::Video, QiCutTrackHeightPreset::Medium) => {
                QICUT_TRACK_HEIGHT_DEFAULT_PX
            }
            (QiCutTrackKind::Video, QiCutTrackHeightPreset::Large) => 96,
            (QiCutTrackKind::Audio, QiCutTrackHeightPreset::Small) => 30,
            (QiCutTrackKind::Audio, QiCutTrackHeightPreset::Medium) => {
                QICUT_TRACK_HEIGHT_DEFAULT_PX
            }
            (QiCutTrackKind::Audio, QiCutTrackHeightPreset::Large) => 80,
            (QiCutTrackKind::Overlay, QiCutTrackHeightPreset::Small) => 28,
            (QiCutTrackKind::Overlay, QiCutTrackHeightPreset::Medium) => {
                QICUT_TRACK_HEIGHT_DEFAULT_PX
            }
            (QiCutTrackKind::Overlay, QiCutTrackHeightPreset::Large) => 96,
            (QiCutTrackKind::Captions, QiCutTrackHeightPreset::Small) => 30,
            (QiCutTrackKind::Captions, QiCutTrackHeightPreset::Medium) => {
                QICUT_TRACK_HEIGHT_DEFAULT_PX
            }
            (QiCutTrackKind::Captions, QiCutTrackHeightPreset::Large) => 80,
        };
        if self.kind == QiCutTrackKind::Video && track_index == 0 {
            height.max(QICUT_MAIN_VIDEO_TRACK_HEIGHT_MIN_PX)
        } else {
            height
        }
    }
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
    /// OpenFilm-compatible group ID for clips edited as one linked unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_group_id: Option<String>,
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
    /// Replaceable In, Out, and Loop motion slots with the keyframes each slot temporarily replaced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motion_presets: Vec<QiCutClipMotionSlotState>,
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
    /// OpenFilm's stage-camera translation and X/Y rotations for native projective 3D.
    #[serde(default)]
    pub transform_3d: QiCutTransform3d,
    pub opacity: f64,
    pub fit: QiCutObjectFit,
    /// CSS `object-position`, in percentages of the free fit space on each axis.
    #[serde(default)]
    pub object_position: QiCutObjectPosition,
    /// CSS `clip-path: inset(...)` crop, in top/right/bottom/left percentages.
    #[serde(default)]
    pub crop: QiCutCrop,
    /// Optional native mask, evaluated after clip effects in the shared renderer.
    #[serde(default)]
    pub mask: Option<QiCutMask>,
    /// Verbatim CSS mask for custom gradients and composited layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_mask_css: Option<QiCutCustomMaskCss>,
    /// Optional CSS `border-radius` clip applied independently after the geometric mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_radius_percent: Option<QiCutCornerRadii>,
    /// Optional four-edge CSS-style alpha fade, multiplied with the geometric mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_fade: Option<QiCutMaskFade>,
    /// Optional OpenFilm-style outline composited along the mask boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_stroke: Option<QiCutMaskStroke>,
    /// OpenFilm-compatible CSS blend mode. Older manifests default to `normal`.
    #[serde(default)]
    pub blend_mode: QiCutBlendMode,
    /// Ordered references to project-level grades shared with other clips.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_grade_layer_ids: Vec<String>,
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
/// Values and neutral points follow OpenFilm's inspector contract. A non-neutral basic grade
/// activates the managed ACEScct path, which uses default Rec.709 input/output roles unless the
/// clip or project supplies explicit transform roles.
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

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutColorAdjustField {
    Temperature,
    Tint,
    Exposure,
    Contrast,
    Highlights,
    Shadows,
    Saturation,
}

/// A curve effect family, used when appending a neutral RGB or hue curve to clips.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutColorCurveKind {
    Rgb,
    Hue,
}

/// One editable channel in an RGB tone-curve or OpenFilm hue-curve effect.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutColorCurveChannel {
    RgbMaster,
    RgbRed,
    RgbGreen,
    RgbBlue,
    HueHue,
    HueSat,
    HueLum,
    LumSat,
    SatSat,
    LumLum,
    SatLum,
    HueFx,
}

impl QiCutColorCurveChannel {
    pub const fn qicut_curve_kind(self) -> QiCutColorCurveKind {
        match self {
            Self::RgbMaster | Self::RgbRed | Self::RgbGreen | Self::RgbBlue => {
                QiCutColorCurveKind::Rgb
            }
            Self::HueHue
            | Self::HueSat
            | Self::HueLum
            | Self::LumSat
            | Self::SatSat
            | Self::LumLum
            | Self::SatLum
            | Self::HueFx => QiCutColorCurveKind::Hue,
        }
    }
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

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct QiCutColorWheelPatch {
    pub red: Option<f64>,
    pub green: Option<f64>,
    pub blue: Option<f64>,
    pub master: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct QiCutColorWheelsPatch {
    pub shadows: Option<QiCutColorWheelPatch>,
    pub midtones: Option<QiCutColorWheelPatch>,
    pub highlights: Option<QiCutColorWheelPatch>,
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

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutChromaKeyAlgorithm {
    #[default]
    FfmpegYuv,
    OpenFilmRgb,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutVideoCutoutModel {
    PersonFast,
    #[default]
    Portrait,
    Subject,
    VitMatte,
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
        #[serde(default)]
        spread_px: f64,
        /// Whether this CSS box shadow is clipped inside its source alpha shape.
        #[serde(default)]
        inset: bool,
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
    FilterSepia {
        amount: f64,
    },
    FilterInvert {
        amount: f64,
    },
    /// A self-contained OpenFilm library look, preserving its source ID and exact applied grade.
    OpenFilmFilter {
        filter_id: String,
        amount: f64,
        /// Full-strength target: row-major 3x4 RGB matrix with one offset per output channel.
        #[serde(default)]
        matrix: Option<Vec<f64>>,
        /// Full-strength OpenFilm ASC CDL saturation multiplier; 1 is neutral.
        #[serde(default = "qicut_default_openfilm_filter_saturation")]
        saturation: f64,
        /// Full-strength OpenFilm 17-sample curves, in red/green/blue channel order.
        #[serde(default)]
        curves: Option<Box<QiCutOpenFilmFilterCurves>>,
    },
    /// Chroma-key transparency applied by the shared preview/export renderer.
    ChromaKey {
        /// Six hexadecimal RGB digits without a prefix, such as `00FF00`.
        color: String,
        /// Color-distance threshold from 0.00001 through 1.0.
        similarity: f64,
        /// Softness of the key boundary from 0 through 1.
        blend: f64,
        /// Legacy FFmpeg YUV or OpenFilm's RGB-derived luma/chroma distance.
        #[serde(default)]
        algorithm: QiCutChromaKeyAlgorithm,
        /// OpenFilm guided matte edge softness, 0..1.
        #[serde(default)]
        edge: f64,
        /// OpenFilm matte contraction/expansion, -1..1.
        #[serde(default)]
        shrink: f64,
        /// Green-screen spill suppression, 0..1.
        #[serde(default)]
        despill: f64,
    },
    /// AI video foreground matting, precomputed to a source-range alpha proxy for shared preview/export.
    VideoCutout {
        model: QiCutVideoCutoutModel,
        /// OpenFilm guided matte edge softness, 0..1.
        edge: f64,
        /// Matte contraction/expansion, -1..1.
        shrink: f64,
        /// Previous-frame alpha blend, gated by RGB similarity, 0..1.
        temporal_stability: f64,
    },
    /// Landmark-guided local face retouch for a source-range video proxy.
    FaceRetouch {
        smooth: f64,
        light: f64,
        warm: f64,
        rosy: f64,
        detail: f64,
        even: f64,
        blemish: f64,
        highlights: f64,
        #[serde(default)]
        dark_circles: f64,
        #[serde(default)]
        eye_bright: f64,
        #[serde(default)]
        teeth: f64,
        #[serde(default)]
        slim: f64,
        #[serde(default)]
        jaw: f64,
        #[serde(default)]
        chin: f64,
        #[serde(default)]
        eyes: f64,
        #[serde(default)]
        nose: f64,
        #[serde(default)]
        lip: f64,
        #[serde(default)]
        blush: f64,
        #[serde(default)]
        shadow: f64,
        #[serde(default)]
        quality: f64,
        #[serde(default = "qicut_default_face_glasses_protection")]
        protect_glasses: f64,
        #[serde(default = "qicut_default_face_lip_color")]
        lip_color: String,
        #[serde(default = "qicut_default_face_blush_color")]
        blush_color: String,
        #[serde(default = "qicut_default_face_shadow_color")]
        shadow_color: String,
        #[serde(default = "qicut_default_face_texture_retention")]
        texture_retention: f64,
    },
    /// Frame-to-frame motion stabilization for registered video assets.
    /// The shared renderer applies a bounded deshake pass to the source range.
    VideoStabilization {},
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
    /// Per-channel affine grade estimated against one clip or still image in the QiCut SDR domain.
    ColorMatch {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reference_clip_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reference_asset_id: Option<String>,
        slope: [f64; 3],
        offset: [f64; 3],
    },
    /// Source-to-working-space transform applied before clip grading controls.
    ColorInputTransform {
        lut_id: String,
    },
    /// Working-space-to-display transform applied at its position in the clip effect chain.
    ColorOutputTransform {
        lut_id: String,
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

fn qicut_default_openfilm_filter_saturation() -> f64 {
    1.0
}

fn qicut_default_face_texture_retention() -> f64 {
    0.6
}

fn qicut_default_face_glasses_protection() -> f64 {
    1.0
}

fn qicut_default_face_lip_color() -> String {
    "#A62138".to_owned()
}

fn qicut_default_face_blush_color() -> String {
    "#C45970".to_owned()
}

fn qicut_default_face_shadow_color() -> String {
    "#72505B".to_owned()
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
            transform_3d: QiCutTransform3d::default(),
            opacity: 1.0,
            fit: QiCutObjectFit::Contain,
            object_position: QiCutObjectPosition::default(),
            crop: QiCutCrop::default(),
            mask: None,
            custom_mask_css: None,
            border_radius_percent: None,
            mask_fade: None,
            mask_stroke: None,
            blend_mode: QiCutBlendMode::Normal,
            color_grade_layer_ids: Vec::new(),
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
/// Position and size use box percentages; mask feather uses its selected basis and corner radius uses the box's shorter side.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutMaskFeatherBasis {
    #[default]
    ShortSide,
    Width,
}

impl QiCutMaskFeatherBasis {
    fn qicut_is_short_side(&self) -> bool {
        *self == Self::ShortSide
    }
}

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
    #[serde(
        default,
        skip_serializing_if = "QiCutMaskFeatherBasis::qicut_is_short_side"
    )]
    pub feather_basis: QiCutMaskFeatherBasis,
    pub radius_percent: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radii_percent: Option<QiCutCornerRadii>,
    #[serde(
        default,
        skip_serializing_if = "qicut_mask_polygon_vertex_count_is_zero"
    )]
    pub polygon_vertex_count: u8,
    #[serde(default, skip_serializing_if = "qicut_mask_polygon_is_empty")]
    pub polygon_vertices: [QiCutMaskPoint; QICUT_MASK_POLYGON_VERTEX_LIMIT],
    pub invert: bool,
}

pub const QICUT_MASK_POLYGON_VERTEX_LIMIT: usize = 32;

/// One normalized vertex in a native polygon mask's bounding box.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutMaskPoint {
    pub x_percent: f64,
    pub y_percent: f64,
}

fn qicut_mask_polygon_is_empty(mask: &[QiCutMaskPoint; QICUT_MASK_POLYGON_VERTEX_LIMIT]) -> bool {
    mask.iter()
        .all(|point| point.x_percent == 0.0 && point.y_percent == 0.0)
}

fn qicut_mask_polygon_vertex_count_is_zero(count: &u8) -> bool {
    *count == 0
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
            feather_basis: QiCutMaskFeatherBasis::ShortSide,
            radius_percent: 0.0,
            corner_radii_percent: None,
            polygon_vertex_count: 0,
            polygon_vertices: [QiCutMaskPoint::default(); QICUT_MASK_POLYGON_VERTEX_LIMIT],
            invert: false,
        }
    }
}

/// A custom OpenFilm CSS alpha mask retained verbatim for native rendering and interchange.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct QiCutCustomMaskCss {
    #[schemars(length(max = 8_192))]
    pub image: String,
    /// Registered project image assets referenced by `url()` layers, in CSS layer order.
    #[schemars(length(max = 8))]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub image_asset_ids: Vec<String>,
    #[schemars(length(max = 512))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composite: Option<String>,
    #[schemars(length(max = 256))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[schemars(length(max = 256))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[schemars(length(max = 256))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    #[schemars(length(max = 256))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    #[schemars(length(max = 256))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[schemars(length(max = 256))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<String>,
}

/// Independent horizontal and vertical CSS corner radii, relative to the mask box.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutCornerRadii {
    pub top_left: QiCutCornerRadius,
    pub top_right: QiCutCornerRadius,
    pub bottom_right: QiCutCornerRadius,
    pub bottom_left: QiCutCornerRadius,
}

/// One elliptical CSS corner radius, stored as percentages of the mask box dimensions.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutCornerRadius {
    pub x_percent: f64,
    pub y_percent: f64,
}

fn qicut_interpolate_corner_radius(
    left: QiCutCornerRadius,
    right: QiCutCornerRadius,
    amount: f64,
) -> QiCutCornerRadius {
    QiCutCornerRadius {
        x_percent: left.x_percent + (right.x_percent - left.x_percent) * amount,
        y_percent: left.y_percent + (right.y_percent - left.y_percent) * amount,
    }
}

fn qicut_corner_radii_are_valid(radii: QiCutCornerRadii) -> bool {
    let corners = [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ];
    corners
        .iter()
        .flat_map(|radius| [radius.x_percent, radius.y_percent])
        .all(|percent| percent.is_finite() && (0.0..=100.0).contains(&percent))
        && radii.top_left.x_percent + radii.top_right.x_percent <= 100.0 + 1e-9
        && radii.bottom_left.x_percent + radii.bottom_right.x_percent <= 100.0 + 1e-9
        && radii.top_left.y_percent + radii.bottom_left.y_percent <= 100.0 + 1e-9
        && radii.top_right.y_percent + radii.bottom_right.y_percent <= 100.0 + 1e-9
}

fn qicut_corner_radii_have_radius(radii: QiCutCornerRadii) -> bool {
    [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ]
    .into_iter()
    .any(|corner| corner.x_percent > 0.0 && corner.y_percent > 0.0)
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
    Diamond,
    Star,
    Heart,
    Polygon,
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

/// QiCut's native equivalent of OpenFilm `--fx-z`, `--fx-rx`, and `--fx-ry`.
/// Depth is in sequence pixels; rotations are degrees around the clip's transform anchor.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTransformProjection {
    #[default]
    Perspective,
    Orthographic,
}

impl QiCutTransformProjection {
    pub const fn is_perspective(&self) -> bool {
        matches!(self, Self::Perspective)
    }
}

/// Perspective matches QiCut's stage camera. Orthographic matches CSS 3D transforms without a
/// `perspective` property and is used by OpenFilm's card Flip transition.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutTransform3d {
    pub translate_z_px: f64,
    /// Local CSS perspective coefficient in inverse stage pixels; zero uses no local projection.
    pub perspective_strength: f64,
    pub rotate_x_deg: f64,
    pub rotate_y_deg: f64,
    #[serde(
        default,
        skip_serializing_if = "QiCutTransformProjection::is_perspective"
    )]
    pub projection: QiCutTransformProjection,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutObjectFit {
    #[default]
    Contain,
    Cover,
    Fill,
}

/// OpenFilm CSS `object-position` as percentages across and down the fitted media box.
/// The default is centered framing, matching CSS and OpenFilm's inspector behavior.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default)]
pub struct QiCutObjectPosition {
    pub x_percent: f64,
    pub y_percent: f64,
}

impl Default for QiCutObjectPosition {
    fn default() -> Self {
        Self {
            x_percent: 50.0,
            y_percent: 50.0,
        }
    }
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
    /// Source HTML page for compositions migrated from OpenFilm static pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_document_path: Option<String>,
    /// Optional editable nested timeline rendered as this composition's media source.
    /// `None` keeps legacy layer-based compositions unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_sequence_id: Option<String>,
    /// Optional source and license metadata for imported native compositions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<QiCutAssetProvenance>,
    /// Original timeline lanes retained for a safe editable ungroup operation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeline_track_origins: Vec<QiCutCompositionTimelineTrackOrigin>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutCompositionTimelineTrackOrigin {
    pub timeline_track_id: String,
    pub source_track_id: String,
    pub source_track_index: usize,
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
    /// Render only the shadow pixels for an imported CSS box-shadow overlay layer.
    #[serde(default, skip_serializing_if = "qicut_render_shadow_only_is_false")]
    #[schemars(skip)]
    pub render_shadow_only: bool,
}

fn qicut_render_shadow_only_is_false(value: &bool) -> bool {
    !value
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
    /// CSS text content insets in top, right, bottom, left pixel order.
    #[serde(default)]
    pub text_insets_px: [f64; 4],
    pub rotation_deg: f64,
    /// OpenFilm-compatible stage-camera depth and perspective rotations.
    #[serde(default)]
    pub transform_3d: QiCutTransform3d,
    /// Pixel offset from the fitted box center used as the 2D rotation/scale anchor.
    #[serde(default)]
    pub anchor: QiCutTransformAnchor,
    pub opacity: f64,
    pub fit: QiCutObjectFit,
    /// CSS `object-position`, in percentages of the free fit space on each axis.
    #[serde(default)]
    pub object_position: QiCutObjectPosition,
    /// CSS `clip-path: inset(...)` crop, in top/right/bottom/left percentages.
    #[serde(default)]
    pub crop: QiCutCrop,
    /// Optional native mask, evaluated in the shared composition renderer.
    #[serde(default)]
    pub mask: Option<QiCutMask>,
    /// Verbatim CSS mask for custom gradients and composited layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_mask_css: Option<QiCutCustomMaskCss>,
    /// Optional CSS `border-radius` clip applied independently after the geometric mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_radius_percent: Option<QiCutCornerRadii>,
    /// Optional four-edge CSS-style alpha fade, multiplied with the geometric mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_fade: Option<QiCutMaskFade>,
    /// Optional OpenFilm-style outline composited along the mask boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_stroke: Option<QiCutMaskStroke>,
    /// OpenFilm-compatible CSS blend mode. Older manifests default to `normal`.
    #[serde(default)]
    pub blend_mode: QiCutBlendMode,
    /// Ordered native CSS filter effects for this composition layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<QiCutEffect>,
}

impl Default for QiCutLayerVisual {
    fn default() -> Self {
        Self {
            x_px: 0.0,
            y_px: 0.0,
            width_px: None,
            height_px: None,
            text_insets_px: [0.0; 4],
            rotation_deg: 0.0,
            transform_3d: QiCutTransform3d::default(),
            anchor: QiCutTransformAnchor::default(),
            opacity: 1.0,
            fit: QiCutObjectFit::Contain,
            object_position: QiCutObjectPosition::default(),
            crop: QiCutCrop::default(),
            mask: None,
            custom_mask_css: None,
            border_radius_percent: None,
            mask_fade: None,
            mask_stroke: None,
            blend_mode: QiCutBlendMode::Normal,
            effects: Vec::new(),
        }
    }
}

/// One shadow behind a composition text layer.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTextShadow {
    pub offset_x_px: f64,
    pub offset_y_px: f64,
    /// Gaussian blur radius in pixels; zero preserves a hard edge.
    #[serde(default)]
    pub blur_radius_px: f64,
    pub color: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextGradientKind {
    #[default]
    Linear,
    Radial,
    Conic,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextGradientRadialShape {
    Circle,
    #[default]
    Ellipse,
}

fn qicut_default_text_gradient_angle() -> f64 {
    180.0
}

fn qicut_default_text_gradient_size_percent() -> f64 {
    100.0
}

fn qicut_default_text_gradient_position_percent() -> f64 {
    0.0
}

fn qicut_default_text_gradient_center_percent() -> f64 {
    50.0
}

/// One glyph-fill color stop. Offsets are normalized to `0..=1`; color alpha is preserved.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTextGradientStop {
    #[schemars(range(min = 0.0, max = 1.0))]
    pub offset: f64,
    #[schemars(length(max = 32))]
    pub color: String,
}

/// Alpha-aware CSS color gradient clipped to composition text glyphs or an SVG paint layer.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutTextGradientFill {
    /// Older project files omit this and retain the original linear-gradient behavior.
    #[serde(default)]
    pub kind: QiCutTextGradientKind,
    /// Circle or ellipse geometry for radial gradients.
    #[serde(default)]
    pub radial_shape: QiCutTextGradientRadialShape,
    /// Optional CSS ellipse X radius relative to the gradient image's painting box.
    /// When both radii are omitted, the shape uses the CSS farthest-corner extent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.01, max = 10000.0))]
    pub radial_radius_x_percent: Option<f64>,
    /// Optional CSS ellipse Y radius relative to the gradient image's painting box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.01, max = 10000.0))]
    pub radial_radius_y_percent: Option<f64>,
    /// Repeats the gradient's first-to-last stop interval across its paint geometry.
    #[serde(default)]
    pub repeating: bool,
    /// CSS angle convention: zero points up and ninety points right.
    #[serde(default = "qicut_default_text_gradient_angle")]
    #[schemars(range(min = 0.0, max = 360.0))]
    pub angle_deg: f64,
    /// CSS background image width relative to its painting box.
    #[serde(default = "qicut_default_text_gradient_size_percent")]
    #[schemars(range(min = 0.01, max = 10000.0))]
    pub size_width_percent: f64,
    /// CSS background image height relative to its painting box.
    #[serde(default = "qicut_default_text_gradient_size_percent")]
    #[schemars(range(min = 0.01, max = 10000.0))]
    pub size_height_percent: f64,
    /// CSS background-position percentage along the horizontal axis.
    #[serde(default = "qicut_default_text_gradient_position_percent")]
    #[schemars(range(min = -10000.0, max = 10000.0))]
    pub position_x_percent: f64,
    /// CSS background-position percentage along the vertical axis.
    #[serde(default = "qicut_default_text_gradient_position_percent")]
    #[schemars(range(min = -10000.0, max = 10000.0))]
    pub position_y_percent: f64,
    /// Conic/radial center along the gradient image's horizontal axis; defaults to 50%.
    #[serde(default = "qicut_default_text_gradient_center_percent")]
    #[schemars(range(min = -10000.0, max = 10000.0))]
    pub center_x_percent: f64,
    /// Conic/radial center along the gradient image's vertical axis; defaults to 50%.
    #[serde(default = "qicut_default_text_gradient_center_percent")]
    #[schemars(range(min = -10000.0, max = 10000.0))]
    pub center_y_percent: f64,
    #[schemars(length(min = 2, max = 16))]
    pub stops: Vec<QiCutTextGradientStop>,
}

fn qicut_deserialize_text_shadows<'de, D>(deserializer: D) -> Result<Vec<QiCutTextShadow>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct QiCutTextShadowsVisitor;

    impl<'de> serde::de::Visitor<'de> for QiCutTextShadowsVisitor {
        type Value = Vec<QiCutTextShadow>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("one text shadow, an array of text shadows, or null")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Vec::new())
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Vec::new())
        }

        fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let mut shadows = Vec::new();
            while let Some(shadow) = sequence.next_element()? {
                shadows.push(shadow);
            }
            Ok(shadows)
        }

        fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            QiCutTextShadow::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                .map(|shadow| vec![shadow])
        }
    }

    deserializer.deserialize_any(QiCutTextShadowsVisitor)
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
// Keep the public tagged JSON/MCP shape ergonomic; boxing this variant would change that schema.
#[allow(clippy::large_enum_variant)]
pub enum QiCutLayerContent {
    Text {
        text: String,
        font_family: String,
        font_size_px: f64,
        /// CSS-resolved baseline distance for multiline text; `None` selects native normal leading.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_height_px: Option<f64>,
        /// CSS-resolved additional advance between adjacent glyphs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        letter_spacing_px: Option<f64>,
        /// Additional vertical distance between paragraphs separated by a blank line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paragraph_spacing_px: Option<f64>,
        /// Optional centered glyph outline rendered beneath the text fill.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_outline_width_px: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_outline_color: Option<String>,
        /// Native shadows in CSS paint order; accepts the legacy `text_shadow` object when loading.
        #[serde(
            default,
            rename = "text_shadows",
            alias = "text_shadow",
            deserialize_with = "qicut_deserialize_text_shadows",
            skip_serializing_if = "Vec::is_empty"
        )]
        #[schemars(length(max = 8))]
        text_shadows: Vec<QiCutTextShadow>,
        /// CSS-compatible font weight in the inclusive range 1..=1000.
        #[serde(default = "qicut_default_text_font_weight")]
        font_weight: f64,
        #[serde(default)]
        font_style: QiCutFontStyle,
        color: String,
        /// Optional CSS glyph fill kept distinct from the inherited `color` property.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_fill_color: Option<String>,
        /// Optional native linear gradient painted through the glyph alpha mask.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_gradient_fill: Option<Box<QiCutTextGradientFill>>,
        /// Horizontal line alignment inside the layer's visual box.
        #[serde(default)]
        text_align: QiCutTextAlign,
        /// CSS `white-space` behavior used to preserve explicit breaks and wrap to the layer box.
        #[serde(default, skip_serializing_if = "QiCutTextWhiteSpace::is_default")]
        white_space: QiCutTextWhiteSpace,
        /// CSS text transformation applied after timeline text keyframes are sampled.
        #[serde(default, skip_serializing_if = "QiCutTextTransform::is_default")]
        text_transform: QiCutTextTransform,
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
    /// Deterministic, editable procedural particle field.
    Particles {
        field: QiCutParticleField,
    },
    /// Sanitized static SVG markup rasterized by the shared render engine.
    Svg {
        svg: String,
        /// CSS background gradient metadata for editable geometry animation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background_gradient: Option<Box<QiCutTextGradientFill>>,
    },
}

/// Horizontal alignment for native composition text and imported OpenFilm page text.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Bounded CSS whitespace modes supported by native text import, layout, and rendering.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub enum QiCutTextWhiteSpace {
    Normal,
    #[serde(rename = "nowrap")]
    NoWrap,
    #[default]
    Pre,
    #[serde(rename = "pre-wrap")]
    PreWrap,
}

impl QiCutTextWhiteSpace {
    pub fn is_default(&self) -> bool {
        *self == Self::Pre
    }

    pub fn wraps(self) -> bool {
        matches!(self, Self::Normal | Self::PreWrap)
    }

    pub fn preserves_whitespace(self) -> bool {
        matches!(self, Self::Pre | Self::PreWrap)
    }

    pub fn css_name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::NoWrap => "nowrap",
            Self::Pre => "pre",
            Self::PreWrap => "pre-wrap",
        }
    }

    /// Normalize CSS-collapsible whitespace while preserving preformatted content and line ends.
    pub fn normalize_text(self, text: &str) -> String {
        let line_endings = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.preserves_whitespace() {
            return line_endings;
        }
        let mut normalized = String::with_capacity(line_endings.len());
        let mut pending_space = false;
        for character in line_endings.chars() {
            if qicut_is_css_collapsible_whitespace(character) {
                pending_space = !normalized.is_empty();
                continue;
            }
            if pending_space {
                normalized.push(' ');
                pending_space = false;
            }
            normalized.push(character);
        }
        normalized
    }
}

fn qicut_is_css_collapsible_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{000c}')
}

/// Typeface slant for native composition text.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

/// CSS casing transformation for native composition text.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTextTransform {
    #[default]
    None,
    Capitalize,
    Uppercase,
    Lowercase,
}

impl QiCutTextTransform {
    pub fn is_default(&self) -> bool {
        *self == Self::None
    }

    /// Apply the bounded CSS casing subset with Unicode case mappings.
    pub fn apply(self, text: &str) -> String {
        match self {
            Self::None => text.to_owned(),
            Self::Uppercase => text.to_uppercase(),
            Self::Lowercase => text.to_lowercase(),
            Self::Capitalize => {
                let mut at_word_start = true;
                let mut transformed = String::with_capacity(text.len());
                for character in text.chars() {
                    if character.is_alphanumeric() {
                        if at_word_start {
                            transformed.extend(character.to_uppercase());
                        } else {
                            transformed.push(character);
                        }
                        at_word_start = false;
                    } else {
                        transformed.push(character);
                        at_word_start = !character.is_alphanumeric();
                    }
                }
                transformed
            }
        }
    }
}

fn qicut_default_text_font_weight() -> f64 {
    400.0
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
pub const QICUT_TEXT_ANIMATION_SEGMENT_LIMIT: usize = 512;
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

/// Split text into the same grapheme units used by text animation.
pub fn qicut_text_graphemes(text: &str) -> Vec<String> {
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
        if self.property == QiCutAnimatedProperty::Opacity {
            amount = amount.clamp(0.0, 1.0);
        }
        if matches!(
            self.property,
            QiCutAnimatedProperty::FaceRetouch { .. }
                | QiCutAnimatedProperty::FaceRetouchColor { .. }
        ) {
            return Some(if amount < 0.5 {
                left.value.clone()
            } else {
                right.value.clone()
            });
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
                QiCutValue::CornerRadii { value: left_value },
                QiCutValue::CornerRadii { value: right_value },
            ) => Some(QiCutValue::CornerRadii {
                value: QiCutCornerRadii {
                    top_left: qicut_interpolate_corner_radius(
                        left_value.top_left,
                        right_value.top_left,
                        amount,
                    ),
                    top_right: qicut_interpolate_corner_radius(
                        left_value.top_right,
                        right_value.top_right,
                        amount,
                    ),
                    bottom_right: qicut_interpolate_corner_radius(
                        left_value.bottom_right,
                        right_value.bottom_right,
                        amount,
                    ),
                    bottom_left: qicut_interpolate_corner_radius(
                        left_value.bottom_left,
                        right_value.bottom_left,
                        amount,
                    ),
                },
            }),
            (
                QiCutValue::Scalar { value: left_value },
                QiCutValue::Scalar { value: right_value },
            ) => Some(QiCutValue::Scalar {
                value: left_value + (right_value - left_value) * amount,
            }),
            (
                QiCutValue::DropShadow {
                    offset_x_px: left_x,
                    offset_y_px: left_y,
                    sigma_px: left_sigma,
                    spread_px: left_spread,
                    red: left_red,
                    green: left_green,
                    blue: left_blue,
                    alpha: left_alpha,
                    inset: left_inset,
                },
                QiCutValue::DropShadow {
                    offset_x_px: right_x,
                    offset_y_px: right_y,
                    sigma_px: right_sigma,
                    spread_px: right_spread,
                    red: right_red,
                    green: right_green,
                    blue: right_blue,
                    alpha: right_alpha,
                    inset: right_inset,
                },
            ) => Some(QiCutValue::DropShadow {
                offset_x_px: left_x + (right_x - left_x) * amount,
                offset_y_px: left_y + (right_y - left_y) * amount,
                sigma_px: left_sigma + (right_sigma - left_sigma) * amount,
                spread_px: left_spread + (right_spread - left_spread) * amount,
                red: left_red + (right_red - left_red) * amount,
                green: left_green + (right_green - left_green) * amount,
                blue: left_blue + (right_blue - left_blue) * amount,
                alpha: left_alpha + (right_alpha - left_alpha) * amount,
                inset: if amount < 0.5 {
                    *left_inset
                } else {
                    *right_inset
                },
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
            (QiCutValue::Color { value: left_value }, QiCutValue::Color { value: right_value })
                if matches!(
                    self.property,
                    QiCutAnimatedProperty::TextColor
                        | QiCutAnimatedProperty::ShapeColor
                        | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                        | QiCutAnimatedProperty::TextGradientStopColorAt { .. }
                ) =>
            {
                Some(QiCutValue::Color {
                    value: qicut_interpolate_css_color(left_value, right_value, amount)?,
                })
            }
            (
                QiCutValue::CustomMaskCss { value: left_value },
                QiCutValue::CustomMaskCss { value: right_value },
            ) => Some(QiCutValue::CustomMaskCss {
                value: if amount < 0.5 {
                    left_value.clone()
                } else {
                    right_value.clone()
                },
            }),
            _ => None,
        }
    }

    /// Resolve distinct text-value intervals for one composition-local render range.
    /// Adjacent intervals with the same string are merged so downstream text animation
    /// does not restart on keyframes that leave the text unchanged.
    pub fn text_keyframe_segments(
        &self,
        base_text: &str,
        duration_us: u64,
    ) -> Vec<QiCutTextKeyframeSegment> {
        if self.property != QiCutAnimatedProperty::Text || duration_us == 0 {
            return Vec::new();
        }
        let mut boundaries = vec![0, duration_us];
        boundaries.extend(
            self.keyframes
                .iter()
                .map(|keyframe| keyframe.at_us)
                .filter(|time_us| *time_us < duration_us),
        );
        boundaries.sort_unstable();
        boundaries.dedup();

        let mut segments: Vec<QiCutTextKeyframeSegment> = Vec::new();
        for pair in boundaries.windows(2) {
            let (start_us, end_us) = (pair[0], pair[1]);
            if end_us <= start_us {
                continue;
            }
            let text = self
                .sample(start_us)
                .and_then(|value| match value {
                    QiCutValue::Text { value } => Some(value),
                    _ => None,
                })
                .unwrap_or_else(|| base_text.to_owned());
            if let Some(previous) = segments.last_mut()
                && previous.text == text
            {
                previous.end_us = end_us;
            } else {
                segments.push(QiCutTextKeyframeSegment {
                    start_us,
                    end_us,
                    text,
                });
            }
        }
        segments
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QiCutTextKeyframeSegment {
    pub start_us: u64,
    pub end_us: u64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutAnimatedProperty {
    Position,
    Scale,
    Anchor,
    AnchorX,
    AnchorY,
    RotationDeg,
    DepthPx,
    /// CSS 3D perspective coefficient in inverse stage pixels; zero is orthographic.
    PerspectiveStrength,
    RotationXDeg,
    RotationYDeg,
    Opacity,
    /// Linear clip gain multiplier; zero is silence and one is unity gain.
    AudioGain,
    /// Stereo balance from full left (-1) through center (0) to full right (1).
    AudioPan,
    MaskPosition,
    MaskSize,
    MaskRotationDeg,
    MaskFeatherPercent,
    MaskRadiusPercent,
    MaskCornerRadiiPercent,
    BorderRadiusPercent,
    StrokeTrimPercent,
    BackgroundGradientPosition,
    BackgroundGradientSize,
    /// Color of one CSS background gradient stop, addressed by its zero-based ordinal.
    BackgroundGradientStopColorAt {
        index: u8,
    },
    BackgroundImagePosition,
    BackgroundImageSize,
    TextGradientPosition,
    TextGradientSize,
    /// Additional advance between adjacent glyphs in a non-wrapping composition text layer.
    TextLetterSpacingPx,
    /// Color of one CSS text-gradient stop, addressed by its zero-based ordinal.
    TextGradientStopColorAt {
        index: u8,
    },
    TextColor,
    ShapeColor,
    CustomMaskCss,
    FilterBrightness,
    FilterContrast,
    FilterSaturation,
    FilterHueDeg,
    FilterGrayscale,
    FilterSepia,
    FilterInvert,
    FilterBlurPx,
    FilterGlowPx,
    FilterDropShadow,
    /// Additional indexed CSS shadow channels, using zero-based shadow ordinals.
    /// The serialized form is `{"filter_drop_shadow_at":{"index":1}}` for the second shadow;
    /// indices 1–15 address CSS filter `drop-shadow()` and 16–71 address repeated OpenFilm
    /// `box-shadow` animation tracks. Ordinal zero remains `FilterDropShadow` for compatibility.
    FilterDropShadowAt {
        index: u8,
    },
    /// One bounded numeric OpenFilm `--of-beauty-*` channel.
    FaceRetouch {
        parameter: QiCutFaceRetouchParameter,
    },
    /// One unregistered OpenFilm makeup pigment custom property.
    FaceRetouchColor {
        pigment: QiCutFaceRetouchPigment,
    },
    Text,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFaceRetouchParameter {
    Smooth,
    Light,
    Warm,
    Rosy,
    Detail,
    Even,
    Blemish,
    Highlights,
    DarkCircles,
    EyeBright,
    Teeth,
    Slim,
    Jaw,
    Chin,
    Eyes,
    Nose,
    Lip,
    Blush,
    Shadow,
    Quality,
    ProtectGlasses,
    TextureRetention,
}

impl QiCutFaceRetouchParameter {
    pub const ALL: [Self; 22] = [
        Self::Smooth,
        Self::Light,
        Self::Warm,
        Self::Rosy,
        Self::Detail,
        Self::Even,
        Self::Blemish,
        Self::Highlights,
        Self::DarkCircles,
        Self::EyeBright,
        Self::Teeth,
        Self::Slim,
        Self::Jaw,
        Self::Chin,
        Self::Eyes,
        Self::Nose,
        Self::Lip,
        Self::Blush,
        Self::Shadow,
        Self::Quality,
        Self::ProtectGlasses,
        Self::TextureRetention,
    ];

    pub const fn bounds(self) -> (f64, f64) {
        match self {
            Self::Warm | Self::Chin => (-1.0, 1.0),
            _ => (0.0, 1.0),
        }
    }

    pub const fn default_value(self) -> f64 {
        match self {
            Self::ProtectGlasses => 1.0,
            Self::TextureRetention => 0.6,
            _ => 0.0,
        }
    }

    pub const fn catalog_id(self) -> &'static str {
        match self {
            Self::Smooth => "face_retouch_smooth",
            Self::Light => "face_retouch_light",
            Self::Warm => "face_retouch_warm",
            Self::Rosy => "face_retouch_rosy",
            Self::Detail => "face_retouch_detail",
            Self::Even => "face_retouch_even",
            Self::Blemish => "face_retouch_blemish",
            Self::Highlights => "face_retouch_highlights",
            Self::DarkCircles => "face_retouch_dark_circles",
            Self::EyeBright => "face_retouch_eye_bright",
            Self::Teeth => "face_retouch_teeth",
            Self::Slim => "face_retouch_slim",
            Self::Jaw => "face_retouch_jaw",
            Self::Chin => "face_retouch_chin",
            Self::Eyes => "face_retouch_eyes",
            Self::Nose => "face_retouch_nose",
            Self::Lip => "face_retouch_lip",
            Self::Blush => "face_retouch_blush",
            Self::Shadow => "face_retouch_shadow",
            Self::Quality => "face_retouch_quality",
            Self::ProtectGlasses => "face_retouch_protect_glasses",
            Self::TextureRetention => "face_retouch_texture_retention",
        }
    }

    pub const fn openfilm_css_property(self) -> &'static str {
        match self {
            Self::Smooth => "--of-beauty-smooth",
            Self::Light => "--of-beauty-light",
            Self::Warm => "--of-beauty-warm",
            Self::Rosy => "--of-beauty-rosy",
            Self::Detail => "--of-beauty-detail",
            Self::Even => "--of-beauty-even",
            Self::Blemish => "--of-beauty-blemish",
            Self::Highlights => "--of-beauty-highlights",
            Self::DarkCircles => "--of-beauty-dark-circles",
            Self::EyeBright => "--of-beauty-eye-bright",
            Self::Teeth => "--of-beauty-teeth",
            Self::Slim => "--of-beauty-slim",
            Self::Jaw => "--of-beauty-jaw",
            Self::Chin => "--of-beauty-chin",
            Self::Eyes => "--of-beauty-eyes",
            Self::Nose => "--of-beauty-nose",
            Self::Lip => "--of-beauty-lip",
            Self::Blush => "--of-beauty-blush",
            Self::Shadow => "--of-beauty-shadow",
            Self::Quality => "--of-beauty-quality",
            Self::ProtectGlasses => "--of-beauty-protect-glasses",
            Self::TextureRetention => "--of-beauty-texture",
        }
    }

    pub fn value(self, effect: &QiCutEffect) -> Option<f64> {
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
            texture_retention,
            ..
        } = effect
        else {
            return None;
        };
        Some(match self {
            Self::Smooth => *smooth,
            Self::Light => *light,
            Self::Warm => *warm,
            Self::Rosy => *rosy,
            Self::Detail => *detail,
            Self::Even => *even,
            Self::Blemish => *blemish,
            Self::Highlights => *highlights,
            Self::DarkCircles => *dark_circles,
            Self::EyeBright => *eye_bright,
            Self::Teeth => *teeth,
            Self::Slim => *slim,
            Self::Jaw => *jaw,
            Self::Chin => *chin,
            Self::Eyes => *eyes,
            Self::Nose => *nose,
            Self::Lip => *lip,
            Self::Blush => *blush,
            Self::Shadow => *shadow,
            Self::Quality => *quality,
            Self::ProtectGlasses => *protect_glasses,
            Self::TextureRetention => *texture_retention,
        })
    }

    pub fn set_value(self, effect: &mut QiCutEffect, value: f64) -> bool {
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
            texture_retention,
            ..
        } = effect
        else {
            return false;
        };
        let target = match self {
            Self::Smooth => smooth,
            Self::Light => light,
            Self::Warm => warm,
            Self::Rosy => rosy,
            Self::Detail => detail,
            Self::Even => even,
            Self::Blemish => blemish,
            Self::Highlights => highlights,
            Self::DarkCircles => dark_circles,
            Self::EyeBright => eye_bright,
            Self::Teeth => teeth,
            Self::Slim => slim,
            Self::Jaw => jaw,
            Self::Chin => chin,
            Self::Eyes => eyes,
            Self::Nose => nose,
            Self::Lip => lip,
            Self::Blush => blush,
            Self::Shadow => shadow,
            Self::Quality => quality,
            Self::ProtectGlasses => protect_glasses,
            Self::TextureRetention => texture_retention,
        };
        *target = value;
        true
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFaceRetouchPigment {
    Lip,
    Blush,
    Shadow,
}

impl QiCutFaceRetouchPigment {
    pub const ALL: [Self; 3] = [Self::Lip, Self::Blush, Self::Shadow];

    pub const fn catalog_id(self) -> &'static str {
        match self {
            Self::Lip => "face_retouch_lip_color",
            Self::Blush => "face_retouch_blush_color",
            Self::Shadow => "face_retouch_shadow_color",
        }
    }

    pub const fn openfilm_css_property(self) -> &'static str {
        match self {
            Self::Lip => "--of-beauty-lip-color",
            Self::Blush => "--of-beauty-blush-color",
            Self::Shadow => "--of-beauty-shadow-color",
        }
    }

    pub const fn default_value(self) -> &'static str {
        match self {
            Self::Lip => "#A62138",
            Self::Blush => "#C45970",
            Self::Shadow => "#72505B",
        }
    }

    pub fn value(self, effect: &QiCutEffect) -> Option<&str> {
        let QiCutEffect::FaceRetouch {
            lip_color,
            blush_color,
            shadow_color,
            ..
        } = effect
        else {
            return None;
        };
        Some(match self {
            Self::Lip => lip_color,
            Self::Blush => blush_color,
            Self::Shadow => shadow_color,
        })
    }

    pub fn set_value(self, effect: &mut QiCutEffect, value: &str) -> bool {
        if !qicut_face_retouch_color_is_valid(value) {
            return false;
        }
        let QiCutEffect::FaceRetouch {
            lip_color,
            blush_color,
            shadow_color,
            ..
        } = effect
        else {
            return false;
        };
        let target = match self {
            Self::Lip => lip_color,
            Self::Blush => blush_color,
            Self::Shadow => shadow_color,
        };
        target.clear();
        target.push_str(value);
        true
    }
}

impl QiCutAnimatedProperty {
    /// Return the CSS drop-shadow ordinal when this property addresses one.
    pub const fn drop_shadow_index(self) -> Option<usize> {
        match self {
            Self::FilterDropShadow => Some(0),
            Self::FilterDropShadowAt { index } if index > 0 && index <= 71 => Some(index as usize),
            _ => None,
        }
    }

    pub const fn is_drop_shadow(self) -> bool {
        self.drop_shadow_index().is_some()
    }

    pub const fn drop_shadow_at(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::FilterDropShadow),
            1..=71 => Some(Self::FilterDropShadowAt { index: index as u8 }),
            _ => None,
        }
    }

    /// Address one of the at most sixteen CSS gradient stops supported by QiCut.
    pub const fn background_gradient_stop_color_at(index: usize) -> Option<Self> {
        match index {
            0..=15 => Some(Self::BackgroundGradientStopColorAt { index: index as u8 }),
            _ => None,
        }
    }

    /// Address one of the at most sixteen native text-gradient stops.
    pub const fn text_gradient_stop_color_at(index: usize) -> Option<Self> {
        match index {
            0..=15 => Some(Self::TextGradientStopColorAt { index: index as u8 }),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutKeyframe {
    pub at_us: u64,
    pub value: QiCutValue,
    pub easing: QiCutEasing,
    /// Cubic-Bezier controls: x values are 0..=1; y values are 0..=2 to support bounded overshoot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bezier: Option<QiCutBezierCurve>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutBezierCurve {
    #[schemars(range(min = 0.0, max = 1.0))]
    pub x1: f64,
    #[schemars(range(min = 0.0, max = 2.0))]
    pub y1: f64,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub x2: f64,
    #[schemars(range(min = 0.0, max = 2.0))]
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
            && (0.0..=2.0).contains(&self.y1)
            && (0.0..=1.0).contains(&self.x2)
            && (0.0..=2.0).contains(&self.y2)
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
    Vector2 {
        x: f64,
        y: f64,
    },
    Scalar {
        value: f64,
    },
    CornerRadii {
        value: QiCutCornerRadii,
    },
    DropShadow {
        offset_x_px: f64,
        offset_y_px: f64,
        sigma_px: f64,
        #[serde(default)]
        spread_px: f64,
        red: f64,
        green: f64,
        blue: f64,
        alpha: f64,
        #[serde(default)]
        inset: bool,
    },
    Text {
        value: String,
    },
    Color {
        value: String,
    },
    CustomMaskCss {
        value: Option<QiCutCustomMaskCss>,
    },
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
    qicut_snap_clip_start_for_duration_excluding(
        sequence,
        Some(moving_clip_id),
        excluded_clip_ids,
        moving_duration_us,
        proposed_start_us,
        tolerance_us,
    )
}

/// Snap a newly inserted clip to nearby sequence frame, clip, caption, or marker boundaries.
pub fn qicut_snap_clip_start_for_duration(
    sequence: &QiCutSequence,
    moving_duration_us: u64,
    proposed_start_us: u64,
    tolerance_us: u64,
) -> Option<u64> {
    qicut_snap_clip_start_for_duration_excluding(
        sequence,
        None,
        &BTreeSet::new(),
        moving_duration_us,
        proposed_start_us,
        tolerance_us,
    )
}

fn qicut_snap_clip_start_for_duration_excluding(
    sequence: &QiCutSequence,
    moving_clip_id: Option<&str>,
    excluded_clip_ids: &BTreeSet<String>,
    moving_duration_us: u64,
    proposed_start_us: u64,
    tolerance_us: u64,
) -> Option<u64> {
    if moving_duration_us == 0 {
        return None;
    }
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
        .filter(|clip| {
            Some(clip.id.as_str()) != moving_clip_id && !excluded_clip_ids.contains(&clip.id)
        })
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
    for marker in &sequence.markers {
        let Some(marker_time_us) = qicut_timeline_marker_position_us(sequence, marker) else {
            continue;
        };
        targets.push(marker_time_us);
        if let Some(start_us) = marker_time_us.checked_sub(moving_duration_us) {
            targets.push(start_us);
        }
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
            media_folders: Vec::new(),
            fonts: Vec::new(),
            luts: Vec::new(),
            color_grade_layers: Vec::new(),
            color_management: QiCutColorManagement::default(),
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
                        name: "Main video".to_owned(),
                        kind: QiCutTrackKind::Video,
                        enabled: true,
                        muted: false,
                        audio_gain: 1.0,
                        audio_pan: 0.0,
                        locked: false,
                        timeline_height_px: None,
                        collapsed: false,
                        audio_role_override: None,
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
                        audio_gain: 1.0,
                        audio_pan: 0.0,
                        locked: false,
                        timeline_height_px: None,
                        collapsed: false,
                        audio_role_override: None,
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
                markers: Vec::new(),
            }],
            compositions: Vec::new(),
            canvases: vec![QiCutCanvasBoard::empty("canvas_main", "Canvas 1")],
            review_annotations: Vec::new(),
            transitions: Vec::new(),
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

        if self.media_folders.len() > QICUT_MEDIA_FOLDER_LIMIT {
            push_diagnostic(
                &mut diagnostics,
                "media_folder_limit_exceeded",
                "media_folders",
                "A project may contain at most 4096 media-bin folders.",
            );
        }
        for (index, folder) in self.media_folders.iter().enumerate() {
            let path = format!("media_folders[{index}]");
            claim_id(
                &folder.id,
                &format!("{path}.id"),
                &mut ids,
                &mut diagnostics,
            );
            if folder.validate().is_err() {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_media_folder",
                    &path,
                    "Media folders require a printable ID, a visible name of at most 80 characters, and no path separators.",
                );
            }
            if folder.parent_id.as_ref().is_some_and(|parent_id| {
                parent_id == &folder.id
                    || !self
                        .media_folders
                        .iter()
                        .any(|candidate| candidate.id == *parent_id)
            }) {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_media_folder_parent",
                    &format!("{path}.parent_id"),
                    "A media folder parent must reference a different folder in the same project.",
                );
            }
            let normalized_name = folder.name.trim().to_lowercase();
            if self.media_folders[..index].iter().any(|existing| {
                existing.parent_id == folder.parent_id
                    && existing.name.trim().to_lowercase() == normalized_name
            }) {
                push_diagnostic(
                    &mut diagnostics,
                    "duplicate_media_folder_name",
                    &format!("{path}.name"),
                    "Sibling media folders must have unique names, ignoring case.",
                );
            }
            let mut ancestors = BTreeSet::new();
            let mut next_parent = folder.parent_id.as_deref();
            let mut depth = 1_usize;
            while let Some(parent_id) = next_parent {
                if !ancestors.insert(parent_id) || parent_id == folder.id {
                    push_diagnostic(
                        &mut diagnostics,
                        "media_folder_parent_cycle",
                        &format!("{path}.parent_id"),
                        "Media folder parent links must not contain a cycle.",
                    );
                    break;
                }
                depth = depth.saturating_add(1);
                if depth > QICUT_MEDIA_FOLDER_DEPTH_LIMIT {
                    push_diagnostic(
                        &mut diagnostics,
                        "media_folder_depth_exceeded",
                        &format!("{path}.parent_id"),
                        "Media folder nesting may not exceed 64 levels.",
                    );
                    break;
                }
                next_parent = self
                    .media_folders
                    .iter()
                    .find(|candidate| candidate.id == parent_id)
                    .and_then(|candidate| candidate.parent_id.as_deref());
            }
        }

        for (index, asset) in self.assets.iter().enumerate() {
            let path = format!("assets[{index}]");
            claim_id(&asset.id, &format!("{path}.id"), &mut ids, &mut diagnostics);
            if asset.metadata.validate().is_err() {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_asset_metadata",
                    &format!("{path}.metadata"),
                    "Asset display names, notes, and tags must satisfy their bounded QiCut metadata limits.",
                );
            }
            if asset.folder_id.as_ref().is_some_and(|folder_id| {
                !self
                    .media_folders
                    .iter()
                    .any(|folder| folder.id == *folder_id)
            }) {
                push_diagnostic(
                    &mut diagnostics,
                    "missing_asset_media_folder",
                    &format!("{path}.folder_id"),
                    "An asset's media-bin folder must reference a folder in this project.",
                );
            }
            if asset
                .media_dimensions
                .is_some_and(|dimensions| !dimensions.is_valid())
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_asset_media_dimensions",
                    &format!("{path}.media_dimensions"),
                    "Asset media dimensions must both be nonzero.",
                );
            }
            if asset
                .media_probe
                .as_ref()
                .is_some_and(|probe| probe.validate().is_err())
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_asset_media_probe",
                    &format!("{path}.media_probe"),
                    "Asset media probe metadata must use bounded formats and unique, valid stream details.",
                );
            }
            if !is_safe_relative_path(&asset.relative_path) {
                push_diagnostic(
                    &mut diagnostics,
                    "unsafe_asset_path",
                    &format!("{path}.relative_path"),
                    "Asset paths must be relative and may not contain traversal, root, or drive components.",
                );
            }
            if asset.linked_source_path.as_ref().is_some_and(|source| {
                source.is_empty()
                    || source.len() > 32_768
                    || source.chars().any(char::is_control)
                    || !std::path::Path::new(source).is_absolute()
                    || source.starts_with("\\\\")
                    || source.starts_with("//")
                    || !qicut_linked_asset_path_is_valid(&asset.relative_path, &asset.id)
            }) {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_linked_media_source",
                    &format!("{path}.linked_source_path"),
                    "Linked media must use a bounded absolute local path and the matching QiCut linked-asset path; access still requires current-user authorization.",
                );
            }
            if asset.provenance.as_ref().is_some_and(|provenance| {
                provenance.source.trim().is_empty()
                    || provenance.source.chars().count() > 2048
                    || provenance.source.chars().any(char::is_control)
                    || provenance.license.as_ref().is_some_and(|license| {
                        license.trim().is_empty()
                            || license.chars().count() > 200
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

        if self.color_grade_layers.len() > 10_000 {
            push_diagnostic(
                &mut diagnostics,
                "color_grade_layer_limit_exceeded",
                "color_grade_layers",
                "A project may contain at most 10000 shared color-grade layers.",
            );
        }
        for (index, layer) in self.color_grade_layers.iter().enumerate() {
            let path = format!("color_grade_layers[{index}]");
            claim_id(&layer.id, &format!("{path}.id"), &mut ids, &mut diagnostics);
            if layer.name.trim().is_empty()
                || layer.name.chars().count() > 128
                || layer.name.chars().any(char::is_control)
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_color_grade_layer_name",
                    &format!("{path}.name"),
                    "Shared color-grade layer names must contain visible text and be at most 128 characters.",
                );
            }
            if !qicut_color_adjust_is_valid(&layer.grade.color_adjust)
                || !qicut_color_wheels_are_valid(&layer.grade.color_wheels)
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_color_grade_layer_values",
                    &format!("{path}.grade"),
                    "Shared color-grade values must use the documented QiCut ranges.",
                );
            }
            if layer.grade.color_effects.len() > 64 {
                push_diagnostic(
                    &mut diagnostics,
                    "color_grade_layer_effect_limit_exceeded",
                    &format!("{path}.grade.color_effects"),
                    "A shared color-grade layer may contain at most 64 ordered color effects.",
                );
            }
            for (effect_index, effect) in layer.grade.color_effects.iter().enumerate() {
                let effect_path = format!("{path}.grade.color_effects[{effect_index}]");
                if !qicut_effect_is_valid(effect) || !qicut_effect_is_color_grade(effect) {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_color_grade_layer_effect",
                        &effect_path,
                        "Shared color-grade layers accept only valid static color-grade effects.",
                    );
                }
                if let QiCutEffect::Lut3d { lut_id } = effect
                    && !self.luts.iter().any(|lut| lut.id == *lut_id)
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "missing_color_grade_layer_lut",
                        &format!("{effect_path}.lut_id"),
                        "A shared color-grade LUT effect must reference a registered project LUT.",
                    );
                }
            }
        }

        for (index, font) in self.fonts.iter().enumerate() {
            let path = format!("fonts[{index}]");
            claim_id(&font.id, &format!("{path}.id"), &mut ids, &mut diagnostics);
            let standard_path = font.relative_path == format!("media/fonts/{}.ttf", font.id)
                || font.relative_path == format!("media/fonts/{}.otf", font.id);
            let versioned_path = font
                .relative_path
                .strip_prefix("media/fonts/versions/")
                .and_then(|relative| relative.split_once('/'))
                .is_some_and(|(version_id, filename)| {
                    !version_id.is_empty()
                        && version_id
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
                        && !filename.contains('/')
                        && (filename == format!("{}.ttf", font.id)
                            || filename == format!("{}.otf", font.id))
                });
            let valid_path =
                is_safe_relative_path(&font.relative_path) && (standard_path || versioned_path);
            if !valid_path {
                push_diagnostic(
                    &mut diagnostics,
                    "unsafe_project_font_path",
                    &format!("{path}.relative_path"),
                    "Project fonts must use a safe QiCut-managed TTF or OTF path under media/fonts/.",
                );
            }
            if font.family.trim().is_empty()
                || font.family.chars().count() > 256
                || font.family.chars().any(char::is_control)
                || !(1..=1000).contains(&font.weight)
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_project_font_face",
                    &path,
                    "Project font family and weight must be valid and bounded.",
                );
            }
            if font.openfilm_sources.len() > QICUT_PROJECT_FONT_SOURCE_LIMIT {
                push_diagnostic(
                    &mut diagnostics,
                    "too_many_openfilm_font_sources",
                    &format!("{path}.openfilm_sources"),
                    "A project font may retain at most 256 OpenFilm page declarations.",
                );
            }
            for (source_index, source) in font.openfilm_sources.iter().enumerate() {
                let source_path = format!("{path}.openfilm_sources[{source_index}]");
                if !is_safe_relative_path(&source.document_path)
                    || source.document_path.len() > 2048
                    || source.document_path.chars().any(char::is_control)
                    || !is_safe_relative_path(&source.stylesheet_path)
                    || source.stylesheet_path.len() > 2048
                    || source.stylesheet_path.chars().any(char::is_control)
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_openfilm_font_source",
                        &source_path,
                        "OpenFilm font source document and stylesheet paths must be bounded safe relative paths.",
                    );
                }
                if font.openfilm_sources[..source_index]
                    .iter()
                    .any(|existing| {
                        existing.document_path == source.document_path
                            && existing.stylesheet_path == source.stylesheet_path
                    })
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "duplicate_openfilm_font_source",
                        &source_path,
                        "OpenFilm font source declarations must be unique per page and stylesheet.",
                    );
                }
            }
        }
        if self.fonts.len() > QICUT_PROJECT_FONT_LIMIT {
            push_diagnostic(
                &mut diagnostics,
                "too_many_project_fonts",
                "fonts",
                "A QiCut project may register at most 256 font faces.",
            );
        }

        if let Some(lut_id) = self.color_management.output_transform_lut_id.as_ref()
            && !self.luts.iter().any(|lut| lut.id == *lut_id)
        {
            push_diagnostic(
                &mut diagnostics,
                "missing_output_color_transform",
                "color_management.output_transform_lut_id",
                "The project output transform must reference a registered project LUT.",
            );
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

            if sequence.markers.len() > QICUT_TIMELINE_MARKER_LIMIT {
                push_diagnostic(
                    &mut diagnostics,
                    "timeline_marker_limit_exceeded",
                    &format!("{sequence_path}.markers"),
                    "A sequence may contain at most 1000 timeline markers.",
                );
            }
            for (marker_index, marker) in sequence.markers.iter().enumerate() {
                let marker_path = format!("{sequence_path}.markers[{marker_index}]");
                claim_id(
                    &marker.id,
                    &format!("{marker_path}.id"),
                    &mut ids,
                    &mut diagnostics,
                );
                if marker.name.as_ref().is_some_and(|name| {
                    name.trim().is_empty()
                        || name.chars().count() > QICUT_TIMELINE_MARKER_NAME_LIMIT
                        || name.chars().any(char::is_control)
                }) {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_timeline_marker_name",
                        &format!("{marker_path}.name"),
                        "Marker names must contain visible text, be at most 80 characters, and contain no control characters.",
                    );
                }
                if let QiCutTimelineMarkerAnchor::Clip { clip_id, .. } = &marker.anchor
                    && clip_id.trim().is_empty()
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_timeline_marker_clip_anchor",
                        &format!("{marker_path}.anchor.clip_id"),
                        "Clip-local markers must reference a non-empty clip ID.",
                    );
                }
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
                if track.audio_role_override.is_some() && track.kind == QiCutTrackKind::Captions {
                    push_diagnostic(
                        &mut diagnostics,
                        "audio_role_on_caption_track",
                        &format!("{track_path}.audio_role_override"),
                        "Caption tracks cannot override an audio stem role.",
                    );
                }
                if !track.audio_gain.is_finite()
                    || !(0.0..=100.0).contains(&track.audio_gain)
                    || !track.audio_pan.is_finite()
                    || !(-1.0..=1.0).contains(&track.audio_pan)
                    || (track.kind == QiCutTrackKind::Captions
                        && ((track.audio_gain - 1.0).abs() >= f64::EPSILON
                            || track.audio_pan.abs() >= f64::EPSILON))
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_track_audio_mix",
                        &format!("{track_path}.audio_gain"),
                        "Audio-capable tracks require gain 0..100× and pan -1..1; caption tracks must keep unity gain and centered pan.",
                    );
                }
                if let Some(height_px) = track.timeline_height_px
                    && (!(QICUT_TRACK_HEIGHT_MIN_PX..=QICUT_TRACK_HEIGHT_MAX_PX)
                        .contains(&height_px)
                        || (track_index == 0
                            && track.kind == QiCutTrackKind::Video
                            && height_px < QICUT_MAIN_VIDEO_TRACK_HEIGHT_MIN_PX))
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_track_height",
                        &format!("{track_path}.timeline_height_px"),
                        "Track height must be between 28 and 160 pixels; the primary video track must be at least 64 pixels high.",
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
                    if clip.link_group_id.as_ref().is_some_and(|link_group_id| {
                        link_group_id.trim().is_empty()
                            || link_group_id.chars().count() > 128
                            || link_group_id.chars().any(char::is_control)
                    }) {
                        push_diagnostic(
                            &mut diagnostics,
                            "invalid_clip_link_group",
                            &format!("{clip_path}.link_group_id"),
                            "Clip link group IDs must contain 1-128 printable characters.",
                        );
                    }
                    if !clip.visual.x_px.is_finite()
                        || !clip.visual.y_px.is_finite()
                        || clip.visual.x_px.abs() > 65_536.0
                        || clip.visual.y_px.abs() > 65_536.0
                        || !clip.visual.rotation_deg.is_finite()
                        || clip.visual.rotation_deg.abs() > 36_000.0
                        || !qicut_transform_3d_is_valid(clip.visual.transform_3d)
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
                        || !qicut_object_position_is_valid(clip.visual.object_position)
                        || !qicut_crop_is_valid(clip.visual.crop)
                        || !clip.visual.mask.as_ref().is_none_or(qicut_mask_is_valid)
                        || !clip.visual.custom_mask_css.as_ref().is_none_or(|mask| {
                            qicut_custom_mask_css_is_valid(mask)
                                && qicut_custom_mask_image_assets_are_valid(mask, &self.assets)
                        })
                        || !clip
                            .visual
                            .border_radius_percent
                            .as_ref()
                            .is_none_or(|radii| {
                                qicut_corner_radii_are_valid(*radii)
                                    && qicut_corner_radii_have_radius(*radii)
                            })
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
                    if clip
                        .visual
                        .effects
                        .iter()
                        .filter(|effect| matches!(effect, QiCutEffect::VideoCutout { .. }))
                        .count()
                        > 1
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "multiple_video_cutout_effects",
                            &format!("{clip_path}.visual.effects"),
                            "A clip may contain at most one AI VideoCutout effect.",
                        );
                    }
                    if clip
                        .visual
                        .effects
                        .iter()
                        .filter(|effect| matches!(effect, QiCutEffect::FaceRetouch { .. }))
                        .count()
                        > 1
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "multiple_face_retouch_effects",
                            &format!("{clip_path}.visual.effects"),
                            "A clip may contain at most one FaceRetouch effect.",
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
                        if matches!(effect, QiCutEffect::VideoCutout { .. })
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(
                                &clip.source,
                                QiCutClipSource::Asset { asset_id }
                                    if self.assets.iter().any(|asset| {
                                        asset.id == *asset_id && asset.kind == QiCutAssetKind::Video
                                    })
                            ))
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "video_cutout_requires_video_asset",
                                &format!("{clip_path}.visual.effects[{effect_index}]"),
                                "AI VideoCutout only applies to video assets on video or overlay tracks.",
                            );
                        }
                        if matches!(effect, QiCutEffect::FaceRetouch { .. })
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(
                                &clip.source,
                                QiCutClipSource::Asset { asset_id }
                                    if self.assets.iter().any(|asset| {
                                        asset.id == *asset_id && asset.kind == QiCutAssetKind::Video
                                    })
                            ))
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "face_retouch_requires_video_asset",
                                &format!("{clip_path}.visual.effects[{effect_index}]"),
                                "FaceRetouch only applies to registered video assets on video or overlay tracks.",
                            );
                        }
                        if matches!(effect, QiCutEffect::VideoStabilization {})
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(
                                &clip.source,
                                QiCutClipSource::Asset { asset_id }
                                    if self.assets.iter().any(|asset| {
                                        asset.id == *asset_id && asset.kind == QiCutAssetKind::Video
                                    })
                            ))
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "video_stabilization_requires_video_asset",
                                &format!("{clip_path}.visual.effects[{effect_index}]"),
                                "Video stabilization only applies to registered video assets on video or overlay tracks.",
                            );
                        }
                        if let QiCutEffect::Lut3d { lut_id }
                        | QiCutEffect::ColorInputTransform { lut_id }
                        | QiCutEffect::ColorOutputTransform { lut_id } = effect
                            && !self.luts.iter().any(|lut| lut.id == *lut_id)
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "missing_clip_lut",
                                &format!("{clip_path}.visual.effects[{effect_index}].lut_id"),
                                "A LUT-based color transform must reference a registered project LUT.",
                            );
                        }
                        if matches!(effect, QiCutEffect::ColorInputTransform { .. })
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                                    if self.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video)))
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "invalid_clip_input_color_transform",
                                &format!("{clip_path}.visual.effects[{effect_index}]"),
                                "Input color transforms require a registered video asset on a video or overlay track.",
                            );
                        }
                        if matches!(effect, QiCutEffect::ColorOutputTransform { .. })
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                                    if self.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video)))
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "invalid_clip_output_color_transform",
                                &format!("{clip_path}.visual.effects[{effect_index}]"),
                                "Output color transforms require a registered video asset on a video or overlay track.",
                            );
                        }
                        if matches!(effect, QiCutEffect::ColorOutputTransform { .. })
                            && clip.visual.effects[..effect_index].iter().any(|previous| {
                                matches!(previous, QiCutEffect::ColorOutputTransform { .. })
                            })
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "duplicate_clip_output_color_transform",
                                &format!("{clip_path}.visual.effects[{effect_index}]"),
                                "A clip may have at most one output color transform.",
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
                    let mut attached_grade_ids = BTreeSet::new();
                    for (layer_index, layer_id) in
                        clip.visual.color_grade_layer_ids.iter().enumerate()
                    {
                        let layer_path =
                            format!("{clip_path}.visual.color_grade_layer_ids[{layer_index}]");
                        if !attached_grade_ids.insert(layer_id) {
                            push_diagnostic(
                                &mut diagnostics,
                                "duplicate_clip_color_grade_layer",
                                &layer_path,
                                "A clip may reference a shared color-grade layer only once.",
                            );
                        }
                        if !self
                            .color_grade_layers
                            .iter()
                            .any(|layer| layer.id == *layer_id)
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "missing_clip_color_grade_layer",
                                &layer_path,
                                "Clip color-grade references must resolve to a project layer.",
                            );
                        }
                    }
                    if !clip.visual.color_grade_layer_ids.is_empty()
                        && !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "color_grade_layer_on_nonvisual_track",
                            &format!("{clip_path}.visual.color_grade_layer_ids"),
                            "Shared color-grade layers can only be attached to video or overlay clips.",
                        );
                    }
                    if clip.visual.color_grade_layer_ids.len()
                        > QICUT_COLOR_GRADE_LAYER_REFERENCE_LIMIT
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "clip_color_grade_layer_limit_exceeded",
                            &format!("{clip_path}.visual.color_grade_layer_ids"),
                            "A clip may reference at most 64 ordered shared color-grade layers.",
                        );
                    }
                    let shared_effect_count = clip
                        .visual
                        .color_grade_layer_ids
                        .iter()
                        .filter_map(|layer_id| {
                            self.color_grade_layers
                                .iter()
                                .find(|layer| layer.id == *layer_id)
                        })
                        .fold(0_usize, |total, layer| {
                            total.saturating_add(layer.grade.color_effects.len())
                        });
                    if shared_effect_count > QICUT_SHARED_COLOR_GRADE_EFFECT_LIMIT {
                        push_diagnostic(
                            &mut diagnostics,
                            "clip_shared_color_grade_effect_limit_exceeded",
                            &format!("{clip_path}.visual.color_grade_layer_ids"),
                            "The ordered shared grade stack may contain at most 64 color effects per clip.",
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
                            clip.visual
                                .effects
                                .iter()
                                .any(|effect| matches!(effect, QiCutEffect::FaceRetouch { .. })),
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
                    if !clip.motion_presets.is_empty()
                        && !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "clip_motion_slot_on_non_visual_track",
                            &format!("{clip_path}.motion_presets"),
                            "Clip motion slots require a video or overlay track.",
                        );
                    }
                    if let Err(message) = qicut_validate_clip_motion_states(clip) {
                        push_diagnostic(
                            &mut diagnostics,
                            "invalid_clip_motion_slot_state",
                            &format!("{clip_path}.motion_presets"),
                            &message,
                        );
                    }
                    for (state_index, state) in clip.motion_presets.iter().enumerate() {
                        for (property_index, snapshot) in state.properties.iter().enumerate() {
                            for (keyframe_index, keyframe) in
                                snapshot.previous_keyframes.iter().enumerate()
                            {
                                let keyframe_path = format!(
                                    "{clip_path}.motion_presets[{state_index}].properties[{property_index}].previous_keyframes[{keyframe_index}]"
                                );
                                validate_keyframe_value(
                                    snapshot.property,
                                    &keyframe.value,
                                    &format!("{keyframe_path}.value"),
                                    &mut diagnostics,
                                );
                                validate_keyframe_easing(
                                    keyframe,
                                    &keyframe_path,
                                    &mut diagnostics,
                                );
                            }
                        }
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
            if composition
                .source_document_path
                .as_ref()
                .is_some_and(|path| {
                    !is_safe_relative_path(path)
                        || path.len() > 2048
                        || path.chars().any(char::is_control)
                })
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_composition_source_document",
                    &format!("{composition_path}.source_document_path"),
                    "A migrated source document must be a bounded safe relative HTML path.",
                );
            }
            if composition.provenance.as_ref().is_some_and(|provenance| {
                provenance.source.trim().is_empty()
                    || provenance.source.chars().count() > 2048
                    || provenance.source.chars().any(char::is_control)
                    || provenance.license.as_ref().is_some_and(|license| {
                        license.trim().is_empty()
                            || license.chars().count() > 200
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
                    "invalid_composition_provenance",
                    &format!("{composition_path}.provenance"),
                    "Composition provenance must use bounded, non-empty source and license metadata without control characters.",
                );
            }
            if let Some(sequence_id) = composition.timeline_sequence_id.as_deref()
                && !self
                    .sequences
                    .iter()
                    .any(|sequence| sequence.id == sequence_id)
            {
                push_diagnostic(
                    &mut diagnostics,
                    "missing_composition_timeline",
                    &format!("{composition_path}.timeline_sequence_id"),
                    "A timeline-backed composition must reference an existing QiCut sequence.",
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
                if !qicut_layer_visual_is_valid(&layer.visual)
                    || layer.visual.custom_mask_css.as_ref().is_some_and(|mask| {
                        !qicut_custom_mask_image_assets_are_valid(mask, &self.assets)
                    })
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "invalid_layer_visual",
                        &format!("{layer_path}.visual"),
                        "Layer position, rotation, and text insets must be finite and within their supported bounds, 3D transform values must be within their supported bounds, opacity must be between 0 and 1, optional dimensions must be within 1..=16384, and crop insets must be finite percentages within -100..=100.",
                    );
                }
                if layer.visual.text_insets_px != [0.0; 4]
                    && !matches!(&layer.content, QiCutLayerContent::Text { .. })
                {
                    push_diagnostic(
                        &mut diagnostics,
                        "text_insets_on_non_text_layer",
                        &format!("{layer_path}.visual.text_insets_px"),
                        "CSS text content insets can only be applied to a native text layer.",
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
                    if animation.property == QiCutAnimatedProperty::CustomMaskCss
                        && !qicut_custom_mask_css_animation_is_bounded(animation)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "custom_mask_css_animation_too_large",
                            &animation_path,
                            "A custom CSS mask animation is limited to 32 keyframes and 256 KiB of combined CSS declarations.",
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
                    if animation.property == QiCutAnimatedProperty::TextColor
                        && !matches!(&layer.content, QiCutLayerContent::Text { .. })
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_color_animation_on_non_text_layer",
                            &animation_path,
                            "The text color property can only be animated on a text layer.",
                        );
                    }
                    if animation.property == QiCutAnimatedProperty::TextLetterSpacingPx
                        && !matches!(
                            &layer.content,
                            QiCutLayerContent::Text {
                                white_space,
                                ..
                            } if !white_space.wraps() && layer.text_animation.is_none()
                        )
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_letter_spacing_animation_on_unsupported_layer",
                            &animation_path,
                            "Animated letter spacing requires a non-wrapping text layer without a split text animation.",
                        );
                    }
                    if animation.property == QiCutAnimatedProperty::ShapeColor
                        && !matches!(&layer.content, QiCutLayerContent::Shape { .. })
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "shape_color_animation_on_non_shape_layer",
                            &animation_path,
                            "The shape color property can only be animated on a shape layer.",
                        );
                    }
                    if matches!(
                        animation.property,
                        QiCutAnimatedProperty::BackgroundGradientPosition
                            | QiCutAnimatedProperty::BackgroundGradientSize
                    ) && !matches!(
                        &layer.content,
                        QiCutLayerContent::Svg {
                            background_gradient: Some(_),
                            ..
                        }
                    ) {
                        push_diagnostic(
                            &mut diagnostics,
                            "background_gradient_animation_without_gradient",
                            &animation_path,
                            "Background gradient geometry keyframes require an imported gradient SVG layer.",
                        );
                    }
                    if let QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } =
                        animation.property
                        && !matches!(
                            &layer.content,
                            QiCutLayerContent::Svg {
                                background_gradient: Some(fill),
                                ..
                            } if usize::from(index) < fill.stops.len()
                        )
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "background_gradient_stop_animation_without_stop",
                            &animation_path,
                            "Background gradient stop color keyframes require an imported gradient SVG layer with the addressed stop.",
                        );
                    }
                    if let QiCutAnimatedProperty::TextGradientStopColorAt { index } =
                        animation.property
                        && !matches!(
                            &layer.content,
                            QiCutLayerContent::Text {
                                text_gradient_fill: Some(fill),
                                ..
                            } if usize::from(index) < fill.stops.len()
                        )
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_gradient_stop_animation_without_stop",
                            &animation_path,
                            "Text gradient stop color keyframes require a native text layer with the addressed gradient stop.",
                        );
                    }
                    if animation.property == QiCutAnimatedProperty::BackgroundImagePosition
                        && !matches!(
                            &layer.content,
                            QiCutLayerContent::Asset { .. }
                                | QiCutLayerContent::Svg {
                                    background_gradient: None,
                                    ..
                                }
                        )
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "background_image_position_animation_on_non_asset_layer",
                            &animation_path,
                            "Background image position keyframes require a native image/video asset or static SVG artwork layer.",
                        );
                    }
                    if animation.property == QiCutAnimatedProperty::BackgroundImageSize
                        && !matches!(
                            &layer.content,
                            QiCutLayerContent::Asset { .. }
                                | QiCutLayerContent::Svg {
                                    background_gradient: None,
                                    ..
                                }
                        )
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "background_image_size_animation_on_non_asset_layer",
                            &animation_path,
                            "Background image size keyframes require a native image/video asset or static SVG artwork layer.",
                        );
                    }
                    if matches!(
                        animation.property,
                        QiCutAnimatedProperty::TextGradientPosition
                            | QiCutAnimatedProperty::TextGradientSize
                    ) && !matches!(
                        &layer.content,
                        QiCutLayerContent::Text {
                            text_gradient_fill: Some(_),
                            ..
                        }
                    ) {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_gradient_animation_without_gradient",
                            &animation_path,
                            "Text gradient geometry keyframes require a native text layer with a gradient fill.",
                        );
                    }
                    if animation.property == QiCutAnimatedProperty::StrokeTrimPercent
                        && !matches!(
                            &layer.content,
                            QiCutLayerContent::Svg { svg, .. }
                                if qicut_vector_svg_supports_stroke_trim(svg)
                        )
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "stroke_trim_animation_on_non_svg_layer",
                            &animation_path,
                            "Stroke trim keyframes require a static SVG layer with stroked paths.",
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
                        && !qicut_mask_animation_supports_mask(animation.property, mask)
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "mask_animation_incompatible_with_shape",
                            &animation_path,
                            "Ellipse masks cannot rotate, feather keyframes do not apply to star/heart masks, and uniform radius keyframes require a rectangular mask without custom corner radii.",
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
                    let mut text_segment_count = 0;
                    let split_unit_counts =
                        if let QiCutLayerContent::Text { text, .. } = &layer.content {
                            if let Some(text_track) = layer
                                .animations
                                .iter()
                                .find(|track| track.property == QiCutAnimatedProperty::Text)
                            {
                                let segments = text_track
                                    .text_keyframe_segments(text, composition.duration_us);
                                text_segment_count = segments.len();
                                segments
                                    .iter()
                                    .map(|segment| text_animation.unit_count(&segment.text))
                                    .collect()
                            } else {
                                vec![text_animation.unit_count(text)]
                            }
                        } else {
                            Vec::new()
                        };
                    let scheduled_unit_count = split_unit_counts
                        .iter()
                        .copied()
                        .fold(0_usize, usize::saturating_add);
                    let max_unit_count = split_unit_counts.iter().copied().max().unwrap_or(0);
                    if text_segment_count > QICUT_TEXT_ANIMATION_SEGMENT_LIMIT {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_animation_segment_limit_exceeded",
                            &animation_path,
                            "A split text animation may render at most 512 distinct text-keyframe segments per layer.",
                        );
                    }
                    if scheduled_unit_count > QICUT_TEXT_ANIMATION_UNIT_LIMIT {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_animation_unit_limit_exceeded",
                            &animation_path,
                            "A split text animation may schedule at most 2048 units across the base text and all distinct text-keyframe values.",
                        );
                    }
                    if text_animation.start_us >= composition.duration_us
                        && scheduled_unit_count > 0
                    {
                        push_diagnostic(
                            &mut diagnostics,
                            "text_animation_start_out_of_range",
                            &format!("{animation_path}.start_us"),
                            "A split text animation must start before the composition ends.",
                        );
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
                    if max_unit_count > 0 {
                        let last_turn = (max_unit_count - 1) as u64;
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
        let asset_kinds = self
            .assets
            .iter()
            .map(|asset| (asset.id.as_str(), asset.kind))
            .collect::<BTreeMap<_, _>>();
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
                    if !asset_kinds.contains_key(asset_id) {
                        push_diagnostic(
                            &mut diagnostics,
                            "missing_canvas_asset",
                            &format!("{board_path}.nodes[{node_index}]"),
                            &format!("Canvas node references unregistered QiCut asset {asset_id}."),
                        );
                    }
                }
                if let QiCutCanvasNodeKind::Generation { task } = &node.kind {
                    let expected_kind = match task.media_kind {
                        QiCutCanvasMediaKind::Image => QiCutAssetKind::Image,
                        QiCutCanvasMediaKind::Video => QiCutAssetKind::Video,
                        QiCutCanvasMediaKind::Speech
                        | QiCutCanvasMediaKind::Music
                        | QiCutCanvasMediaKind::SoundEffect => QiCutAssetKind::Audio,
                    };
                    for asset_id in &task.output_asset_ids {
                        if asset_kinds
                            .get(asset_id.as_str())
                            .is_some_and(|actual_kind| *actual_kind != expected_kind)
                        {
                            push_diagnostic(
                                &mut diagnostics,
                                "invalid_canvas_output_kind",
                                &format!("{board_path}.nodes[{node_index}].output_asset_ids"),
                                &format!(
                                    "Generation output {asset_id} must reference a {expected_kind:?} asset."
                                ),
                            );
                        }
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
        if self.transitions.len() > 100_000 {
            push_diagnostic(
                &mut diagnostics,
                "timeline_transition_limit_exceeded",
                "transitions",
                "A project may contain at most 100000 timeline transitions.",
            );
        }
        let mut transition_clip_ids = BTreeSet::new();
        for (transition_index, transition) in self.transitions.iter().enumerate() {
            let transition_path = format!("transitions[{transition_index}]");
            claim_id(
                &transition.id,
                &format!("{transition_path}.id"),
                &mut ids,
                &mut diagnostics,
            );
            let sequence = self
                .sequences
                .iter()
                .find(|sequence| sequence.id == transition.sequence_id);
            let clip_exists = |clip_id: &str| {
                sequence.is_some_and(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                })
            };
            let second_shape_is_valid = match transition.kind {
                QiCutTimelineTransitionKind::FadeIn | QiCutTimelineTransitionKind::FadeOut => {
                    transition.second_clip_id.is_none() && transition.edge.is_none()
                }
                QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite => {
                    match (transition.second_clip_id.as_deref(), transition.edge) {
                        (Some(clip_id), None) => {
                            clip_id != transition.first_clip_id && clip_exists(clip_id)
                        }
                        (None, Some(_)) => true,
                        _ => false,
                    }
                }
                QiCutTimelineTransitionKind::Dissolve
                | QiCutTimelineTransitionKind::Crossfade
                | QiCutTimelineTransitionKind::Move => {
                    transition.edge.is_none()
                        && transition.split.as_ref().is_some_and(|split| {
                            transition.second_clip_id.as_deref()
                                == Some(split.expected_head_clip.id.as_str())
                                && split.original_clip.id == split.expected_head_clip.id
                                && split.expected_head_clip.id != split.expected_rest_clip.id
                                && split.expected_head_clip.link_group_id
                                    == split.expected_rest_clip.link_group_id
                                && split.original_clip.link_group_id.as_ref().is_none_or(
                                    |group_id| {
                                        split.expected_head_clip.link_group_id.as_ref()
                                            == Some(group_id)
                                    },
                                )
                                && clip_exists(&split.expected_head_clip.id)
                                && clip_exists(&split.expected_rest_clip.id)
                                && split.linked_splits.iter().all(|linked| {
                                    linked.original_clip.id == linked.expected_head_clip.id
                                        && linked.expected_head_clip.id
                                            != linked.expected_rest_clip.id
                                        && linked.original_clip.link_group_id.is_some()
                                        && linked.expected_head_clip.link_group_id
                                            == linked.original_clip.link_group_id
                                        && linked.expected_rest_clip.link_group_id
                                            == linked.original_clip.link_group_id
                                        && clip_exists(&linked.expected_head_clip.id)
                                        && clip_exists(&linked.expected_rest_clip.id)
                                        && sequence.is_some_and(|sequence| {
                                            sequence.tracks.iter().any(|track| {
                                                track.id == linked.source_track_id
                                                    && track.clips.iter().any(|clip| {
                                                        clip.id == linked.expected_rest_clip.id
                                                    })
                                            }) && sequence
                                                .tracks
                                                .iter()
                                                .any(|track| track.id == linked.anchor_track_id)
                                                && sequence.tracks.iter().any(|track| {
                                                    track.id == linked.head_track_id
                                                        && track.kind == linked.head_track_kind
                                                        && track.name == linked.head_track_name
                                                        && track.clips.iter().any(|clip| {
                                                            clip.id == linked.expected_head_clip.id
                                                        })
                                                })
                                        })
                                })
                                && split.linked_outgoing_moves.iter().all(|move_state| {
                                    move_state.original_clip.id == move_state.expected_clip.id
                                        && clip_exists(&move_state.expected_clip.id)
                                        && sequence.is_some_and(|sequence| {
                                            sequence.tracks.iter().any(|track| {
                                                track.id == move_state.track_id
                                                    && track.clips.iter().any(|clip| {
                                                        clip == &move_state.expected_clip
                                                    })
                                            })
                                        })
                                })
                                && sequence.is_some_and(|sequence| {
                                    sequence
                                        .tracks
                                        .iter()
                                        .any(|track| track.id == split.source_track_id)
                                        && sequence
                                            .tracks
                                            .iter()
                                            .any(|track| track.id == split.anchor_track_id)
                                        && sequence.tracks.iter().any(|track| {
                                            track.id == split.head_track_id
                                                && track.kind == split.head_track_kind
                                                && track.clips.iter().any(|clip| {
                                                    clip.id == split.expected_head_clip.id
                                                })
                                        })
                                })
                        })
                }
            };
            let white_overlay_shape_is_valid = match transition.kind {
                QiCutTimelineTransitionKind::DipWhite => transition
                    .white_overlay_track_id
                    .as_deref()
                    .zip(transition.white_overlay_clip_id.as_deref())
                    .zip(transition.white_overlay_composition_id.as_deref())
                    .zip(transition.white_overlay_layer_id.as_deref())
                    .is_some_and(|(((track_id, clip_id), composition_id), layer_id)| {
                        sequence.is_some_and(|sequence| {
                            sequence.tracks.iter().any(|track| {
                                track.id == track_id
                                    && track.clips.iter().any(|clip| clip.id == clip_id)
                            })
                        }) && self.compositions.iter().any(|composition| {
                            composition.id == composition_id
                                && composition.layers.iter().any(|layer| layer.id == layer_id)
                        })
                    }),
                _ => {
                    transition.white_overlay_track_id.is_none()
                        && transition.white_overlay_clip_id.is_none()
                        && transition.white_overlay_composition_id.is_none()
                        && transition.white_overlay_layer_id.is_none()
                }
            };
            let mut fade_target_ids = BTreeSet::new();
            let fade_target_shape_is_valid = transition.fade_targets.is_empty()
                || (matches!(
                    transition.kind,
                    QiCutTimelineTransitionKind::FadeIn
                        | QiCutTimelineTransitionKind::FadeOut
                        | QiCutTimelineTransitionKind::DipBlack
                        | QiCutTimelineTransitionKind::DipWhite
                        | QiCutTimelineTransitionKind::Dissolve
                        | QiCutTimelineTransitionKind::Crossfade
                        | QiCutTimelineTransitionKind::Move
                ) && transition.fade_targets.iter().all(|target| {
                    fade_target_ids.insert(target.clip_id.as_str())
                        && clip_exists(&target.clip_id)
                        && (target.affects_audio || target.affects_visual)
                }));
            let unique_clip_ownership = transition_clip_ids
                .insert(transition.first_clip_id.clone())
                && transition
                    .second_clip_id
                    .as_ref()
                    .is_none_or(|clip_id| transition_clip_ids.insert(clip_id.clone()))
                && transition.split.as_ref().is_none_or(|split| {
                    transition_clip_ids.insert(split.expected_rest_clip.id.clone())
                        && split.linked_splits.iter().all(|linked| {
                            transition_clip_ids.insert(linked.expected_head_clip.id.clone())
                                && transition_clip_ids.insert(linked.expected_rest_clip.id.clone())
                        })
                        && split.linked_outgoing_moves.iter().all(|move_state| {
                            transition_clip_ids.insert(move_state.expected_clip.id.clone())
                        })
                })
                && transition.fade_targets.iter().all(|target| {
                    target.clip_id == transition.first_clip_id
                        || transition.second_clip_id.as_deref() == Some(target.clip_id.as_str())
                        || transition.split.as_ref().is_some_and(|split| {
                            split
                                .linked_outgoing_moves
                                .iter()
                                .any(|move_state| move_state.expected_clip.id == target.clip_id)
                        })
                        || transition_clip_ids.insert(target.clip_id.clone())
                });
            let split_shape_is_valid = match transition.kind {
                QiCutTimelineTransitionKind::Dissolve
                | QiCutTimelineTransitionKind::Crossfade
                | QiCutTimelineTransitionKind::Move => transition.split.is_some(),
                _ => transition.split.is_none(),
            };
            let linked_outgoing_move_shape_is_valid =
                transition.split.as_ref().is_none_or(|split| {
                    transition.kind == QiCutTimelineTransitionKind::Move
                        || split.linked_outgoing_moves.is_empty()
                });
            let ripple_shape_is_valid = transition.split.as_ref().is_none_or(|split| {
                split.ripple_clips.len() <= QICUT_TRANSITION_RIPPLE_CLIP_LIMIT
                    && split
                        .ripple_clips
                        .iter()
                        .enumerate()
                        .all(|(index, ripple)| {
                            ripple.original_clip.id == ripple.expected_clip.id
                                && ripple.original_clip.id != transition.first_clip_id
                                && ripple.original_clip.id != split.expected_head_clip.id
                                && ripple.original_clip.id != split.expected_rest_clip.id
                                && !split.linked_splits.iter().any(|linked| {
                                    ripple.original_clip.id == linked.expected_head_clip.id
                                        || ripple.original_clip.id == linked.expected_rest_clip.id
                                })
                                && transition.second_clip_id.as_deref()
                                    != Some(ripple.original_clip.id.as_str())
                                && transition_clip_ids.insert(ripple.expected_clip.id.clone())
                                && !split.ripple_clips[..index].iter().any(|previous| {
                                    previous.expected_clip.id == ripple.expected_clip.id
                                })
                                && sequence.is_some_and(|sequence| {
                                    sequence.tracks.iter().any(|track| {
                                        track.id == ripple.track_id
                                            && track
                                                .clips
                                                .iter()
                                                .any(|clip| clip.id == ripple.expected_clip.id)
                                    })
                                })
                        })
            });
            if sequence.is_none()
                || !clip_exists(&transition.first_clip_id)
                || !second_shape_is_valid
                || !white_overlay_shape_is_valid
                || !split_shape_is_valid
                || !linked_outgoing_move_shape_is_valid
                || !ripple_shape_is_valid
                || !fade_target_shape_is_valid
                || !unique_clip_ownership
                || transition.requested_duration_us == 0
                || transition.duration_us == 0
                || transition.requested_duration_us > 60_000_000
                || transition.duration_us > 60_000_000
                || (!transition.affects_audio && !transition.affects_visual)
                || transition.second_fade_state.is_some() != transition.second_clip_id.is_some()
                || (transition.kind == QiCutTimelineTransitionKind::Move)
                    != transition.move_preset.is_some()
            {
                push_diagnostic(
                    &mut diagnostics,
                    "invalid_timeline_transition",
                    &transition_path,
                    "A timeline transition must reference existing clips without sharing a clip with another transition, have a valid clip shape, affect audio or picture, and stay within 60 seconds.",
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
            line_height_px,
            letter_spacing_px,
            paragraph_spacing_px,
            text_outline_width_px,
            text_outline_color,
            text_shadows,
            font_weight,
            color,
            text_fill_color,
            text_gradient_fill,
            text_align: _,
            white_space: _,
            font_style: _,
            text_transform: _,
        } => {
            if font_family.trim().is_empty()
                || font_family.chars().any(char::is_control)
                || font_family.len() > 256
                || text.len() > 16_384
                || text.contains('\0')
                || !font_size_px.is_finite()
                || *font_size_px <= 0.0
                || *font_size_px > 16_384.0
                || line_height_px.is_some_and(|height| {
                    !height.is_finite() || !(0.0..=16_384.0).contains(&height)
                })
                || letter_spacing_px.is_some_and(|spacing| {
                    !spacing.is_finite() || !(-64.0..=64.0).contains(&spacing)
                })
                || paragraph_spacing_px.is_some_and(|spacing| {
                    !spacing.is_finite() || !(0.0..=16_384.0).contains(&spacing)
                })
                || text_outline_width_px
                    .is_some_and(|width| !width.is_finite() || !(0.0..=64.0).contains(&width))
                || !font_weight.is_finite()
                || !(1.0..=1000.0).contains(font_weight)
            {
                push_diagnostic(
                    diagnostics,
                    "invalid_text_style",
                    path,
                    "Text layers need a bounded font family and text value, font size and line height within 0..=16384 px, letter spacing within -64..=64 px, outline width within 0..=64 px, and font weight within 1..=1000.",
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
            if text_fill_color
                .as_deref()
                .is_some_and(|fill| !qicut_color_is_valid(fill))
            {
                push_diagnostic(
                    diagnostics,
                    "invalid_layer_text_fill_color",
                    &format!("{path}.content.text_fill_color"),
                    "Text fill color must be a standard color name or a 3/4/6/8 digit hexadecimal color.",
                );
            }
            if let Some(gradient) = text_gradient_fill
                && (text_fill_color.is_some() || !qicut_text_gradient_fill_is_valid(gradient))
            {
                push_diagnostic(
                    diagnostics,
                    "invalid_layer_text_gradient_fill",
                    &format!("{path}.content.text_gradient_fill"),
                    "Text gradient fill needs 2–16 ordered stops with supported CSS colors and a finite angle from 0 through 360 degrees; it cannot be combined with text_fill_color.",
                );
            }
            if text_outline_color
                .as_deref()
                .is_some_and(|outline_color| !qicut_color_is_valid(outline_color))
            {
                push_diagnostic(
                    diagnostics,
                    "invalid_layer_outline_color",
                    &format!("{path}.content.text_outline_color"),
                    "Text outline color must be a standard color name or a 3/4/6/8 digit hexadecimal color.",
                );
            }
            if text_shadows.len() > 8
                || text_shadows.iter().any(|shadow| {
                    !shadow.offset_x_px.is_finite()
                        || !shadow.offset_y_px.is_finite()
                        || !(-64.0..=64.0).contains(&shadow.offset_x_px)
                        || !(-64.0..=64.0).contains(&shadow.offset_y_px)
                        || !shadow.blur_radius_px.is_finite()
                        || !(0.0..=64.0).contains(&shadow.blur_radius_px)
                        || !qicut_color_is_valid(&shadow.color)
                })
            {
                push_diagnostic(
                    diagnostics,
                    "invalid_layer_text_shadow",
                    &format!("{path}.content.text_shadows"),
                    "Text layers support at most eight shadows; each needs finite x/y offsets from -64 to 64 px, blur from 0 to 64 px, and a supported name or hexadecimal color.",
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
        QiCutLayerContent::Particles { field } => {
            if let Err(message) = field.validate() {
                push_diagnostic(
                    diagnostics,
                    "invalid_particle_field",
                    &format!("{path}.content.field"),
                    &message,
                );
            }
        }
        QiCutLayerContent::Svg {
            svg,
            background_gradient,
        } => {
            if let Err(message) = qicut_validate_vector_svg(svg) {
                push_diagnostic(
                    diagnostics,
                    "invalid_static_svg",
                    &format!("{path}.content.svg"),
                    &message,
                );
            }
            if let Some(gradient) = background_gradient.as_deref()
                && !qicut_text_gradient_fill_is_valid(gradient)
            {
                push_diagnostic(
                    diagnostics,
                    "invalid_svg_background_gradient",
                    &format!("{path}.content.background_gradient"),
                    "Background gradient metadata must contain a valid bounded CSS gradient.",
                );
            } else if let Some(gradient) = background_gradient.as_deref()
                && !qicut_vector_svg_css_background_gradient_matches(svg, gradient)
            {
                push_diagnostic(
                    diagnostics,
                    "stale_svg_background_gradient",
                    &format!("{path}.content.background_gradient"),
                    "Background gradient metadata must match the canonical SVG layer contents.",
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

fn qicut_face_retouch_color_is_valid(color: &str) -> bool {
    let Some(hex) = color.strip_prefix('#') else {
        return false;
    };
    hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn qicut_text_gradient_fill_is_valid(gradient: &QiCutTextGradientFill) -> bool {
    (0.0..=360.0).contains(&gradient.angle_deg)
        && gradient.angle_deg.is_finite()
        && (!gradient.repeating
            || gradient
                .stops
                .first()
                .zip(gradient.stops.last())
                .is_some_and(|(first, last)| last.offset > first.offset))
        && (0.01..=10_000.0).contains(&gradient.size_width_percent)
        && gradient.size_width_percent.is_finite()
        && (0.01..=10_000.0).contains(&gradient.size_height_percent)
        && gradient.size_height_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.position_x_percent)
        && gradient.position_x_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.position_y_percent)
        && gradient.position_y_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.center_x_percent)
        && gradient.center_x_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.center_y_percent)
        && gradient.center_y_percent.is_finite()
        && gradient.radial_radius_x_percent.is_some() == gradient.radial_radius_y_percent.is_some()
        && (gradient.radial_radius_x_percent.is_none()
            || (gradient.kind == QiCutTextGradientKind::Radial
                && gradient.radial_shape == QiCutTextGradientRadialShape::Ellipse))
        && gradient
            .radial_radius_x_percent
            .is_none_or(|radius| radius.is_finite() && (0.01..=10_000.0).contains(&radius))
        && gradient
            .radial_radius_y_percent
            .is_none_or(|radius| radius.is_finite() && (0.01..=10_000.0).contains(&radius))
        && (2..=16).contains(&gradient.stops.len())
        && gradient.stops.iter().all(|stop| {
            stop.offset.is_finite()
                && (0.0..=1.0).contains(&stop.offset)
                && qicut_text_gradient_color_is_valid(&stop.color)
        })
        && gradient
            .stops
            .windows(2)
            .all(|pair| pair[0].offset <= pair[1].offset)
}

fn qicut_text_gradient_color_is_valid(color: &str) -> bool {
    if !qicut_color_is_valid(color) {
        return false;
    }
    if let Some(hex) = color.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    matches!(
        color.to_ascii_lowercase().as_str(),
        "black"
            | "white"
            | "red"
            | "green"
            | "blue"
            | "yellow"
            | "cyan"
            | "aqua"
            | "magenta"
            | "fuchsia"
            | "transparent"
            | "lime"
            | "gray"
            | "grey"
            | "silver"
            | "navy"
            | "orange"
            | "purple"
    )
}

fn qicut_layer_visual_is_valid(visual: &QiCutLayerVisual) -> bool {
    visual.x_px.is_finite()
        && visual.y_px.is_finite()
        && visual.rotation_deg.is_finite()
        && qicut_text_insets_are_valid(visual.text_insets_px)
        && qicut_transform_3d_is_valid(visual.transform_3d)
        && visual.opacity.is_finite()
        && (0.0..=1.0).contains(&visual.opacity)
        && visual
            .width_px
            .is_none_or(|dimension| (1..=16_384).contains(&dimension))
        && visual
            .height_px
            .is_none_or(|dimension| (1..=16_384).contains(&dimension))
        && qicut_object_position_is_valid(visual.object_position)
        && qicut_crop_is_valid(visual.crop)
        && visual.mask.as_ref().is_none_or(qicut_mask_is_valid)
        && visual
            .custom_mask_css
            .as_ref()
            .is_none_or(qicut_custom_mask_css_is_valid)
        && visual.border_radius_percent.as_ref().is_none_or(|radii| {
            qicut_corner_radii_are_valid(*radii) && qicut_corner_radii_have_radius(*radii)
        })
        && visual
            .mask_fade
            .as_ref()
            .is_none_or(qicut_mask_fade_is_valid)
        && visual
            .mask_stroke
            .as_ref()
            .is_none_or(|stroke| visual.mask.is_some() && qicut_mask_stroke_is_valid(stroke))
        && visual.effects.len() <= 64
        && visual
            .effects
            .iter()
            .all(qicut_layer_visual_effect_is_valid)
        && qicut_transform_anchor_is_valid(visual.anchor)
}

fn qicut_text_insets_are_valid(insets_px: [f64; 4]) -> bool {
    insets_px
        .into_iter()
        .all(|inset| inset.is_finite() && (0.0..=16_384.0).contains(&inset))
}

fn qicut_layer_visual_effect_is_valid(effect: &QiCutEffect) -> bool {
    matches!(
        effect,
        QiCutEffect::Brightness { .. }
            | QiCutEffect::Contrast { .. }
            | QiCutEffect::Saturation { .. }
            | QiCutEffect::Gamma { .. }
            | QiCutEffect::Hue { .. }
            | QiCutEffect::BoxBlur { .. }
            | QiCutEffect::GaussianBlur { .. }
            | QiCutEffect::CssGlow { .. }
            | QiCutEffect::CssDropShadow { .. }
            | QiCutEffect::FilterBrightness { .. }
            | QiCutEffect::FilterContrast { .. }
            | QiCutEffect::FilterSaturation { .. }
            | QiCutEffect::FilterGrayscale { .. }
            | QiCutEffect::FilterSepia { .. }
            | QiCutEffect::FilterInvert { .. }
    ) && !matches!(
        effect,
        QiCutEffect::VideoCutout { .. }
            | QiCutEffect::FaceRetouch { .. }
            | QiCutEffect::VideoStabilization { .. }
    ) && qicut_effect_is_valid(effect)
}

fn qicut_mask_fade_is_valid(fade: &QiCutMaskFade) -> bool {
    (fade.top || fade.right || fade.bottom || fade.left)
        && fade.size_percent.is_finite()
        && (0.5..=50.0).contains(&fade.size_percent)
}

fn qicut_custom_mask_css_is_valid(mask: &QiCutCustomMaskCss) -> bool {
    let valid_value = |value: &str, maximum: usize| {
        !value.trim().is_empty()
            && value.len() <= maximum
            && value
                .chars()
                .all(|character| !character.is_control() || matches!(character, '\n' | '\r' | '\t'))
    };
    valid_value(&mask.image, 8_192)
        && mask.image_asset_ids.len() <= 8
        && mask
            .image_asset_ids
            .iter()
            .all(|asset_id| valid_value(asset_id, 128))
        && mask
            .composite
            .as_ref()
            .is_none_or(|value| valid_value(value, 512))
        && [
            mask.mode.as_deref(),
            mask.size.as_deref(),
            mask.position.as_deref(),
            mask.repeat.as_deref(),
            mask.origin.as_deref(),
            mask.clip.as_deref(),
        ]
        .into_iter()
        .flatten()
        .all(|value| valid_value(value, 256))
}

fn qicut_custom_mask_image_assets_are_valid(
    mask: &QiCutCustomMaskCss,
    assets: &[QiCutAsset],
) -> bool {
    mask.image_asset_ids.iter().all(|asset_id| {
        assets
            .iter()
            .any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Image)
    })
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

pub fn qicut_mask_polygon_is_valid(mask: &QiCutMask) -> bool {
    let count = usize::from(mask.polygon_vertex_count);
    if !(3..=QICUT_MASK_POLYGON_VERTEX_LIMIT).contains(&count) {
        return false;
    }
    let vertices = &mask.polygon_vertices[..count];
    if !vertices.iter().all(|point| {
        point.x_percent.is_finite()
            && point.y_percent.is_finite()
            && (0.0..=100.0).contains(&point.x_percent)
            && (0.0..=100.0).contains(&point.y_percent)
    }) {
        return false;
    }
    let cross = |a: QiCutMaskPoint, b: QiCutMaskPoint, c: QiCutMaskPoint| {
        (b.x_percent - a.x_percent) * (c.y_percent - a.y_percent)
            - (b.y_percent - a.y_percent) * (c.x_percent - a.x_percent)
    };
    let area_twice = (0..count)
        .map(|index| {
            let left = vertices[index];
            let right = vertices[(index + 1) % count];
            left.x_percent * right.y_percent - right.x_percent * left.y_percent
        })
        .sum::<f64>();
    if area_twice.abs() <= 1e-6
        || (0..count).any(|index| {
            let left = vertices[index];
            let right = vertices[(index + 1) % count];
            (left.x_percent - right.x_percent).abs() <= 1e-9
                && (left.y_percent - right.y_percent).abs() <= 1e-9
        })
    {
        return false;
    }
    for index in 0..count {
        let previous = vertices[(index + count - 1) % count];
        let current = vertices[index];
        let next = vertices[(index + 1) % count];
        let previous_dx = current.x_percent - previous.x_percent;
        let previous_dy = current.y_percent - previous.y_percent;
        let next_dx = next.x_percent - current.x_percent;
        let next_dy = next.y_percent - current.y_percent;
        if cross(previous, current, next).abs() <= 1e-9
            && previous_dx * next_dx + previous_dy * next_dy < -1e-9
        {
            return false;
        }
    }
    let on_segment = |a: QiCutMaskPoint, b: QiCutMaskPoint, p: QiCutMaskPoint| {
        p.x_percent >= a.x_percent.min(b.x_percent) - 1e-9
            && p.x_percent <= a.x_percent.max(b.x_percent) + 1e-9
            && p.y_percent >= a.y_percent.min(b.y_percent) - 1e-9
            && p.y_percent <= a.y_percent.max(b.y_percent) + 1e-9
    };
    for left_index in 0..count {
        let left_start = vertices[left_index];
        let left_end = vertices[(left_index + 1) % count];
        for right_index in (left_index + 1)..count {
            if right_index == left_index + 1 || (left_index == 0 && right_index == count - 1) {
                continue;
            }
            let right_start = vertices[right_index];
            let right_end = vertices[(right_index + 1) % count];
            let a = cross(left_start, left_end, right_start);
            let b = cross(left_start, left_end, right_end);
            let c = cross(right_start, right_end, left_start);
            let d = cross(right_start, right_end, left_end);
            let intersects = (a * b < 0.0 && c * d < 0.0)
                || (a.abs() <= 1e-9 && on_segment(left_start, left_end, right_start))
                || (b.abs() <= 1e-9 && on_segment(left_start, left_end, right_end))
                || (c.abs() <= 1e-9 && on_segment(right_start, right_end, left_start))
                || (d.abs() <= 1e-9 && on_segment(right_start, right_end, left_end));
            if intersects {
                return false;
            }
        }
    }
    true
}

fn qicut_mask_is_valid(mask: &QiCutMask) -> bool {
    let sized_shape = matches!(
        mask.shape,
        QiCutMaskShape::Ellipse
            | QiCutMaskShape::Rect
            | QiCutMaskShape::Diamond
            | QiCutMaskShape::Star
            | QiCutMaskShape::Heart
            | QiCutMaskShape::Polygon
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
        && (mask.feather_basis != QiCutMaskFeatherBasis::Width
            || mask.shape == QiCutMaskShape::Linear)
        && (!matches!(mask.shape, QiCutMaskShape::Star | QiCutMaskShape::Heart)
            || mask.feather_percent == 0.0)
        && match mask.shape {
            QiCutMaskShape::Polygon => {
                mask.radius_percent == 0.0
                    && mask.corner_radii_percent.is_none()
                    && qicut_mask_polygon_is_valid(mask)
            }
            _ => {
                mask.polygon_vertex_count == 0
                    && qicut_mask_polygon_is_empty(&mask.polygon_vertices)
            }
        }
        && mask.radius_percent.is_finite()
        && (0.0..=100.0).contains(&mask.radius_percent)
        && mask.corner_radii_percent.is_none_or(|radii| {
            let corners = [
                radii.top_left,
                radii.top_right,
                radii.bottom_right,
                radii.bottom_left,
            ];
            mask.shape == QiCutMaskShape::Rect
                && mask.radius_percent == 0.0
                && corners
                    .iter()
                    .flat_map(|radius| [radius.x_percent, radius.y_percent])
                    .all(|percent| percent.is_finite() && (0.0..=100.0).contains(&percent))
                && corners
                    .iter()
                    .any(|radius| radius.x_percent > 0.0 || radius.y_percent > 0.0)
                && radii.top_left.x_percent + radii.top_right.x_percent <= 100.0 + 1e-9
                && radii.bottom_left.x_percent + radii.bottom_right.x_percent <= 100.0 + 1e-9
                && radii.top_left.y_percent + radii.bottom_left.y_percent <= 100.0 + 1e-9
                && radii.top_right.y_percent + radii.bottom_right.y_percent <= 100.0 + 1e-9
        })
}

fn qicut_object_position_is_valid(position: QiCutObjectPosition) -> bool {
    position.x_percent.is_finite()
        && position.y_percent.is_finite()
        && (0.0..=100.0).contains(&position.x_percent)
        && (0.0..=100.0).contains(&position.y_percent)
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

fn qicut_transform_3d_is_valid(transform: QiCutTransform3d) -> bool {
    transform.translate_z_px.is_finite()
        && transform.translate_z_px.abs() <= 65_536.0
        && transform.perspective_strength.is_finite()
        && (0.0..=1.0).contains(&transform.perspective_strength)
        && transform.rotate_x_deg.is_finite()
        && transform.rotate_x_deg.abs() <= 36_000.0
        && transform.rotate_y_deg.is_finite()
        && transform.rotate_y_deg.abs() <= 36_000.0
}

pub fn qicut_effect_is_valid(effect: &QiCutEffect) -> bool {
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
            spread_px,
            inset: _,
            color,
            alpha,
        } => {
            offset_x_px.is_finite()
                && (-4096.0..=4096.0).contains(offset_x_px)
                && offset_y_px.is_finite()
                && (-4096.0..=4096.0).contains(offset_y_px)
                && sigma_px.is_finite()
                && (0.0..=64.0).contains(sigma_px)
                && spread_px.is_finite()
                && (-256.0..=256.0).contains(spread_px)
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
        QiCutEffect::FilterGrayscale { amount }
        | QiCutEffect::FilterSepia { amount }
        | QiCutEffect::FilterInvert { amount } => {
            amount.is_finite() && (0.0..=1.0).contains(amount)
        }
        QiCutEffect::OpenFilmFilter {
            filter_id,
            amount,
            matrix,
            saturation,
            curves,
        } => {
            (filter_id.starts_with("filters/") || filter_id.starts_with("community/v1/filter/"))
                && filter_id.len() <= 256
                && filter_id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"/_-".contains(&byte))
                && amount.is_finite()
                && (0.0..=1.0).contains(amount)
                && saturation.is_finite()
                && (0.0..=4.0).contains(saturation)
                && matrix.as_ref().is_none_or(|values| {
                    values.len() == 12
                        && values
                            .iter()
                            .all(|value| value.is_finite() && value.abs() <= 16.0)
                })
                && curves.as_ref().is_none_or(|curves| {
                    [&curves.red, &curves.green, &curves.blue]
                        .into_iter()
                        .all(|values| {
                            values.len() == 17
                                && values
                                    .iter()
                                    .all(|value| value.is_finite() && (0.0..=1.0).contains(value))
                        })
                })
        }
        QiCutEffect::ChromaKey {
            color,
            similarity,
            blend,
            algorithm,
            edge,
            shrink,
            despill,
        } => {
            color.len() == 6
                && color.bytes().all(|byte| byte.is_ascii_hexdigit())
                && similarity.is_finite()
                && (0.00001..=1.0).contains(similarity)
                && blend.is_finite()
                && (0.0..=1.0).contains(blend)
                && match algorithm {
                    QiCutChromaKeyAlgorithm::FfmpegYuv => {
                        *edge == 0.0 && *shrink == 0.0 && *despill == 0.0
                    }
                    QiCutChromaKeyAlgorithm::OpenFilmRgb => {
                        edge.is_finite()
                            && (0.0..=1.0).contains(edge)
                            && shrink.is_finite()
                            && (-1.0..=1.0).contains(shrink)
                            && despill.is_finite()
                            && (0.0..=1.0).contains(despill)
                    }
                }
        }
        QiCutEffect::VideoCutout {
            edge,
            shrink,
            temporal_stability,
            ..
        } => {
            edge.is_finite()
                && (0.0..=1.0).contains(edge)
                && shrink.is_finite()
                && (-1.0..=1.0).contains(shrink)
                && temporal_stability.is_finite()
                && (0.0..=1.0).contains(temporal_stability)
        }
        QiCutEffect::FaceRetouch {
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
        } => {
            [
                smooth,
                light,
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
                eyes,
                nose,
                lip,
                blush,
                shadow,
                quality,
                protect_glasses,
                texture_retention,
            ]
            .into_iter()
            .all(|value| value.is_finite() && (0.0..=1.0).contains(value))
                && warm.is_finite()
                && (-1.0..=1.0).contains(warm)
                && chin.is_finite()
                && (-1.0..=1.0).contains(chin)
                && [lip_color, blush_color, shadow_color]
                    .into_iter()
                    .all(|color| qicut_face_retouch_color_is_valid(color))
        }
        QiCutEffect::VideoStabilization {} => true,
        QiCutEffect::RgbCurves {
            master,
            red,
            green,
            blue,
        } => [master, red, green, blue]
            .into_iter()
            .all(|curve| qicut_rgb_curve_is_valid(curve)),
        QiCutEffect::HueCurves { curves } => qicut_hue_curves_are_valid(curves),
        QiCutEffect::ColorMatch {
            reference_clip_id,
            reference_asset_id,
            slope,
            offset,
        } => {
            (reference_clip_id.is_some() != reference_asset_id.is_some())
                && reference_clip_id
                    .as_ref()
                    .or(reference_asset_id.as_ref())
                    .is_some_and(|reference_id| {
                        !reference_id.is_empty()
                            && reference_id.len() <= 128
                            && !reference_id.chars().any(char::is_control)
                    })
                && slope
                    .iter()
                    .all(|value| value.is_finite() && (0.6..=1.7).contains(value))
                && offset
                    .iter()
                    .all(|value| value.is_finite() && (-1.7..=1.0).contains(value))
        }
        QiCutEffect::Lut3d { lut_id }
        | QiCutEffect::ColorInputTransform { lut_id }
        | QiCutEffect::ColorOutputTransform { lut_id } => {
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

fn qicut_effect_is_color_grade(effect: &QiCutEffect) -> bool {
    matches!(
        effect,
        QiCutEffect::Brightness { .. }
            | QiCutEffect::Contrast { .. }
            | QiCutEffect::Saturation { .. }
            | QiCutEffect::Gamma { .. }
            | QiCutEffect::Hue { .. }
            | QiCutEffect::FilterBrightness { .. }
            | QiCutEffect::FilterContrast { .. }
            | QiCutEffect::FilterSaturation { .. }
            | QiCutEffect::FilterGrayscale { .. }
            | QiCutEffect::FilterSepia { .. }
            | QiCutEffect::FilterInvert { .. }
            | QiCutEffect::OpenFilmFilter { .. }
            | QiCutEffect::RgbCurves { .. }
            | QiCutEffect::HueCurves { .. }
            | QiCutEffect::ColorMatch { .. }
            | QiCutEffect::Lut3d { .. }
    )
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
    if !qicut_animation_property_catalog::qicut_animated_property_value_is_valid(property, value) {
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
            "Bezier x control points must be within 0..=1 and y control points within 0..=2.",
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
    has_face_retouch: bool,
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
        if animation.property == QiCutAnimatedProperty::CustomMaskCss
            && !qicut_custom_mask_css_animation_is_bounded(animation)
        {
            push_diagnostic(
                diagnostics,
                "custom_mask_css_animation_too_large",
                &path,
                "A custom CSS mask animation is limited to 32 keyframes and 256 KiB of combined CSS declarations.",
            );
        }
        let is_visual_track = matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay);
        let is_audio_capable_track = matches!(
            track_kind,
            QiCutTrackKind::Video | QiCutTrackKind::Overlay | QiCutTrackKind::Audio
        );
        let supports_audio_mix_animation = is_audio_capable_track
            && matches!(
                animation.property,
                QiCutAnimatedProperty::AudioGain | QiCutAnimatedProperty::AudioPan
            );
        if !(supports_audio_mix_animation
            || (is_visual_track
                && (animation.property.is_drop_shadow()
                    || matches!(
                        animation.property,
                        QiCutAnimatedProperty::Position
                            | QiCutAnimatedProperty::Scale
                            | QiCutAnimatedProperty::Anchor
                            | QiCutAnimatedProperty::AnchorX
                            | QiCutAnimatedProperty::AnchorY
                            | QiCutAnimatedProperty::RotationDeg
                            | QiCutAnimatedProperty::DepthPx
                            | QiCutAnimatedProperty::PerspectiveStrength
                            | QiCutAnimatedProperty::RotationXDeg
                            | QiCutAnimatedProperty::RotationYDeg
                            | QiCutAnimatedProperty::Opacity
                            | QiCutAnimatedProperty::MaskPosition
                            | QiCutAnimatedProperty::MaskSize
                            | QiCutAnimatedProperty::MaskRotationDeg
                            | QiCutAnimatedProperty::MaskFeatherPercent
                            | QiCutAnimatedProperty::MaskRadiusPercent
                            | QiCutAnimatedProperty::MaskCornerRadiiPercent
                            | QiCutAnimatedProperty::BorderRadiusPercent
                            | QiCutAnimatedProperty::CustomMaskCss
                            | QiCutAnimatedProperty::FilterBrightness
                            | QiCutAnimatedProperty::FilterContrast
                            | QiCutAnimatedProperty::FilterSaturation
                            | QiCutAnimatedProperty::FilterHueDeg
                            | QiCutAnimatedProperty::FilterGrayscale
                            | QiCutAnimatedProperty::FilterSepia
                            | QiCutAnimatedProperty::FilterInvert
                            | QiCutAnimatedProperty::FilterBlurPx
                            | QiCutAnimatedProperty::FilterGlowPx
                            | QiCutAnimatedProperty::FilterDropShadow
                            | QiCutAnimatedProperty::FaceRetouch { .. }
                            | QiCutAnimatedProperty::FaceRetouchColor { .. }
                    ))))
        {
            push_diagnostic(
                diagnostics,
                "unsupported_clip_animation_property",
                &path,
                "Video and overlay clips support transform, opacity, CSS filters, and FaceRetouch channels when a FaceRetouch effect is present.",
            );
        }
        if matches!(
            animation.property,
            QiCutAnimatedProperty::FaceRetouch { .. }
                | QiCutAnimatedProperty::FaceRetouchColor { .. }
        ) && !has_face_retouch
        {
            push_diagnostic(
                diagnostics,
                "face_retouch_animation_without_effect",
                &path,
                "FaceRetouch keyframes require a FaceRetouch effect on the clip.",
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
                && !qicut_mask_animation_supports_mask(animation.property, mask)
        }) {
            push_diagnostic(
                diagnostics,
                "mask_animation_incompatible_with_shape",
                &path,
                "Ellipse masks cannot rotate, feather keyframes do not apply to star/heart masks, and uniform radius keyframes require a rectangular mask without custom corner radii.",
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

fn qicut_custom_mask_css_animation_is_bounded(animation: &QiCutAnimationTrack) -> bool {
    animation.keyframes.len() <= QICUT_CUSTOM_MASK_CSS_ANIMATION_KEYFRAME_LIMIT
        && animation
            .keyframes
            .iter()
            .filter_map(|keyframe| match &keyframe.value {
                QiCutValue::CustomMaskCss { value: Some(mask) } => Some(mask),
                _ => None,
            })
            .try_fold(0_usize, |total, mask| {
                let bytes = mask.image.len()
                    + mask.composite.as_ref().map_or(0, String::len)
                    + mask.mode.as_ref().map_or(0, String::len)
                    + mask.size.as_ref().map_or(0, String::len)
                    + mask.position.as_ref().map_or(0, String::len)
                    + mask.repeat.as_ref().map_or(0, String::len)
                    + mask.origin.as_ref().map_or(0, String::len)
                    + mask.clip.as_ref().map_or(0, String::len);
                total.checked_add(bytes)
            })
            .is_some_and(|total| total <= QICUT_CUSTOM_MASK_CSS_ANIMATION_BYTES_LIMIT)
}

fn qicut_is_mask_animation(property: QiCutAnimatedProperty) -> bool {
    matches!(
        property,
        QiCutAnimatedProperty::MaskPosition
            | QiCutAnimatedProperty::MaskSize
            | QiCutAnimatedProperty::MaskRotationDeg
            | QiCutAnimatedProperty::MaskFeatherPercent
            | QiCutAnimatedProperty::MaskRadiusPercent
            | QiCutAnimatedProperty::MaskCornerRadiiPercent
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
        QiCutAnimatedProperty::MaskRadiusPercent
        | QiCutAnimatedProperty::MaskCornerRadiiPercent => shape == QiCutMaskShape::Rect,
        _ => true,
    }
}

fn qicut_mask_animation_supports_mask(property: QiCutAnimatedProperty, mask: QiCutMask) -> bool {
    qicut_mask_animation_supports_shape(property, mask.shape)
        && !(property == QiCutAnimatedProperty::MaskRadiusPercent
            && mask.corner_radii_percent.is_some())
}

fn claim_id(
    id: &str,
    path: &str,
    ids: &mut BTreeSet<String>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    let valid = qicut_is_project_id(id);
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

fn qicut_linked_asset_path_is_valid(relative_path: &str, asset_id: &str) -> bool {
    let stem = format!("media/linked/{asset_id}");
    if relative_path == stem {
        return true;
    }
    let Some(extension) = relative_path.strip_prefix(&format!("{stem}.")) else {
        return false;
    };
    !extension.is_empty()
        && extension.len() <= 12
        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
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
