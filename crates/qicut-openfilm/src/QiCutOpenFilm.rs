//! OpenFilm film.html migration into a native QiCut sequence.
//!
//! This importer intentionally never executes source scripts or uses a web runtime. It converts
//! the interoperable timeline subset and a bounded static HTML page subset into native QiCut
//! clips, compositions, and layers, with explicit diagnostics for behavior that needs a rewrite.

#[path = "QiCutOpenFilmAdjustExport.rs"]
mod qicut_openfilm_adjust_export;
#[path = "QiCutOpenFilmAnimationExport.rs"]
mod qicut_openfilm_animation_export;
#[path = "QiCutOpenFilmClipPath.rs"]
mod qicut_openfilm_clip_path;
#[path = "QiCutOpenFilmCompositionExport.rs"]
mod qicut_openfilm_composition_export;
#[path = "QiCutOpenFilmCounters.rs"]
mod qicut_openfilm_counters;
#[path = "QiCutOpenFilmCssLayout.rs"]
mod qicut_openfilm_css_layout;
#[path = "QiCutOpenFilmEffectLibrary.rs"]
mod qicut_openfilm_effect_library;
#[path = "QiCutOpenFilmFilterAnimation.rs"]
mod qicut_openfilm_filter_animation;
#[path = "QiCutOpenFilmLettersText.rs"]
mod qicut_openfilm_letters_text;
#[path = "QiCutOpenFilmPageBorder.rs"]
mod qicut_openfilm_page_border;
#[path = "QiCutOpenFilmPageBox.rs"]
mod qicut_openfilm_page_box;
#[path = "QiCutOpenFilmPageGradient.rs"]
mod qicut_openfilm_page_gradient;
#[path = "QiCutOpenFilmPageLayout.rs"]
mod qicut_openfilm_page_layout;
#[path = "QiCutOpenFilmPseudoMotion.rs"]
mod qicut_openfilm_pseudo_motion;
use qicut_openfilm_pseudo_motion::{
    QiCutStaticPageInlinePseudoContext, qicut_static_page_inline_pseudo_layout,
    qicut_static_page_pseudo_compose_host_motion, qicut_static_page_pseudo_host_motion,
    qicut_static_page_pseudo_reflow_host_layers,
};
#[path = "QiCutOpenFilmPageShadow.rs"]
mod qicut_openfilm_page_shadow;
#[path = "QiCutOpenFilmParticles.rs"]
mod qicut_openfilm_particles;
#[path = "QiCutOpenFilmStaggeredText.rs"]
mod qicut_openfilm_staggered_text;
#[path = "QiCutOpenFilmTitleLibrary.rs"]
mod qicut_openfilm_title_library;
pub use qicut_openfilm_effect_library::{
    QiCutOpenFilmEffectTemplate, qicut_openfilm_discard_effect_template_files,
    qicut_openfilm_effect_template_catalog, qicut_openfilm_effect_template_info,
    qicut_openfilm_effect_template_poster, qicut_openfilm_import_effect_template,
    qicut_openfilm_import_effect_template_at, qicut_openfilm_search_effect_templates,
};
use qicut_openfilm_page_border::{
    QiCutOpenFilmPageBorder, qicut_page_border_svg, qicut_page_has_border_declaration,
    qicut_page_parse_border,
};
use qicut_openfilm_page_box::{
    qicut_page_containing_dimensions, qicut_page_css_length, qicut_page_position_value,
    qicut_page_resolve_box,
};
use qicut_openfilm_page_gradient::{
    qicut_page_background_gradient_svg, qicut_page_gradient_is_opaque,
};
use qicut_openfilm_page_layout::{
    QiCutOpenFilmPageFontDatabase, qicut_page_local_font_database, qicut_page_padding,
    qicut_page_resolve_layout_box,
};
pub use qicut_openfilm_title_library::{
    QiCutOpenFilmTitleField, QiCutOpenFilmTitleImport, QiCutOpenFilmTitleTemplate,
    qicut_openfilm_discard_title_template_files, qicut_openfilm_import_title_template,
    qicut_openfilm_import_title_template_at, qicut_openfilm_search_title_templates,
    qicut_openfilm_title_template_catalog, qicut_openfilm_title_template_info,
    qicut_openfilm_title_template_poster,
};
#[path = "QiCutOpenFilmCssVariables.rs"]
mod qicut_openfilm_css_variables;
#[path = "QiCutOpenFilmExport.rs"]
mod qicut_openfilm_export;
#[path = "QiCutOpenFilmFonts.rs"]
mod qicut_openfilm_fonts;
#[path = "QiCutOpenFilmFrameExpression.rs"]
mod qicut_openfilm_frame_expression;
#[path = "QiCutOpenFilmLut.rs"]
mod qicut_openfilm_lut;
#[path = "QiCutOpenFilmMarkers.rs"]
mod qicut_openfilm_markers;
#[path = "QiCutOpenFilmMask.rs"]
mod qicut_openfilm_mask;
#[path = "QiCutOpenFilmMaskExport.rs"]
mod qicut_openfilm_mask_export;
#[path = "QiCutOpenFilmMediaQueries.rs"]
mod qicut_openfilm_media_queries;
#[path = "QiCutOpenFilmMotion.rs"]
mod qicut_openfilm_motion;
#[path = "QiCutOpenFilmOpacity.rs"]
mod qicut_openfilm_opacity;
#[path = "QiCutOpenFilmScriptLiterals.rs"]
mod qicut_openfilm_script_literals;
#[path = "QiCutOpenFilmSelectors.rs"]
mod qicut_openfilm_selectors;
#[path = "QiCutOpenFilmShadow.rs"]
mod qicut_openfilm_shadow;
#[path = "QiCutOpenFilmStylesheets.rs"]
mod qicut_openfilm_stylesheets;
#[path = "QiCutOpenFilmSvg.rs"]
mod qicut_openfilm_svg;
#[path = "QiCutOpenFilmSvgMotion.rs"]
mod qicut_openfilm_svg_motion;
#[path = "QiCutOpenFilmTransform.rs"]
mod qicut_openfilm_transform;
#[path = "QiCutOpenFilmVision.rs"]
mod qicut_openfilm_vision;
pub use qicut_openfilm_animation_export::{
    QiCutOpenFilmAnimationCss, qicut_serialize_openfilm_clip_animations,
};
use qicut_openfilm_clip_path::{
    QiCutOpenFilmClipPath, QiCutOpenFilmClipPathRectGeometry, qicut_parse_openfilm_clip_path,
    qicut_parse_openfilm_rect_clip_path_animation_value,
};
use qicut_openfilm_counters::{
    QiCutStaticPageCounterSnapshots, QiCutStaticPageGeneratedContent,
    qicut_parse_static_page_generated_content, qicut_static_page_counter_snapshots,
    qicut_static_page_quote_language,
};
use qicut_openfilm_css_layout::{
    qicut_expand_page_font_shorthand, qicut_page_computed_font_size_px, qicut_page_parse_font_size,
    qicut_page_pseudo_font_size_px, qicut_parse_page_css_drop_shadow,
};
use qicut_openfilm_css_variables::{
    qicut_css_value_references_custom_property, qicut_resolve_css_custom_properties,
};
pub use qicut_openfilm_export::{
    QiCutOpenFilmCompanionFile, QiCutOpenFilmExportDraft, qicut_export_openfilm_sequence,
    qicut_export_openfilm_sequence_with_compositions,
    qicut_export_openfilm_sequence_with_compositions_and_luts,
    qicut_export_openfilm_sequence_with_dimensions, qicut_openfilm_clip_input_transform_path_key,
    qicut_openfilm_clip_output_transform_path_key, qicut_openfilm_export_asset_ids,
    qicut_openfilm_export_composition_ids, qicut_openfilm_export_editable_composition_ids,
    qicut_openfilm_export_lut_ids, qicut_openfilm_export_role_lut_ctf,
    qicut_openfilm_export_role_lut_ctf_with_interpolation,
};
use qicut_openfilm_filter_animation::{
    qicut_css_filter_effect_order, qicut_css_filter_effect_stack,
    qicut_css_filter_merge_function_order,
};
use qicut_openfilm_fonts::{
    QiCutOpenFilmFontBudget, QiCutOpenFilmFontFiles, QiCutOpenFilmFontImport,
    qicut_import_openfilm_css_fonts,
};
use qicut_openfilm_selectors::{
    QiCutCssPseudoElement, QiCutCssSelector, qicut_css_parse_selector,
    qicut_css_selector_matches_element, qicut_css_selector_matches_nodes_with_budget,
    qicut_css_specificity,
};

use qicut_openfilm_vision::{
    qicut_openfilm_video_vision_property_is_known, qicut_parse_openfilm_video_cutout,
    qicut_parse_openfilm_video_face_retouch,
};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use html5ever::{
    tendril::StrTendril,
    tokenizer::{
        BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
        states,
    },
};
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe};
use qicut_openfilm_lut::{
    QiCutOpenFilmLutChainOptions, QiCutOpenFilmLutFiles, QiCutOpenFilmLutImport,
    QiCutOpenFilmLutTarget, qicut_openfilm_extract_trailing_library_filters,
    qicut_openfilm_import_lut_chain, qicut_openfilm_read_native_clip_grade,
    qicut_openfilm_read_shared_color_grades,
};
use qicut_openfilm_markers::qicut_import_openfilm_markers;
use qicut_openfilm_mask::qicut_parse_openfilm_mask_css;
use qicut_openfilm_media_queries::qicut_expand_openfilm_media_queries;
use qicut_openfilm_shadow::{
    qicut_css_drop_shadow_effect_value, qicut_parse_css_drop_shadow_value,
};
use qicut_openfilm_stylesheets::{
    QiCutOpenFilmCssDocument, QiCutOpenFilmStylesheetSource, qicut_load_openfilm_stylesheets,
};
use qicut_openfilm_svg::{
    qicut_openfilm_svg_set_root_attribute, qicut_serialize_openfilm_static_svg,
    qicut_split_svg_circle,
};
use qicut_openfilm_transform::{
    QiCutOpenFilmTransform,
    qicut_parse_css_animation_transform_with_reference_dimensions_and_font_size,
    qicut_parse_css_perspective_transform, qicut_parse_css_transform,
    qicut_parse_css_transform_with_reference_dimensions_and_font_size,
    qicut_parse_css_transform_with_reference_dimensions_and_limits_and_font_size,
};
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAsset, QiCutAssetDimensions, QiCutAssetKind,
    QiCutBezierCurve, QiCutBlendMode, QiCutClip, QiCutClipSource, QiCutClipVisual,
    QiCutComposition, QiCutCornerRadii, QiCutCornerRadius, QiCutCrop, QiCutCustomMaskCss,
    QiCutDiagnostic, QiCutEasing, QiCutEffect, QiCutFaceRetouchParameter, QiCutFaceRetouchPigment,
    QiCutFontStyle, QiCutKeyframe, QiCutLayer, QiCutLayerContent, QiCutLayerVisual, QiCutMask,
    QiCutMaskShape, QiCutObjectFit, QiCutObjectPosition, QiCutProject, QiCutProjectFont,
    QiCutRational, QiCutShape, QiCutTextAlign, QiCutTextAnimation, QiCutTextDirection,
    QiCutTextGradientFill, QiCutTextGradientKind, QiCutTextGradientRadialShape,
    QiCutTextGradientStop, QiCutTextOrder, QiCutTextPreset, QiCutTextSplit, QiCutTextTransform,
    QiCutTextWhiteSpace, QiCutTrack, QiCutTrackKind, QiCutTransform3d, QiCutTransformAnchor,
    QiCutTransformProjection, QiCutValue, qicut_animated_property_value_is_valid,
    qicut_css_color_rgba, qicut_decode_css_svg_data_url, qicut_interpolate_css_color,
    qicut_interpolate_css_color_in_srgb_linear, qicut_parse_webvtt_document,
};
use serde_json::Value;
use thiserror::Error;

const QICUT_OPENFILM_MAX_BYTES: u64 = 16 * 1024 * 1024;
const QICUT_OPENFILM_MAX_CSS_RULES: usize = 1_024;
const QICUT_OPENFILM_MAX_STYLESHEET_SOURCES: usize = 64;
const QICUT_OPENFILM_MAX_CSS_KEYFRAME_VARIABLE_SCOPES: usize = 64;
const QICUT_OPENFILM_MAX_SELECTOR_MATCH_STEPS: usize = 16_000_000;
const QICUT_OPENFILM_MAX_OVERRIDES_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_MAX_PAGE_LAYERS: usize = 4_096;
const QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS: usize = 16;
const QICUT_OPENFILM_MAX_PAGE_NODES: usize = 10_000;
const QICUT_OPENFILM_MAX_SCRIPT_METADATA_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS: usize = 256;
const QICUT_OPENFILM_MAX_CSS_ANIMATION_LIST_ITEMS: usize = 256;
const QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES: usize = 16_384;
const QICUT_OPENFILM_MAX_STEPS_PER_SEGMENT: usize = 16_384;
const QICUT_OPENFILM_CUSTOM_MASK_KEYFRAME_LIMIT: usize = 32;
const QICUT_OPENFILM_CUSTOM_MASK_CSS_BYTES_LIMIT: usize = 262_144;
const QICUT_CSS_MASK_IMAGE_FROM_BASELINE: &str = "__qicut_mask_image_from_baseline__";

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmImporter {
    media_probe: QiCutMediaProbe,
    sequence_frame_rate: Option<QiCutRational>,
    animation_frame_grid_offset_us: u64,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmImportResult {
    pub project: QiCutProject,
    pub diagnostics: Vec<QiCutDiagnostic>,
    pub imported_clip_count: usize,
    pub skipped_element_count: usize,
    /// New managed LUT files; callers remove them if the project mutation does not commit.
    pub created_lut_files: Vec<PathBuf>,
    /// New managed font files; callers remove them if the project mutation does not commit.
    pub created_font_files: Vec<PathBuf>,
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
    #[error("sequence frame rate must be a positive rational value")]
    InvalidSequenceFrameRate,
    #[error("standalone OpenFilm page could not be imported: {0}")]
    StandalonePage(String),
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
    stylesheet_sources: Vec<QiCutOpenFilmStylesheetSource>,
    active_stylesheet_source: Option<usize>,
    stylesheet_source_limit_reported: bool,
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
    script_animations: Vec<qicut_project::QiCutAnimationTrack>,
    svg_point_motion: Option<qicut_project::QiCutAnimationTrack>,
}

#[derive(Clone, Copy)]
struct QiCutPageFlattenedSingleChildGroup {
    node_index: usize,
    child_box: (f64, f64, u32, u32),
    origin_in_canvas: (f64, f64),
    dimensions: (u32, u32),
    opacity: f64,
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
    frame_rate: QiCutRational,
    timeline_start_us: u64,
    raw_overrides: Option<&'a str>,
    fallback_dimensions: (u32, u32),
    line: u64,
    used_ids: &'a mut BTreeSet<String>,
    assets: &'a mut Vec<QiCutAsset>,
    asset_indices: &'a mut HashMap<String, usize>,
    media_infos: &'a mut HashMap<String, QiCutMediaInfo>,
    project_fonts: &'a mut Vec<QiCutProjectFont>,
    font_budget: &'a mut QiCutOpenFilmFontBudget,
    created_font_files: &'a mut QiCutOpenFilmFontFiles,
}

struct QiCutOpenFilmTokenSink {
    scan: RefCell<QiCutOpenFilmScan>,
}

#[derive(Clone)]
struct QiCutCssRule {
    parsed_selector: QiCutCssSelector,
    page_matches: Option<Vec<bool>>,
    declarations: Vec<(String, String)>,
}

type QiCutCssBackgroundLayerValues = Arc<[(usize, QiCutValue)]>;
type QiCutCssBackgroundGradientSignatures = Arc<[(usize, String)]>;
type QiCutCssBackgroundUrlSources = Arc<[(usize, String)]>;

struct QiCutCssGradientKeyframeLayers {
    gradients: Vec<(usize, QiCutTextGradientFill)>,
    url_sources: Vec<(usize, String)>,
}

#[derive(Clone)]
struct QiCutCssBackgroundImageKeyframe {
    progress: f64,
    url_sources: QiCutCssBackgroundUrlSources,
}

#[derive(Clone)]
struct QiCutCssPropertyKeyframes {
    property: QiCutAnimatedProperty,
    relative_to_base: bool,
    from_transform_property: bool,
    source_is_stroke_dashoffset: bool,
    frames: Vec<QiCutCssPropertyKeyframe>,
}

#[derive(Clone)]
struct QiCutCssPropertyKeyframe {
    progress: f64,
    value: QiCutValue,
    background_layer_values: Option<QiCutCssBackgroundLayerValues>,
    background_gradient_signatures: Option<QiCutCssBackgroundGradientSignatures>,
    translate_percent_axes: u8,
    translate_percent_offset_px: (f64, f64),
    background_size_contains_auto: bool,
    background_size_auto_layers: Option<Arc<[bool]>>,
    deferred_transform_declarations: Option<Arc<[(String, String)]>>,
    timing: Option<QiCutCssAnimationTiming>,
}

#[derive(Clone)]
struct QiCutCssFilterKeyframe {
    progress: f64,
    functions: Vec<(QiCutAnimatedProperty, QiCutValue)>,
    timing: Option<QiCutCssAnimationTiming>,
}

#[derive(Default)]
struct QiCutCssFilterAnimationTracks {
    tracks: Vec<QiCutCssPropertyKeyframes>,
    chain_order: Vec<QiCutAnimatedProperty>,
}

#[derive(Clone)]
struct QiCutCssKeyframeMetadata {
    source_is_stroke_dashoffset: bool,
    translate_percent_axes: u8,
    translate_percent_offset_px: (f64, f64),
    background_size_contains_auto: bool,
    background_layer_values: Option<QiCutCssBackgroundLayerValues>,
    background_gradient_signatures: Option<QiCutCssBackgroundGradientSignatures>,
    background_size_auto_layers: Option<Arc<[bool]>>,
    deferred_transform_declarations: Option<Arc<[(String, String)]>>,
    timing: Option<QiCutCssAnimationTiming>,
}

struct QiCutOpenFilmPageLayerVisual {
    visual: QiCutLayerVisual,
    clip_visual: QiCutClipVisual,
    text_insets_px: [f64; 4],
    border: Option<QiCutOpenFilmPageBorder>,
    box_shadow_effects: Vec<QiCutEffect>,
    static_transform: Option<QiCutOpenFilmTransform>,
    transform_reference_dimensions: (u32, u32),
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmPageBackgroundLayer<'a> {
    node_index: usize,
    paint_slot: u8,
    id_prefix: &'a str,
    name: &'a str,
    viewport_dimensions: (u32, u32),
    visual: &'a QiCutLayerVisual,
    shadow_effects: &'a [QiCutEffect],
    animations: &'a [QiCutAnimationTrack],
    gradient_animations: &'a [QiCutOpenFilmPageBackgroundGradientAnimations],
    line: u64,
}

struct QiCutOpenFilmPageShadowLayer<'a> {
    background: QiCutOpenFilmPageBackgroundLayer<'a>,
    animations: &'a [QiCutAnimationTrack],
    index: usize,
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmGradientParseGeometry {
    box_dimensions_px: (u32, u32),
    viewport_dimensions: (u32, u32),
    size_percent: (f64, f64),
}

#[derive(Clone, Debug)]
enum QiCutOpenFilmPageBackgroundPaint {
    Solid(String),
    Gradient {
        css_layer_index: usize,
        fill: QiCutTextGradientFill,
    },
}

struct QiCutOpenFilmPageBackgroundGradientAnimations {
    css_layer_index: usize,
    tracks: Vec<QiCutAnimationTrack>,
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
struct QiCutCssClipPathKeyframe {
    progress: f64,
    value: String,
    timing: Option<QiCutCssAnimationTiming>,
}

#[derive(Clone)]
struct QiCutCssKeyframes {
    name: String,
    tracks: Vec<QiCutCssPropertyKeyframes>,
    filter_keyframes: Vec<QiCutCssFilterKeyframe>,
    filter_keyframes_invalid: bool,
    background_image_keyframes: Vec<QiCutCssBackgroundImageKeyframe>,
    background_image_keyframes_invalid: bool,
    mask_tracks: Vec<QiCutCssMaskKeyTrack>,
    clip_path_keyframes: Vec<QiCutCssClipPathKeyframe>,
    clip_path_invalid: bool,
    orthographic_rotation: bool,
    clip_path_final_crop: Option<QiCutCrop>,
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
    position: QiCutCssStepPosition,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QiCutCssStepPosition {
    Start,
    End,
    None,
    Both,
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
    delay_us: i64,
    timing: QiCutCssAnimationTiming,
    fill_mode: String,
    iteration_count: f64,
    iteration_count_infinite: bool,
    direction: QiCutCssAnimationDirection,
    paused: bool,
}

#[derive(Clone, Copy)]
struct QiCutCssAnimationEffect {
    animation_index: usize,
    delay_us: u64,
    active_end_us: u64,
    active_duration_us: u64,
    phase_offset_us: u64,
    fill_backwards: bool,
    fill_forwards: bool,
    paused: bool,
}

#[derive(Clone)]
struct QiCutCssAnimationEffectTrack {
    effect: QiCutCssAnimationEffect,
    track: QiCutAnimationTrack,
    relative_to_base: bool,
    from_filter_list: bool,
    filter_chain_order: Vec<QiCutAnimatedProperty>,
}

impl QiCutCssAnimationEffect {
    fn applies_at(&self, time_us: u64) -> bool {
        if self.phase_offset_us > 0 {
            return true;
        }
        if time_us < self.delay_us {
            return self.fill_backwards;
        }
        if self.paused {
            return true;
        }
        if self.active_duration_us == 0 {
            return self.fill_forwards;
        }
        time_us <= self.active_end_us || self.fill_forwards
    }
}

#[derive(Clone, Copy)]
struct QiCutCssAnimationExpansion<'a> {
    duration_us: u64,
    delay_us: u64,
    phase_offset_us: u64,
    iteration_count: f64,
    active_duration_us: u64,
    direction: QiCutCssAnimationDirection,
    clip_duration_us: u64,
    fill_mode: &'a str,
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

#[derive(Clone, Copy)]
struct QiCutCssAnimationContext<'a> {
    keyframes: &'a [QiCutCssKeyframes],
    clip_duration_us: u64,
    frame_rate: QiCutRational,
    timeline_start_us: u64,
    stage_dimensions: (u32, u32),
    base_dimensions: (u32, u32),
    transform_reference_dimensions: (u32, u32),
    base_visual: &'a QiCutClipVisual,
    clip_path_base_geometry: Option<QiCutOpenFilmClipPathRectGeometry>,
    static_transform: Option<QiCutOpenFilmTransform>,
    allow_text_color: bool,
    allow_background_color: bool,
    allow_text_letter_spacing: bool,
    text_font_size_px: f64,
    base_letter_spacing_px: f64,
    text_color_baseline: Option<&'a str>,
    background_layer_index: Option<usize>,
    background_geometry_only: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct QiCutCssKeyframeOptions {
    allow_stroke_trim: bool,
    allow_background_gradient_geometry: bool,
    allow_background_gradient_stops: bool,
    allow_text_color: bool,
    allow_background_color: bool,
}

#[derive(Default)]
struct QiCutCssVisualAnimations {
    tracks: Vec<QiCutAnimationTrack>,
    filter_list_properties: Vec<QiCutAnimatedProperty>,
    filter_effect_stack: Option<Vec<QiCutEffect>>,
    orthographic_rotation: bool,
}

impl QiCutOpenFilmImporter {
    pub fn new(media_probe: QiCutMediaProbe) -> Self {
        Self {
            media_probe,
            sequence_frame_rate: None,
            animation_frame_grid_offset_us: 0,
        }
    }

    pub fn from_environment() -> Self {
        Self::new(QiCutMediaProbe::from_environment())
    }

    /// Sets the imported sequence timing used to align composed CSS animations to rendered frames.
    pub fn with_sequence_timing(
        mut self,
        frame_rate: QiCutRational,
        animation_frame_grid_offset_us: u64,
    ) -> Result<Self, QiCutOpenFilmError> {
        if !frame_rate.is_valid() {
            return Err(QiCutOpenFilmError::InvalidSequenceFrameRate);
        }
        self.sequence_frame_rate = Some(frame_rate);
        self.animation_frame_grid_offset_us = animation_frame_grid_offset_us;
        Ok(self)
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
        let root = film_path
            .parent()
            .ok_or(QiCutOpenFilmError::InvalidFilmPath)?;
        let (loaded_css, stylesheet_documents, stylesheet_diagnostics) =
            qicut_load_openfilm_stylesheets(
                root,
                "film.html",
                root,
                (scan.width.unwrap_or(1920), scan.height.unwrap_or(1080)),
                &scan.stylesheet_sources,
            );
        let url_base_directories =
            qicut_static_page_url_base_directories(root, &stylesheet_documents);
        scan.diagnostics
            .extend(
                stylesheet_diagnostics
                    .into_iter()
                    .map(|diagnostic| QiCutDiagnostic {
                        code: diagnostic.code,
                        path: diagnostic.path,
                        message: diagnostic.message,
                    }),
            );
        let stripped_css = qicut_strip_css_comments(&loaded_css);
        let css_text = qicut_expand_openfilm_media_queries(
            &stripped_css,
            (scan.width.unwrap_or(1920), scan.height.unwrap_or(1080)),
            &mut scan.diagnostics,
        );
        let css_rules = qicut_parse_css(&css_text, &scan.elements, None, &mut scan.diagnostics);
        let css_root_custom_properties =
            qicut_css_root_custom_properties(&scan.elements, &css_rules);
        let css_keyframes_use_element_variables = qicut_css_keyframes_use_var_functions(&css_text);
        let css_keyframes = (!css_keyframes_use_element_variables).then(|| {
            qicut_parse_css_keyframes(
                &css_text,
                scan.width.unwrap_or(1920),
                scan.height.unwrap_or(1080),
                &css_root_custom_properties,
                QiCutCssKeyframeOptions::default(),
                &mut scan.diagnostics,
            )
        });
        let mut css_keyframes_by_variable_scope =
            HashMap::<Vec<(String, String)>, Vec<QiCutCssKeyframes>>::new();
        let mut css_keyframe_variable_scope_limit_reported = false;
        let mut created_lut_files = QiCutOpenFilmLutFiles::default();
        let mut created_font_files = QiCutOpenFilmFontFiles::default();
        let mut font_budget = QiCutOpenFilmFontBudget::default();
        let mut project = QiCutProject::empty(project_id, project_name);
        let (sequence_id, sequence_width, sequence_height, sequence_frame_rate, empty_video_track) = {
            let sequence = project
                .sequences
                .first_mut()
                .expect("QiCutProject::empty always creates a main sequence");
            sequence.width = scan.width.unwrap_or(1920);
            sequence.height = scan.height.unwrap_or(1080);
            if let Some(frame_rate) = self.sequence_frame_rate {
                sequence.frame_rate = frame_rate;
            }
            let empty_video_track = sequence.tracks[0].clone();
            sequence.tracks.clear();
            (
                sequence.id.clone(),
                sequence.width,
                sequence.height,
                sequence.frame_rate,
                empty_video_track,
            )
        };

        let mut assets = Vec::<QiCutAsset>::new();
        let mut asset_indices = HashMap::<String, usize>::new();
        let mut media_infos = HashMap::<String, QiCutMediaInfo>::new();
        let mut imported_clip_ids = HashMap::<String, String>::new();
        let mut used_ids = BTreeSet::new();
        used_ids.insert(project.project_id.clone());
        used_ids.insert(sequence_id);
        qicut_import_openfilm_css_fonts(QiCutOpenFilmFontImport {
            project_root: root,
            documents: &stylesheet_documents,
            viewport: (sequence_width, sequence_height),
            project_fonts: &mut project.fonts,
            used_ids: &mut used_ids,
            budget: &mut font_budget,
            created_files: &mut created_font_files,
            diagnostics: &mut scan.diagnostics,
        });
        let mut imported_clip_count = 0_usize;
        let mut skipped_element_count = 0_usize;
        let mut stage_camera_enabled_by_css = false;

        // A standalone OpenFilm page has no timeline sections. Convert its static DOM
        // into an editable composition and place it on the main sequence.
        if scan.elements.is_empty()
            && scan
                .sections
                .iter()
                .all(|section| section.caption_tracks.is_empty())
        {
            // The timeline scan treats page DOM selectors as unbound. The page
            // importer below provides the authoritative diagnostics for this path.
            scan.diagnostics.clear();
            let page_scan = qicut_scan_openfilm_html(&html, true);
            let metadata =
                qicut_static_page_metadata(&page_scan.script_text, page_scan.script_text_truncated);
            let duration_us = metadata.duration_us.unwrap_or(5_000_000);
            if metadata.duration_us.is_none() {
                qicut_push_diagnostic(
                    &mut scan.diagnostics,
                    "standalone_duration_defaulted",
                    1,
                    "The standalone page has no literal window.film.duration; a five-second duration was used.",
                );
            }
            let page = QiCutStaticPageSource {
                relative_path: "film.html".to_owned(),
                path: film_path.clone(),
                scan: page_scan,
            };
            let (composition, (_, diagnostics)) = self
                .qicut_build_static_page_composition(QiCutPageImportContext {
                    root,
                    page,
                    page_duration_us: duration_us,
                    clip_duration_us: duration_us,
                    frame_rate: sequence_frame_rate,
                    timeline_start_us: self.animation_frame_grid_offset_us,
                    raw_overrides: None,
                    fallback_dimensions: (sequence_width, sequence_height),
                    line: 1,
                    used_ids: &mut used_ids,
                    assets: &mut assets,
                    asset_indices: &mut asset_indices,
                    media_infos: &mut media_infos,
                    project_fonts: &mut project.fonts,
                    font_budget: &mut font_budget,
                    created_font_files: &mut created_font_files,
                })
                .await
                .map_err(QiCutOpenFilmError::StandalonePage)?;
            scan.diagnostics.extend(diagnostics);
            let clip = QiCutClip {
                id: qicut_unique_id("clip", "standalone", &mut used_ids),
                source: QiCutClipSource::Composition {
                    composition_id: composition.id.clone(),
                },
                start_us: 0,
                source_in_us: 0,
                source_out_us: duration_us,
                playback_rate: QiCutRational::ONE,
                enabled: true,
                link_group_id: None,
                audio_gain: 1.0,
                audio_pan: 0.0,
                audio_fade_in_us: 0,
                audio_fade_out_us: 0,
                audio_fade_origin_duration_us: 0,
                audio_fade_offset_us: 0,
                visual_fade_in_us: 0,
                visual_fade_out_us: 0,
                visual_fade_origin_duration_us: 0,
                visual_fade_offset_us: 0,
                visual: Default::default(),
                animations: Vec::new(),
                motion_presets: Vec::new(),
                animation_offset_us: 0,
            };
            project.compositions.push(composition);
            scan.sections.clear();
            scan.sections.push(QiCutOpenFilmSection {
                visual_clips: vec![clip],
                line: 1,
                ..Default::default()
            });
            imported_clip_count += 1;
        }

        for element in scan.elements.clone() {
            let declarations =
                qicut_css_element_declarations(&element, &css_rules, &css_root_custom_properties);
            stage_camera_enabled_by_css |= declarations
                .iter()
                .any(|(property, _)| matches!(property.as_str(), "--fx-z" | "--fx-rx" | "--fx-ry"));
            let Some(section_index) = element.section_index else {
                skipped_element_count += 1;
                continue;
            };
            let clip_css_keyframes = if let Some(keyframes) = css_keyframes.as_deref() {
                keyframes
            } else {
                let variable_scope = qicut_css_custom_property_scope(&declarations);
                if !css_keyframes_by_variable_scope.contains_key(&variable_scope) {
                    if css_keyframes_by_variable_scope.len()
                        < QICUT_OPENFILM_MAX_CSS_KEYFRAME_VARIABLE_SCOPES
                    {
                        let keyframes = qicut_parse_css_keyframes(
                            &css_text,
                            scan.width.unwrap_or(1920),
                            scan.height.unwrap_or(1080),
                            &variable_scope,
                            QiCutCssKeyframeOptions::default(),
                            &mut scan.diagnostics,
                        );
                        css_keyframes_by_variable_scope.insert(variable_scope.clone(), keyframes);
                    } else if !css_keyframe_variable_scope_limit_reported {
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "css_keyframe_variable_scope_limit_reached",
                            element.line,
                            format!(
                                "CSS keyframe conversion is limited to {QICUT_OPENFILM_MAX_CSS_KEYFRAME_VARIABLE_SCOPES} distinct clip-level custom property scopes. Additional unique scopes keep static styling but do not import their CSS animations."
                            ),
                        );
                        css_keyframe_variable_scope_limit_reported = true;
                    }
                }
                css_keyframes_by_variable_scope
                    .get(&variable_scope)
                    .map_or(&[][..], Vec::as_slice)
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
                        frame_rate: sequence_frame_rate,
                        timeline_start_us: self
                            .animation_frame_grid_offset_us
                            .saturating_add(start_us),
                        raw_overrides: element.attrs.get("overrides").map(String::as_str),
                        fallback_dimensions: (sequence_width, sequence_height),
                        line: element.line,
                        used_ids: &mut used_ids,
                        assets: &mut assets,
                        asset_indices: &mut asset_indices,
                        media_infos: &mut media_infos,
                        project_fonts: &mut project.fonts,
                        font_budget: &mut font_budget,
                        created_font_files: &mut created_font_files,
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
                let (mut visual, static_transform, transform_reference_dimensions) =
                    qicut_parse_clip_visual(
                        &element,
                        &declarations,
                        &mut QiCutOpenFilmLutImport {
                            project_root: root,
                            target: QiCutOpenFilmLutTarget::ScreenPicture,
                            project_luts: &mut project.luts,
                            project_color_grade_layers: &mut project.color_grade_layers,
                            used_ids: &mut used_ids,
                            created_files: &mut created_lut_files,
                        },
                        &mut scan.diagnostics,
                        (composition.width, composition.height),
                        None,
                        None,
                    );
                let mut mask_asset_context = QiCutStaticPageImageAssetContext {
                    root,
                    page_dir: root,
                    url_base_directories: &url_base_directories,
                    inline_url_base_directory: qicut_static_page_inline_mask_image_declared(
                        &element,
                    )
                    .then_some(root),
                    media_probe: &self.media_probe,
                    assets: &mut assets,
                    asset_indices: &mut asset_indices,
                    media_infos: &mut media_infos,
                };
                qicut_openfilm_import_static_clip_mask_image(
                    &element,
                    &mut visual,
                    &mut mask_asset_context,
                    &mut used_ids,
                    &mut scan.diagnostics,
                )
                .await;
                let visual_dimensions = qicut_openfilm_visual_dimensions(
                    &visual,
                    sequence_width,
                    sequence_height,
                    Some(composition.width),
                    Some(composition.height),
                );
                let clip_path_base_geometry = qicut_prepare_css_clip_path_mask(
                    &declarations,
                    clip_css_keyframes,
                    clip_duration_us,
                    visual_dimensions,
                    (composition.width, composition.height),
                    &mut visual.crop,
                    &mut visual.mask,
                );
                let animation_result = qicut_parse_css_visual_animations(
                    &element,
                    &declarations,
                    QiCutCssAnimationContext {
                        keyframes: clip_css_keyframes,
                        clip_duration_us,
                        frame_rate: sequence_frame_rate,
                        timeline_start_us: self
                            .animation_frame_grid_offset_us
                            .saturating_add(start_us),
                        stage_dimensions: (composition.width, composition.height),
                        base_dimensions: visual_dimensions,
                        transform_reference_dimensions,
                        base_visual: &visual,
                        clip_path_base_geometry,
                        static_transform,
                        allow_text_color: false,
                        allow_background_color: false,
                        text_color_baseline: None,
                        background_layer_index: None,
                        background_geometry_only: false,
                        allow_text_letter_spacing: false,
                        text_font_size_px: 16.0,
                        base_letter_spacing_px: 0.0,
                    },
                    &mut scan.diagnostics,
                );
                if let Some(effects) = animation_result.filter_effect_stack.clone() {
                    visual.effects = effects;
                }
                if animation_result.orthographic_rotation {
                    visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
                }
                mask_asset_context.inline_url_base_directory = None;
                let animations = qicut_openfilm_import_animated_url_mask_tracks(
                    animation_result.tracks,
                    &element,
                    &mut mask_asset_context,
                    &mut used_ids,
                    &mut scan.diagnostics,
                )
                .await;
                let source_clip_id = element.attrs.get("id").map(String::as_str).unwrap_or("");
                let clip_id = qicut_unique_id(
                    "clip",
                    if source_clip_id.is_empty() {
                        "page"
                    } else {
                        source_clip_id
                    },
                    &mut used_ids,
                );
                if !source_clip_id.is_empty() {
                    imported_clip_ids
                        .entry(source_clip_id.to_owned())
                        .or_insert_with(|| clip_id.clone());
                }
                let clip = QiCutClip {
                    id: clip_id,
                    link_group_id: qicut_openfilm_link_group_id(&element, &mut scan.diagnostics),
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
                    motion_presets: Vec::new(),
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
                    // A still image has no intrinsic playback duration. OpenFilm's media
                    // fragment supplies the duration of each timeline use instead.
                    duration_us: if asset_kind == QiCutAssetKind::Image {
                        None
                    } else {
                        media.duration_us.filter(|duration| *duration > 0)
                    },
                    folder_id: None,
                    metadata: Default::default(),
                    linked_source_path: None,
                    provenance: None,
                    media_dimensions: media.video_streams.first().and_then(|stream| {
                        stream
                            .width
                            .zip(stream.height)
                            .map(|(width, height)| QiCutAssetDimensions { width, height })
                    }),
                    media_probe: Some((&media).into()),
                });
                asset_indices.insert(asset_key.clone(), index);
                media_infos.insert(asset_key.clone(), media);
                index
            };
            let asset_id = assets[asset_index].id.clone();
            let info = media_infos
                .get(&asset_key)
                .expect("media info is stored with each new asset")
                .clone();
            let (source_in_us, source_out_us) = match qicut_parse_media_range(
                source,
                info.duration_us
                    .filter(|duration| *duration > 0 && asset_kind != QiCutAssetKind::Image),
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
            let (mut visual, static_transform, transform_reference_dimensions) =
                if asset_kind == QiCutAssetKind::Audio {
                    (
                        QiCutClipVisual::default(),
                        None,
                        (sequence_width, sequence_height),
                    )
                } else {
                    qicut_parse_clip_visual(
                        &element,
                        &declarations,
                        &mut QiCutOpenFilmLutImport {
                            project_root: root,
                            target: if asset_kind == QiCutAssetKind::Video {
                                QiCutOpenFilmLutTarget::Video
                            } else {
                                QiCutOpenFilmLutTarget::ScreenPicture
                            },
                            project_luts: &mut project.luts,
                            project_color_grade_layers: &mut project.color_grade_layers,
                            used_ids: &mut used_ids,
                            created_files: &mut created_lut_files,
                        },
                        &mut scan.diagnostics,
                        (sequence_width, sequence_height),
                        info.video_streams.first().and_then(|stream| stream.width),
                        info.video_streams.first().and_then(|stream| stream.height),
                    )
                };
            let mut mask_asset_context = QiCutStaticPageImageAssetContext {
                root,
                page_dir: root,
                url_base_directories: &url_base_directories,
                inline_url_base_directory: qicut_static_page_inline_mask_image_declared(&element)
                    .then_some(root),
                media_probe: &self.media_probe,
                assets: &mut assets,
                asset_indices: &mut asset_indices,
                media_infos: &mut media_infos,
            };
            qicut_openfilm_import_static_clip_mask_image(
                &element,
                &mut visual,
                &mut mask_asset_context,
                &mut used_ids,
                &mut scan.diagnostics,
            )
            .await;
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
            let clip_path_base_geometry = qicut_prepare_css_clip_path_mask(
                &declarations,
                clip_css_keyframes,
                clip_duration_us,
                base_visual_dimensions,
                (sequence_width, sequence_height),
                &mut visual.crop,
                &mut visual.mask,
            );
            let animation_result = if asset_kind == QiCutAssetKind::Audio {
                QiCutCssVisualAnimations::default()
            } else {
                qicut_parse_css_visual_animations(
                    &element,
                    &declarations,
                    QiCutCssAnimationContext {
                        keyframes: clip_css_keyframes,
                        clip_duration_us,
                        frame_rate: sequence_frame_rate,
                        timeline_start_us: self
                            .animation_frame_grid_offset_us
                            .saturating_add(start_us),
                        stage_dimensions: (sequence_width, sequence_height),
                        base_dimensions: base_visual_dimensions,
                        transform_reference_dimensions,
                        base_visual: &visual,
                        clip_path_base_geometry,
                        static_transform,
                        allow_text_color: false,
                        allow_background_color: false,
                        text_color_baseline: None,
                        background_layer_index: None,
                        background_geometry_only: false,
                        allow_text_letter_spacing: false,
                        text_font_size_px: 16.0,
                        base_letter_spacing_px: 0.0,
                    },
                    &mut scan.diagnostics,
                )
            };
            if let Some(effects) = animation_result.filter_effect_stack.clone() {
                visual.effects = effects;
            }
            if animation_result.orthographic_rotation {
                visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
            }
            mask_asset_context.inline_url_base_directory = None;
            let mut animations = qicut_openfilm_import_animated_url_mask_tracks(
                animation_result.tracks,
                &element,
                &mut mask_asset_context,
                &mut used_ids,
                &mut scan.diagnostics,
            )
            .await;
            if animations.iter().any(|track| {
                matches!(
                    track.property,
                    QiCutAnimatedProperty::FaceRetouch { .. }
                        | QiCutAnimatedProperty::FaceRetouchColor { .. }
                )
            }) && !visual
                .effects
                .iter()
                .any(|effect| matches!(effect, QiCutEffect::FaceRetouch { .. }))
            {
                if visual.effects.len() < 64 {
                    visual.effects.insert(
                        0,
                        QiCutEffect::FaceRetouch {
                            smooth: 0.0,
                            light: 0.0,
                            warm: 0.0,
                            rosy: 0.0,
                            detail: 0.0,
                            even: 0.0,
                            blemish: 0.0,
                            highlights: 0.0,
                            dark_circles: 0.0,
                            eye_bright: 0.0,
                            teeth: 0.0,
                            slim: 0.0,
                            jaw: 0.0,
                            chin: 0.0,
                            eyes: 0.0,
                            nose: 0.0,
                            lip: 0.0,
                            blush: 0.0,
                            shadow: 0.0,
                            quality: 0.0,
                            protect_glasses: 1.0,
                            lip_color: "#A62138".to_owned(),
                            blush_color: "#C45970".to_owned(),
                            shadow_color: "#72505B".to_owned(),
                            texture_retention: 0.6,
                        },
                    );
                } else {
                    qicut_css_animation_warning(
                        &element,
                        &mut scan.diagnostics,
                        "the native effect stack is full and cannot hold the required FaceRetouch effect",
                    );
                    animations.retain(|track| {
                        !matches!(
                            track.property,
                            QiCutAnimatedProperty::FaceRetouch { .. }
                                | QiCutAnimatedProperty::FaceRetouchColor { .. }
                        )
                    });
                }
            }
            let raw_id = element.attrs.get("id").map(String::as_str).unwrap_or("");
            let clip_id = qicut_unique_id("clip", raw_id, &mut used_ids);
            if !raw_id.is_empty() {
                imported_clip_ids
                    .entry(raw_id.to_owned())
                    .or_insert_with(|| clip_id.clone());
            }
            let clip = QiCutClip {
                id: clip_id,
                link_group_id: qicut_openfilm_link_group_id(&element, &mut scan.diagnostics),
                source: QiCutClipSource::Asset { asset_id },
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
                motion_presets: Vec::new(),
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
                    audio_gain: 1.0,
                    audio_pan: 0.0,
                    locked,
                    timeline_height_px: None,
                    collapsed: false,
                    audio_role_override: None,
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
                    audio_gain: 1.0,
                    audio_pan: 0.0,
                    locked,
                    timeline_height_px: None,
                    collapsed: false,
                    audio_role_override: None,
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
                    audio_gain: 1.0,
                    audio_pan: 0.0,
                    locked,
                    timeline_height_px: None,
                    collapsed: false,
                    audio_role_override: None,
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
            // Keep the project valid and editable even when every source is missing.
            sequence.tracks.push(empty_video_track);
        }
        let stage_camera_enabled = stage_camera_enabled_by_css
            || sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .any(|clip| {
                    let transform = clip.visual.transform_3d;
                    transform.perspective_strength <= f64::EPSILON
                        && !clip.animations.iter().any(|animation| {
                            animation.property == QiCutAnimatedProperty::PerspectiveStrength
                        })
                        && transform.projection == QiCutTransformProjection::Perspective
                        && (transform.translate_z_px.abs() > f64::EPSILON
                            || transform.rotate_x_deg.abs() > f64::EPSILON
                            || transform.rotate_y_deg.abs() > f64::EPSILON
                            || clip.animations.iter().any(|animation| {
                                matches!(
                                    animation.property,
                                    QiCutAnimatedProperty::DepthPx
                                        | QiCutAnimatedProperty::RotationXDeg
                                        | QiCutAnimatedProperty::RotationYDeg
                                )
                            }))
                });
        if stage_camera_enabled {
            for clip in sequence
                .tracks
                .iter_mut()
                .flat_map(|track| &mut track.clips)
            {
                if clip.visual.transform_3d.projection == QiCutTransformProjection::Orthographic
                    && clip.visual.transform_3d.perspective_strength <= f64::EPSILON
                    && !clip.animations.iter().any(|animation| {
                        animation.property == QiCutAnimatedProperty::PerspectiveStrength
                    })
                {
                    clip.visual.transform_3d.projection = QiCutTransformProjection::Perspective;
                }
            }
        }
        let marker_import = qicut_import_openfilm_markers(root, &mut used_ids, &imported_clip_ids);
        scan.diagnostics.extend(marker_import.diagnostics);
        if let Some(sequence) = project.sequences.first_mut() {
            sequence.markers = marker_import.markers;
        }
        project.assets = assets;

        Ok(QiCutOpenFilmImportResult {
            project,
            diagnostics: scan.diagnostics,
            imported_clip_count,
            skipped_element_count,
            created_lut_files: created_lut_files.commit(),
            created_font_files: created_font_files.commit(),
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
            frame_rate,
            timeline_start_us,
            raw_overrides,
            fallback_dimensions,
            line,
            used_ids,
            assets,
            asset_indices,
            media_infos,
            project_fonts,
            font_budget,
            created_font_files,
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
        let page_dir = page_path
            .parent()
            .ok_or_else(|| "page source has no parent directory".to_owned())?;
        let (loaded_css, stylesheet_documents, stylesheet_diagnostics) =
            qicut_load_openfilm_stylesheets(
                root,
                &page_relative_path,
                page_dir,
                (page_width, page_height),
                &page.stylesheet_sources,
            );
        let url_base_directories =
            qicut_static_page_url_base_directories(root, &stylesheet_documents);
        qicut_import_openfilm_css_fonts(QiCutOpenFilmFontImport {
            project_root: root,
            documents: &stylesheet_documents,
            viewport: (page_width, page_height),
            project_fonts,
            used_ids,
            budget: font_budget,
            created_files: created_font_files,
            diagnostics: &mut page.diagnostics,
        });
        let layout_font_database =
            qicut_page_local_font_database(root, &page_relative_path, project_fonts)?;
        page.diagnostics
            .extend(
                stylesheet_diagnostics
                    .into_iter()
                    .map(|diagnostic| QiCutDiagnostic {
                        code: diagnostic.code,
                        path: diagnostic.path,
                        message: diagnostic.message,
                    }),
            );
        let stripped_css = qicut_strip_css_comments(&loaded_css);
        let css_text = qicut_expand_openfilm_media_queries(
            &stripped_css,
            (page_width, page_height),
            &mut page.diagnostics,
        );
        let page_elements = page
            .nodes
            .iter()
            .map(|node| node.element.clone())
            .collect::<Vec<_>>();
        let css_rules = qicut_parse_css(
            &css_text,
            &page_elements,
            Some(&page.nodes),
            &mut page.diagnostics,
        );
        let composition_id = qicut_unique_id(
            "composition",
            &format!("page_{}", page_relative_path),
            used_ids,
        );
        qicut_openfilm_script_literals::qicut_apply_literal_text(
            &page.script_text,
            &mut page.nodes,
        );
        let staggered_text = qicut_openfilm_staggered_text::qicut_parse_staggered_text(
            &page.script_text,
            &mut page.nodes,
            page_duration_us,
        );
        let letters_text = qicut_openfilm_letters_text::qicut_parse_letters_text(
            &page.script_text,
            &page.nodes,
            page_duration_us,
        );
        let spaced_text = qicut_openfilm_staggered_text::qicut_parse_spaced_text(
            &page.script_text,
            page_duration_us,
        );
        qicut_openfilm_script_literals::qicut_apply_frame_assignments(
            &page.script_text,
            &mut page.nodes,
            page_duration_us,
            (page_width, page_height),
        );
        if page.script_text.contains(".getPointAtLength(")
            && !page
                .nodes
                .iter()
                .any(|node| node.svg_point_motion.is_some())
        {
            qicut_push_diagnostic(
                &mut page.diagnostics,
                "page_svg_point_motion_not_imported",
                line,
                "SVG point-following motion requires separate geometry animation and was not imported. Stroke trim may still be available.",
            );
        }
        let (fade, mut override_diagnostics) = qicut_apply_page_overrides(
            raw_overrides,
            &mut page.nodes,
            page_duration_us,
            clip_duration_us,
            line,
        );
        let css_node_styles = qicut_css_page_node_styles(&page.nodes, &css_rules);
        qicut_page_svg_apply_css_presentation_attributes(&mut page.nodes, &css_node_styles);
        qicut_openfilm_motion::qicut_apply_credits_roll_motion(
            &page.script_text,
            &mut page.nodes,
            &css_node_styles,
            (page_width, page_height),
            page_duration_us,
        );
        let page_root_custom_properties: Vec<(String, String)> = page
            .nodes
            .iter()
            .position(|node| node.element.tag == "html")
            .and_then(|root_index| css_node_styles.get(root_index))
            .into_iter()
            .flatten()
            .filter(|(property, _)| property.starts_with("--"))
            .cloned()
            .collect();
        let css_keyframes_use_element_variables = qicut_css_keyframes_use_var_functions(&css_text);
        let css_keyframes = qicut_parse_css_keyframes(
            &css_text,
            page_width,
            page_height,
            &page_root_custom_properties,
            QiCutCssKeyframeOptions {
                allow_stroke_trim: true,
                allow_background_gradient_geometry: true,
                allow_background_gradient_stops: true,
                allow_text_color: true,
                allow_background_color: true,
            },
            &mut page.diagnostics,
        );
        let mut css_keyframes_by_variable_scope =
            HashMap::<Vec<(String, String)>, Vec<QiCutCssKeyframes>>::new();
        let mut css_keyframe_variable_scope_limit_reported = false;
        let mut scoped_keyframe_diagnostic_signatures = page
            .diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.code.clone(),
                    diagnostic.path.clone(),
                    diagnostic.message.clone(),
                )
            })
            .collect::<HashSet<_>>();
        let mut layers = Vec::new();
        let mut layer_node_indexes = Vec::new();
        let mut pending_page_borders = Vec::new();
        let mut child_count = vec![0_usize; page.nodes.len()];
        let mut qicut_text_descendants = vec![false; page.nodes.len()];
        for node in &page.nodes {
            if let Some(parent) = node.parent
                && let Some(count) = child_count.get_mut(parent)
            {
                *count += 1;
            }
        }
        for (node_index, node) in page.nodes.iter().enumerate() {
            if node.parent.is_some_and(|parent| {
                qicut_text_descendants[parent]
                    || page.nodes[parent]
                        .element
                        .attrs
                        .contains_key("data-qicut-text")
            }) {
                qicut_text_descendants[node_index] = true;
                continue;
            }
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
            if element.tag != "svg" && qicut_page_node_is_inside_svg(node_index, &page.nodes) {
                continue;
            }
            if matches!(
                element.tag.as_str(),
                "html" | "head" | "body" | "style" | "script" | "meta" | "title" | "br"
            ) {
                continue;
            }
            if element.tag == "link" {
                continue;
            }
            if matches!(
                element.tag.as_str(),
                "canvas" | "iframe" | "video" | "audio" | "object" | "embed"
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
            let declarations = &css_node_styles[node_index];
            let node_css_keyframes = if css_keyframes_use_element_variables {
                let variable_scope = qicut_css_custom_property_scope(declarations);
                if !css_keyframes_by_variable_scope.contains_key(&variable_scope) {
                    if css_keyframes_by_variable_scope.len()
                        < QICUT_OPENFILM_MAX_CSS_KEYFRAME_VARIABLE_SCOPES
                    {
                        let mut scoped_diagnostics = Vec::new();
                        let scoped_keyframes = qicut_parse_css_keyframes(
                            &css_text,
                            page_width,
                            page_height,
                            &variable_scope,
                            QiCutCssKeyframeOptions {
                                allow_stroke_trim: true,
                                allow_background_gradient_geometry: true,
                                allow_background_gradient_stops: true,
                                allow_text_color: true,
                                allow_background_color: true,
                            },
                            &mut scoped_diagnostics,
                        );
                        for diagnostic in scoped_diagnostics {
                            if scoped_keyframe_diagnostic_signatures.insert((
                                diagnostic.code.clone(),
                                diagnostic.path.clone(),
                                diagnostic.message.clone(),
                            )) {
                                page.diagnostics.push(diagnostic);
                            }
                        }
                        css_keyframes_by_variable_scope
                            .insert(variable_scope.clone(), scoped_keyframes);
                    } else if !css_keyframe_variable_scope_limit_reported {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "css_keyframe_variable_scope_limit_reached",
                            element.line,
                            format!(
                                "Static page keyframe conversion is limited to {QICUT_OPENFILM_MAX_CSS_KEYFRAME_VARIABLE_SCOPES} distinct custom property scopes. Additional unique scopes keep static styling but do not import their CSS animations."
                            ),
                        );
                        css_keyframe_variable_scope_limit_reported = true;
                    }
                }
                css_keyframes_by_variable_scope
                    .get(&variable_scope)
                    .map_or(&[][..], Vec::as_slice)
            } else {
                &css_keyframes
            };
            let display = qicut_page_css_value(declarations, "display");
            let visibility = qicut_page_css_value(declarations, "visibility");
            if display.is_some_and(|value| value.eq_ignore_ascii_case("none"))
                || visibility.is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
            {
                continue;
            }
            let custom_qicut_text = element.attrs.get("data-qicut-text");
            let has_text = node
                .replacement_text
                .as_deref()
                .or(custom_qicut_text.map(String::as_str))
                .unwrap_or(node.text.as_str())
                .trim()
                .chars()
                .next()
                .is_some();
            let background_image_sources = qicut_static_page_background_image_sources(declarations);
            let has_animated_background_color = qicut_page_has_animated_background_color(
                declarations,
                node_css_keyframes,
                page_duration_us,
                has_text,
            );
            let has_background =
                qicut_page_has_background(declarations, has_text) || has_animated_background_color;
            let background_style_declarations = declarations.clone();
            let has_border = declarations
                .iter()
                .any(|(property, _)| qicut_page_has_border_declaration(property));
            let is_image = element.tag == "img";
            let is_svg = element.tag == "svg";
            if !has_text && !has_background && !has_border && !is_image && !is_svg {
                continue;
            }
            if has_text
                && child_count[node_index] > 0
                && custom_qicut_text.is_none()
                && node.replacement_text.is_none()
            {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "nested_page_text_not_imported",
                    element.line,
                    "Nested inline page content is outside the static importer subset; put the text on a positioned leaf element.",
                );
                continue;
            }
            let text_font_size_px = qicut_page_computed_font_size_px(
                node_index,
                &page.nodes,
                &css_node_styles,
                (page_width, page_height),
            )
            .unwrap_or(32.0);
            let page_layer_text = has_text.then_some(
                node.replacement_text
                    .as_deref()
                    .or(custom_qicut_text.map(String::as_str))
                    .unwrap_or(&node.text),
            );
            let flex_item_box = qicut_page_resolve_layout_box(
                node_index,
                &page.nodes,
                &css_node_styles,
                (page_width, page_height),
                page_layer_text,
                Some(&layout_font_database),
            );
            let QiCutOpenFilmPageLayerVisual {
                visual: mut layer_visual,
                mut clip_visual,
                text_insets_px,
                border,
                box_shadow_effects,
                static_transform,
                transform_reference_dimensions,
            } = match qicut_parse_page_layer_visual(
                element,
                &background_style_declarations,
                QiCutOpenFilmPageLayerLayout {
                    viewport_dimensions: qicut_page_containing_dimensions(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        (page_width, page_height),
                    ),
                    text_font_size_px,
                    text: page_layer_text,
                    current_color: qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "color",
                    )
                    .unwrap_or_else(|| "black".to_owned()),
                    flex_item_box,
                    stage_dimensions: (page_width, page_height),
                    is_pseudo_element: false,
                },
                &mut page.diagnostics,
            ) {
                Ok(visual) => visual,
                Err(message) => {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_layout_not_imported",
                        element.line,
                        format!(
                            "{message} ({})",
                            qicut_page_layout_node_context(
                                node_index,
                                &page.nodes,
                                &css_node_styles,
                            )
                        ),
                    );
                    continue;
                }
            };
            if let Some(mask_image_sources) =
                match qicut_static_page_mask_image_sources(declarations) {
                    Ok(sources) => sources,
                    Err(message) => {
                        qicut_css_warning(&mut page.diagnostics, element, "mask-image", &message);
                        None
                    }
                }
            {
                if mask_image_sources.len() <= 8 {
                    let mut asset_context = QiCutStaticPageImageAssetContext {
                        root,
                        page_dir,
                        url_base_directories: &url_base_directories,
                        inline_url_base_directory: qicut_static_page_inline_mask_image_declared(
                            element,
                        )
                        .then_some(page_dir),
                        media_probe: &self.media_probe,
                        assets,
                        asset_indices,
                        media_infos,
                    };
                    let asset_checkpoint = asset_context.assets.len();
                    let mut asset_ids = Vec::with_capacity(mask_image_sources.len());
                    for image_source in &mask_image_sources {
                        match qicut_static_page_image_asset_id(
                            &mut asset_context,
                            image_source,
                            used_ids,
                        )
                        .await
                        {
                            Ok(asset_id) => asset_ids.push(asset_id),
                            Err(message) => {
                                qicut_static_page_rollback_image_assets(
                                    &mut asset_context,
                                    asset_checkpoint,
                                    used_ids,
                                );
                                qicut_css_warning(
                                    &mut page.diagnostics,
                                    element,
                                    "mask-image",
                                    &message,
                                );
                                asset_ids.clear();
                                break;
                            }
                        }
                    }
                    if asset_ids.len() == mask_image_sources.len() {
                        if let Some(mask) = layer_visual.custom_mask_css.as_mut() {
                            mask.image_asset_ids.clone_from(&asset_ids);
                        }
                        if let Some(mask) = clip_visual.custom_mask_css.as_mut() {
                            mask.image_asset_ids = asset_ids;
                        }
                    }
                } else {
                    qicut_css_warning(
                        &mut page.diagnostics,
                        element,
                        "mask-image",
                        "static page layers support up to eight local URL mask images",
                    );
                }
            }
            if let Err(message) = qicut_page_apply_ancestor_static_transforms(
                node_index,
                &page.nodes,
                &css_node_styles,
                (page_width, page_height),
                &layout_font_database,
                &mut layer_visual,
            ) {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "nested_page_effects_not_imported",
                    element.line,
                    format!(
                        "Ancestor transform could not be represented natively: {message} ({})",
                        qicut_page_layout_node_context(node_index, &page.nodes, &css_node_styles,)
                    ),
                );
                continue;
            }
            let mut flattened_group = qicut_page_flattenable_single_child_animation_group(
                node_index,
                &page.nodes,
                &css_node_styles,
                (page_width, page_height),
                &layout_font_database,
                &layer_visual,
            );
            let mut flattened_group_effects = Vec::new();
            if let Some(group) = flattened_group {
                let group_node = &page.nodes[group.node_index];
                let group_declarations = &css_node_styles[group.node_index];
                if let Some(filter) = qicut_page_css_value(group_declarations, "filter")
                    && !filter.trim().eq_ignore_ascii_case("none")
                {
                    if filter.to_ascii_lowercase().contains("openfilm-mask-stroke") {
                        flattened_group = None;
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_group_filter_not_imported",
                            group_node.element.line,
                            "A CSS group filter URL mask cannot be flattened into a single child layer.",
                        );
                    } else {
                        let mut filter_diagnostics = Vec::new();
                        let group_font_size = qicut_page_computed_font_size_px(
                            group.node_index,
                            &page.nodes,
                            &css_node_styles,
                            (page_width, page_height),
                        )
                        .unwrap_or(16.0);
                        let effects = qicut_parse_css_filter_effects(
                            filter,
                            group_declarations,
                            &group_node.element,
                            &mut filter_diagnostics,
                            group_font_size,
                            (page_width, page_height),
                        );
                        if filter_diagnostics.is_empty()
                            && layer_visual.effects.len().saturating_add(effects.len()) <= 64
                        {
                            flattened_group_effects = effects;
                        } else {
                            flattened_group = None;
                            page.diagnostics.extend(filter_diagnostics);
                            if layer_visual.effects.len().saturating_add(effects.len()) > 64 {
                                qicut_push_diagnostic(
                                    &mut page.diagnostics,
                                    "page_group_filter_not_imported",
                                    group_node.element.line,
                                    "The single-child CSS group filter exceeds the native 64-effect limit and was omitted.",
                                );
                            }
                        }
                    }
                }
            }
            let child_static_opacity = layer_visual.opacity;
            if let Some(group) = flattened_group {
                layer_visual.x_px = group.child_box.0;
                layer_visual.y_px = group.child_box.1;
                layer_visual.width_px = Some(group.child_box.2);
                layer_visual.height_px = Some(group.child_box.3);
                layer_visual.opacity *= group.opacity;
            }
            let exempt_group_node = flattened_group.map(|group| group.node_index);
            let ancestor_group_effects_approximated =
                qicut_page_has_unsupported_ancestor_effects_except(
                    node_index,
                    &page.nodes,
                    &css_node_styles,
                    exempt_group_node,
                    true,
                    false,
                    Some(&child_count),
                ) && !qicut_page_has_unsupported_ancestor_effects_except(
                    node_index,
                    &page.nodes,
                    &css_node_styles,
                    exempt_group_node,
                    true,
                    true,
                    Some(&child_count),
                );
            if qicut_page_has_unsupported_ancestor_effects_except(
                node_index,
                &page.nodes,
                &css_node_styles,
                exempt_group_node,
                true,
                true,
                Some(&child_count),
            ) {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "nested_page_effects_not_imported",
                    element.line,
                    "This page layer is inside an offset, transformed, composited, or nested CSS stacking-context ancestor; its layout needs a native rewrite.",
                );
                continue;
            }
            if ancestor_group_effects_approximated
                && !page
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.code == "page_ancestor_effect_approximated")
            {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "page_ancestor_effect_approximated",
                    element.line,
                    "An ancestor CSS filter or mask is omitted because native layers do not yet support group-level effects; apply only with explicit partial-conversion consent.",
                );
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
            clip_visual.anchor = layer_visual.anchor;
            clip_visual.transform_3d = layer_visual.transform_3d;
            clip_visual.opacity = layer_visual.opacity;
            clip_visual.mask = layer_visual.mask;
            clip_visual.custom_mask_css = layer_visual.custom_mask_css.clone();
            clip_visual.border_radius_percent = layer_visual.border_radius_percent;
            clip_visual.mask_fade = layer_visual.mask_fade;
            clip_visual.mask_stroke = layer_visual.mask_stroke.clone();
            clip_visual.effects = layer_visual.effects.clone();
            if has_background && layer_visual.opacity < 1.0 && (has_text || is_image) {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "page_group_opacity_approximated",
                    element.line,
                    "A node with both content and a background is represented by separate native layers; its CSS group opacity can differ where those layers overlap.",
                );
            }
            if has_background && !layer_visual.effects.is_empty() && (has_text || is_image) {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "page_group_filter_approximated",
                    element.line,
                    "A node with both content and a background is represented by separate native layers; its CSS filter is applied to each layer independently.",
                );
            }
            let clip_path_base_dimensions = (
                layer_visual.width_px.unwrap_or(page_width),
                layer_visual.height_px.unwrap_or(page_height),
            );
            let clip_path_base_geometry = qicut_prepare_css_clip_path_mask(
                declarations,
                node_css_keyframes,
                page_duration_us,
                clip_path_base_dimensions,
                (page_width, page_height),
                &mut clip_visual.crop,
                &mut clip_visual.mask,
            );
            if clip_path_base_geometry.is_some() {
                layer_visual.crop = clip_visual.crop;
                layer_visual.mask = clip_visual.mask;
            }
            let animation_text_color = if has_text && !is_svg && !is_image {
                qicut_page_inherited_css_value(
                    node_index,
                    &page.nodes,
                    &css_node_styles,
                    declarations,
                    "color",
                )
                .and_then(|color| qicut_page_color_to_native(&color))
            } else {
                None
            };
            let background_animation_paints =
                qicut_page_background_paints(declarations, has_text).0;
            let animation_white_space = qicut_page_inherited_css_value(
                node_index,
                &page.nodes,
                &css_node_styles,
                declarations,
                "white-space",
            )
            .as_deref()
            .and_then(qicut_parse_page_text_white_space)
            .unwrap_or(QiCutTextWhiteSpace::Normal);
            let animation_base_letter_spacing_px = qicut_resolve_page_letter_spacing(
                node_index,
                &page.nodes,
                &css_node_styles,
                declarations,
                text_font_size_px,
            )
            .ok()
            .flatten()
            .unwrap_or(0.0);
            let mut animation_base_visual = clip_visual.clone();
            if flattened_group.is_some() {
                animation_base_visual.opacity = child_static_opacity;
            }
            let animation_context = QiCutCssAnimationContext {
                keyframes: node_css_keyframes,
                clip_duration_us: page_duration_us,
                frame_rate,
                timeline_start_us,
                stage_dimensions: (page_width, page_height),
                base_dimensions: clip_path_base_dimensions,
                transform_reference_dimensions,
                base_visual: &animation_base_visual,
                clip_path_base_geometry,
                static_transform,
                allow_text_color: has_text && !is_svg && !is_image,
                allow_background_color: background_animation_paints
                    .iter()
                    .any(|paint| matches!(paint, QiCutOpenFilmPageBackgroundPaint::Solid(_)))
                    || has_animated_background_color,
                text_color_baseline: animation_text_color.as_deref(),
                background_layer_index: qicut_static_page_background_image_sources(declarations)
                    .and_then(|sources| sources.first().map(|(index, _)| *index)),
                background_geometry_only: false,
                allow_text_letter_spacing: has_text
                    && !animation_white_space.wraps()
                    && page.nodes[node_index].text_animation.is_none(),
                text_font_size_px,
                base_letter_spacing_px: animation_base_letter_spacing_px,
            };
            let resolved_animation_declarations = qicut_page_resolve_animation_delay_inheritance(
                page.nodes.get(node_index).and_then(|node| node.parent),
                &page.nodes,
                &css_node_styles,
                declarations,
                page_duration_us,
            );
            let animation_declarations = resolved_animation_declarations
                .as_deref()
                .unwrap_or(declarations);
            let layer_animation_result = qicut_parse_css_visual_animations(
                element,
                animation_declarations,
                animation_context,
                &mut page.diagnostics,
            );
            if let Some(effects) = layer_animation_result.filter_effect_stack.clone() {
                layer_visual.effects = effects.clone();
                clip_visual.effects = effects;
            }
            let background_gradient_animations = qicut_page_parse_background_gradient_animations(
                element,
                animation_declarations,
                animation_context,
                &background_animation_paints,
                &mut page.diagnostics,
            );
            if layer_animation_result.orthographic_rotation {
                layer_visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
                clip_visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
            }
            if let Some(crop) = qicut_css_visible_clip_path_animation_end_crop(
                declarations,
                node_css_keyframes,
                clip_visual.crop,
            ) {
                layer_visual.crop = crop;
                clip_visual.crop = crop;
                qicut_css_approximation_warning(
                    &mut page.diagnostics,
                    element,
                    "clip-path",
                    "the empty initial crop is flattened to the visible final state; wipe timing is not represented by the native layer animation",
                );
            }
            let mut layer_animations = layer_animation_result.tracks;
            if let Some(group) = flattened_group {
                for track in &mut layer_animations {
                    if track.property == QiCutAnimatedProperty::Opacity {
                        for keyframe in &mut track.keyframes {
                            if let QiCutValue::Scalar { value } = &mut keyframe.value {
                                *value *= group.opacity;
                            }
                        }
                    }
                }
            }
            let mut script_tracks = qicut_openfilm_motion::qicut_script_tracks(
                &page.nodes,
                node_index,
                page_duration_us,
            );
            if has_text && !is_svg && !is_image {
                script_tracks.extend(
                    node.script_animations
                        .iter()
                        .filter(|t| t.property == QiCutAnimatedProperty::Text)
                        .cloned(),
                );
            }
            if is_svg {
                let mut trim = None;
                let mut ambiguous = false;
                for candidate in &page.nodes {
                    let mut ancestor = candidate.parent;
                    while let Some(parent) = ancestor {
                        if parent == node_index {
                            for track in candidate
                                .script_animations
                                .iter()
                                .filter(|t| t.property == QiCutAnimatedProperty::StrokeTrimPercent)
                            {
                                if trim.is_some() {
                                    ambiguous = true;
                                }
                                trim = Some(track.clone());
                            }
                            break;
                        }
                        ancestor = page.nodes[parent].parent;
                    }
                }
                if !ambiguous && let Some(track) = trim {
                    script_tracks.push(track);
                }
            }
            if let Some(group) = flattened_group {
                let group_node = &page.nodes[group.node_index];
                let group_declarations = &css_node_styles[group.node_index];
                let resolved_group_declarations = qicut_page_resolve_animation_delay_inheritance(
                    group_node.parent,
                    &page.nodes,
                    &css_node_styles,
                    group_declarations,
                    page_duration_us,
                );
                let group_animation_declarations = resolved_group_declarations
                    .as_deref()
                    .unwrap_or(group_declarations);
                let group_anchor = QiCutTransformAnchor {
                    x_offset_px: group.origin_in_canvas.0
                        - (clip_visual.x_px
                            + f64::from(clip_visual.width_px.unwrap_or(group.dimensions.0)) / 2.0),
                    y_offset_px: group.origin_in_canvas.1
                        - (clip_visual.y_px
                            + f64::from(clip_visual.height_px.unwrap_or(group.dimensions.1)) / 2.0),
                };
                let mut group_base_visual = clip_visual.clone();
                group_base_visual.anchor = group_anchor;
                group_base_visual.opacity = group.opacity;
                let diagnostics_before_group_animation = page.diagnostics.len();
                let group_animation_result = qicut_parse_css_visual_animations(
                    &group_node.element,
                    group_animation_declarations,
                    QiCutCssAnimationContext {
                        keyframes: node_css_keyframes,
                        clip_duration_us: page_duration_us,
                        frame_rate,
                        timeline_start_us,
                        stage_dimensions: (page_width, page_height),
                        base_dimensions: group.dimensions,
                        transform_reference_dimensions: group.dimensions,
                        base_visual: &group_base_visual,
                        clip_path_base_geometry: None,
                        static_transform: None,
                        allow_text_color: false,
                        allow_background_color: false,
                        text_color_baseline: None,
                        background_layer_index: None,
                        background_geometry_only: false,
                        allow_text_letter_spacing: false,
                        text_font_size_px: 16.0,
                        base_letter_spacing_px: 0.0,
                    },
                    &mut page.diagnostics,
                );
                let group_animation_rejected = page.diagnostics
                    [diagnostics_before_group_animation..]
                    .iter()
                    .any(|diagnostic| diagnostic.code == "css_animation_not_imported");
                let group_tracks_are_supported = !group_animation_result.tracks.is_empty()
                    && !group_animation_result.orthographic_rotation
                    && group_animation_result.tracks.iter().all(|track| {
                        matches!(
                            track.property,
                            QiCutAnimatedProperty::Position
                                | QiCutAnimatedProperty::Scale
                                | QiCutAnimatedProperty::RotationDeg
                                | QiCutAnimatedProperty::Opacity
                        )
                    });
                let group_animation_uses_pivot =
                    group_animation_result.tracks.iter().any(|track| {
                        matches!(
                            track.property,
                            QiCutAnimatedProperty::Scale | QiCutAnimatedProperty::RotationDeg
                        )
                    });
                let group_track_conflicts = group_animation_result.tracks.iter().any(|track| {
                    layer_animations
                        .iter()
                        .any(|existing| existing.property == track.property)
                        || script_tracks
                            .iter()
                            .any(|existing| existing.property == track.property)
                }) || (group_animation_uses_pivot
                    && layer_animations.iter().chain(&script_tracks).any(|track| {
                        matches!(
                            track.property,
                            QiCutAnimatedProperty::Position
                                | QiCutAnimatedProperty::Scale
                                | QiCutAnimatedProperty::RotationDeg
                        )
                    }));
                if group_animation_rejected || !group_tracks_are_supported || group_track_conflicts
                {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "nested_page_effects_not_imported",
                        element.line,
                        "A positioned single-child ancestor group has an unsupported, ambiguous, or conflicting animation. The static child layer was retained.",
                    );
                } else {
                    if group_animation_uses_pivot {
                        layer_visual.anchor = group_anchor;
                        clip_visual.anchor = group_anchor;
                    }
                    layer_animations.extend(group_animation_result.tracks.into_iter().map(
                        |mut track| {
                            if track.property == QiCutAnimatedProperty::Opacity {
                                for keyframe in &mut track.keyframes {
                                    if let QiCutValue::Scalar { value } = &mut keyframe.value {
                                        *value *= child_static_opacity;
                                    }
                                }
                            }
                            track
                        },
                    ));
                }
            }
            if !flattened_group_effects.is_empty() {
                if layer_visual
                    .effects
                    .len()
                    .saturating_add(flattened_group_effects.len())
                    <= 64
                {
                    layer_visual.effects.extend(flattened_group_effects);
                    clip_visual.effects.clone_from(&layer_visual.effects);
                } else {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_group_filter_not_imported",
                        element.line,
                        "The animated child filter stack leaves no room for the single-child CSS group filter; the group filter was omitted.",
                    );
                }
            }
            for track in script_tracks {
                if !layer_animations
                    .iter()
                    .any(|existing| existing.property == track.property)
                {
                    let mut track = track;
                    if track.property == QiCutAnimatedProperty::Opacity
                        && !node
                            .script_animations
                            .iter()
                            .any(|t| t.property == QiCutAnimatedProperty::Opacity)
                    {
                        for frame in &mut track.keyframes {
                            if let QiCutValue::Scalar { value } = &mut frame.value {
                                *value *= layer_visual.opacity;
                            }
                        }
                    }
                    if track.property == QiCutAnimatedProperty::Position {
                        for frame in &mut track.keyframes {
                            if let QiCutValue::Vector2 { x, y } = &mut frame.value {
                                *x += layer_visual.x_px;
                                *y += layer_visual.y_px;
                            }
                        }
                    }
                    layer_animations.push(track);
                }
            }
            if !is_svg
                && layer_animations
                    .iter()
                    .any(|track| track.property == QiCutAnimatedProperty::StrokeTrimPercent)
            {
                layer_animations
                    .retain(|track| track.property != QiCutAnimatedProperty::StrokeTrimPercent);
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "page_stroke_trim_requires_svg",
                    element.line,
                    "OpenFilm Trim keyframes apply only to SVG path layers and were omitted here.",
                );
            }
            let mut animation_asset_context = QiCutStaticPageImageAssetContext {
                root,
                page_dir,
                url_base_directories: &url_base_directories,
                inline_url_base_directory: None,
                media_probe: &self.media_probe,
                assets,
                asset_indices,
                media_infos,
            };
            layer_animations = qicut_openfilm_import_animated_url_mask_tracks(
                layer_animations,
                element,
                &mut animation_asset_context,
                used_ids,
                &mut page.diagnostics,
            )
            .await;
            if let Some(border) = border {
                let animations = layer_animations
                    .iter()
                    .filter(|track| {
                        !matches!(
                            track.property,
                            QiCutAnimatedProperty::Text
                                | QiCutAnimatedProperty::TextColor
                                | QiCutAnimatedProperty::ShapeColor
                                | QiCutAnimatedProperty::StrokeTrimPercent
                        ) && !(has_background && qicut_is_css_box_shadow_animation(track.property))
                    })
                    .cloned()
                    .collect();
                pending_page_borders.push((node_index, border, layer_visual.clone(), animations));
            }
            if has_background {
                let background_animations = layer_animations
                    .iter()
                    .filter(|track| {
                        !matches!(
                            track.property,
                            QiCutAnimatedProperty::Text
                                | QiCutAnimatedProperty::StrokeTrimPercent
                                | QiCutAnimatedProperty::BackgroundImagePosition
                                | QiCutAnimatedProperty::BackgroundImageSize
                        )
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                qicut_page_push_css_background_layers(
                    &mut layers,
                    &mut layer_node_indexes,
                    &mut page.diagnostics,
                    used_ids,
                    QiCutOpenFilmPageBackgroundLayer {
                        node_index,
                        paint_slot: 0,
                        id_prefix: &format!("page_{node_index}_background"),
                        name: &format!("{} background", element.tag),
                        viewport_dimensions: (page_width, page_height),
                        visual: &layer_visual,
                        shadow_effects: &box_shadow_effects,
                        animations: &background_animations,
                        gradient_animations: &background_gradient_animations,
                        line: element.line,
                    },
                    &background_style_declarations,
                    has_text,
                );
            }
            if let Some(image_sources) = background_image_sources.as_deref() {
                if image_sources.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS {
                    qicut_css_warning(
                        &mut page.diagnostics,
                        element,
                        "background-image",
                        &format!(
                            "local CSS background images are limited to {QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} layers"
                        ),
                    );
                }
                let mut asset_context = QiCutStaticPageImageAssetContext {
                    root,
                    page_dir,
                    url_base_directories: &url_base_directories,
                    inline_url_base_directory: qicut_static_page_inline_background_image_declared(
                        element,
                    )
                    .then_some(page_dir),
                    media_probe: &self.media_probe,
                    assets,
                    asset_indices,
                    media_infos,
                };
                let shared_image_animations = layer_animations
                    .iter()
                    .filter(|track| {
                        !matches!(
                            track.property,
                            QiCutAnimatedProperty::Text
                                | QiCutAnimatedProperty::TextColor
                                | QiCutAnimatedProperty::ShapeColor
                                | QiCutAnimatedProperty::StrokeTrimPercent
                                | QiCutAnimatedProperty::BackgroundGradientPosition
                                | QiCutAnimatedProperty::BackgroundGradientSize
                                | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                                | QiCutAnimatedProperty::BackgroundImagePosition
                                | QiCutAnimatedProperty::BackgroundImageSize
                        )
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                for (image_index, image_source) in image_sources
                    .iter()
                    .take(QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS)
                    .rev()
                {
                    let image_index = *image_index;
                    let mut image_animations = shared_image_animations.clone();
                    let layer_geometry_animations = if image_index == 0 {
                        layer_animations
                            .iter()
                            .filter(|track| {
                                matches!(
                                    track.property,
                                    QiCutAnimatedProperty::BackgroundImagePosition
                                        | QiCutAnimatedProperty::BackgroundImageSize
                                        | QiCutAnimatedProperty::TextColor
                                )
                            })
                            .cloned()
                            .collect::<Vec<_>>()
                    } else {
                        let mut layer_diagnostics = Vec::new();
                        let layer_tracks = qicut_parse_css_visual_animations(
                            element,
                            animation_declarations,
                            QiCutCssAnimationContext {
                                keyframes: node_css_keyframes,
                                clip_duration_us: page_duration_us,
                                frame_rate,
                                timeline_start_us,
                                stage_dimensions: (page_width, page_height),
                                base_dimensions: clip_path_base_dimensions,
                                transform_reference_dimensions,
                                base_visual: &clip_visual,
                                clip_path_base_geometry,
                                static_transform,
                                allow_text_color: has_text && !is_svg && !is_image,
                                allow_background_color: false,
                                text_color_baseline: animation_text_color.as_deref(),
                                background_layer_index: Some(image_index),
                                background_geometry_only: true,
                                allow_text_letter_spacing: false,
                                text_font_size_px: 16.0,
                                base_letter_spacing_px: 0.0,
                            },
                            &mut layer_diagnostics,
                        )
                        .tracks;
                        qicut_push_css_background_layer_animation_diagnostics(
                            &mut page.diagnostics,
                            image_index,
                            layer_diagnostics,
                        );
                        layer_tracks
                            .into_iter()
                            .filter(|track| {
                                matches!(
                                    track.property,
                                    QiCutAnimatedProperty::BackgroundImagePosition
                                        | QiCutAnimatedProperty::BackgroundImageSize
                                )
                            })
                            .collect()
                    };
                    image_animations.extend(layer_geometry_animations);
                    let layer_declarations =
                        qicut_page_background_layer_declarations(declarations, image_index);
                    let background_visual = match qicut_static_page_background_image_visual(
                        &layer_declarations,
                        &layer_visual,
                    ) {
                        Ok(visual) => visual,
                        Err(message) => {
                            qicut_css_warning(
                                &mut page.diagnostics,
                                element,
                                "background-image",
                                &format!("background layer {}: {message}", image_index + 1),
                            );
                            continue;
                        }
                    };
                    match qicut_static_page_image_asset_id(
                        &mut asset_context,
                        image_source,
                        used_ids,
                    )
                    .await
                    {
                        Ok(asset_id) => {
                            let id = qicut_unique_id(
                                "layer",
                                &format!("page_{node_index}_background_image_{image_index}"),
                                used_ids,
                            );
                            let layer_name = element
                                .attrs
                                .get("id")
                                .cloned()
                                .unwrap_or_else(|| format!("{} background image", element.tag));
                            layers.push(QiCutLayer {
                                id,
                                name: if image_sources.len() == 1 {
                                    layer_name
                                } else {
                                    format!("{layer_name} {}", image_index + 1)
                                },
                                content: QiCutLayerContent::Asset { asset_id },
                                visual: background_visual,
                                animations: image_animations.clone(),
                                text_animation: None,
                                render_shadow_only: false,
                            });
                            layer_node_indexes.push((node_index, 0_u8));
                        }
                        Err(message) => qicut_css_warning(
                            &mut page.diagnostics,
                            element,
                            "background-image",
                            &format!("background layer {}: {message}", image_index + 1),
                        ),
                    }
                }
                qicut_page_reorder_background_paint_layers(
                    &mut layers,
                    &mut layer_node_indexes,
                    node_index,
                    &format!("page_{node_index}_background"),
                );
                layer_animations.retain(|track| {
                    !matches!(
                        track.property,
                        QiCutAnimatedProperty::BackgroundImagePosition
                            | QiCutAnimatedProperty::BackgroundImageSize
                    )
                });
            }
            if is_svg {
                let circles: Vec<_> = page
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.parent == Some(node_index) && n.svg_point_motion.is_some())
                    .map(|(index, _)| index)
                    .collect();
                let split = if circles.len() == 1 {
                    qicut_split_svg_circle(&page.nodes, node_index, circles[0]).ok()
                } else {
                    None
                };
                if !circles.is_empty() && split.is_none() {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_svg_point_motion_not_imported",
                        element.line,
                        "Animated SVG circles require a supported viewBox and a single direct child.",
                    );
                }
                let mut svg = match split.as_ref().map(|split| split.base.clone()).map_or_else(
                    || qicut_serialize_openfilm_static_svg(&page.nodes, node_index),
                    Ok,
                ) {
                    Ok(svg) => svg,
                    Err(message) => {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_svg_not_imported",
                            element.line,
                            format!("Static SVG was not imported: {message}."),
                        );
                        continue;
                    }
                };
                for property in [
                    "color",
                    "fill",
                    "fill-opacity",
                    "fill-rule",
                    "stroke",
                    "stroke-width",
                    "stroke-linecap",
                    "stroke-linejoin",
                    "stroke-miterlimit",
                    "stroke-dasharray",
                    "stroke-opacity",
                ] {
                    if let Some(value) = qicut_page_css_value(declarations, property) {
                        match qicut_openfilm_svg_set_root_attribute(&svg, property, value) {
                            Ok(updated) => svg = updated,
                            Err(message) => qicut_push_diagnostic(
                                &mut page.diagnostics,
                                "page_svg_stroke_style_not_imported",
                                element.line,
                                format!("SVG {property} style was not imported: {message}."),
                            ),
                        }
                    }
                }
                if let Some(track) = qicut_page_svg_css_stroke_trim_animation(
                    node_index,
                    &page.nodes,
                    &css_node_styles,
                    QiCutCssAnimationContext {
                        keyframes: node_css_keyframes,
                        clip_duration_us: page_duration_us,
                        frame_rate,
                        timeline_start_us,
                        stage_dimensions: (page_width, page_height),
                        base_dimensions: clip_path_base_dimensions,
                        transform_reference_dimensions,
                        base_visual: &clip_visual,
                        clip_path_base_geometry: None,
                        static_transform: None,
                        allow_text_color: false,
                        allow_background_color: false,
                        text_color_baseline: None,
                        background_layer_index: None,
                        background_geometry_only: false,
                        allow_text_letter_spacing: false,
                        text_font_size_px: 16.0,
                        base_letter_spacing_px: 0.0,
                    },
                    &mut page.diagnostics,
                ) {
                    if layer_animations.iter().any(|existing| {
                        existing.property == QiCutAnimatedProperty::StrokeTrimPercent
                    }) {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_svg_stroke_trim_animation_conflict",
                            element.line,
                            "The SVG root and a descendant path both animate stroke trim; the child animation was omitted.",
                        );
                    } else {
                        layer_animations.push(track);
                    }
                }
                let trim_tracks = layer_animations
                    .iter()
                    .any(|track| track.property == QiCutAnimatedProperty::StrokeTrimPercent);
                let trim_declaration = qicut_page_css_value(declarations, "--fx-trim");
                let trim_value = trim_declaration
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .filter(|value| value.is_finite() && (0.0..=100.0).contains(value));
                if trim_declaration.is_some() && trim_value.is_none() {
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_svg_stroke_trim_value_not_imported",
                        element.line,
                        "OpenFilm SVG --fx-trim must be a finite number from 0 to 100; the static value was omitted.",
                    );
                }
                if let Some(trim_value) = trim_value {
                    match qicut_project::qicut_vector_svg_with_stroke_trim(&svg, trim_value) {
                        Ok(updated) => svg = updated,
                        Err(message) => qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_svg_stroke_trim_not_imported",
                            element.line,
                            format!("SVG stroke trim was not imported: {message}."),
                        ),
                    }
                }
                if trim_tracks && !qicut_project::qicut_vector_svg_supports_stroke_trim(&svg) {
                    layer_animations
                        .retain(|track| track.property != QiCutAnimatedProperty::StrokeTrimPercent);
                    qicut_push_diagnostic(
                        &mut page.diagnostics,
                        "page_svg_stroke_trim_animation_not_imported",
                        element.line,
                        "This SVG has no single-length dashed stroke that supports OpenFilm Trim animation.",
                    );
                }
                let id = qicut_unique_id("layer", &format!("page_{node_index}_svg"), used_ids);
                let dot_layer = split.and_then(|split| {
                    let circle = &page.nodes[circles[0]];
                    let mut motion = circle.svg_point_motion.clone()?;
                    let scale = (f64::from(layer_visual.width_px.unwrap_or(page_width))
                        / split.view_width)
                        .min(
                            f64::from(layer_visual.height_px.unwrap_or(page_height))
                                / split.view_height,
                        );
                    let coordinate = |name: &str| {
                        circle
                            .element
                            .attrs
                            .get(name)
                            .and_then(|v| v.parse::<f64>().ok())
                            .unwrap_or(0.0)
                    };
                    let parent = layer_animations
                        .iter()
                        .find(|t| t.property == QiCutAnimatedProperty::Position);
                    for frame in &mut motion.keyframes {
                        let QiCutValue::Vector2 { x, y } = &mut frame.value else {
                            return None;
                        };
                        let base = parent.and_then(|t| t.sample(frame.at_us));
                        let (bx, by) = match base {
                            Some(QiCutValue::Vector2 { x, y }) => (x, y),
                            _ => (layer_visual.x_px, layer_visual.y_px),
                        };
                        *x = bx + (*x + coordinate("cx") - split.center_x) * scale;
                        *y = by + (*y + coordinate("cy") - split.center_y) * scale;
                    }
                    let mut animations: Vec<_> = layer_animations
                        .iter()
                        .filter(|t| {
                            t.property != QiCutAnimatedProperty::Position
                                && t.property != QiCutAnimatedProperty::StrokeTrimPercent
                                && !qicut_is_css_box_shadow_animation(t.property)
                        })
                        .cloned()
                        .collect();
                    animations.push(motion);
                    Some(QiCutLayer {
                        id: qicut_unique_id(
                            "layer",
                            &format!("page_{}_svg_circle", node_index),
                            used_ids,
                        ),
                        name: circle
                            .element
                            .attrs
                            .get("id")
                            .cloned()
                            .unwrap_or_else(|| "SVG circle".to_owned()),
                        content: QiCutLayerContent::Svg {
                            svg: split.circle,
                            background_gradient: None,
                        },
                        visual: layer_visual.clone(),
                        animations,
                        text_animation: None,
                        render_shadow_only: false,
                    })
                });
                layers.push(QiCutLayer {
                    id,
                    name: element
                        .attrs
                        .get("id")
                        .cloned()
                        .unwrap_or_else(|| "Page SVG".to_owned()),
                    content: QiCutLayerContent::Svg {
                        svg,
                        background_gradient: None,
                    },
                    visual: layer_visual,
                    animations: layer_animations
                        .into_iter()
                        .filter(|track| {
                            track.property != QiCutAnimatedProperty::ShapeColor
                                && !(has_background
                                    && qicut_is_css_box_shadow_animation(track.property))
                        })
                        .collect(),
                    text_animation: None,
                    render_shadow_only: false,
                });
                layer_node_indexes.push((node_index, 2_u8));
                if let Some(dot_layer) = dot_layer {
                    layers.push(dot_layer);
                    layer_node_indexes.push((node_index, 3_u8));
                }
                continue;
            }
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
                    match qicut_resolve_openfilm_page_media(root, page_dir, image_source) {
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
                        folder_id: None,
                        metadata: Default::default(),
                        linked_source_path: None,
                        provenance: None,
                        media_dimensions: media.video_streams.first().and_then(|stream| {
                            stream
                                .width
                                .zip(stream.height)
                                .map(|(width, height)| QiCutAssetDimensions { width, height })
                        }),
                        media_probe: Some((&media).into()),
                    });
                    asset_indices.insert(asset_key.clone(), index);
                    media_infos.insert(asset_key, media);
                    index
                };
                QiCutLayerContent::Asset {
                    asset_id: assets[asset_index].id.clone(),
                }
            } else {
                let page_text = node
                    .replacement_text
                    .as_deref()
                    .or(custom_qicut_text.map(String::as_str))
                    .unwrap_or(node.text.as_str());
                let white_space = qicut_page_inherited_css_value(
                    node_index,
                    &page.nodes,
                    &css_node_styles,
                    declarations,
                    "white-space",
                )
                .as_deref()
                .and_then(qicut_parse_page_text_white_space)
                .unwrap_or(QiCutTextWhiteSpace::Normal);
                let mut text_value = white_space.normalize_text(page_text);
                let replacement_animation = node.text_animation.clone();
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
                let paragraph_spacing_px = element
                    .attrs
                    .get("data-qicut-paragraph-spacing-px")
                    .and_then(|raw| match raw.parse::<f64>() {
                        Ok(spacing) if spacing.is_finite() && (0.0..=16_384.0).contains(&spacing) => {
                            Some(spacing)
                        }
                        _ => {
                            qicut_push_diagnostic(
                                &mut page.diagnostics,
                                "invalid_qicut_paragraph_spacing",
                                element.line,
                                "QiCut paragraph spacing metadata must be a finite value from 0 to 16384 pixels.",
                            );
                            None
                        }
                    });
                if !text_value.is_empty() {
                    let color = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "color",
                    )
                    .unwrap_or_else(|| "black".to_owned());
                    let color = qicut_page_color_to_native(&color).unwrap_or(color);
                    let (text_fill_color, text_gradient_fill) = match qicut_resolve_page_text_fills(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        (
                            layer_visual.width_px.unwrap_or(page_width).max(1),
                            layer_visual.height_px.unwrap_or(page_height).max(1),
                        ),
                        (page_width, page_height),
                    ) {
                        Ok(fill) => fill,
                        Err(message) => {
                            qicut_css_warning(
                                &mut page.diagnostics,
                                element,
                                "-webkit-text-fill-color",
                                &message,
                            );
                            (
                                Some(if qicut_page_color_is_transparent(&color) {
                                    "black".to_owned()
                                } else {
                                    color.clone()
                                }),
                                None,
                            )
                        }
                    };
                    let font_family = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "font-family",
                    )
                    .as_deref()
                    .map(qicut_page_font_family)
                    .unwrap_or_else(|| "Times New Roman".to_owned());
                    let font_size_px = text_font_size_px;
                    let line_height_px = match qicut_resolve_page_line_height(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        font_size_px,
                    ) {
                        Ok(line_height_px) => line_height_px,
                        Err(message) => {
                            qicut_css_warning(
                                &mut page.diagnostics,
                                element,
                                "line-height",
                                &message,
                            );
                            None
                        }
                    };
                    let line_height_px = if element
                        .attrs
                        .get("data-qicut-line-height-default")
                        .is_some_and(|value| value.eq_ignore_ascii_case("true"))
                        && line_height_px
                            .is_some_and(|height| (height - font_size_px * 1.2).abs() <= 0.001)
                    {
                        None
                    } else {
                        line_height_px
                    };
                    let letter_spacing_px = match qicut_resolve_page_letter_spacing(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        font_size_px,
                    ) {
                        Ok(letter_spacing_px) => letter_spacing_px,
                        Err(message) => {
                            qicut_css_warning(
                                &mut page.diagnostics,
                                element,
                                "letter-spacing",
                                &message,
                            );
                            None
                        }
                    };
                    let (text_outline_width_px, text_outline_color) =
                        match qicut_resolve_page_text_outline(
                            node_index,
                            &page.nodes,
                            &css_node_styles,
                            declarations,
                            font_size_px,
                            (page_width, page_height),
                            &color,
                        ) {
                            Ok(outline) => outline,
                            Err(message) => {
                                qicut_css_warning(
                                    &mut page.diagnostics,
                                    element,
                                    "-webkit-text-stroke",
                                    &message,
                                );
                                (None, None)
                            }
                        };
                    let text_shadows = match qicut_resolve_page_text_shadow(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        font_size_px,
                        (page_width, page_height),
                        &color,
                    ) {
                        Ok(shadow) => shadow,
                        Err(message) => {
                            qicut_css_warning(
                                &mut page.diagnostics,
                                element,
                                "text-shadow",
                                &message,
                            );
                            Vec::new()
                        }
                    };
                    let font_weight = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "font-weight",
                    )
                    .as_deref()
                    .and_then(qicut_parse_page_font_weight)
                    .unwrap_or(400.0);
                    let font_style = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "font-style",
                    )
                    .as_deref()
                    .and_then(qicut_parse_page_font_style)
                    .unwrap_or_default();
                    let text_align = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "text-align",
                    )
                    .as_deref()
                    .and_then(qicut_parse_page_text_align)
                    .unwrap_or_default();
                    let text_transform = qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "text-transform",
                    )
                    .as_deref()
                    .and_then(qicut_parse_page_text_transform)
                    .unwrap_or_default();
                    if qicut_page_inherited_css_value(
                        node_index,
                        &page.nodes,
                        &css_node_styles,
                        declarations,
                        "font-size",
                    )
                    .is_some_and(|value| {
                        qicut_page_parse_font_size(&value, 16.0, (page_width, page_height))
                            .is_none()
                    }) {
                        qicut_css_warning(
                            &mut page.diagnostics,
                            element,
                            "font-size",
                            "font-size must resolve to a supported CSS length (px, em, rem, percent, viewport, or absolute unit)",
                        );
                    }
                    if !qicut_page_color_is_valid(&color) {
                        qicut_push_diagnostic(
                            &mut page.diagnostics,
                            "page_text_color_not_imported",
                            element.line,
                            "Page text color must be a CSS name, hexadecimal, rgb(), rgba(), hsl(), or hsla() value.",
                        );
                    } else {
                        let id =
                            qicut_unique_id("layer", &format!("page_{node_index}_text"), used_ids);
                        let mut text_layer_visual = layer_visual.clone();
                        text_layer_visual.text_insets_px = text_insets_px;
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
                                text_gradient_fill: text_gradient_fill.map(Box::new),
                                text_align,
                                white_space,
                                text_transform,
                            },
                            visual: text_layer_visual,
                            animations: layer_animations
                                .iter()
                                .filter(|track| {
                                    track.property != QiCutAnimatedProperty::ShapeColor
                                        && !(has_background
                                            && qicut_is_css_box_shadow_animation(track.property))
                                })
                                .cloned()
                                .collect(),
                            text_animation: replacement_animation,
                            render_shadow_only: false,
                        });
                        layer_node_indexes.push((node_index, 2_u8));
                    }
                }
                continue;
            };
            if is_image {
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
                    animations: layer_animations
                        .into_iter()
                        .filter(|track| {
                            track.property != QiCutAnimatedProperty::ShapeColor
                                && !(has_background
                                    && qicut_is_css_box_shadow_animation(track.property))
                        })
                        .collect(),
                    text_animation: None,
                    render_shadow_only: false,
                });
                layer_node_indexes.push((node_index, 2_u8));
            }
        }
        if layers.len() > QICUT_OPENFILM_MAX_PAGE_LAYERS {
            let omitted_layers = layers.len() - QICUT_OPENFILM_MAX_PAGE_LAYERS;
            layers.truncate(QICUT_OPENFILM_MAX_PAGE_LAYERS);
            layer_node_indexes.truncate(QICUT_OPENFILM_MAX_PAGE_LAYERS);
            qicut_push_diagnostic(
                &mut page.diagnostics,
                "page_layer_limit_reached",
                page.nodes.last().map_or(0, |node| node.element.line),
                format!(
                    "Static page conversion omitted {omitted_layers} trailing layers at the 4096-layer limit."
                ),
            );
        }
        let counter_snapshots = qicut_static_page_counter_snapshots(
            &page.nodes,
            &css_node_styles,
            &css_rules,
            &mut page.diagnostics,
        );
        qicut_append_static_page_pseudo_layers(
            QiCutStaticPagePseudoLayerContext {
                nodes: &page.nodes,
                node_styles: &css_node_styles,
                counter_snapshots: &counter_snapshots,
                rules: &css_rules,
                keyframes: &css_keyframes,
                duration_us: page_duration_us,
                frame_rate,
                timeline_start_us,
                viewport_dimensions: (page_width, page_height),
                font_database: &layout_font_database,
            },
            QiCutStaticPageImageAssetContext {
                root,
                page_dir,
                url_base_directories: &url_base_directories,
                inline_url_base_directory: None,
                media_probe: &self.media_probe,
                assets,
                asset_indices,
                media_infos,
            },
            &mut layers,
            &mut layer_node_indexes,
            used_ids,
            &mut page.diagnostics,
        )
        .await;
        for (node_index, border, visual, animations) in pending_page_borders {
            if layers.len() >= QICUT_OPENFILM_MAX_PAGE_LAYERS {
                qicut_push_diagnostic(
                    &mut page.diagnostics,
                    "page_layer_limit_reached",
                    page.nodes[node_index].element.line,
                    "Static page conversion is limited to 4096 native composition layers.",
                );
                break;
            }
            let width = visual.width_px.unwrap_or(page_width);
            let height = visual.height_px.unwrap_or(page_height);
            let svg =
                match qicut_page_border_svg(width, height, visual.border_radius_percent, &border) {
                    Ok(svg) => svg,
                    Err(message) => {
                        qicut_css_warning(
                            &mut page.diagnostics,
                            &page.nodes[node_index].element,
                            "border",
                            &message,
                        );
                        continue;
                    }
                };
            let element = &page.nodes[node_index].element;
            layers.push(QiCutLayer {
                id: qicut_unique_id("layer", &format!("page_{node_index}_border"), used_ids),
                name: element
                    .attrs
                    .get("id")
                    .cloned()
                    .unwrap_or_else(|| format!("{} border", element.tag)),
                content: QiCutLayerContent::Svg {
                    svg,
                    background_gradient: None,
                },
                visual,
                animations,
                text_animation: None,
                render_shadow_only: false,
            });
            layer_node_indexes.push((node_index, 2_u8));
        }
        let mut layers_with_nodes = layers
            .into_iter()
            .zip(layer_node_indexes)
            .collect::<Vec<_>>();
        let mut paint_order_keys = HashMap::new();
        for (_, (node_index, _)) in &layers_with_nodes {
            paint_order_keys.entry(*node_index).or_insert_with(|| {
                qicut_page_static_paint_order_key(*node_index, &css_node_styles)
            });
        }
        layers_with_nodes.sort_by_key(|(_, (node_index, pseudo_order))| {
            (paint_order_keys[node_index], *pseudo_order)
        });
        let layers = layers_with_nodes
            .into_iter()
            .map(|(layer, _)| layer)
            .collect::<Vec<_>>();
        let mut layers = layers;
        if !page.script_text_truncated
            && let Some(field) = qicut_openfilm_particles::qicut_parse_snow_field(
                &page.script_text,
                page_width,
                page_height,
                &page_root_custom_properties,
                &css_text,
            )
        {
            layers.push(QiCutLayer {
                id: qicut_unique_id(
                    "layer",
                    &format!("particles_{page_relative_path}"),
                    used_ids,
                ),
                name: "Snow particles".to_owned(),
                content: QiCutLayerContent::Particles { field },
                visual: QiCutLayerVisual::default(),
                animations: Vec::new(),
                text_animation: None,
                render_shadow_only: false,
            });
            page.diagnostics.retain(|d| {
                d.code != "film_script_not_executed"
                    && !(d.code == "dynamic_page_element_not_imported"
                        && d.message.contains("<canvas>"))
            });
        }
        let layers = qicut_openfilm_staggered_text::qicut_expand_staggered_text(
            layers,
            staggered_text.as_ref(),
            page_duration_us,
            used_ids,
        );
        let layers = qicut_openfilm_staggered_text::qicut_expand_spaced_text(
            layers,
            spaced_text.as_ref(),
            page_duration_us,
            used_ids,
        );
        let layers = qicut_openfilm_letters_text::qicut_expand_letters_text(
            layers,
            &letters_text,
            page_duration_us,
            page_height,
            used_ids,
        );
        if layers.is_empty() {
            qicut_push_diagnostic(
                &mut page.diagnostics,
                "page_has_no_static_layers",
                1,
                "No statically positioned text, solid or supported gradient backgrounds, local images, or supported inline SVG artwork were convertible on this page.",
            );
        }
        let composition = QiCutComposition {
            id: composition_id,
            name: page_relative_path.clone(),
            width: page_width,
            height: page_height,
            duration_us: page_duration_us,
            layers,
            source_document_path: Some(page_relative_path.clone()),
            timeline_sequence_id: None,
            provenance: None,
            timeline_track_origins: Vec::new(),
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
    let mut selector_match_budget = QICUT_OPENFILM_MAX_SELECTOR_MATCH_STEPS;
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
        let parsed_selector = match qicut_css_parse_selector(selector) {
            Ok(selector) => selector,
            Err(reason) => {
                qicut_push_diagnostic(
                    &mut diagnostics,
                    "complex_page_override_selector",
                    line,
                    format!("Page override selector {selector} was not converted: {reason}."),
                );
                continue;
            }
        };
        if parsed_selector.pseudo_element().is_some() {
            qicut_push_diagnostic(
                &mut diagnostics,
                "page_override_pseudo_element_not_supported",
                line,
                format!(
                    "Studio page override selector {selector} targets a pseudo-element; overrides apply to real page nodes only."
                ),
            );
            continue;
        }
        let mut matching = Vec::new();
        let mut match_budget_exceeded = false;
        for index in 0..nodes.len() {
            match qicut_css_selector_matches_nodes_with_budget(
                &parsed_selector,
                nodes,
                index,
                &mut selector_match_budget,
            ) {
                Some(true) => matching.push(index),
                Some(false) => {}
                None => {
                    match_budget_exceeded = true;
                    break;
                }
            }
        }
        if match_budget_exceeded {
            qicut_push_diagnostic(
                &mut diagnostics,
                "page_override_selector_budget_exceeded",
                line,
                format!(
                    "Page override selector {selector} exceeded the bounded DOM matching work budget."
                ),
            );
            continue;
        }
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
        .find(|(property, _)| {
            if property.starts_with("--") || name.starts_with("--") {
                property == name
            } else {
                property.eq_ignore_ascii_case(name)
            }
        })
        .map(|(_, value)| value.as_str())
}

pub(crate) fn qicut_page_css_space_tokens(value: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut depth = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in value.char_indices() {
        if let Some(quote_character) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == quote_character {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            character if character.is_whitespace() && depth == 0 => {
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

fn qicut_parse_page_z_index(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        None
    } else {
        value.parse::<i64>().ok()
    }
}

fn qicut_page_static_paint_order_key(
    node_index: usize,
    css_node_styles: &[Vec<(String, String)>],
) -> (i64, u8, usize) {
    let declarations = css_node_styles
        .get(node_index)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let z_index = qicut_page_css_value(declarations, "z-index")
        .and_then(qicut_parse_page_z_index)
        .unwrap_or(0);
    let phase = if z_index < 0 {
        0
    } else if z_index == 0 {
        1
    } else {
        2
    };
    (z_index, phase, node_index)
}

fn qicut_page_inherited_css_value(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    property: &str,
) -> Option<String> {
    qicut_page_inherited_css_source(node_index, nodes, css_node_styles, declarations, property)
        .map(|(value, _)| value)
}

fn qicut_page_inherited_css_source(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    property: &str,
) -> Option<(String, usize)> {
    if let Some(value) = qicut_page_css_value(declarations, property) {
        return Some((value.to_owned(), node_index));
    }
    let mut parent = nodes.get(node_index)?.parent;
    while let Some(index) = parent {
        let node = nodes.get(index)?;
        let inherited = css_node_styles.get(index)?;
        if let Some(value) = qicut_page_css_value(inherited, property) {
            return Some((value.to_owned(), index));
        }
        parent = node.parent;
    }
    None
}

fn qicut_page_inherited_animation_delay(
    mut parent_node_index: Option<usize>,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    clip_duration_us: u64,
) -> String {
    let mut depth = 0_usize;
    while let Some(node_index) = parent_node_index {
        depth += 1;
        if depth > 64 {
            break;
        }
        let Some(node) = nodes.get(node_index) else {
            break;
        };
        let Some(styles) = css_node_styles.get(node_index) else {
            break;
        };
        let Some((property, value)) = styles
            .iter()
            .rev()
            .find(|(property, _)| matches!(property.as_str(), "animation" | "animation-delay"))
        else {
            return "0s".to_owned();
        };
        if property == "animation" {
            return qicut_css_animation_delay_list_from_shorthand(value, clip_duration_us)
                .unwrap_or_else(|| "0s".to_owned());
        }
        match value.trim().to_ascii_lowercase().as_str() {
            "inherit" => parent_node_index = node.parent,
            "initial" | "unset" | "revert" | "revert-layer" => return "0s".to_owned(),
            _ => return value.to_owned(),
        }
    }
    "0s".to_owned()
}

fn qicut_css_animation_delay_list_from_shorthand(
    value: &str,
    clip_duration_us: u64,
) -> Option<String> {
    let delays = qicut_css_split_top_level(value, ',')
        .into_iter()
        .map(|shorthand| {
            qicut_parse_css_animation_shorthand(shorthand, clip_duration_us)
                .ok()
                .map(|spec| qicut_css_animation_delay_us_to_css(spec.delay_us))
        })
        .collect::<Option<Vec<_>>>()?;
    (!delays.is_empty()).then(|| delays.join(", "))
}

fn qicut_css_animation_delay_us_to_css(delay_us: i64) -> String {
    let sign = if delay_us < 0 { "-" } else { "" };
    let magnitude = delay_us.unsigned_abs();
    let whole_seconds = magnitude / 1_000_000;
    let fractional_micros = magnitude % 1_000_000;
    if fractional_micros == 0 {
        return format!("{sign}{whole_seconds}s");
    }
    let fractional_seconds = format!("{fractional_micros:06}");
    format!(
        "{sign}{whole_seconds}.{}s",
        fractional_seconds.trim_end_matches('0')
    )
}

fn qicut_page_resolve_animation_delay_inheritance(
    parent_node_index: Option<usize>,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    clip_duration_us: u64,
) -> Option<Vec<(String, String)>> {
    if !declarations.iter().any(|(property, value)| {
        property == "animation-delay" && value.trim().eq_ignore_ascii_case("inherit")
    }) {
        return None;
    }
    let inherited_delay = qicut_page_inherited_animation_delay(
        parent_node_index,
        nodes,
        css_node_styles,
        clip_duration_us,
    );
    Some(
        declarations
            .iter()
            .map(|(property, value)| {
                if property == "animation-delay" && value.trim().eq_ignore_ascii_case("inherit") {
                    (property.clone(), inherited_delay.clone())
                } else {
                    (property.clone(), value.clone())
                }
            })
            .collect(),
    )
}

fn qicut_page_css_owner_font_size_px(
    node_index: usize,
    owner_node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    current_font_size_px: f64,
) -> f64 {
    if owner_node_index == node_index {
        return current_font_size_px;
    }
    let owner_declarations = css_node_styles
        .get(owner_node_index)
        .map_or(&[][..], Vec::as_slice);
    qicut_page_inherited_css_value(
        owner_node_index,
        nodes,
        css_node_styles,
        owner_declarations,
        "font-size",
    )
    .and_then(|font_size| qicut_parse_css_length(&font_size).ok())
    .filter(|font_size| (1.0..=16_384.0).contains(font_size))
    .unwrap_or(32.0)
}

fn qicut_resolve_page_line_height(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    current_font_size_px: f64,
) -> Result<Option<f64>, String> {
    let Some((value, owner_node_index)) = qicut_page_inherited_css_source(
        node_index,
        nodes,
        css_node_styles,
        declarations,
        "line-height",
    ) else {
        return Ok(None);
    };
    let value = value.trim().to_ascii_lowercase();
    if value.eq_ignore_ascii_case("normal") {
        return Ok(None);
    }
    let owner_font_size_px = qicut_page_css_owner_font_size_px(
        node_index,
        owner_node_index,
        nodes,
        css_node_styles,
        current_font_size_px,
    );
    let line_height_px = if let Some(raw) = value.strip_suffix("px") {
        qicut_parse_page_css_number(raw, "line-height")?
    } else if let Some(raw) = value.strip_suffix("em") {
        qicut_parse_page_css_number(raw, "line-height")? * owner_font_size_px
    } else if let Some(raw) = value.strip_suffix('%') {
        qicut_parse_page_css_number(raw, "line-height")? * owner_font_size_px / 100.0
    } else {
        qicut_parse_page_css_number(&value, "line-height")? * current_font_size_px
    };
    if !line_height_px.is_finite() || !(0.0..=16_384.0).contains(&line_height_px) {
        return Err("line-height must resolve to a value from 0 to 16384 px".to_owned());
    }
    Ok(Some(line_height_px))
}

fn qicut_parse_page_css_number(value: &str, property: &str) -> Result<f64, String> {
    let number = value
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("{property} must be a number or use px, em, or % units"))?;
    if !number.is_finite() || !(0.0..=16_384.0).contains(&number) {
        return Err(format!("{property} must be a finite non-negative value"));
    }
    Ok(number)
}

fn qicut_page_line_height_syntax_is_supported(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    if value.eq_ignore_ascii_case("normal") {
        return true;
    }
    ["px", "em", "%"]
        .into_iter()
        .find_map(|suffix| value.strip_suffix(suffix))
        .map_or_else(
            || qicut_parse_page_css_number(&value, "line-height").is_ok(),
            |number| qicut_parse_page_css_number(number, "line-height").is_ok(),
        )
}

fn qicut_resolve_page_letter_spacing(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    current_font_size_px: f64,
) -> Result<Option<f64>, String> {
    let Some((value, owner_node_index)) = qicut_page_inherited_css_source(
        node_index,
        nodes,
        css_node_styles,
        declarations,
        "letter-spacing",
    ) else {
        return Ok(None);
    };
    let value = value.trim().to_ascii_lowercase();
    if value.eq_ignore_ascii_case("normal") {
        return Ok(None);
    }
    let owner_font_size_px = qicut_page_css_owner_font_size_px(
        node_index,
        owner_node_index,
        nodes,
        css_node_styles,
        current_font_size_px,
    );
    let letter_spacing_px = if let Some(raw) = value.strip_suffix("px") {
        qicut_parse_page_signed_css_number(raw, "letter-spacing")?
    } else if let Some(raw) = value.strip_suffix("em") {
        qicut_parse_page_signed_css_number(raw, "letter-spacing")? * owner_font_size_px
    } else if value
        .parse::<f64>()
        .ok()
        .is_some_and(|number| number == 0.0)
    {
        0.0
    } else {
        return Err("letter-spacing must use normal, px, em, or a unitless zero".to_owned());
    };
    if !letter_spacing_px.is_finite() || !(-64.0..=64.0).contains(&letter_spacing_px) {
        return Err("letter-spacing must resolve to a value from -64 to 64 px".to_owned());
    }
    Ok(Some(letter_spacing_px))
}

fn qicut_parse_page_letter_spacing_value(
    value: &str,
    font_size_px: f64,
    inherited_spacing_px: f64,
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    if matches!(value.as_str(), "normal" | "initial") {
        return Ok(0.0);
    }
    if matches!(value.as_str(), "inherit" | "unset") {
        return Ok(inherited_spacing_px);
    }
    let letter_spacing_px = if let Some(raw) = value.strip_suffix("px") {
        qicut_parse_page_signed_css_number(raw, "letter-spacing")?
    } else if let Some(raw) = value.strip_suffix("em") {
        qicut_parse_page_signed_css_number(raw, "letter-spacing")? * font_size_px
    } else if value
        .parse::<f64>()
        .ok()
        .is_some_and(|number| number == 0.0)
    {
        0.0
    } else {
        return Err("letter-spacing must use normal, px, em, or a unitless zero".to_owned());
    };
    if !letter_spacing_px.is_finite()
        || !(qicut_project::QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX[0]
            ..=qicut_project::QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX[1])
            .contains(&letter_spacing_px)
    {
        return Err(
            "animated letter-spacing must resolve to a value from -256 to 256 px".to_owned(),
        );
    }
    Ok(letter_spacing_px)
}

fn qicut_parse_page_signed_css_number(value: &str, property: &str) -> Result<f64, String> {
    let number = value
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("{property} must use a numeric CSS length"))?;
    if !number.is_finite() || number.abs() > 65_536.0 {
        return Err(format!("{property} is outside the supported range"));
    }
    Ok(number)
}

fn qicut_page_letter_spacing_syntax_is_supported(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    if value.eq_ignore_ascii_case("normal")
        || value
            .parse::<f64>()
            .ok()
            .is_some_and(|number| number == 0.0)
    {
        return true;
    }
    ["px", "em"].into_iter().any(|suffix| {
        value.strip_suffix(suffix).is_some_and(|number| {
            qicut_parse_page_signed_css_number(number, "letter-spacing").is_ok()
        })
    })
}

fn qicut_page_text_stroke_syntax(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<(f64, Option<String>), String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok((0.0, None));
    }
    let mut width_px = None;
    let mut color = None;
    for token in qicut_css_whitespace_tokens(value) {
        if let Ok(width) =
            qicut_parse_page_text_stroke_width_px(token, font_size_px, viewport_dimensions)
        {
            if width_px.replace(width).is_some() {
                return Err("text outline shorthand can contain only one width".to_owned());
            }
            continue;
        }
        if token.eq_ignore_ascii_case("currentcolor") {
            if color.replace(token.to_owned()).is_some() {
                return Err("text outline shorthand can contain only one color".to_owned());
            }
            continue;
        }
        if let Some(native_color) = qicut_page_color_to_native(token) {
            if color.replace(native_color).is_some() {
                return Err("text outline shorthand can contain only one color".to_owned());
            }
            continue;
        }
        return Err(
            "text outline shorthand must use one px, em, vw, or vh width and one supported color"
                .to_owned(),
        );
    }
    let width_px = width_px.unwrap_or(0.0);
    if !width_px.is_finite() || !(0.0..=64.0).contains(&width_px) {
        return Err("text outline width must resolve to a value from 0 to 64 px".to_owned());
    }
    Ok((width_px, color))
}

fn qicut_parse_page_text_stroke_width_px(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    let width_px = if let Some(raw) = value.strip_suffix("px") {
        qicut_parse_page_signed_css_number(raw, "text outline width")?
    } else if let Some(raw) = value.strip_suffix("em") {
        qicut_parse_page_signed_css_number(raw, "text outline width")? * font_size_px
    } else if let Some(raw) = value.strip_suffix("vw") {
        qicut_parse_page_signed_css_number(raw, "text outline width")?
            * f64::from(viewport_dimensions.0.max(1))
            / 100.0
    } else if let Some(raw) = value.strip_suffix("vh") {
        qicut_parse_page_signed_css_number(raw, "text outline width")?
            * f64::from(viewport_dimensions.1.max(1))
            / 100.0
    } else if value
        .parse::<f64>()
        .ok()
        .is_some_and(|number| number == 0.0)
    {
        0.0
    } else {
        return Err("text outline width must use px, em, vw, vh, or zero".to_owned());
    };
    Ok(width_px)
}

fn qicut_page_text_stroke_width_syntax_is_supported(
    value: &str,
    viewport_dimensions: (u32, u32),
) -> bool {
    qicut_parse_page_text_stroke_width_px(value, 32.0, viewport_dimensions).is_ok()
}

fn qicut_resolve_page_text_outline(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    current_font_size_px: f64,
    viewport_dimensions: (u32, u32),
    text_color: &str,
) -> Result<(Option<f64>, Option<String>), String> {
    let (mut width_px, mut outline_color) = qicut_page_inherited_css_source(
        node_index,
        nodes,
        css_node_styles,
        declarations,
        "-webkit-text-stroke",
    )
    .map(|(value, owner_node_index)| {
        let owner_font_size_px = qicut_page_css_owner_font_size_px(
            node_index,
            owner_node_index,
            nodes,
            css_node_styles,
            current_font_size_px,
        );
        qicut_page_text_stroke_syntax(&value, owner_font_size_px, viewport_dimensions)
    })
    .transpose()?
    .unwrap_or((0.0, None));

    if let Some((value, owner_node_index)) = qicut_page_inherited_css_source(
        node_index,
        nodes,
        css_node_styles,
        declarations,
        "-webkit-text-stroke-width",
    ) {
        let owner_font_size_px = qicut_page_css_owner_font_size_px(
            node_index,
            owner_node_index,
            nodes,
            css_node_styles,
            current_font_size_px,
        );
        width_px =
            qicut_parse_page_text_stroke_width_px(&value, owner_font_size_px, viewport_dimensions)?;
    }
    if !width_px.is_finite() || !(0.0..=64.0).contains(&width_px) {
        return Err("text outline width must resolve to a value from 0 to 64 px".to_owned());
    }

    if let Some((value, _)) = qicut_page_inherited_css_source(
        node_index,
        nodes,
        css_node_styles,
        declarations,
        "-webkit-text-stroke-color",
    ) {
        outline_color = Some(value);
    }
    if width_px == 0.0 {
        return Ok((None, None));
    }
    let outline_color = outline_color
        .map(|color| {
            if color.eq_ignore_ascii_case("currentcolor") {
                text_color.to_owned()
            } else {
                color
            }
        })
        .unwrap_or_else(|| text_color.to_owned());
    let Some(outline_color) = qicut_page_color_to_native(&outline_color) else {
        return Err(
            "text outline color must be currentcolor, a CSS name, hexadecimal, rgb(), rgba(), hsl(), or hsla()"
                .to_owned(),
        );
    };
    Ok((Some(width_px), Some(outline_color)))
}

fn qicut_page_text_shadow_syntax_is_supported(value: &str) -> bool {
    qicut_parse_page_text_shadow(value, 32.0, (1920, 1080)).is_ok()
}

fn qicut_parse_page_text_shadow_length(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(raw) = value.strip_suffix("px") {
        qicut_parse_page_signed_css_number(raw, "text-shadow offset")
    } else if let Some(raw) = value.strip_suffix("em") {
        Ok(qicut_parse_page_signed_css_number(raw, "text-shadow offset")? * font_size_px)
    } else if let Some(raw) = value.strip_suffix("vw") {
        Ok(
            qicut_parse_page_signed_css_number(raw, "text-shadow offset")?
                * f64::from(viewport_dimensions.0)
                / 100.0,
        )
    } else if let Some(raw) = value.strip_suffix("vh") {
        Ok(
            qicut_parse_page_signed_css_number(raw, "text-shadow offset")?
                * f64::from(viewport_dimensions.1)
                / 100.0,
        )
    } else if let Some(raw) = value.strip_suffix("vmin") {
        Ok(
            qicut_parse_page_signed_css_number(raw, "text-shadow offset")?
                * f64::from(viewport_dimensions.0.min(viewport_dimensions.1))
                / 100.0,
        )
    } else if let Some(raw) = value.strip_suffix("vmax") {
        Ok(
            qicut_parse_page_signed_css_number(raw, "text-shadow offset")?
                * f64::from(viewport_dimensions.0.max(viewport_dimensions.1))
                / 100.0,
        )
    } else if value
        .parse::<f64>()
        .ok()
        .is_some_and(|number| number == 0.0)
    {
        Ok(0.0)
    } else {
        Err("text-shadow lengths must use px, em, vw, vh, vmin, vmax, or zero".to_owned())
    }
}

fn qicut_parse_page_text_shadow(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<Vec<qicut_project::QiCutTextShadow>, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }
    let entries = qicut_css_split_top_level(value, ',');
    if entries.len() > 8 {
        return Err("text-shadow supports at most eight layers".to_owned());
    }
    if entries
        .iter()
        .any(|entry| entry.trim().eq_ignore_ascii_case("none"))
    {
        return Err("text-shadow none cannot be combined with shadow layers".to_owned());
    }
    entries
        .iter()
        .map(|entry| qicut_parse_page_text_shadow_layer(entry, font_size_px, viewport_dimensions))
        .collect()
}

fn qicut_parse_page_text_shadow_layer(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<qicut_project::QiCutTextShadow, String> {
    let mut lengths = Vec::new();
    let mut color = None;
    for token in qicut_css_whitespace_tokens(value) {
        let normalized_token = token.to_ascii_lowercase();
        if ["px", "em", "vw", "vh", "vmin", "vmax"]
            .iter()
            .any(|unit| normalized_token.ends_with(unit))
            || token
                .parse::<f64>()
                .ok()
                .is_some_and(|number| number == 0.0)
        {
            lengths.push(qicut_parse_page_text_shadow_length(
                token,
                font_size_px,
                viewport_dimensions,
            )?);
        } else if token.eq_ignore_ascii_case("currentcolor") {
            if color.replace(token.to_owned()).is_some() {
                return Err("text-shadow accepts only one color".to_owned());
            }
        } else if let Some(native_color) = qicut_page_color_to_native(token) {
            if color.replace(native_color).is_some() {
                return Err("text-shadow accepts only one color".to_owned());
            }
        } else {
            return Err(
                "text-shadow accepts two offsets, an optional blur radius, and one supported color"
                    .to_owned(),
            );
        }
    }
    if !(2..=3).contains(&lengths.len()) {
        return Err("text-shadow needs horizontal and vertical offsets".to_owned());
    }
    let blur_radius_px = lengths.get(2).copied().unwrap_or(0.0);
    if !blur_radius_px.is_finite() || !(0.0..=64.0).contains(&blur_radius_px) {
        return Err("text-shadow blur must resolve to a value from 0 to 64 px".to_owned());
    }
    let offset_x_px = lengths[0];
    let offset_y_px = lengths[1];
    if !offset_x_px.is_finite()
        || !(-64.0..=64.0).contains(&offset_x_px)
        || !offset_y_px.is_finite()
        || !(-64.0..=64.0).contains(&offset_y_px)
    {
        return Err("text-shadow offsets must resolve to values from -64 to 64 px".to_owned());
    }
    Ok(qicut_project::QiCutTextShadow {
        offset_x_px,
        offset_y_px,
        blur_radius_px,
        color: color.unwrap_or_else(|| "currentcolor".to_owned()),
    })
}

fn qicut_resolve_page_text_shadow(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    current_font_size_px: f64,
    viewport_dimensions: (u32, u32),
    text_color: &str,
) -> Result<Vec<qicut_project::QiCutTextShadow>, String> {
    let Some((value, owner_node_index)) = qicut_page_inherited_css_source(
        node_index,
        nodes,
        css_node_styles,
        declarations,
        "text-shadow",
    ) else {
        return Ok(Vec::new());
    };
    let owner_font_size_px = qicut_page_css_owner_font_size_px(
        node_index,
        owner_node_index,
        nodes,
        css_node_styles,
        current_font_size_px,
    );
    qicut_parse_page_text_shadow(&value, owner_font_size_px, viewport_dimensions)?
        .into_iter()
        .map(|mut shadow| {
            if shadow.color.eq_ignore_ascii_case("currentcolor") {
                shadow.color = text_color.to_owned();
            }
            let Some(native_color) = qicut_page_color_to_native(&shadow.color) else {
                return Err(
                    "text-shadow color must be currentcolor, a CSS name, hexadecimal, rgb(), rgba(), hsl(), or hsla()"
                        .to_owned(),
                );
            };
            shadow.color = native_color;
            Ok(shadow)
        })
        .collect()
}

fn qicut_parse_page_text_align(value: &str) -> Option<QiCutTextAlign> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Some(QiCutTextAlign::Left),
        "center" => Some(QiCutTextAlign::Center),
        "right" => Some(QiCutTextAlign::Right),
        _ => None,
    }
}

fn qicut_parse_page_text_white_space(value: &str) -> Option<QiCutTextWhiteSpace> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(QiCutTextWhiteSpace::Normal),
        "nowrap" => Some(QiCutTextWhiteSpace::NoWrap),
        "pre" => Some(QiCutTextWhiteSpace::Pre),
        "pre-wrap" => Some(QiCutTextWhiteSpace::PreWrap),
        _ => None,
    }
}

fn qicut_parse_page_text_transform(value: &str) -> Option<QiCutTextTransform> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(QiCutTextTransform::None),
        "capitalize" => Some(QiCutTextTransform::Capitalize),
        "uppercase" => Some(QiCutTextTransform::Uppercase),
        "lowercase" => Some(QiCutTextTransform::Lowercase),
        _ => None,
    }
}

fn qicut_parse_page_font_weight(value: &str) -> Option<f64> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(400.0),
        "bold" => Some(700.0),
        weight => weight
            .parse::<f64>()
            .ok()
            .filter(|weight| weight.is_finite() && (1.0..=1000.0).contains(weight)),
    }
}

fn qicut_parse_page_font_style(value: &str) -> Option<QiCutFontStyle> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(QiCutFontStyle::Normal),
        "italic" => Some(QiCutFontStyle::Italic),
        "oblique" => Some(QiCutFontStyle::Oblique),
        _ => None,
    }
}

fn qicut_page_has_unsupported_ancestor_effects(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    static_transforms_applied: bool,
    approximate_group_effects: bool,
) -> bool {
    qicut_page_has_unsupported_ancestor_effects_except(
        node_index,
        nodes,
        css_node_styles,
        None,
        static_transforms_applied,
        approximate_group_effects,
        None,
    )
}

fn qicut_page_has_unsupported_ancestor_effects_except(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    exempt_ancestor: Option<usize>,
    static_transforms_applied: bool,
    approximate_group_effects: bool,
    child_counts: Option<&[usize]>,
) -> bool {
    let mut parent = nodes.get(node_index).and_then(|node| node.parent);
    while let Some(index) = parent {
        let Some(node) = nodes.get(index) else {
            return true;
        };
        if exempt_ancestor == Some(index) {
            parent = node.parent;
            continue;
        }
        let Some(declarations) = css_node_styles.get(index) else {
            return true;
        };
        let positioned = qicut_page_css_value(declarations, "position")
            .is_some_and(|value| !value.eq_ignore_ascii_case("static"));
        let flex_or_grid_item = node.parent.is_some_and(|parent_index| {
            let Some(_) = nodes.get(parent_index) else {
                return false;
            };
            let Some(parent_declarations) = css_node_styles.get(parent_index) else {
                return false;
            };
            let display = qicut_page_css_value(parent_declarations, "display")
                .unwrap_or_default()
                .to_ascii_lowercase();
            matches!(
                display.as_str(),
                "flex" | "inline-flex" | "grid" | "inline-grid"
            )
        });
        let has_stacking_z_index = qicut_page_css_value(declarations, "z-index")
            .and_then(qicut_parse_page_z_index)
            .is_some()
            && (positioned || flex_or_grid_item)
            && !child_counts.is_some_and(|counts| {
                qicut_page_single_child_static_transform_chain(
                    index,
                    nodes,
                    css_node_styles,
                    counts,
                )
            });
        let has_isolated_stacking_context = qicut_page_css_value(declarations, "isolation")
            .is_some_and(|value| value.eq_ignore_ascii_case("isolate"));
        if positioned {
            let has_offset = ["left", "top", "right", "bottom"]
                .into_iter()
                .filter_map(|property| qicut_page_css_value(declarations, property))
                .any(|value| {
                    qicut_parse_css_length(value).map_or(true, |length| length.abs() > f64::EPSILON)
                });
            if has_offset {
                return true;
            }
        }
        let has_compositing_effect = [
            ("opacity", "1"),
            ("transform", "none"),
            ("translate", "none"),
            ("scale", "none"),
            ("rotate", "none"),
            ("filter", "none"),
            ("clip-path", "none"),
            ("mix-blend-mode", "normal"),
            ("mask", "none"),
            ("mask-image", "none"),
            ("-webkit-mask", "none"),
            ("-webkit-mask-image", "none"),
        ]
        .into_iter()
        .any(|(property, default)| {
            if static_transforms_applied
                && matches!(property, "transform" | "translate" | "scale" | "rotate")
            {
                return false;
            }
            if approximate_group_effects
                && matches!(
                    property,
                    "filter" | "mask" | "mask-image" | "-webkit-mask" | "-webkit-mask-image"
                )
            {
                return false;
            }
            qicut_page_css_value(declarations, property)
                .is_some_and(|value| qicut_page_ancestor_effect_is_active(property, default, value))
        });
        if has_compositing_effect || has_stacking_z_index || has_isolated_stacking_context {
            return true;
        }
        parent = node.parent;
    }
    false
}

/// A z-index wrapper can be flattened when its only child remains alone all the way into a
/// static-transform stacking context. This preserves document paint order while allowing the
/// child's already-resolved transform to be represented directly on its native layer.
fn qicut_page_single_child_static_transform_chain(
    stacking_node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    child_counts: &[usize],
) -> bool {
    let mut node_index = stacking_node_index;
    loop {
        let Some(node) = nodes.get(node_index) else {
            return false;
        };
        if child_counts.get(node_index) != Some(&1)
            || !node.text.trim().is_empty()
            || node.replacement_text.is_some()
            || !node.script_animations.is_empty()
            || matches!(node.element.tag.as_str(), "img" | "svg")
        {
            return false;
        }
        let Some(declarations) = css_node_styles.get(node_index) else {
            return false;
        };
        if qicut_page_has_background(declarations, false)
            || declarations
                .iter()
                .any(|(property, _)| qicut_page_has_border_declaration(property))
            || qicut_page_css_value(declarations, "box-shadow")
                .is_some_and(|value| !value.eq_ignore_ascii_case("none"))
            || ["animation", "animation-name"].into_iter().any(|property| {
                qicut_page_css_value(declarations, property)
                    .is_some_and(|value| !value.eq_ignore_ascii_case("none"))
            })
        {
            return false;
        }
        if node_index != stacking_node_index
            && ["transform", "translate", "scale", "rotate"]
                .into_iter()
                .any(|property| {
                    qicut_page_css_value(declarations, property).is_some_and(|value| {
                        qicut_page_ancestor_effect_is_active(property, "none", value)
                    })
                })
        {
            return true;
        }
        let Some(parent_index) = node.parent else {
            return false;
        };
        node_index = parent_index;
    }
}

fn qicut_page_flattenable_single_child_animation_group(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_database: &QiCutOpenFilmPageFontDatabase,
    visual: &QiCutLayerVisual,
) -> Option<QiCutPageFlattenedSingleChildGroup> {
    let child = nodes.get(node_index)?;
    let group_index = child.parent?;
    let group = nodes.get(group_index)?;
    let declarations = css_node_styles.get(group_index)?;
    if !group.text.trim().is_empty()
        || group.replacement_text.is_some()
        || !group.script_animations.is_empty()
        || group.scale != 1.0
        || group.rotation_deg != 0.0
        || group.translate_x_px != 0.0
        || group.translate_y_px != 0.0
        || nodes
            .iter()
            .filter(|candidate| candidate.parent == Some(group_index))
            .count()
            != 1
    {
        return None;
    }
    let mut outer_ancestor = group.parent;
    while let Some(index) = outer_ancestor {
        let node_declarations = css_node_styles.get(index)?;
        if ["transform", "translate", "scale", "rotate"]
            .into_iter()
            .any(|property| {
                qicut_page_css_value(node_declarations, property)
                    .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
            })
        {
            return None;
        }
        outer_ancestor = nodes.get(index)?.parent;
    }
    let position = qicut_page_css_value(declarations, "position")?
        .trim()
        .to_ascii_lowercase();
    if !matches!(position.as_str(), "absolute" | "fixed") {
        return None;
    }
    let has_css_animation = ["animation", "animation-name"].into_iter().any(|property| {
        qicut_page_css_value(declarations, property)
            .is_some_and(|value| !matches!(value.trim().to_ascii_lowercase().as_str(), "none" | ""))
    });
    if !has_css_animation
        || declarations.iter().any(|(property, _)| {
            property.starts_with("animation-")
                && !matches!(
                    property.as_str(),
                    "animation-delay"
                        | "animation-direction"
                        | "animation-duration"
                        | "animation-fill-mode"
                        | "animation-iteration-count"
                        | "animation-name"
                        | "animation-play-state"
                        | "animation-timing-function"
                )
        })
        || !["transform", "translate", "scale", "rotate"]
            .into_iter()
            .all(|property| {
                qicut_page_css_value(declarations, property)
                    .is_none_or(|value| value.trim().eq_ignore_ascii_case("none"))
            })
        || ![
            "clip-path",
            "mask",
            "mask-image",
            "-webkit-mask",
            "-webkit-mask-image",
        ]
        .into_iter()
        .all(|property| {
            qicut_page_css_value(declarations, property)
                .is_none_or(|value| value.trim().eq_ignore_ascii_case("none"))
        })
        || !qicut_page_css_value(declarations, "mix-blend-mode")
            .is_none_or(|value| value.trim().eq_ignore_ascii_case("normal"))
        || !qicut_page_css_value(declarations, "isolation")
            .is_none_or(|value| value.trim().eq_ignore_ascii_case("auto"))
        || !qicut_page_css_value(declarations, "overflow")
            .is_none_or(|value| value.trim().eq_ignore_ascii_case("visible"))
        || !qicut_page_css_value(declarations, "transform-box")
            .is_none_or(|value| value.trim().eq_ignore_ascii_case("border-box"))
        || qicut_page_css_value(declarations, "z-index")
            .is_some_and(|value| qicut_parse_page_z_index(value).is_some())
        || qicut_page_has_background(declarations, false)
        || declarations
            .iter()
            .any(|(property, _)| qicut_page_has_border_declaration(property))
        || qicut_page_css_value(declarations, "box-shadow")
            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
    {
        return None;
    }
    let child_declarations = css_node_styles.get(node_index)?;
    let child_has_elements = nodes
        .iter()
        .any(|candidate| candidate.parent == Some(node_index));
    let full_size_svg = child.element.tag == "svg"
        && qicut_page_css_value(child_declarations, "width")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("100%"))
        && qicut_page_css_value(child_declarations, "height")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("100%"));
    let has_text_content = child.replacement_text.is_some()
        || child
            .element
            .attrs
            .get("data-qicut-text")
            .is_some_and(|value| !value.trim().is_empty())
        || !child.text.trim().is_empty();
    let single_text_layer = child.element.tag != "svg"
        && !child_has_elements
        && qicut_page_css_value(child_declarations, "position")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("absolute"))
        && has_text_content
        && !qicut_page_has_background(child_declarations, true)
        && !child_declarations
            .iter()
            .any(|(property, _)| qicut_page_has_border_declaration(property))
        && qicut_page_css_value(child_declarations, "box-shadow")
            .is_none_or(|value| value.trim().eq_ignore_ascii_case("none"));
    if !full_size_svg && !single_text_layer {
        return None;
    }
    if qicut_css_custom_property_scope(child_declarations)
        != qicut_css_custom_property_scope(declarations)
        || [
            "transform",
            "translate",
            "scale",
            "rotate",
            "transform-origin",
            "--fx-ax",
            "--fx-ay",
        ]
        .into_iter()
        .any(|property| {
            qicut_page_css_value(child_declarations, property).is_some_and(|value| {
                !matches!(
                    (property, value.trim().to_ascii_lowercase().as_str()),
                    ("transform", "none")
                        | ("translate", "none")
                        | ("scale", "none")
                        | ("rotate", "none")
                )
            })
        })
    {
        return None;
    }
    let group_box = qicut_page_resolve_layout_box(
        group_index,
        nodes,
        css_node_styles,
        viewport,
        None,
        Some(font_database),
    )?;
    if full_size_svg
        && ((group_box.0 - visual.x_px).abs() > 1.0 || (group_box.1 - visual.y_px).abs() > 1.0)
    {
        return None;
    }
    let dimensions = (group_box.2, group_box.3);
    // Absolute child percentages resolve against the positioned parent's padding
    // box. Parent borders are rejected above, so the resolved outer box is also
    // the containing block origin and size, including any CSS padding.
    let child_box = if full_size_svg {
        (group_box.0, group_box.1, dimensions.0, dimensions.1)
    } else {
        let text = child
            .replacement_text
            .as_deref()
            .or_else(|| {
                child
                    .element
                    .attrs
                    .get("data-qicut-text")
                    .map(String::as_str)
            })
            .unwrap_or(&child.text);
        let child_font_size =
            qicut_page_computed_font_size_px(node_index, nodes, css_node_styles, viewport)
                .unwrap_or(32.0);
        let (x, y, width, height) = qicut_page_resolve_box(
            &child.element,
            child_declarations,
            dimensions,
            child_font_size,
            Some(text),
            viewport,
        )
        .ok()?;
        (group_box.0 + x, group_box.1 + y, width, height)
    };
    let transform_origin = match qicut_page_css_value(declarations, "transform-origin") {
        Some(value) => qicut_parse_css_transform_origin(value, dimensions, viewport).ok()?,
        None => (f64::from(dimensions.0) / 2.0, f64::from(dimensions.1) / 2.0),
    };
    let opacity = qicut_page_css_value(declarations, "opacity")
        .unwrap_or("1")
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|opacity| opacity.is_finite() && (0.0..=1.0).contains(opacity))?;
    Some(QiCutPageFlattenedSingleChildGroup {
        node_index: group_index,
        child_box,
        dimensions,
        origin_in_canvas: (
            group_box.0 + transform_origin.0,
            group_box.1 + transform_origin.1,
        ),
        opacity,
    })
}

fn qicut_page_apply_ancestor_static_transforms(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_database: &QiCutOpenFilmPageFontDatabase,
    visual: &mut QiCutLayerVisual,
) -> Result<(), String> {
    let mut parent = nodes.get(node_index).and_then(|node| node.parent);
    let mut depth = 0_usize;
    while let Some(index) = parent {
        depth += 1;
        if depth > 64 {
            return Err("ancestor depth exceeds 64 elements".to_owned());
        }
        let node = nodes
            .get(index)
            .ok_or_else(|| "ancestor element is missing".to_owned())?;
        qicut_page_apply_static_transform_node(
            index,
            nodes,
            css_node_styles,
            viewport,
            font_database,
            visual,
        )?;
        parent = node.parent;
    }
    Ok(())
}

fn qicut_page_apply_static_transform_node(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_database: &QiCutOpenFilmPageFontDatabase,
    visual: &mut QiCutLayerVisual,
) -> Result<(), String> {
    if nodes.get(node_index).is_none() {
        return Err("transform element is missing".to_owned());
    }
    let declarations = css_node_styles
        .get(node_index)
        .ok_or_else(|| "transform element styles are missing".to_owned())?;
    let has_transform = ["transform", "translate", "rotate", "scale"]
        .into_iter()
        .any(|property| {
            qicut_page_css_value(declarations, property)
                .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
        });
    if !has_transform {
        return Ok(());
    }
    let (transform_x, transform_y, transform_width, transform_height) =
        qicut_page_resolve_layout_box(
            node_index,
            nodes,
            css_node_styles,
            viewport,
            None,
            Some(font_database),
        )
        .ok_or_else(|| "static transform box could not be resolved".to_owned())?;
    let transform = qicut_parse_static_css_transform(
        declarations,
        viewport,
        (transform_width, transform_height),
    )
    .map_err(|(_, message)| message)?;
    if (transform.scale_x - transform.scale_y).abs() > 0.000_001 {
        return Err("non-uniform ancestor scale is not representable".to_owned());
    }
    if visual.transform_3d.translate_z_px.abs() > f64::EPSILON
        || visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON
        || visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON
    {
        return Err("a 3D child transform cannot be combined with a 2D ancestor".to_owned());
    }
    let origin = qicut_parse_css_transform_origin(
        qicut_page_css_value(declarations, "transform-origin").unwrap_or("50% 50%"),
        (transform_width, transform_height),
        viewport,
    )?;
    let width = visual.width_px.unwrap_or(viewport.0);
    let height = visual.height_px.unwrap_or(viewport.1);
    let center_x = visual.x_px + f64::from(width) / 2.0;
    let center_y = visual.y_px + f64::from(height) / 2.0;
    let origin_x = transform_x + origin.0;
    let origin_y = transform_y + origin.1;
    let delta_x = center_x - origin_x;
    let delta_y = center_y - origin_y;
    let scale = transform.scale_x;
    let radians = transform.rotation_deg.to_radians();
    let (sin, cos) = radians.sin_cos();
    let transformed_center_x =
        origin_x + transform.translate_x_px + scale * (cos * delta_x - sin * delta_y);
    let transformed_center_y =
        origin_y + transform.translate_y_px + scale * (sin * delta_x + cos * delta_y);
    let transformed_width = (f64::from(width) * scale).round();
    let transformed_height = (f64::from(height) * scale).round();
    if !transformed_center_x.is_finite()
        || !transformed_center_y.is_finite()
        || transformed_center_x.abs() > 65_536.0
        || transformed_center_y.abs() > 65_536.0
        || !(1.0..=16_384.0).contains(&transformed_width)
        || !(1.0..=16_384.0).contains(&transformed_height)
    {
        return Err("static transform exceeds native geometry bounds".to_owned());
    }
    let transformed_width = transformed_width as u32;
    let transformed_height = transformed_height as u32;
    visual.x_px = transformed_center_x - f64::from(transformed_width) / 2.0;
    visual.y_px = transformed_center_y - f64::from(transformed_height) / 2.0;
    visual.width_px = Some(transformed_width);
    visual.height_px = Some(transformed_height);
    visual.rotation_deg += transform.rotation_deg;
    visual.anchor.x_offset_px *= scale;
    visual.anchor.y_offset_px *= scale;
    Ok(())
}

fn qicut_page_layout_node_context(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
) -> String {
    let Some(node) = nodes.get(node_index) else {
        return "unknown page node".to_owned();
    };
    let identifier = node
        .element
        .attrs
        .get("id")
        .map(|value| value.chars().take(64).collect::<String>());
    let classes = node
        .element
        .attrs
        .get("class")
        .map(|value| value.chars().take(96).collect::<String>());
    let parent = node
        .parent
        .and_then(|parent_index| nodes.get(parent_index).zip(styles.get(parent_index)))
        .map(|(parent, style)| {
            format!(
                " parent=<{} display={}",
                parent.element.tag,
                qicut_page_css_value(style, "display").unwrap_or("default")
            )
        })
        .unwrap_or_default();
    format!(
        "page node <{}>{}{}{}",
        node.element.tag,
        identifier.map_or(String::new(), |value| format!(" id={value:?}")),
        classes.map_or(String::new(), |value| format!(" class={value:?}")),
        parent,
    )
}

fn qicut_page_ancestor_effect_is_active(property: &str, default: &str, value: &str) -> bool {
    if value.trim().eq_ignore_ascii_case(default) {
        return false;
    }
    match property {
        "opacity" => value.trim().parse::<f64>().map_or(true, |opacity| {
            !opacity.is_finite() || (opacity - 1.0).abs() > f64::EPSILON
        }),
        "transform" => qicut_parse_css_transform(value, (1920, 1080)).map_or(true, |transform| {
            transform.translate_x_px.abs() > f64::EPSILON
                || transform.translate_y_px.abs() > f64::EPSILON
                || (transform.scale_x - 1.0).abs() > f64::EPSILON
                || (transform.scale_y - 1.0).abs() > f64::EPSILON
                || transform.rotation_deg.abs() > f64::EPSILON
        }),
        "translate" => qicut_parse_css_translate(value, (1920, 1080)).map_or(true, |translate| {
            translate.0.abs() > f64::EPSILON || translate.1.abs() > f64::EPSILON || translate.2 != 0
        }),
        "scale" => {
            let values = qicut_page_css_space_tokens(value);
            values.is_empty()
                || values.len() > 3
                || values.iter().any(|value| {
                    value
                        .parse::<f64>()
                        .map_or(true, |scale| (scale - 1.0).abs() > f64::EPSILON)
                })
        }
        "rotate" => qicut_parse_css_angle(value).map_or(true, |angle| angle.abs() > f64::EPSILON),
        _ => true,
    }
}

fn qicut_page_color_is_valid(color: &str) -> bool {
    qicut_page_color_to_native(color).is_some()
}

fn qicut_page_color_to_native(color: &str) -> Option<String> {
    qicut_page_color_to_native_with_depth(color, 0)
}

fn qicut_page_color_to_native_with_depth(color: &str, depth: usize) -> Option<String> {
    let color = color.trim();
    if color
        .get(.."color-mix".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("color-mix"))
    {
        return qicut_page_color_mix_to_native(color, depth);
    }
    if let Some(hex) = color.strip_prefix('#') {
        return (matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| color.to_owned());
    }
    if !color.is_empty()
        && color.len() <= 32
        && color.bytes().all(|byte| byte.is_ascii_alphabetic())
    {
        return Some(color.to_owned());
    }
    qicut_openfilm_shadow::qicut_css_function_color_to_hex(color)
}

fn qicut_page_color_mix_to_native(value: &str, depth: usize) -> Option<String> {
    const MAX_NESTING: usize = 8;
    if depth >= MAX_NESTING {
        return None;
    }
    let open = value.find('(')?;
    if !value[..open].trim().eq_ignore_ascii_case("color-mix") {
        return None;
    }
    let arguments = value.get(open + 1..)?.strip_suffix(')')?;
    let arguments = qicut_split_page_css_commas(arguments);
    if arguments.len() != 3 {
        return None;
    }
    let linear_srgb = if arguments[0].trim().eq_ignore_ascii_case("in srgb") {
        false
    } else if arguments[0].trim().eq_ignore_ascii_case("in srgb-linear") {
        true
    } else {
        return None;
    };
    let (left_value, left_percent) = qicut_page_color_mix_component(arguments[1])?;
    let (right_value, right_percent) = qicut_page_color_mix_component(arguments[2])?;
    let (left_percent, right_percent) = match (left_percent, right_percent) {
        (None, None) => (50.0, 50.0),
        (Some(left), None) => (left, 100.0 - left),
        (None, Some(right)) => (100.0 - right, right),
        (Some(left), Some(right)) => (left, right),
    };
    let total_percent = left_percent + right_percent;
    if !total_percent.is_finite() || total_percent <= 0.0 {
        return None;
    }
    let left = qicut_page_color_to_native_with_depth(left_value, depth + 1)?;
    let right = qicut_page_color_to_native_with_depth(right_value, depth + 1)?;
    let interpolation_amount = right_percent / total_percent;
    let mixed = if linear_srgb {
        qicut_interpolate_css_color_in_srgb_linear(&left, &right, interpolation_amount)?
    } else {
        qicut_interpolate_css_color(&left, &right, interpolation_amount)?
    };
    let mut rgba = qicut_css_color_rgba(&mixed)?;
    if total_percent < 100.0 {
        rgba[3] = (f64::from(rgba[3]) * total_percent / 100.0)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    Some(if rgba[3] == u8::MAX {
        format!("#{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2])
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            rgba[0], rgba[1], rgba[2], rgba[3]
        )
    })
}

fn qicut_page_color_mix_component(value: &str) -> Option<(&str, Option<f64>)> {
    let tokens = qicut_css_whitespace_tokens(value.trim());
    match tokens.as_slice() {
        [color] => Some((color, None)),
        [color, percentage] => {
            let percentage = percentage.strip_suffix('%')?.parse::<f64>().ok()?;
            (percentage.is_finite() && (0.0..=100.0).contains(&percentage))
                .then_some((*color, Some(percentage)))
        }
        _ => None,
    }
}

fn qicut_page_text_fill_color_is_supported(value: &str) -> bool {
    ["currentcolor", "initial", "unset", "revert", "revert-layer"]
        .iter()
        .any(|keyword| value.trim().eq_ignore_ascii_case(keyword))
        || qicut_page_color_is_valid(value)
}

fn qicut_page_text_gradient_is_supported(declarations: &[(String, String)]) -> bool {
    qicut_page_text_gradient_is_supported_with_geometry(declarations, None)
}

fn qicut_page_text_gradient_fill(
    declarations: &[(String, String)],
) -> Option<QiCutTextGradientFill> {
    if !qicut_page_text_gradient_is_supported(declarations) {
        return None;
    }
    ["background-image", "background"]
        .into_iter()
        .filter_map(|property| {
            qicut_page_css_value(declarations, property).map(|value| (property, value))
        })
        .find_map(|(property, value)| {
            qicut_page_parse_background_gradient_with_geometry(
                value,
                declarations,
                property == "background",
                None,
            )
            .ok()
        })
}

fn qicut_page_text_gradient_is_supported_with_geometry(
    declarations: &[(String, String)],
    geometry: Option<QiCutOpenFilmGradientParseGeometry>,
) -> bool {
    let clips_text = ["background-clip", "-webkit-background-clip"]
        .into_iter()
        .any(|property| {
            qicut_page_css_value(declarations, property)
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("text"))
        });
    clips_text
        && ["background-image", "background"]
            .into_iter()
            .filter_map(|property| {
                qicut_page_css_value(declarations, property).map(|value| (property, value))
            })
            .find(|(_, value)| {
                let value = value.to_ascii_lowercase();
                value.contains("linear-gradient(")
                    || value.contains("radial-gradient(")
                    || value.contains("conic-gradient(")
            })
            .and_then(|(property, value)| {
                qicut_page_parse_background_gradient_with_geometry(
                    value,
                    declarations,
                    property == "background",
                    geometry,
                )
                .ok()
            })
            .is_some()
}

fn qicut_page_standalone_gradient_geometry_is_supported(
    declarations: &[(String, String)],
    background_layer_index: Option<usize>,
) -> bool {
    if qicut_page_text_gradient_is_supported(declarations) {
        return false;
    }
    let (paints, unsupported) = qicut_page_background_paints(declarations, false);
    unsupported.is_none()
        && background_layer_index.map_or_else(
            || {
                paints
                    .iter()
                    .any(|paint| matches!(paint, QiCutOpenFilmPageBackgroundPaint::Gradient { .. }))
            },
            |layer_index| {
                paints.iter().any(|paint| {
                    matches!(
                        paint,
                        QiCutOpenFilmPageBackgroundPaint::Gradient {
                            css_layer_index,
                            ..
                        } if *css_layer_index == layer_index
                    )
                })
            },
        )
}

fn qicut_resolve_css_gradient_animation_property(
    property: QiCutAnimatedProperty,
    declarations: &[(String, String)],
    background_layer_index: Option<usize>,
) -> Option<QiCutAnimatedProperty> {
    let image_layer =
        qicut_static_page_background_image_sources(declarations).is_some_and(|sources| {
            background_layer_index.is_none_or(|layer_index| {
                sources
                    .iter()
                    .any(|(css_index, _)| *css_index == layer_index)
            })
        });
    let text_gradient = qicut_page_text_gradient_is_supported(declarations);
    let standalone_gradient = !text_gradient
        && qicut_page_standalone_gradient_geometry_is_supported(
            declarations,
            background_layer_index,
        );
    Some(match property {
        QiCutAnimatedProperty::BackgroundGradientPosition
            if image_layer
                && qicut_page_background_image_position_animation_is_supported(
                    declarations,
                    background_layer_index,
                ) =>
        {
            QiCutAnimatedProperty::BackgroundImagePosition
        }
        QiCutAnimatedProperty::BackgroundGradientSize if image_layer => {
            if !qicut_page_background_image_size_animation_is_supported(
                declarations,
                background_layer_index,
            ) {
                return None;
            }
            QiCutAnimatedProperty::BackgroundImageSize
        }
        QiCutAnimatedProperty::BackgroundGradientPosition if text_gradient => {
            QiCutAnimatedProperty::TextGradientPosition
        }
        QiCutAnimatedProperty::BackgroundGradientSize if text_gradient => {
            QiCutAnimatedProperty::TextGradientSize
        }
        QiCutAnimatedProperty::BackgroundGradientPosition if standalone_gradient => {
            QiCutAnimatedProperty::BackgroundGradientPosition
        }
        QiCutAnimatedProperty::BackgroundGradientSize if standalone_gradient => {
            QiCutAnimatedProperty::BackgroundGradientSize
        }
        _ => return None,
    })
}

fn qicut_page_background_image_size_animation_is_supported(
    declarations: &[(String, String)],
    layer_index: Option<usize>,
) -> bool {
    let Some(image_sources) = qicut_static_page_background_image_sources(declarations) else {
        return false;
    };
    if image_sources.is_empty() || image_sources.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS
    {
        return false;
    }
    let layer_supports_animation = |css_layer_index| {
        let layer_declarations =
            qicut_page_background_layer_declarations(declarations, css_layer_index);
        let Some(size) = qicut_page_css_value(&layer_declarations, "background-size") else {
            return false;
        };
        let tokens = qicut_page_css_space_tokens(size);
        tokens.len() == 2
            && tokens[0].trim().eq_ignore_ascii_case("100%")
            && tokens[1].trim().eq_ignore_ascii_case("100%")
    };
    match layer_index {
        Some(index) => {
            image_sources
                .iter()
                .any(|(css_index, _)| *css_index == index)
                && layer_supports_animation(index)
        }
        None => image_sources
            .iter()
            .all(|(css_index, _)| layer_supports_animation(*css_index)),
    }
}

fn qicut_page_background_image_position_animation_is_supported(
    declarations: &[(String, String)],
    layer_index: Option<usize>,
) -> bool {
    let Some(image_sources) = qicut_static_page_background_image_sources(declarations) else {
        return false;
    };
    if image_sources.is_empty() || image_sources.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS
    {
        return false;
    }
    if let Some(layer_index) = layer_index {
        if !image_sources
            .iter()
            .any(|(css_index, _)| *css_index == layer_index)
        {
            return false;
        }
        let layer_declarations =
            qicut_page_background_layer_declarations(declarations, layer_index);
        return qicut_page_css_value(&layer_declarations, "background-position")
            .map(qicut_page_parse_background_position)
            .unwrap_or(Some((0.0, 0.0)))
            .is_some();
    }

    let mut positions = image_sources.iter().map(|(layer_index, _)| {
        let layer_declarations =
            qicut_page_background_layer_declarations(declarations, *layer_index);
        qicut_page_css_value(&layer_declarations, "background-position")
            .map(qicut_page_parse_background_position)
            .unwrap_or(Some((0.0, 0.0)))
    });
    let Some(Some((first_x, first_y))) = positions.next() else {
        return false;
    };
    positions.all(|position| {
        position.is_some_and(|(x, y)| {
            (x - first_x).abs() <= f64::EPSILON && (y - first_y).abs() <= f64::EPSILON
        })
    })
}

fn qicut_resolve_page_text_fills(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    declarations: &[(String, String)],
    box_dimensions_px: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<(Option<String>, Option<QiCutTextGradientFill>), String> {
    let value = qicut_page_inherited_css_value(
        node_index,
        nodes,
        css_node_styles,
        declarations,
        "-webkit-text-fill-color",
    );
    let fill = value.as_deref().and_then(|value| {
        (!["currentcolor", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|keyword| value.eq_ignore_ascii_case(keyword)))
        .then(|| qicut_page_color_to_native(value))
        .flatten()
    });
    if value.is_some() && fill.is_none() {
        let value = value.as_deref().unwrap_or_default();
        if !["currentcolor", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|keyword| value.eq_ignore_ascii_case(keyword))
        {
            return Err(
                "solid text fill must be a supported CSS name, hexadecimal, rgb(), rgba(), hsl(), or hsla() color".to_owned(),
            );
        }
    }
    let inherited_color =
        qicut_page_inherited_css_value(node_index, nodes, css_node_styles, declarations, "color")
            .and_then(|color| qicut_page_color_to_native(&color));
    let fill_is_transparent = fill
        .as_deref()
        .or(inherited_color.as_deref())
        .is_some_and(qicut_page_color_is_transparent);
    let clips_text = ["background-clip", "-webkit-background-clip"]
        .into_iter()
        .any(|property| {
            qicut_page_css_value(declarations, property)
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("text"))
        });
    let gradient_background = ["background-image", "background"]
        .into_iter()
        .filter_map(|property| {
            qicut_page_css_value(declarations, property).map(|value| (property, value))
        })
        .find(|(_, value)| {
            let value = value.to_ascii_lowercase();
            value.contains("linear-gradient(") || value.contains("radial-gradient(")
        });
    if fill_is_transparent && (clips_text || gradient_background.is_some()) {
        if !clips_text {
            return Err(
                "a CSS text gradient requires background-clip:text or -webkit-background-clip:text"
                    .to_owned(),
            );
        }
        let geometry = qicut_page_gradient_parse_geometry(
            declarations,
            box_dimensions_px,
            viewport_dimensions,
        );
        let gradient = gradient_background
            .and_then(|(property, value)| {
                qicut_page_parse_background_gradient_with_geometry(
                    value,
                    declarations,
                    property == "background",
                    geometry,
                )
                .ok()
            })
            .ok_or_else(|| {
                "text fill supports one bounded linear/repeating-linear or percentage-centered circle/ellipse radial/repeating-radial gradient with optional percentage ellipse radii, or conic/repeating-conic gradient with bounded percentage or keyword centers, 2–16 ordered alpha-aware color stops, in-range stop positions, percentage background size, and percentage or keyword position".to_owned()
            })?;
        return Ok((None, Some(gradient)));
    }
    Ok((fill, None))
}

fn qicut_page_color_is_transparent(color: &str) -> bool {
    color.eq_ignore_ascii_case("transparent")
        || color.strip_prefix('#').is_some_and(|hex| match hex.len() {
            4 => hex.ends_with('0'),
            8 => hex.ends_with("00"),
            _ => false,
        })
}

fn qicut_page_color_has_opaque_alpha(color: &str) -> bool {
    match color.strip_prefix('#') {
        Some(hex) if hex.len() == 4 => matches!(hex.as_bytes().get(3), Some(b'F' | b'f')),
        Some(hex) if hex.len() == 8 => hex[6..].eq_ignore_ascii_case("FF"),
        _ => !qicut_page_color_is_transparent(color),
    }
}

fn qicut_parse_page_text_gradient(value: &str) -> Option<QiCutTextGradientFill> {
    qicut_parse_page_text_gradient_with_background_suffix(value, false, None)
}

fn qicut_parse_page_text_gradient_with_background_suffix(
    value: &str,
    allow_background_suffix: bool,
    geometry: Option<QiCutOpenFilmGradientParseGeometry>,
) -> Option<QiCutTextGradientFill> {
    let body = value.trim();
    let open = body.find('(')?;
    let (kind, repeating) = match body[..open].trim().to_ascii_lowercase().as_str() {
        "linear-gradient" => (QiCutTextGradientKind::Linear, false),
        "repeating-linear-gradient" => (QiCutTextGradientKind::Linear, true),
        "radial-gradient" => (QiCutTextGradientKind::Radial, false),
        "repeating-radial-gradient" => (QiCutTextGradientKind::Radial, true),
        "conic-gradient" => (QiCutTextGradientKind::Conic, false),
        "repeating-conic-gradient" => (QiCutTextGradientKind::Conic, true),
        _ => return None,
    };
    let bytes = body.as_bytes();
    let mut depth = 0_u32;
    let mut close = None;
    for (index, byte) in bytes.iter().enumerate().skip(open) {
        match byte {
            b'(' => depth = depth.saturating_add(1),
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let suffix = body.get(close + 1..)?.trim();
    if (!allow_background_suffix && !suffix.is_empty())
        || (allow_background_suffix && !qicut_page_gradient_background_suffix_is_supported(suffix))
    {
        return None;
    }
    let arguments = qicut_split_page_css_commas(body.get(open + 1..close)?);
    if !(2..=17).contains(&arguments.len()) {
        return None;
    }
    let mut angle_deg = if kind == QiCutTextGradientKind::Conic {
        0.0
    } else {
        180.0
    };
    let mut conic_center_x_percent = 50.0;
    let mut conic_center_y_percent = 50.0;
    let mut radial_shape = QiCutTextGradientRadialShape::Ellipse;
    let mut radial_radius_percent = None;
    let mut first_stop = 0;
    match kind {
        QiCutTextGradientKind::Linear => {
            if let Some(direction) = arguments
                .first()
                .and_then(|argument| qicut_parse_page_gradient_direction(argument))
            {
                angle_deg = direction;
                first_stop = 1;
            }
        }
        QiCutTextGradientKind::Radial => {
            if let Some(prelude) = arguments.first() {
                if let Some(prelude) = qicut_parse_page_radial_gradient_prelude(prelude) {
                    radial_shape = prelude.shape;
                    conic_center_x_percent = prelude.center_x_percent;
                    conic_center_y_percent = prelude.center_y_percent;
                    radial_radius_percent = prelude.radius_percent;
                    first_stop = 1;
                } else {
                    let is_color = qicut_page_color_to_native(prelude)
                        .is_some_and(|color| qicut_page_gradient_color_is_supported(&color));
                    if !is_color {
                        return None;
                    }
                }
            }
        }
        QiCutTextGradientKind::Conic => {
            if let Some(prelude) = arguments.first() {
                if let Some((angle, center_x, center_y)) =
                    qicut_parse_page_conic_gradient_prelude(prelude)
                {
                    angle_deg = angle;
                    conic_center_x_percent = center_x;
                    conic_center_y_percent = center_y;
                    first_stop = 1;
                } else {
                    let is_color = qicut_page_color_to_native(prelude)
                        .is_some_and(|color| qicut_page_gradient_color_is_supported(&color));
                    if !is_color {
                        return None;
                    }
                }
            }
        }
    }
    let stop_length_reference_px = geometry.and_then(|geometry| {
        let width = f64::from(geometry.box_dimensions_px.0) * geometry.size_percent.0 / 100.0;
        let height = f64::from(geometry.box_dimensions_px.1) * geometry.size_percent.1 / 100.0;
        let reference = match kind {
            QiCutTextGradientKind::Linear => {
                angle_deg.to_radians().sin().abs() * width
                    + angle_deg.to_radians().cos().abs() * height
            }
            QiCutTextGradientKind::Radial
                if radial_shape == QiCutTextGradientRadialShape::Circle =>
            {
                let center_x = width * conic_center_x_percent / 100.0;
                let center_y = height * conic_center_y_percent / 100.0;
                let farthest_x = center_x.abs().max((width - center_x).abs());
                let farthest_y = center_y.abs().max((height - center_y).abs());
                (farthest_x * farthest_x + farthest_y * farthest_y).sqrt()
            }
            QiCutTextGradientKind::Radial | QiCutTextGradientKind::Conic => return None,
        };
        (reference.is_finite() && reference > 0.0).then_some(reference)
    });
    let raw_stops = arguments.get(first_stop..)?;
    if !(2..=16).contains(&raw_stops.len()) {
        return None;
    }
    let mut stops = Vec::with_capacity(raw_stops.len());
    for argument in raw_stops {
        let tokens = qicut_css_whitespace_tokens(argument);
        if !(1..=3).contains(&tokens.len()) {
            return None;
        }
        let color = qicut_page_color_to_native(tokens[0])?;
        if !qicut_page_gradient_color_is_supported(&color) {
            return None;
        }
        let first_offset = match tokens.get(1) {
            Some(position) => Some(qicut_parse_page_gradient_stop_position(
                position,
                kind,
                stop_length_reference_px,
                geometry.map(|geometry| geometry.viewport_dimensions),
            )?),
            None => None,
        };
        let second_offset = match tokens.get(2) {
            Some(position) => Some(qicut_parse_page_gradient_stop_position(
                position,
                kind,
                stop_length_reference_px,
                geometry.map(|geometry| geometry.viewport_dimensions),
            )?),
            None => None,
        };
        if second_offset.is_some_and(|second| first_offset.is_none_or(|first| first > second)) {
            return None;
        }
        stops.push((color.clone(), first_offset));
        if let Some(second_offset) = second_offset {
            stops.push((color, Some(second_offset)));
        }
        if stops.len() > 16 {
            return None;
        }
    }
    if stops.first()?.1.is_none() {
        stops[0].1 = Some(0.0);
    }
    if stops.last()?.1.is_none() {
        stops.last_mut()?.1 = Some(1.0);
    }
    let mut index = 0;
    while index < stops.len() {
        if stops[index].1.is_some() {
            index += 1;
            continue;
        }
        let start = index - 1;
        let end = (index + 1..stops.len()).find(|candidate| stops[*candidate].1.is_some())?;
        let low = stops[start].1?;
        let high = stops[end].1?;
        for (offset_index, stop_index) in (index..end).enumerate() {
            stops[stop_index].1 =
                Some(low + (high - low) * (offset_index + 1) as f64 / (end - start) as f64);
        }
        index = end;
    }
    let mut stops = stops
        .into_iter()
        .map(|(color, offset)| {
            Some(QiCutTextGradientStop {
                offset: offset?,
                color,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    for pair in stops.windows(2) {
        if pair[0].offset > pair[1].offset {
            return None;
        }
    }
    if repeating && stops.last()?.offset <= stops.first()?.offset {
        return None;
    }
    Some(QiCutTextGradientFill {
        kind,
        radial_shape,
        radial_radius_x_percent: radial_radius_percent.map(|radii| radii.0),
        radial_radius_y_percent: radial_radius_percent.map(|radii| radii.1),
        repeating,
        angle_deg: angle_deg.rem_euclid(360.0),
        size_width_percent: 100.0,
        size_height_percent: 100.0,
        position_x_percent: 0.0,
        position_y_percent: 0.0,
        center_x_percent: conic_center_x_percent,
        center_y_percent: conic_center_y_percent,
        stops: std::mem::take(&mut stops),
    })
}

fn qicut_page_gradient_background_suffix_is_supported(suffix: &str) -> bool {
    qicut_page_css_space_tokens(suffix).iter().all(|token| {
        matches!(
            token.to_ascii_lowercase().as_str(),
            "no-repeat" | "repeat" | "repeat-x" | "repeat-y" | "scroll" | "fixed" | "local"
        )
    })
}

struct QiCutPageRadialGradientPrelude {
    shape: QiCutTextGradientRadialShape,
    center_x_percent: f64,
    center_y_percent: f64,
    radius_percent: Option<(f64, f64)>,
}

fn qicut_parse_page_radial_gradient_prelude(value: &str) -> Option<QiCutPageRadialGradientPrelude> {
    let tokens = qicut_page_css_space_tokens(value);
    if tokens.is_empty() {
        return None;
    }
    let at_index = tokens
        .iter()
        .position(|token| token.eq_ignore_ascii_case("at"));
    let shape_tokens = &tokens[..at_index.unwrap_or(tokens.len())];
    let position_tokens = at_index.map(|index| &tokens[index + 1..]);

    let (shape, size_tokens) = match shape_tokens.first().map(|token| token.to_ascii_lowercase()) {
        Some(token) if token == "circle" => {
            (QiCutTextGradientRadialShape::Circle, &shape_tokens[1..])
        }
        Some(token) if token == "ellipse" => {
            (QiCutTextGradientRadialShape::Ellipse, &shape_tokens[1..])
        }
        _ => (QiCutTextGradientRadialShape::Ellipse, shape_tokens),
    };

    let radius_percent = match size_tokens {
        [] => None,
        [keyword] if keyword.eq_ignore_ascii_case("farthest-corner") => None,
        [radius_x, radius_y] if shape == QiCutTextGradientRadialShape::Ellipse => {
            let parse_radius = |value: &str| {
                let percent = value.strip_suffix('%')?.trim().parse::<f64>().ok()?;
                (percent.is_finite() && (0.01..=10_000.0).contains(&percent)).then_some(percent)
            };
            Some((parse_radius(radius_x)?, parse_radius(radius_y)?))
        }
        _ => return None,
    };

    let (center_x_percent, center_y_percent) = match position_tokens {
        None => (50.0, 50.0),
        Some([]) => return None,
        Some(position) => qicut_page_parse_background_position(&position.join(" "))?,
    };
    Some(QiCutPageRadialGradientPrelude {
        shape,
        center_x_percent,
        center_y_percent,
        radius_percent,
    })
}

fn qicut_parse_page_conic_gradient_prelude(value: &str) -> Option<(f64, f64, f64)> {
    let tokens = qicut_page_css_space_tokens(value);
    let mut cursor = 0;
    let mut angle = 0.0;
    let mut center = (50.0, 50.0);
    if tokens
        .first()
        .is_some_and(|token| token.eq_ignore_ascii_case("from"))
    {
        angle = qicut_parse_page_css_angle(tokens.get(1)?)?;
        cursor = 2;
    }
    if tokens
        .get(cursor)
        .is_some_and(|token| token.eq_ignore_ascii_case("at"))
    {
        let (parsed_center, next_cursor) = qicut_parse_page_conic_center_position(&tokens, cursor)?;
        center = parsed_center;
        cursor = next_cursor;
    }
    if tokens
        .get(cursor)
        .is_some_and(|token| token.eq_ignore_ascii_case("from"))
    {
        angle = qicut_parse_page_css_angle(tokens.get(cursor + 1)?)?;
        cursor += 2;
    }
    (cursor == tokens.len()).then_some((angle.rem_euclid(360.0), center.0, center.1))
}

fn qicut_parse_page_conic_center_position(
    tokens: &[&str],
    start: usize,
) -> Option<((f64, f64), usize)> {
    let mut cursor = start + 1;
    let position_start = cursor;
    while cursor < tokens.len()
        && !tokens[cursor].eq_ignore_ascii_case("from")
        && !tokens[cursor].eq_ignore_ascii_case("at")
    {
        cursor += 1;
    }
    let position_tokens = &tokens[position_start..cursor];
    if !(1..=2).contains(&position_tokens.len()) {
        return None;
    }
    let component = |value: &str, horizontal: bool| -> Option<f64> {
        let keyword = value.to_ascii_lowercase();
        match keyword.as_str() {
            "left" if horizontal => Some(0.0),
            "right" if horizontal => Some(100.0),
            "top" if !horizontal => Some(0.0),
            "bottom" if !horizontal => Some(100.0),
            "center" => Some(50.0),
            _ => {
                let percent = value.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
                (percent.is_finite() && (-10_000.0..=10_000.0).contains(&percent))
                    .then_some(percent)
            }
        }
    };
    let center = match position_tokens {
        [one] if matches!(one.to_ascii_lowercase().as_str(), "top" | "bottom") => {
            (50.0, component(one, false)?)
        }
        [one] => (component(one, true)?, 50.0),
        [first, second]
            if matches!(first.to_ascii_lowercase().as_str(), "top" | "bottom")
                && !matches!(second.to_ascii_lowercase().as_str(), "top" | "bottom") =>
        {
            (component(second, true)?, component(first, false)?)
        }
        [first, second] if matches!(second.to_ascii_lowercase().as_str(), "left" | "right") => {
            (component(second, true)?, component(first, false)?)
        }
        [first, second] => (component(first, true)?, component(second, false)?),
        _ => return None,
    };
    Some((center, cursor))
}

fn qicut_parse_page_css_angle(value: &str) -> Option<f64> {
    if value.trim().parse::<f64>().ok() == Some(0.0) {
        return Some(0.0);
    }
    let value = value.trim().to_ascii_lowercase();
    let (number, scale) = if let Some(value) = value.strip_suffix("deg") {
        (value, 1.0)
    } else if let Some(value) = value.strip_suffix("turn") {
        (value, 360.0)
    } else if let Some(value) = value.strip_suffix("grad") {
        (value, 0.9)
    } else {
        (value.strip_suffix("rad")?, 180.0 / std::f64::consts::PI)
    };
    let angle = number.trim().parse::<f64>().ok()? * scale;
    (angle.is_finite() && angle.abs() <= 360_000.0).then_some(angle)
}

fn qicut_parse_page_gradient_stop_position(
    value: &str,
    kind: QiCutTextGradientKind,
    length_reference_px: Option<f64>,
    viewport_dimensions: Option<(u32, u32)>,
) -> Option<f64> {
    if kind == QiCutTextGradientKind::Conic {
        let position = if let Some(percentage) = value.strip_suffix('%') {
            let percentage = percentage.trim().parse::<f64>().ok()?;
            (percentage.is_finite() && (0.0..=100.0).contains(&percentage))
                .then_some(percentage / 100.0)?
        } else {
            qicut_parse_page_css_angle(value)? / 360.0
        };
        return (0.0..=1.0).contains(&position).then_some(position);
    }
    if value.trim().parse::<f64>().ok() == Some(0.0) {
        return Some(0.0);
    }
    if let Some(percentage) = value.trim().strip_suffix('%') {
        let percentage = percentage.trim().parse::<f64>().ok()?;
        return (percentage.is_finite() && (0.0..=100.0).contains(&percentage))
            .then_some(percentage / 100.0);
    }
    let reference = length_reference_px?;
    let viewport = viewport_dimensions?;
    let length_px = qicut_parse_page_gradient_stop_length_px(value, viewport)?;
    (length_px.is_finite() && (0.0..=reference).contains(&length_px))
        .then_some(length_px / reference)
}

fn qicut_parse_page_gradient_stop_length_px(
    value: &str,
    viewport_dimensions: (u32, u32),
) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    let (number, scale) = if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("vmin") {
        (
            number,
            f64::from(viewport_dimensions.0.min(viewport_dimensions.1)) / 100.0,
        )
    } else if let Some(number) = value.strip_suffix("vmax") {
        (
            number,
            f64::from(viewport_dimensions.0.max(viewport_dimensions.1)) / 100.0,
        )
    } else if let Some(number) = value.strip_suffix("vw") {
        (number, f64::from(viewport_dimensions.0) / 100.0)
    } else if let Some(number) = value.strip_suffix("vh") {
        (number, f64::from(viewport_dimensions.1) / 100.0)
    } else if let Some(number) = value.strip_suffix("in") {
        (number, 96.0)
    } else if let Some(number) = value.strip_suffix("cm") {
        (number, 96.0 / 2.54)
    } else if let Some(number) = value.strip_suffix("mm") {
        (number, 96.0 / 25.4)
    } else if let Some(number) = value.strip_suffix("pt") {
        (number, 96.0 / 72.0)
    } else {
        (value.strip_suffix("pc")?, 16.0)
    };
    let length = number.trim().parse::<f64>().ok()? * scale;
    (length.is_finite() && length >= 0.0).then_some(length)
}

fn qicut_page_parse_background_gradient_with_geometry(
    value: &str,
    declarations: &[(String, String)],
    is_background_shorthand: bool,
    geometry: Option<QiCutOpenFilmGradientParseGeometry>,
) -> Result<QiCutTextGradientFill, String> {
    let mut gradient = qicut_parse_page_text_gradient_with_background_suffix(
        value,
        is_background_shorthand,
        geometry,
    )
    .ok_or_else(|| {
        "background gradient syntax is outside the supported bounded subset".to_owned()
    })?;
    qicut_page_apply_gradient_background_geometry(&mut gradient, declarations)?;
    Ok(gradient)
}

fn qicut_page_gradient_parse_geometry(
    declarations: &[(String, String)],
    box_dimensions_px: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Option<QiCutOpenFilmGradientParseGeometry> {
    let size_percent = if let Some(size) = qicut_page_css_value(declarations, "background-size") {
        let tokens = qicut_page_css_space_tokens(size);
        if !(1..=2).contains(&tokens.len()) {
            return None;
        }
        let width = qicut_page_parse_background_size_component(tokens[0])?;
        let height = tokens.get(1).map_or(Some(100.0), |value| {
            qicut_page_parse_background_size_component(value)
        })?;
        (width, height)
    } else {
        (100.0, 100.0)
    };
    Some(QiCutOpenFilmGradientParseGeometry {
        box_dimensions_px: (box_dimensions_px.0.max(1), box_dimensions_px.1.max(1)),
        viewport_dimensions: (viewport_dimensions.0.max(1), viewport_dimensions.1.max(1)),
        size_percent,
    })
}

fn qicut_page_apply_gradient_background_geometry(
    gradient: &mut QiCutTextGradientFill,
    declarations: &[(String, String)],
) -> Result<(), String> {
    if let Some(size) = qicut_page_css_value(declarations, "background-size") {
        let tokens = qicut_page_css_space_tokens(size);
        if !(1..=2).contains(&tokens.len()) {
            return Err(
                "background-size supports one or two percentage or auto dimensions".to_owned(),
            );
        }
        let width = qicut_page_parse_background_size_component(tokens[0]).ok_or_else(|| {
            "background-size width must be auto or a percentage from 0.01% to 10000%".to_owned()
        })?;
        let height = match tokens.get(1) {
            Some(value) => qicut_page_parse_background_size_component(value).ok_or_else(|| {
                "background-size height must be auto or a percentage from 0.01% to 10000%"
                    .to_owned()
            })?,
            None => 100.0,
        };
        gradient.size_width_percent = width;
        gradient.size_height_percent = height;
    }
    if let Some(position) = qicut_page_css_value(declarations, "background-position") {
        let (x_percent, y_percent) = qicut_page_parse_background_position(position)
            .ok_or_else(|| "background-position supports one or two percentages, zero values, or standard position keywords".to_owned())?;
        gradient.position_x_percent = x_percent;
        gradient.position_y_percent = y_percent;
    }
    Ok(())
}

fn qicut_page_parse_background_size_component(value: &str) -> Option<f64> {
    if value.eq_ignore_ascii_case("auto") {
        return Some(100.0);
    }
    let percent = value.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
    (percent.is_finite() && (0.01..=10_000.0).contains(&percent)).then_some(percent)
}

fn qicut_page_background_size_is_supported(value: &str) -> bool {
    let tokens = qicut_page_css_space_tokens(value);
    (1..=2).contains(&tokens.len())
        && qicut_page_parse_background_size_component(tokens[0]).is_some()
        && tokens
            .get(1)
            .is_none_or(|height| qicut_page_parse_background_size_component(height).is_some())
}

fn qicut_page_background_size_list_is_supported(value: &str) -> bool {
    let values = qicut_css_split_top_level(value, ',');
    !values.is_empty()
        && values.len() <= QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS
        && values
            .iter()
            .all(|layer| qicut_page_background_size_is_supported(layer.trim()))
}

fn qicut_page_background_repeat_list_is_supported(value: &str) -> bool {
    let values = qicut_css_split_top_level(value, ',');
    !values.is_empty()
        && values.len() <= QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS
        && values
            .iter()
            .all(|layer| layer.trim().eq_ignore_ascii_case("no-repeat"))
}

fn qicut_page_parse_background_position(value: &str) -> Option<(f64, f64)> {
    let tokens = qicut_page_css_space_tokens(value);
    match tokens.as_slice() {
        [single] => {
            if single.eq_ignore_ascii_case("center") {
                Some((50.0, 50.0))
            } else if single.eq_ignore_ascii_case("left") {
                Some((0.0, 50.0))
            } else if single.eq_ignore_ascii_case("right") {
                Some((100.0, 50.0))
            } else if single.eq_ignore_ascii_case("top") {
                Some((50.0, 0.0))
            } else if single.eq_ignore_ascii_case("bottom") {
                Some((50.0, 100.0))
            } else {
                Some((
                    qicut_page_parse_background_position_component(single)?,
                    50.0,
                ))
            }
        }
        [first, second] => {
            if matches!(first.to_ascii_lowercase().as_str(), "top" | "bottom") {
                let y = qicut_page_parse_background_vertical_keyword(first)?;
                let x = qicut_page_parse_background_horizontal_component(second)?;
                Some((x, y))
            } else if matches!(second.to_ascii_lowercase().as_str(), "top" | "bottom") {
                let x = qicut_page_parse_background_horizontal_component(first)?;
                let y = qicut_page_parse_background_vertical_keyword(second)?;
                Some((x, y))
            } else if matches!(first.to_ascii_lowercase().as_str(), "left" | "right") {
                let x = qicut_page_parse_background_horizontal_keyword(first)?;
                let y = qicut_page_parse_background_vertical_component(second)?;
                Some((x, y))
            } else if matches!(second.to_ascii_lowercase().as_str(), "left" | "right") {
                let x = qicut_page_parse_background_horizontal_keyword(second)?;
                let y = qicut_page_parse_background_vertical_component(first)?;
                Some((x, y))
            } else {
                let x = qicut_page_parse_background_horizontal_component(first)?;
                let y = qicut_page_parse_background_vertical_component(second)?;
                Some((x, y))
            }
        }
        _ => None,
    }
}

fn qicut_page_background_position_list_is_supported(value: &str) -> bool {
    let values = qicut_css_split_top_level(value, ',');
    !values.is_empty()
        && values.len() <= QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS
        && values
            .iter()
            .all(|layer| qicut_page_parse_background_position(layer.trim()).is_some())
}

fn qicut_page_parse_background_horizontal_component(value: &str) -> Option<f64> {
    qicut_page_parse_background_horizontal_keyword(value)
        .or_else(|| qicut_page_parse_background_position_component(value))
}

fn qicut_page_parse_background_vertical_component(value: &str) -> Option<f64> {
    qicut_page_parse_background_vertical_keyword(value)
        .or_else(|| qicut_page_parse_background_position_component(value))
}

fn qicut_page_parse_background_position_component(value: &str) -> Option<f64> {
    if value == "0" {
        return Some(0.0);
    }
    let percent = value.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
    (percent.is_finite() && (-10_000.0..=10_000.0).contains(&percent)).then_some(percent)
}

fn qicut_page_parse_background_horizontal_keyword(value: &str) -> Option<f64> {
    match value.to_ascii_lowercase().as_str() {
        "left" => Some(0.0),
        "center" => Some(50.0),
        "right" => Some(100.0),
        _ => None,
    }
}

fn qicut_page_parse_background_vertical_keyword(value: &str) -> Option<f64> {
    match value.to_ascii_lowercase().as_str() {
        "top" => Some(0.0),
        "center" => Some(50.0),
        "bottom" => Some(100.0),
        _ => None,
    }
}

fn qicut_split_page_css_commas(value: &str) -> Vec<&str> {
    let mut arguments = Vec::new();
    let mut depth = 0_u32;
    let mut start = 0;
    for (index, character) in value.char_indices() {
        match character {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                arguments.push(value[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    arguments.push(value[start..].trim());
    arguments
}

fn qicut_parse_page_gradient_direction(value: &str) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(degrees) = value.strip_suffix("deg") {
        let degrees = degrees.trim().parse::<f64>().ok()?;
        return (degrees.is_finite() && degrees.abs() <= 36_000.0).then_some(degrees);
    }
    let direction = value.strip_prefix("to ")?;
    Some(match direction {
        "top" => 0.0,
        "right" => 90.0,
        "bottom" => 180.0,
        "left" => 270.0,
        "top right" | "right top" => 45.0,
        "bottom right" | "right bottom" => 135.0,
        "bottom left" | "left bottom" => 225.0,
        "top left" | "left top" => 315.0,
        _ => return None,
    })
}

fn qicut_page_gradient_color_is_supported(color: &str) -> bool {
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

fn qicut_page_font_family(value: &str) -> String {
    let first = value.split(',').next().unwrap_or("Times New Roman").trim();
    let first = first.trim_matches(['\'', '"']);
    if first.is_empty() || first.len() > 256 || first.chars().any(char::is_control) {
        "Times New Roman".to_owned()
    } else {
        first.to_owned()
    }
}

/// Parse text-style values with the same CSS normalization used by static OpenFilm page import.
pub fn qicut_openfilm_text_style_color(value: &str) -> Option<String> {
    qicut_page_color_to_native(value)
}

/// Resolve the first declared CSS font family using OpenFilm page-import rules.
pub fn qicut_openfilm_text_style_font_family(value: &str) -> String {
    qicut_page_font_family(value)
}

/// Parse a supported linear or radial CSS glyph fill with OpenFilm page-import rules.
pub fn qicut_openfilm_text_style_gradient(value: &str) -> Option<QiCutTextGradientFill> {
    qicut_parse_page_text_gradient(value)
}

/// Parse CSS text shadows into the native QiCut representation used by OpenFilm import.
pub fn qicut_openfilm_text_style_shadows(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    text_color: &str,
) -> Result<Vec<qicut_project::QiCutTextShadow>, String> {
    qicut_parse_page_text_shadow(value, font_size_px, viewport_dimensions)?
        .into_iter()
        .map(|mut shadow| {
            if shadow.color.eq_ignore_ascii_case("currentcolor") {
                shadow.color = text_color.to_owned();
            }
            shadow.color = qicut_page_color_to_native(&shadow.color)
                .ok_or_else(|| "text-shadow color must be a supported CSS color".to_owned())?;
            Ok(shadow)
        })
        .collect()
}

/// Parse OpenFilm text-style `--glow` drop-shadow chains into native glyph shadows.
pub fn qicut_openfilm_text_style_glow(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    text_color: &str,
) -> Result<Vec<qicut_project::QiCutEffect>, String> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }
    let tokens = qicut_css_whitespace_tokens(value);
    if tokens.is_empty() || tokens.len() > 16 {
        return Err("text glow supports one through sixteen drop-shadow layers".to_owned());
    }
    let declarations = [("color".to_owned(), text_color.to_owned())];
    tokens
        .into_iter()
        .map(|token| {
            let (name, arguments) = token
                .split_once('(')
                .ok_or_else(|| "text glow supports only CSS drop-shadow()".to_owned())?;
            if !name.trim().eq_ignore_ascii_case("drop-shadow") {
                return Err("text glow supports only CSS drop-shadow()".to_owned());
            }
            let arguments = arguments
                .strip_suffix(')')
                .ok_or_else(|| "text glow drop-shadow() is not closed".to_owned())?;
            qicut_parse_page_css_drop_shadow(
                arguments,
                &declarations,
                font_size_px,
                viewport_dimensions,
            )
        })
        .collect()
}

struct QiCutOpenFilmPageLayerLayout<'a> {
    viewport_dimensions: (u32, u32),
    text_font_size_px: f64,
    text: Option<&'a str>,
    current_color: String,
    flex_item_box: Option<(f64, f64, u32, u32)>,
    stage_dimensions: (u32, u32),
    is_pseudo_element: bool,
}

fn qicut_parse_page_layer_visual(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    layout: QiCutOpenFilmPageLayerLayout<'_>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Result<QiCutOpenFilmPageLayerVisual, String> {
    let QiCutOpenFilmPageLayerLayout {
        viewport_dimensions,
        text_font_size_px,
        text,
        current_color,
        flex_item_box,
        stage_dimensions,
        is_pseudo_element,
    } = layout;
    let border = match qicut_page_parse_border(
        declarations,
        text_font_size_px,
        viewport_dimensions,
        &current_color,
    ) {
        Ok(border) => border,
        Err(message) => {
            qicut_css_warning(diagnostics, element, "border", &message);
            None
        }
    };
    if border.is_some() {
        qicut_css_approximation_warning(
            diagnostics,
            element,
            "border",
            "edges use native SVG strokes inside the resolved layer box; CSS content-box and flex-item border sizing or unequal-width corner joins can differ",
        );
    }
    let position = qicut_page_css_value(declarations, "position");
    let (x_px, y_px, mut width_px, mut height_px) = if let Some(flex_item_box) = flex_item_box {
        flex_item_box
    } else if position
        .is_some_and(|value| matches!(value.to_ascii_lowercase().as_str(), "absolute" | "fixed"))
    {
        qicut_page_resolve_box(
            element,
            declarations,
            viewport_dimensions,
            text_font_size_px,
            text,
            stage_dimensions,
        )?
    } else {
        return Err(
            "page nodes need absolute/fixed positioning or a supported fixed-canvas flex layout"
                .to_owned(),
        );
    };
    let parsed_padding = qicut_page_padding(
        declarations,
        text_font_size_px,
        viewport_dimensions,
        viewport_dimensions.0,
    );
    let text_insets_px = if text.is_some() && !matches!(element.tag.as_str(), "img" | "svg") {
        parsed_padding.as_ref().copied().unwrap_or([0.0; 4])
    } else {
        [0.0; 4]
    };
    let transform_reference_dimensions = (width_px, height_px);
    let mut visual = QiCutLayerVisual {
        x_px,
        y_px,
        width_px: Some(width_px),
        height_px: Some(height_px),
        ..QiCutLayerVisual::default()
    };
    let css_transform_origin =
        qicut_page_css_value(declarations, "transform-origin").map(|value| {
            qicut_parse_css_transform_origin(value, (width_px, height_px), viewport_dimensions)
        });
    let transform_box_is_supported = qicut_page_css_value(declarations, "transform-box")
        .is_none_or(|value| value.trim().eq_ignore_ascii_case("border-box"));
    let mut transform_origin = (f64::from(width_px) / 2.0, f64::from(height_px) / 2.0);
    let mut transform_origin_is_supported = transform_box_is_supported;
    if !transform_box_is_supported && css_transform_origin.is_none() {
        qicut_css_warning(
            diagnostics,
            element,
            "transform-box",
            "only the border-box reference is represented",
        );
    }
    if let Some(origin) = &css_transform_origin {
        match origin {
            Ok(origin) if transform_box_is_supported => {
                transform_origin = *origin;
                visual.anchor.x_offset_px = origin.0 - f64::from(width_px) / 2.0;
                visual.anchor.y_offset_px = origin.1 - f64::from(height_px) / 2.0;
            }
            Ok(_) => {
                transform_origin_is_supported = false;
                qicut_css_warning(
                    diagnostics,
                    element,
                    "transform-box",
                    "only the border-box reference is represented",
                );
            }
            Err(message) => {
                transform_origin_is_supported = false;
                qicut_css_warning(diagnostics, element, "transform-origin", message);
            }
        }
    }
    let has_explicit_css_anchor = ["--fx-ax", "--fx-ay"]
        .into_iter()
        .any(|property| qicut_page_css_value(declarations, property).is_some());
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
    if has_explicit_css_anchor {
        let css_origin_is_center = css_transform_origin.as_ref().is_none_or(|origin| {
            origin.as_ref().is_ok_and(|(x, y)| {
                (*x - f64::from(width_px) / 2.0).abs() < 0.000_001
                    && (*y - f64::from(height_px) / 2.0).abs() < 0.000_001
            })
        });
        if !css_origin_is_center {
            qicut_css_warning(
                diagnostics,
                element,
                "transform-origin",
                "the explicit OpenFilm --fx-ax/--fx-ay anchor takes precedence",
            );
        }
        transform_origin = (
            f64::from(width_px) / 2.0 + visual.anchor.x_offset_px,
            f64::from(height_px) / 2.0 + visual.anchor.y_offset_px,
        );
        transform_origin_is_supported = true;
    }
    let opacity = qicut_page_css_value(declarations, "opacity").unwrap_or("1");
    visual.opacity = opacity
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
        .ok_or_else(|| "page opacity must be between 0 and 1".to_owned())?;
    for (property, field) in [
        ("--fx-z", &mut visual.transform_3d.translate_z_px),
        ("--fx-rx", &mut visual.transform_3d.rotate_x_deg),
        ("--fx-ry", &mut visual.transform_3d.rotate_y_deg),
    ] {
        if let Some(value) = qicut_page_css_value(declarations, property) {
            *field = if property == "--fx-z" {
                qicut_parse_css_length(value)?
            } else {
                qicut_parse_css_rotation(value)?
            };
            let maximum = if property == "--fx-z" {
                65_536.0
            } else {
                36_000.0
            };
            if field.abs() > maximum {
                return Err(format!("{property} must be within ±{maximum}"));
            }
        }
    }
    if let Some(value) = qicut_page_css_value(declarations, "--fx-perspective-strength") {
        let strength = -value.trim().parse::<f64>().map_err(|_| {
            "--fx-perspective-strength must be a numeric matrix coefficient".to_owned()
        })?;
        if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
            return Err("--fx-perspective-strength must be within 0..=1".to_owned());
        }
        visual.transform_3d.perspective_strength = strength;
        if strength > f64::EPSILON {
            visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
        }
    }
    let has_static_individual_transform = ["translate", "rotate", "scale"]
        .into_iter()
        .any(|property| qicut_page_css_value(declarations, property).is_some());
    let has_openfilm_stage_transform_channels = declarations
        .iter()
        .any(|(property, _)| matches!(property.as_str(), "--fx-z" | "--fx-rx" | "--fx-ry"));
    let css_local_perspective_transform = qicut_page_css_value(declarations, "transform")
        .and_then(|value| {
            qicut_parse_css_perspective_transform(value, viewport_dimensions)
                .ok()
                .flatten()
        })
        .filter(|_| {
            !has_static_individual_transform
                && !has_openfilm_stage_transform_channels
                && qicut_page_css_value(declarations, "--fx-perspective-strength").is_none()
        });
    if let Some(transform) = css_local_perspective_transform {
        visual.transform_3d.perspective_strength = transform.perspective_strength;
        visual.transform_3d.rotate_x_deg = transform.rotation_x_deg;
        visual.transform_3d.rotate_y_deg = transform.rotation_y_deg;
        visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
    }
    let orthographic_rotation = qicut_page_css_value(declarations, "rotate")
        .and_then(qicut_parse_css_individual_orthographic_rotation);
    if let Some((axis, degrees)) = orthographic_rotation {
        if let Err(message) =
            qicut_accumulate_static_css_axis_rotation(&mut visual.transform_3d, axis, degrees)
        {
            qicut_css_warning(diagnostics, element, "rotate", &message);
        }
        let local_perspective_declared = declarations
            .iter()
            .any(|(property, _)| property == "--fx-perspective-strength");
        let stage_camera_declared = !local_perspective_declared
            && declarations
                .iter()
                .any(|(property, _)| matches!(property.as_str(), "--fx-z" | "--fx-rx" | "--fx-ry"));
        if !stage_camera_declared {
            visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
        }
    }
    let mut applied_static_transform = None;
    let qicut_3d_transform_is_supported = css_local_perspective_transform.is_some()
        || qicut_page_css_value(declarations, "transform").is_some_and(|value| {
            qicut_openfilm_animation_export::qicut_openfilm_page_3d_transform_css_is_supported(
                value,
            )
        });
    let has_static_transform = ["translate", "rotate", "scale"]
        .into_iter()
        .any(|property| qicut_page_css_value(declarations, property).is_some())
        || qicut_page_css_value(declarations, "transform").is_some_and(|value| {
            !value.trim().eq_ignore_ascii_case("none") && !qicut_3d_transform_is_supported
        });
    if has_static_transform {
        if !transform_origin_is_supported {
            // The invalid or unsupported origin has already been diagnosed above.
        } else {
            let transform_declarations =
                if orthographic_rotation.is_some() || qicut_3d_transform_is_supported {
                    declarations
                        .iter()
                        .filter(|(property, _)| {
                            !(orthographic_rotation.is_some() && property == "rotate")
                        })
                        .filter(|(property, _)| {
                            !(qicut_3d_transform_is_supported && property == "transform")
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                } else {
                    declarations.to_vec()
                };
            match qicut_parse_static_css_transform(
                &transform_declarations,
                viewport_dimensions,
                (width_px, height_px),
            )
            .and_then(|transform| {
                qicut_css_transform_geometry(
                    visual.x_px,
                    visual.y_px,
                    width_px,
                    height_px,
                    visual.rotation_deg,
                    transform_origin,
                    transform,
                )
                .map(|geometry| (transform, geometry))
                .map_err(|message| ("transform".to_owned(), message))
            }) {
                Ok((transform, geometry)) => {
                    let transform_property_is_present = !qicut_3d_transform_is_supported
                        && qicut_page_css_value(declarations, "transform")
                            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"));
                    let individual_transform_is_present = ["translate", "rotate", "scale"]
                        .into_iter()
                        .any(|property| {
                            qicut_page_css_value(declarations, property)
                                .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
                        });
                    if transform_property_is_present && !individual_transform_is_present {
                        applied_static_transform = Some(transform);
                    }
                    visual.x_px = geometry.x_px;
                    visual.y_px = geometry.y_px;
                    visual.width_px = Some(geometry.width_px);
                    visual.height_px = Some(geometry.height_px);
                    visual.rotation_deg = geometry.rotation_deg;
                    visual.anchor.x_offset_px = geometry.anchor_x_offset_px;
                    visual.anchor.y_offset_px = geometry.anchor_y_offset_px;
                    width_px = geometry.width_px;
                    height_px = geometry.height_px;
                }
                Err((property, message)) => {
                    qicut_css_warning(diagnostics, element, &property, &message)
                }
            }
        }
    }
    let css_clip_path = qicut_page_css_value(declarations, "clip-path");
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
                visual.custom_mask_css = mask.custom_css;
                if let Some(warning) = mask.warning {
                    qicut_css_warning(diagnostics, element, "mask-image", &warning);
                }
            }
        }
        Err(message) => qicut_css_warning(diagnostics, element, "mask-image", &message),
    }
    if let Some(value) = css_clip_path {
        match qicut_apply_static_css_clip_path(
            value,
            (width_px, height_px),
            stage_dimensions,
            &mut visual.crop,
            &mut visual.mask,
        ) {
            Ok(Some(message)) => {
                qicut_css_approximation_warning(diagnostics, element, "clip-path", message)
            }
            Ok(None) => {}
            Err(message) => qicut_css_warning(diagnostics, element, "clip-path", &message),
        }
    }
    match qicut_page_css_border_radius_mask(
        declarations,
        (width_px, height_px),
        viewport_dimensions,
    ) {
        Ok(Some(radius_mask)) => {
            qicut_merge_css_border_radius(
                &mut visual.border_radius_percent,
                radius_mask,
                (width_px, height_px),
            );
        }
        Ok(None) => {}
        Err(message) => qicut_css_warning(diagnostics, element, "border-radius", &message),
    }
    if let Some(value) = qicut_page_css_value(declarations, "filter") {
        visual.effects = qicut_parse_css_filter_effects(
            value,
            declarations,
            element,
            diagnostics,
            text_font_size_px,
            viewport_dimensions,
        );
    }
    let face_retouch = qicut_parse_openfilm_video_face_retouch(element, declarations, diagnostics);
    let video_cutout = qicut_parse_openfilm_video_cutout(element, declarations, diagnostics);
    for effect in video_cutout.into_iter().chain(face_retouch) {
        if visual.effects.len() < 64 {
            visual.effects.insert(0, effect);
        } else {
            qicut_css_warning(
                diagnostics,
                element,
                "--of-cutout",
                "the native effect stack is full",
            );
        }
    }
    let opaque_background = qicut_page_background_paints_for_box(
        declarations,
        false,
        (
            visual.width_px.unwrap_or(viewport_dimensions.0).max(1),
            visual.height_px.unwrap_or(viewport_dimensions.1).max(1),
        ),
        viewport_dimensions,
    )
    .0
    .iter()
    .any(qicut_page_background_paint_is_opaque);
    let box_shadow_result = qicut_page_css_value(declarations, "box-shadow")
        .map(|value| {
            if value.trim().eq_ignore_ascii_case("none") {
                Ok(Vec::new())
            } else if !opaque_background {
                Err("native box shadows currently require an opaque solid color or supported gradient background".to_owned())
            } else {
                qicut_openfilm_page_shadow::qicut_parse_page_box_shadows(
                    value,
                    text_font_size_px,
                    viewport_dimensions,
                    &current_color,
                )
                .and_then(|effects| {
                    (visual.effects.len() + effects.len() <= 64)
                        .then_some(effects)
                        .ok_or_else(|| "the native effect stack is full".to_owned())
                })
            }
        })
        .unwrap_or(Ok(Vec::new()));
    let box_shadow_error = box_shadow_result.as_ref().err().cloned();
    let box_shadow_effects = box_shadow_result.unwrap_or_default();
    if !box_shadow_effects.is_empty() {
        qicut_css_approximation_warning(
            diagnostics,
            element,
            "box-shadow",
            "each solid box shadow is placed on its own native Gaussian shadow layer; inset shadows render over the background, and edge softness or inter-shadow overlap can differ from CSS rasterization",
        );
    }
    if let Some(blend_mode) = qicut_page_css_value(declarations, "mix-blend-mode") {
        visual.blend_mode = qicut_parse_css_blend_mode(blend_mode).ok_or_else(|| {
            "page mix-blend-mode is outside QiCut's supported CSS blend modes".to_owned()
        })?;
    }
    if let Some(fit) = qicut_page_css_value(declarations, "object-fit") {
        visual.fit = match fit.to_ascii_lowercase().as_str() {
            "contain" => QiCutObjectFit::Contain,
            "cover" => QiCutObjectFit::Cover,
            "fill" => QiCutObjectFit::Fill,
            _ => return Err("page object-fit must be contain, cover, or fill".to_owned()),
        };
    }
    if let Some(position) = qicut_page_css_value(declarations, "object-position")
        && let Some(position) = qicut_parse_css_object_position(position)
    {
        visual.object_position = position;
    }
    for (property, value) in declarations {
        let unsupported = match property.as_str() {
            "content" | "inset" if is_pseudo_element => false,
            // Custom properties are inputs to the declarations which consume them; the native
            // importer resolves var() before interpreting visual properties. A variable by
            // itself has no rendered appearance and should not require partial-conversion consent.
            _ if property.starts_with("--") => false,
            "position" => {
                !qicut_openfilm_page_layout::qicut_page_position_declaration_is_supported(
                    declarations,
                    flex_item_box.is_some(),
                    stage_dimensions,
                    text_font_size_px,
                )
            }
            "display" => !matches!(
                value.to_ascii_lowercase().as_str(),
                "none"
                    | "block"
                    | "inline"
                    | "inline-block"
                    | "flex"
                    | "inline-flex"
                    | "grid"
                    | "inline-grid"
            ),
            "flex-direction"
            | "flex-wrap"
            | "flex-flow"
            | "flex-grow"
            | "flex-shrink"
            | "flex-basis"
            | "flex"
            | "min-width"
            | "max-width"
            | "min-height"
            | "max-height"
            | "align-items"
            | "align-self"
            | "justify-content"
            | "justify-items"
            | "justify-self"
            | "align-content"
            | "gap"
            | "row-gap"
            | "column-gap"
            | "order"
            | "grid-template-columns"
            | "grid-template-rows"
            | "grid-area"
            | "grid-row"
            | "grid-column"
            | "grid-auto-flow" => {
                !qicut_openfilm_page_layout::qicut_page_layout_property_is_supported(
                    property, value,
                )
            }
            "visibility" => !matches!(value.as_str(), "visible" | "hidden"),
            "z-index" => {
                !value.eq_ignore_ascii_case("auto") && qicut_parse_page_z_index(value).is_none()
            }
            "white-space" => qicut_parse_page_text_white_space(value).is_none(),
            "perspective" => {
                element.tag != "body"
                    || !qicut_parse_css_length(value).is_ok_and(|distance| {
                        (distance - f64::from(stage_dimensions.0) * 1.38889).abs() <= 0.01
                    })
            }
            "perspective-origin" => {
                element.tag != "body" || !value.trim().eq_ignore_ascii_case("50% 50%")
            }
            "box-sizing" => !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "content-box" | "border-box"
            ),
            "text-align" => !matches!(
                value.to_ascii_lowercase().as_str(),
                "left" | "center" | "right"
            ),
            "text-transform" => qicut_parse_page_text_transform(value).is_none(),
            "font-weight" => qicut_parse_page_font_weight(value).is_none(),
            "font-style" => qicut_parse_page_font_style(value).is_none(),
            "line-height" => !qicut_page_line_height_syntax_is_supported(value),
            "letter-spacing" => !qicut_page_letter_spacing_syntax_is_supported(value),
            "-webkit-text-stroke" => {
                qicut_page_text_stroke_syntax(value, 32.0, viewport_dimensions).is_err()
            }
            "-webkit-text-stroke-width" => {
                !qicut_page_text_stroke_width_syntax_is_supported(value, viewport_dimensions)
            }
            "-webkit-text-stroke-color" => {
                !value.eq_ignore_ascii_case("currentcolor") && !qicut_page_color_is_valid(value)
            }
            "paint-order" => !matches!(
                value.to_ascii_lowercase().as_str(),
                "normal" | "stroke fill"
            ),
            "text-shadow" => !qicut_page_text_shadow_syntax_is_supported(value),
            "-webkit-text-fill-color" => !qicut_page_text_fill_color_is_supported(value),
            "background-clip" | "-webkit-background-clip" => {
                !value.trim().eq_ignore_ascii_case("border-box")
                    && !(text.is_some()
                        && value.trim().eq_ignore_ascii_case("text")
                        && qicut_page_text_gradient_is_supported(declarations))
            }
            "padding" | "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => {
                (element.tag == "img" || element.tag == "svg") || parsed_padding.is_err()
            }
            "margin" | "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => {
                !qicut_openfilm_page_layout::qicut_page_margin_declarations_are_supported(
                    declarations,
                    flex_item_box.is_some(),
                    stage_dimensions,
                    text_font_size_px,
                )
            }
            "border" | "border-width" | "border-style" | "border-color" => false,
            property if property.starts_with("border-") => false,
            "overflow" | "font" => true,
            "background-image" => {
                value.eq_ignore_ascii_case("none")
                    || qicut_page_background_paints_for_box(
                        declarations,
                        text.is_some(),
                        (
                            visual.width_px.unwrap_or(viewport_dimensions.0).max(1),
                            visual.height_px.unwrap_or(viewport_dimensions.1).max(1),
                        ),
                        viewport_dimensions,
                    )
                    .1
                    .is_some()
            }
            "background-repeat" => !qicut_page_background_repeat_list_is_supported(value),
            "background-origin" => !value.trim().eq_ignore_ascii_case("border-box"),
            "background-size" => !qicut_page_background_size_list_is_supported(value),
            "background-position" => !qicut_page_background_position_list_is_supported(value),
            "box-shadow" => box_shadow_error.is_some(),
            "filter" => false,
            "right"
            | "bottom"
            | "left"
            | "top"
            | "width"
            | "height"
            | "opacity"
            | "translate"
            | "scale"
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
            | "transform"
            | "transform-origin"
            | "transform-box"
            | "--fx-ax"
            | "--fx-ay"
            | "--fx-z"
            | "--fx-rx"
            | "--fx-ry"
            | "--fx-perspective-strength" => false,
            "object-position" => qicut_parse_css_object_position(value).is_none(),
            _ if qicut_openfilm_video_vision_property_is_known(property) => false,
            _ => true,
        };
        if unsupported {
            let message = if property == "box-shadow" {
                box_shadow_error
                    .as_deref()
                    .unwrap_or("the box shadow is not represented by the native layer model")
            } else {
                "this page layout or text styling is not represented by the native layer model"
            };
            qicut_css_warning(diagnostics, element, property, message);
        }
    }
    let clip_visual = QiCutClipVisual {
        x_px: visual.x_px,
        y_px: visual.y_px,
        width_px: visual.width_px,
        height_px: visual.height_px,
        rotation_deg: visual.rotation_deg,
        transform_3d: visual.transform_3d,
        anchor: visual.anchor,
        opacity: visual.opacity,
        fit: visual.fit,
        object_position: visual.object_position,
        crop: visual.crop,
        border_radius_percent: visual.border_radius_percent,
        blend_mode: visual.blend_mode,
        effects: visual.effects.clone(),
        ..QiCutClipVisual::default()
    };
    Ok(QiCutOpenFilmPageLayerVisual {
        visual,
        clip_visual,
        text_insets_px,
        border,
        box_shadow_effects,
        static_transform: applied_static_transform,
        transform_reference_dimensions,
    })
}

fn qicut_page_background_visual(
    visual: &QiCutLayerVisual,
    box_shadow_effect: Option<&QiCutEffect>,
) -> QiCutLayerVisual {
    let mut background_visual = visual.clone();
    if let Some(effect) = box_shadow_effect {
        background_visual.effects.push(effect.clone());
    }
    background_visual
}

fn qicut_page_background_paints(
    declarations: &[(String, String)],
    has_text: bool,
) -> (Vec<QiCutOpenFilmPageBackgroundPaint>, Option<String>) {
    qicut_page_background_paints_with_geometry(declarations, has_text, None, None)
}

fn qicut_page_background_paints_for_box(
    declarations: &[(String, String)],
    has_text: bool,
    box_dimensions_px: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> (Vec<QiCutOpenFilmPageBackgroundPaint>, Option<String>) {
    let geometry =
        qicut_page_gradient_parse_geometry(declarations, box_dimensions_px, viewport_dimensions);
    qicut_page_background_paints_with_geometry(
        declarations,
        has_text,
        geometry,
        Some((box_dimensions_px, viewport_dimensions)),
    )
}

fn qicut_page_background_paints_with_geometry(
    declarations: &[(String, String)],
    has_text: bool,
    geometry: Option<QiCutOpenFilmGradientParseGeometry>,
    resolved_dimensions: Option<((u32, u32), (u32, u32))>,
) -> (Vec<QiCutOpenFilmPageBackgroundPaint>, Option<String>) {
    let clips_background_to_text = has_text
        && ["background-clip", "-webkit-background-clip"]
            .into_iter()
            .any(|property| {
                qicut_page_css_value(declarations, property)
                    .is_some_and(|value| value.trim().eq_ignore_ascii_case("text"))
            });
    if clips_background_to_text {
        let clips_gradient_to_text =
            qicut_page_text_gradient_is_supported_with_geometry(declarations, geometry);
        return if clips_gradient_to_text {
            (Vec::new(), None)
        } else {
            (
                Vec::new(),
                Some(
                    "background-clip:text only converts one supported static gradient fill"
                        .to_owned(),
                ),
            )
        };
    }

    let mut paints = Vec::new();
    let mut unsupported = None;
    let mut background_color_fill = None;
    let background_color_index = declarations
        .iter()
        .rposition(|(property, _)| property == "background-color");
    let background_index = declarations
        .iter()
        .rposition(|(property, _)| property == "background");
    let background_color = if background_index
        .is_some_and(|background| background_color_index.is_none_or(|color| background > color))
    {
        None
    } else {
        qicut_page_css_value(declarations, "background-color")
            .filter(|value| !value.eq_ignore_ascii_case("transparent"))
    };
    if let Some(color) = background_color {
        if let Some(fill) = qicut_page_color_to_native(color) {
            background_color_fill = Some(fill);
        } else {
            unsupported = Some(
                "background-color is not a supported CSS named, hexadecimal, rgb(), rgba(), hsl(), or hsla() color"
                    .to_owned(),
            );
        }
    }
    if let Some(color) = qicut_static_page_background_shorthand_color(declarations) {
        background_color_fill = Some(color);
    }

    let (image_list, is_background_shorthand) =
        qicut_static_page_background_image_value(declarations)
            .filter(|(_, value)| !value.eq_ignore_ascii_case("none"))
            .map(|(is_shorthand, value)| {
                (Some(qicut_css_split_top_level(value, ',')), is_shorthand)
            })
            .unwrap_or((None, false));
    if let Some(image_list) = image_list {
        if image_list.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS {
            unsupported = Some(format!(
                "background images are limited to {QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} layers"
            ));
        }
        let supported_image_count = image_list
            .len()
            .min(QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS);
        for (index, image) in image_list
            .iter()
            .take(supported_image_count)
            .enumerate()
            .rev()
        {
            let image = image.trim();
            if is_background_shorthand {
                match qicut_static_page_background_shorthand_image(image) {
                    Ok(Some(shorthand_image)) => {
                        if shorthand_image.color.is_some() && index + 1 != image_list.len() {
                            unsupported = Some(
                                "CSS background color is supported only on the final shorthand layer"
                                    .to_owned(),
                            );
                        }
                        continue;
                    }
                    Err(message) => {
                        unsupported =
                            Some(format!("background image layer {}: {message}", index + 1));
                        continue;
                    }
                    Ok(None) => {}
                }
            }
            let layer_declarations = qicut_page_background_layer_declarations(declarations, index);
            let layer_geometry =
                resolved_dimensions.map_or(geometry, |(box_dimensions, viewport)| {
                    qicut_page_gradient_parse_geometry(
                        &layer_declarations,
                        box_dimensions,
                        viewport,
                    )
                });
            match qicut_page_parse_background_gradient_with_geometry(
                image,
                &layer_declarations,
                is_background_shorthand,
                layer_geometry,
            ) {
                Ok(gradient) => paints.push(QiCutOpenFilmPageBackgroundPaint::Gradient {
                    css_layer_index: index,
                    fill: gradient,
                }),
                Err(_)
                    if is_background_shorthand
                        && index + 1 == image_list.len()
                        && let Some(fill) = qicut_page_color_to_native(image) =>
                {
                    if !qicut_page_color_is_transparent(&fill) {
                        background_color_fill = Some(fill);
                    }
                }
                Err(_)
                    if !is_background_shorthand
                        && qicut_parse_static_css_url(image).ok().flatten().is_some() =>
                {
                    // Local URL layers are registered and inserted by the async image-import
                    // path. Keeping their CSS index here lets gradients retain CSS paint order.
                }
                Err(_) => {
                    unsupported = Some(format!(
                        "background image layer {} is not a supported static gradient or direct url() image; supported gradients are limited to {QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} layers",
                        index + 1
                    ));
                }
            }
        }
        if image_list.len() > supported_image_count {
            unsupported = Some(format!(
                "background image layers beyond the first {QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} are not converted"
            ));
        }
    }
    if let Some(fill) = background_color_fill {
        paints.insert(0, QiCutOpenFilmPageBackgroundPaint::Solid(fill));
    }
    (paints, unsupported)
}

fn qicut_page_background_layer_declarations(
    declarations: &[(String, String)],
    layer_index: usize,
) -> Vec<(String, String)> {
    let mut layer_declarations = declarations
        .iter()
        .map(|(property, value)| {
            if matches!(
                property.as_str(),
                "background-repeat" | "background-size" | "background-position"
            ) {
                let values = qicut_css_split_top_level(value, ',');
                if let Some(layer_value) = values.get(layer_index % values.len().max(1)) {
                    return (property.clone(), layer_value.trim().to_owned());
                }
            }
            (property.clone(), value.clone())
        })
        .collect::<Vec<_>>();
    let Some((background_index, background)) = declarations
        .iter()
        .enumerate()
        .rfind(|(_, (property, _))| property == "background")
    else {
        return layer_declarations;
    };
    let shorthand_layers = qicut_static_page_background_shorthand_layers(&background.1);
    let Some(shorthand_layer) = shorthand_layers.get(layer_index) else {
        return layer_declarations;
    };
    let Some(shorthand_layer) = shorthand_layer.as_ref() else {
        return layer_declarations;
    };
    for (property, value) in [
        ("background-position", shorthand_layer.position.as_str()),
        ("background-size", shorthand_layer.size.as_str()),
        ("background-repeat", shorthand_layer.repeat.as_str()),
    ] {
        let has_later_longhand = declarations
            .iter()
            .enumerate()
            .any(|(index, (name, _))| index > background_index && name == property);
        if !has_later_longhand {
            layer_declarations.push((property.to_owned(), value.to_owned()));
        }
    }
    layer_declarations
}

fn qicut_page_has_background(declarations: &[(String, String)], has_text: bool) -> bool {
    let clips_text_gradient = has_text
        && qicut_page_text_gradient_is_supported(declarations)
        && ["background-clip", "-webkit-background-clip"]
            .into_iter()
            .any(|property| {
                qicut_page_css_value(declarations, property)
                    .is_some_and(|value| value.trim().eq_ignore_ascii_case("text"))
            });
    !clips_text_gradient
        && ["background-color", "background-image", "background"]
            .into_iter()
            .filter_map(|property| qicut_page_css_value(declarations, property))
            .any(|value| {
                !value.eq_ignore_ascii_case("transparent") && !value.eq_ignore_ascii_case("none")
            })
}

fn qicut_page_has_animated_background_color(
    declarations: &[(String, String)],
    keyframes: &[QiCutCssKeyframes],
    clip_duration_us: u64,
    has_text: bool,
) -> bool {
    if has_text
        && ["background-clip", "-webkit-background-clip"]
            .into_iter()
            .any(|property| {
                qicut_page_css_value(declarations, property)
                    .is_some_and(|value| value.trim().eq_ignore_ascii_case("text"))
            })
    {
        return false;
    }
    let Some((property, value)) = declarations
        .iter()
        .rev()
        .find(|(property, _)| matches!(property.as_str(), "animation" | "animation-name"))
    else {
        return false;
    };
    let animation_names = if property == "animation" {
        qicut_css_split_top_level(value, ',')
            .into_iter()
            .filter_map(|animation| {
                qicut_parse_css_animation_shorthand(animation, clip_duration_us)
                    .ok()
                    .map(|spec| spec.name)
            })
            .collect::<Vec<_>>()
    } else {
        qicut_css_split_top_level(value, ',')
            .into_iter()
            .map(|name| name.trim().trim_matches(['"', '\'']))
            .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case("none"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let baseline_color = qicut_page_background_paints(declarations, false)
        .0
        .into_iter()
        .find_map(|paint| match paint {
            QiCutOpenFilmPageBackgroundPaint::Solid(fill) => Some(fill),
            QiCutOpenFilmPageBackgroundPaint::Gradient { .. } => None,
        })
        .unwrap_or_else(|| "#00000000".to_owned());
    let baseline_value = QiCutValue::Color {
        value: baseline_color,
    };
    animation_names.iter().any(|name| {
        keyframes.iter().any(|definition| {
            definition.name == *name
                && definition.tracks.iter().any(|track| {
                    track.property == QiCutAnimatedProperty::ShapeColor
                        && track
                            .frames
                            .iter()
                            .any(|frame| frame.value != baseline_value)
                })
        })
    })
}

fn qicut_page_background_gradient_fill(
    declarations: &[(String, String)],
) -> Option<QiCutTextGradientFill> {
    let (paints, _) = qicut_page_background_paints(declarations, false);
    paints.into_iter().find_map(|paint| match paint {
        QiCutOpenFilmPageBackgroundPaint::Gradient { fill, .. } => Some(fill),
        QiCutOpenFilmPageBackgroundPaint::Solid(_) => None,
    })
}

fn qicut_page_background_gradient_fill_for_layer(
    declarations: &[(String, String)],
    layer_index: usize,
) -> Option<QiCutTextGradientFill> {
    let (paints, _) = qicut_page_background_paints(declarations, false);
    paints.into_iter().find_map(|paint| match paint {
        QiCutOpenFilmPageBackgroundPaint::Gradient {
            css_layer_index,
            fill,
        } if css_layer_index == layer_index => Some(fill),
        QiCutOpenFilmPageBackgroundPaint::Gradient { .. }
        | QiCutOpenFilmPageBackgroundPaint::Solid(_) => None,
    })
}

fn qicut_page_background_paint_is_opaque(paint: &QiCutOpenFilmPageBackgroundPaint) -> bool {
    match paint {
        QiCutOpenFilmPageBackgroundPaint::Solid(fill) => qicut_page_color_has_opaque_alpha(fill),
        QiCutOpenFilmPageBackgroundPaint::Gradient { fill, .. } => {
            qicut_page_gradient_is_opaque(fill)
        }
    }
}

fn qicut_page_parse_background_gradient_animations(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    context: QiCutCssAnimationContext<'_>,
    paints: &[QiCutOpenFilmPageBackgroundPaint],
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutOpenFilmPageBackgroundGradientAnimations> {
    let mut layer_indices = paints
        .iter()
        .filter_map(|paint| match paint {
            QiCutOpenFilmPageBackgroundPaint::Gradient {
                css_layer_index, ..
            } => Some(*css_layer_index),
            QiCutOpenFilmPageBackgroundPaint::Solid(_) => None,
        })
        .collect::<Vec<_>>();
    layer_indices.sort_unstable();
    layer_indices.dedup();

    layer_indices
        .into_iter()
        .map(|css_layer_index| {
            let mut layer_context = context;
            layer_context.background_layer_index = Some(css_layer_index);
            layer_context.background_geometry_only = true;
            let mut layer_diagnostics = Vec::new();
            let tracks = qicut_parse_css_visual_animations(
                element,
                declarations,
                layer_context,
                &mut layer_diagnostics,
            )
            .tracks
            .into_iter()
            .filter(|track| {
                matches!(
                    track.property,
                    QiCutAnimatedProperty::BackgroundGradientPosition
                        | QiCutAnimatedProperty::BackgroundGradientSize
                        | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                )
            })
            .collect();
            qicut_push_css_background_gradient_animation_diagnostics(
                diagnostics,
                css_layer_index,
                layer_diagnostics,
            );
            QiCutOpenFilmPageBackgroundGradientAnimations {
                css_layer_index,
                tracks,
            }
        })
        .collect()
}

fn qicut_push_css_background_gradient_animation_diagnostics(
    diagnostics: &mut Vec<QiCutDiagnostic>,
    layer_index: usize,
    layer_diagnostics: Vec<QiCutDiagnostic>,
) {
    let layer_label = format!("gradient layer {}", layer_index + 1);
    let size_label = format!("gradient background-size for layer {}", layer_index + 1);
    diagnostics.extend(layer_diagnostics.into_iter().filter(|diagnostic| {
        diagnostic.message.contains(&layer_label)
            || diagnostic.message.contains(&size_label)
            || diagnostic.message.contains("gradient stop")
            || diagnostic.message.contains("gradient image layers")
    }));
}

fn qicut_page_push_css_background_layers(
    layers: &mut Vec<QiCutLayer>,
    layer_node_indexes: &mut Vec<(usize, u8)>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
    used_ids: &mut BTreeSet<String>,
    background: QiCutOpenFilmPageBackgroundLayer<'_>,
    declarations: &[(String, String)],
    has_text: bool,
) {
    let has_shape_color_animation = background
        .animations
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::ShapeColor);
    let box_dimensions_px = (
        background
            .visual
            .width_px
            .unwrap_or(background.viewport_dimensions.0)
            .max(1),
        background
            .visual
            .height_px
            .unwrap_or(background.viewport_dimensions.1)
            .max(1),
    );
    let (mut paints, unsupported) = qicut_page_background_paints_for_box(
        declarations,
        has_text,
        box_dimensions_px,
        background.viewport_dimensions,
    );
    if let Some(message) = unsupported {
        qicut_push_diagnostic(
            diagnostics,
            "page_background_not_imported",
            background.line,
            message,
        );
    }
    if has_shape_color_animation
        && !paints
            .iter()
            .any(|paint| matches!(paint, QiCutOpenFilmPageBackgroundPaint::Solid(_)))
    {
        paints.insert(
            0,
            QiCutOpenFilmPageBackgroundPaint::Solid("#00000000".to_owned()),
        );
    }
    if paints.is_empty() {
        return;
    }
    qicut_page_push_background_layers(
        layers,
        layer_node_indexes,
        diagnostics,
        used_ids,
        background,
        &paints,
    );
}

fn qicut_page_reorder_background_paint_layers(
    layers: &mut [QiCutLayer],
    layer_node_indexes: &mut [(usize, u8)],
    node_index: usize,
    id_prefix: &str,
) {
    let solid_id = format!("layer_{id_prefix}_solid");
    let image_prefix = format!("layer_{id_prefix}_image_");
    let gradient_prefix = format!("layer_{id_prefix}_gradient_");
    let mut slots = Vec::new();
    let mut paint_order = Vec::new();
    for (slot, layer) in layers.iter().enumerate() {
        let Some((layer_node_index, _)) = layer_node_indexes.get(slot).copied() else {
            continue;
        };
        if layer_node_index != node_index {
            continue;
        }
        let is_solid = layer.id == solid_id
            || layer.id.strip_prefix(&solid_id).is_some_and(|suffix| {
                suffix
                    .strip_prefix('_')
                    .is_some_and(|collision_suffix| collision_suffix.parse::<u32>().is_ok())
            });
        let css_layer_index = if is_solid {
            None
        } else {
            let suffix = layer
                .id
                .strip_prefix(&image_prefix)
                .or_else(|| layer.id.strip_prefix(&gradient_prefix));
            suffix.and_then(|suffix| {
                let digits = suffix
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>();
                (!digits.is_empty())
                    .then(|| digits.parse::<usize>().ok())
                    .flatten()
            })
        };
        if is_solid || css_layer_index.is_some() {
            slots.push(slot);
            paint_order.push((css_layer_index, slot));
        }
    }
    if paint_order.len() < 2 {
        return;
    }
    paint_order.sort_by(|(left, _), (right, _)| match (left, right) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (Some(left), Some(right)) => right.cmp(left),
    });
    let mut current_sources = slots.clone();
    for (target_index, (_, desired_source)) in paint_order.into_iter().enumerate() {
        let Some(source_index) = current_sources
            .iter()
            .position(|source| *source == desired_source)
        else {
            continue;
        };
        if source_index == target_index {
            continue;
        }
        let target_slot = slots[target_index];
        let source_slot = slots[source_index];
        layers.swap(target_slot, source_slot);
        layer_node_indexes.swap(target_slot, source_slot);
        current_sources.swap(target_index, source_index);
    }
}

fn qicut_page_push_background_layers(
    layers: &mut Vec<QiCutLayer>,
    layer_node_indexes: &mut Vec<(usize, u8)>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
    used_ids: &mut BTreeSet<String>,
    background: QiCutOpenFilmPageBackgroundLayer<'_>,
    paints: &[QiCutOpenFilmPageBackgroundPaint],
) {
    let QiCutOpenFilmPageBackgroundLayer {
        node_index,
        paint_slot,
        id_prefix,
        name,
        viewport_dimensions,
        visual,
        shadow_effects,
        animations,
        gradient_animations,
        line,
    } = background;
    if visual.width_px == Some(0) || visual.height_px == Some(0) {
        let has_box_shadow_animation = animations
            .iter()
            .any(|track| qicut_is_css_box_shadow_animation(track.property));
        if !shadow_effects.is_empty() || has_box_shadow_animation {
            qicut_push_diagnostic(
                diagnostics,
                "page_zero_area_box_shadow_not_imported",
                line,
                "CSS box-shadow on a page background with a zero resolved border-box dimension cannot be represented as a visible native shadow layer.",
            );
        }
        return;
    }
    let shadow_effects = if animations
        .iter()
        .any(|track| qicut_is_css_box_shadow_animation(track.property))
    {
        &[]
    } else {
        shadow_effects
    };
    let available_layers = QICUT_OPENFILM_MAX_PAGE_LAYERS.saturating_sub(layers.len());
    if available_layers == 0 {
        qicut_push_diagnostic(
            diagnostics,
            "page_layer_limit_reached",
            line,
            format!(
                "The static page layer limit omitted this background and its {} box-shadow layers.",
                shadow_effects.len()
            ),
        );
        return;
    }
    let element_animations = animations
        .iter()
        .filter(|track| {
            !matches!(
                track.property,
                QiCutAnimatedProperty::BackgroundGradientPosition
                    | QiCutAnimatedProperty::BackgroundGradientSize
                    | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                    | QiCutAnimatedProperty::BackgroundImagePosition
                    | QiCutAnimatedProperty::BackgroundImageSize
                    | QiCutAnimatedProperty::TextColor
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut layer_contents = Vec::with_capacity(paints.len());
    for paint in paints {
        let (content, layer_animations) = match paint {
            QiCutOpenFilmPageBackgroundPaint::Solid(fill) => (
                QiCutLayerContent::Shape {
                    shape: QiCutShape::Rectangle,
                    fill: fill.clone(),
                },
                element_animations.clone(),
            ),
            QiCutOpenFilmPageBackgroundPaint::Gradient {
                css_layer_index,
                fill,
            } => {
                let width = visual.width_px.unwrap_or(viewport_dimensions.0).max(1);
                let height = visual.height_px.unwrap_or(viewport_dimensions.1).max(1);
                match qicut_page_background_gradient_svg(fill, width, height) {
                    Ok(svg) => {
                        let mut layer_animations = element_animations
                            .iter()
                            .filter(|track| track.property != QiCutAnimatedProperty::ShapeColor)
                            .cloned()
                            .collect::<Vec<_>>();
                        if let Some(gradient_layer_animations) = gradient_animations
                            .iter()
                            .find(|animation| animation.css_layer_index == *css_layer_index)
                        {
                            layer_animations
                                .extend(gradient_layer_animations.tracks.iter().cloned());
                        }
                        (
                            QiCutLayerContent::Svg {
                                svg,
                                background_gradient: Some(Box::new(fill.clone())),
                            },
                            layer_animations,
                        )
                    }
                    Err(message) => {
                        qicut_push_diagnostic(
                            diagnostics,
                            "page_background_gradient_not_imported",
                            line,
                            message,
                        );
                        continue;
                    }
                }
            }
        };
        let css_layer_index = match paint {
            QiCutOpenFilmPageBackgroundPaint::Solid(_) => None,
            QiCutOpenFilmPageBackgroundPaint::Gradient {
                css_layer_index, ..
            } => Some(*css_layer_index),
        };
        layer_contents.push((content, layer_animations, css_layer_index));
    }
    if layer_contents.is_empty() {
        return;
    }
    let omitted_backdrop_paints = layer_contents.len().saturating_sub(available_layers);
    if omitted_backdrop_paints > 0 {
        layer_contents.drain(..omitted_backdrop_paints);
        qicut_push_diagnostic(
            diagnostics,
            "page_layer_limit_reached",
            line,
            format!(
                "The static page layer limit omitted {omitted_backdrop_paints} lower-priority background paint layers."
            ),
        );
    }
    let shadow_count = shadow_effects
        .len()
        .min(available_layers.saturating_sub(layer_contents.len()));
    for index in (0..shadow_count).rev() {
        if !matches!(
            shadow_effects.get(index),
            Some(QiCutEffect::CssDropShadow { inset: true, .. })
        ) {
            qicut_page_push_background_shadow_layer(
                layers,
                layer_node_indexes,
                used_ids,
                QiCutOpenFilmPageShadowLayer {
                    background,
                    animations: &element_animations,
                    index,
                },
            );
        }
    }
    for (index, (content, layer_animations, css_layer_index)) in
        layer_contents.into_iter().enumerate()
    {
        let id_hint = match css_layer_index {
            Some(css_layer_index) => format!("{id_prefix}_gradient_{css_layer_index}"),
            None => format!("{id_prefix}_solid"),
        };
        let id = qicut_unique_id("layer", &id_hint, used_ids);
        layers.push(QiCutLayer {
            id,
            name: if index == 0 {
                name.to_owned()
            } else {
                format!("{name} paint {}", index + 1)
            },
            content,
            visual: visual.clone(),
            animations: layer_animations,
            text_animation: None,
            render_shadow_only: false,
        });
        layer_node_indexes.push((node_index, paint_slot));
    }
    for index in (0..shadow_count).rev() {
        if matches!(
            shadow_effects.get(index),
            Some(QiCutEffect::CssDropShadow { inset: true, .. })
        ) {
            qicut_page_push_background_shadow_layer(
                layers,
                layer_node_indexes,
                used_ids,
                QiCutOpenFilmPageShadowLayer {
                    background,
                    animations: &element_animations,
                    index,
                },
            );
        }
    }
    let omitted_shadows = shadow_effects.len().saturating_sub(shadow_count);
    if omitted_shadows > 0 {
        qicut_push_diagnostic(
            diagnostics,
            "page_layer_limit_reached",
            line,
            format!(
                "The static page layer limit omitted {omitted_shadows} lower-priority box-shadow layers."
            ),
        );
    }
}

fn qicut_page_push_background_shadow_layer(
    layers: &mut Vec<QiCutLayer>,
    layer_node_indexes: &mut Vec<(usize, u8)>,
    used_ids: &mut BTreeSet<String>,
    shadow_layer: QiCutOpenFilmPageShadowLayer<'_>,
) {
    let QiCutOpenFilmPageShadowLayer {
        background,
        animations,
        index,
    } = shadow_layer;
    let id = qicut_unique_id(
        "layer",
        &format!("{}_shadow_{}", background.id_prefix, index + 1),
        used_ids,
    );
    layers.push(QiCutLayer {
        id,
        name: format!("{} shadow {}", background.name, index + 1),
        content: QiCutLayerContent::Shape {
            shape: QiCutShape::Rectangle,
            fill: "#FFFFFF".to_owned(),
        },
        visual: qicut_page_background_visual(
            background.visual,
            background.shadow_effects.get(index),
        ),
        animations: animations
            .iter()
            .filter(|track| track.property != QiCutAnimatedProperty::ShapeColor)
            .cloned()
            .collect(),
        text_animation: None,
        render_shadow_only: matches!(
            background.shadow_effects.get(index),
            Some(QiCutEffect::CssDropShadow { inset: true, .. })
        ),
    });
    layer_node_indexes.push((background.node_index, background.paint_slot));
}

fn qicut_page_css_border_radius_mask(
    declarations: &[(String, String)],
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<Option<QiCutMask>, String> {
    let mut radii = QiCutCornerRadii::default();
    let mut saw_radius = false;
    for (property, value) in declarations {
        match property.as_str() {
            "border-radius" => {
                let parsed =
                    qicut_parse_css_border_radius(value, box_dimensions, viewport_dimensions)?;
                radii = parsed.map_or_else(QiCutCornerRadii::default, |mask| {
                    qicut_mask_corner_radii_in_box(&mask, box_dimensions)
                });
                saw_radius = true;
            }
            "border-top-left-radius" => {
                radii.top_left = qicut_parse_css_border_corner_radius(
                    value,
                    box_dimensions,
                    viewport_dimensions,
                )?;
                saw_radius = true;
            }
            "border-top-right-radius" => {
                radii.top_right = qicut_parse_css_border_corner_radius(
                    value,
                    box_dimensions,
                    viewport_dimensions,
                )?;
                saw_radius = true;
            }
            "border-bottom-right-radius" => {
                radii.bottom_right = qicut_parse_css_border_corner_radius(
                    value,
                    box_dimensions,
                    viewport_dimensions,
                )?;
                saw_radius = true;
            }
            "border-bottom-left-radius" => {
                radii.bottom_left = qicut_parse_css_border_corner_radius(
                    value,
                    box_dimensions,
                    viewport_dimensions,
                )?;
                saw_radius = true;
            }
            _ => {}
        }
    }
    if !saw_radius {
        return Ok(None);
    }
    Ok(Some(QiCutMask {
        shape: QiCutMaskShape::Rect,
        x_percent: 50.0,
        y_percent: 50.0,
        width_percent: 100.0,
        height_percent: 100.0,
        corner_radii_percent: Some(qicut_normalize_css_corner_radii(radii, box_dimensions)),
        ..QiCutMask::default()
    }))
}

fn qicut_parse_css_border_corner_radius(
    value: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<QiCutCornerRadius, String> {
    let tokens = qicut_css_whitespace_tokens(value);
    if !(1..=2).contains(&tokens.len()) {
        return Err("a corner radius requires one or two CSS lengths".to_owned());
    }
    let x_px =
        qicut_parse_css_border_radius_component(tokens[0], box_dimensions.0, viewport_dimensions)?;
    let y_px = qicut_parse_css_border_radius_component(
        tokens.get(1).copied().unwrap_or(tokens[0]),
        box_dimensions.1,
        viewport_dimensions,
    )?;
    Ok(QiCutCornerRadius {
        x_percent: (x_px / f64::from(box_dimensions.0.max(1)) * 100.0).min(100.0),
        y_percent: (y_px / f64::from(box_dimensions.1.max(1)) * 100.0).min(100.0),
    })
}

fn qicut_parse_css_border_radius(
    value: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<Option<QiCutMask>, String> {
    let mut parts = value.split('/');
    let horizontal_tokens = qicut_css_whitespace_tokens(parts.next().unwrap_or_default());
    let vertical_tokens = parts.next().map(qicut_css_whitespace_tokens);
    if parts.next().is_some() {
        return Err("border-radius accepts at most one slash".to_owned());
    }
    if !(1..=4).contains(&horizontal_tokens.len())
        || vertical_tokens
            .as_ref()
            .is_some_and(|tokens| !(1..=4).contains(&tokens.len()))
    {
        return Err(
            "border-radius requires one to four radii on each side of the slash".to_owned(),
        );
    }

    let horizontal = horizontal_tokens
        .iter()
        .map(|token| {
            qicut_parse_css_border_radius_component(token, box_dimensions.0, viewport_dimensions)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let vertical = if let Some(tokens) = vertical_tokens {
        tokens
            .iter()
            .map(|token| {
                qicut_parse_css_border_radius_component(
                    token,
                    box_dimensions.1,
                    viewport_dimensions,
                )
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        horizontal_tokens
            .iter()
            .map(|token| {
                qicut_parse_css_border_radius_component(
                    token,
                    box_dimensions.1,
                    viewport_dimensions,
                )
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    let mut x_radii = qicut_expand_css_corner_radii(&horizontal);
    let mut y_radii = qicut_expand_css_corner_radii(&vertical);
    for index in 0..4 {
        if x_radii[index] == 0.0 || y_radii[index] == 0.0 {
            x_radii[index] = 0.0;
            y_radii[index] = 0.0;
        }
    }

    let width = f64::from(box_dimensions.0.max(1));
    let height = f64::from(box_dimensions.1.max(1));
    let scale = [
        qicut_css_corner_radius_scale(width, x_radii[0] + x_radii[1]),
        qicut_css_corner_radius_scale(width, x_radii[3] + x_radii[2]),
        qicut_css_corner_radius_scale(height, y_radii[0] + y_radii[3]),
        qicut_css_corner_radius_scale(height, y_radii[1] + y_radii[2]),
    ]
    .into_iter()
    .fold(1.0_f64, f64::min);
    for radius in &mut x_radii {
        *radius *= scale;
    }
    for radius in &mut y_radii {
        *radius *= scale;
    }
    if x_radii
        .iter()
        .chain(&y_radii)
        .all(|radius| *radius <= f64::EPSILON)
    {
        return Ok(None);
    }

    let all_equal = x_radii
        .iter()
        .chain(&y_radii)
        .all(|radius| (radius - x_radii[0]).abs() <= 0.001);
    let corner_radii_percent = (!all_equal).then(|| QiCutCornerRadii {
        top_left: QiCutCornerRadius {
            x_percent: (x_radii[0] / width * 100.0).min(100.0),
            y_percent: (y_radii[0] / height * 100.0).min(100.0),
        },
        top_right: QiCutCornerRadius {
            x_percent: (x_radii[1] / width * 100.0).min(100.0),
            y_percent: (y_radii[1] / height * 100.0).min(100.0),
        },
        bottom_right: QiCutCornerRadius {
            x_percent: (x_radii[2] / width * 100.0).min(100.0),
            y_percent: (y_radii[2] / height * 100.0).min(100.0),
        },
        bottom_left: QiCutCornerRadius {
            x_percent: (x_radii[3] / width * 100.0).min(100.0),
            y_percent: (y_radii[3] / height * 100.0).min(100.0),
        },
    });
    let radius_percent = if all_equal {
        x_radii[0] / f64::from(box_dimensions.0.min(box_dimensions.1).max(1)) * 100.0
    } else {
        0.0
    };
    let mask = QiCutMask {
        shape: QiCutMaskShape::Rect,
        x_percent: 50.0,
        y_percent: 50.0,
        width_percent: 100.0,
        height_percent: 100.0,
        radius_percent,
        corner_radii_percent,
        ..QiCutMask::default()
    };
    Ok(Some(mask))
}

fn qicut_parse_css_border_radius_component(
    value: &str,
    box_axis_px: u32,
    viewport_dimensions: (u32, u32),
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    let radius_px = if let Some(percent) = value.strip_suffix('%') {
        let percent = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "border-radius percentage must be numeric".to_owned())?;
        f64::from(box_axis_px) * percent / 100.0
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
                number
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| "border-radius viewport length must be numeric".to_owned())?
                    * scale
            }
            None => qicut_parse_css_length(&value)?,
        }
    };
    if !radius_px.is_finite() || !(0.0..=65_536.0).contains(&radius_px) {
        return Err("border-radius must be finite and within 0..=65536 px".to_owned());
    }
    Ok(radius_px)
}

fn qicut_expand_css_corner_radii(values: &[f64]) -> [f64; 4] {
    match values {
        [a] => [*a; 4],
        [a, b] => [*a, *b, *a, *b],
        [a, b, c] => [*a, *b, *c, *b],
        [a, b, c, d] => [*a, *b, *c, *d],
        _ => [0.0; 4],
    }
}

fn qicut_css_corner_radius_scale(box_axis_px: f64, sum_px: f64) -> f64 {
    if sum_px <= f64::EPSILON {
        1.0
    } else {
        (box_axis_px / sum_px).min(1.0)
    }
}

fn qicut_merge_css_border_radius(
    element_radii: &mut Option<QiCutCornerRadii>,
    radius_mask: QiCutMask,
    box_dimensions: (u32, u32),
) {
    let incoming = qicut_mask_corner_radii_in_box(&radius_mask, box_dimensions);
    let merged = element_radii.map_or(incoming, |existing| {
        qicut_max_css_corner_radii(existing, incoming)
    });
    *element_radii = Some(qicut_normalize_css_corner_radii(merged, box_dimensions));
}

fn qicut_mask_corner_radii_in_box(
    mask: &QiCutMask,
    box_dimensions: (u32, u32),
) -> QiCutCornerRadii {
    if let Some(corners) = mask.corner_radii_percent {
        return corners;
    }
    let radius_px =
        f64::from(box_dimensions.0.min(box_dimensions.1).max(1)) * mask.radius_percent / 100.0;
    let radius = QiCutCornerRadius {
        x_percent: (radius_px / f64::from(box_dimensions.0.max(1)) * 100.0).min(100.0),
        y_percent: (radius_px / f64::from(box_dimensions.1.max(1)) * 100.0).min(100.0),
    };
    QiCutCornerRadii {
        top_left: radius,
        top_right: radius,
        bottom_right: radius,
        bottom_left: radius,
    }
}

fn qicut_max_css_corner_radii(left: QiCutCornerRadii, right: QiCutCornerRadii) -> QiCutCornerRadii {
    let max = |a: QiCutCornerRadius, b: QiCutCornerRadius| QiCutCornerRadius {
        x_percent: a.x_percent.max(b.x_percent),
        y_percent: a.y_percent.max(b.y_percent),
    };
    QiCutCornerRadii {
        top_left: max(left.top_left, right.top_left),
        top_right: max(left.top_right, right.top_right),
        bottom_right: max(left.bottom_right, right.bottom_right),
        bottom_left: max(left.bottom_left, right.bottom_left),
    }
}

fn qicut_normalize_css_corner_radii(
    mut radii: QiCutCornerRadii,
    box_dimensions: (u32, u32),
) -> QiCutCornerRadii {
    let width = f64::from(box_dimensions.0.max(1));
    let height = f64::from(box_dimensions.1.max(1));
    let corners = [
        &mut radii.top_left,
        &mut radii.top_right,
        &mut radii.bottom_right,
        &mut radii.bottom_left,
    ];
    let values = corners
        .iter()
        .map(|radius| {
            (
                radius.x_percent * width / 100.0,
                radius.y_percent * height / 100.0,
            )
        })
        .collect::<Vec<_>>();
    let scale = [
        qicut_css_corner_radius_scale(width, values[0].0 + values[1].0),
        qicut_css_corner_radius_scale(width, values[3].0 + values[2].0),
        qicut_css_corner_radius_scale(height, values[0].1 + values[3].1),
        qicut_css_corner_radius_scale(height, values[1].1 + values[2].1),
    ]
    .into_iter()
    .fold(1.0_f64, f64::min);
    for radius in corners {
        radius.x_percent *= scale;
        radius.y_percent *= scale;
    }
    radii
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
                if name == "link"
                    && attrs.get("rel").is_some_and(|rel| {
                        rel.split_ascii_whitespace()
                            .any(|token| token.eq_ignore_ascii_case("stylesheet"))
                    })
                    && let Some(href) = attrs.get("href")
                {
                    if scan.stylesheet_sources.len() < QICUT_OPENFILM_MAX_STYLESHEET_SOURCES {
                        scan.stylesheet_sources
                            .push(QiCutOpenFilmStylesheetSource::Linked {
                                href: href.clone(),
                                media: attrs.get("media").cloned(),
                                line: line_number,
                            });
                    } else if !scan.stylesheet_source_limit_reported {
                        scan.stylesheet_source_limit_reported = true;
                        qicut_push_diagnostic(
                            &mut scan.diagnostics,
                            "stylesheet_count_limit_reached",
                            line_number,
                            "The HTML document contains more than 64 inline/linked stylesheet sources; later sources were skipped.",
                        );
                    }
                }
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
                            script_animations: Vec::new(),
                            svg_point_motion: None,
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
                    if scan.stylesheet_sources.len() < QICUT_OPENFILM_MAX_STYLESHEET_SOURCES {
                        let source_index = scan.stylesheet_sources.len();
                        scan.stylesheet_sources
                            .push(QiCutOpenFilmStylesheetSource::Inline {
                                css: String::new(),
                                line: line_number,
                            });
                        scan.active_stylesheet_source = Some(source_index);
                    } else {
                        scan.active_stylesheet_source = None;
                        if !scan.stylesheet_source_limit_reported {
                            scan.stylesheet_source_limit_reported = true;
                            qicut_push_diagnostic(
                                &mut scan.diagnostics,
                                "stylesheet_count_limit_reached",
                                line_number,
                                "The HTML document contains more than 64 inline/linked stylesheet sources; later sources were skipped.",
                            );
                        }
                    }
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
                if name == "style" {
                    scan.active_stylesheet_source = None;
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
                Some(QiCutRawTextTarget::Style) => {
                    if let Some(source_index) = scan.active_stylesheet_source
                        && let Some(QiCutOpenFilmStylesheetSource::Inline { css, .. }) =
                            scan.stylesheet_sources.get_mut(source_index)
                    {
                        css.push_str(&text);
                    }
                }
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

fn qicut_page_node_is_inside_svg(node_index: usize, nodes: &[QiCutOpenFilmNode]) -> bool {
    let mut ancestor = nodes.get(node_index).and_then(|node| node.parent);
    while let Some(index) = ancestor {
        let Some(node) = nodes.get(index) else {
            return false;
        };
        if node.element.tag == "svg" {
            return true;
        }
        ancestor = node.parent;
    }
    false
}

fn qicut_page_node_svg_ancestor(node_index: usize, nodes: &[QiCutOpenFilmNode]) -> Option<usize> {
    let mut ancestor = nodes.get(node_index)?.parent;
    while let Some(index) = ancestor {
        let node = nodes.get(index)?;
        if node.element.tag == "svg" {
            return Some(index);
        }
        ancestor = node.parent;
    }
    None
}

fn qicut_page_svg_shape_declarations(
    node_index: usize,
    svg_node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
) -> Vec<(String, String)> {
    let mut declarations = Vec::new();
    if nodes.get(node_index).is_none() {
        return declarations;
    }
    for property in ["stroke", "stroke-dasharray", "stroke-dashoffset"] {
        let inherited_css = css_node_styles.get(node_index).and_then(|styles| {
            qicut_page_inherited_css_value(node_index, nodes, css_node_styles, styles, property)
        });
        let inherited_attribute = if inherited_css.is_none() {
            let mut ancestor = Some(node_index);
            let mut value = None;
            while let Some(index) = ancestor {
                let Some(node) = nodes.get(index) else {
                    break;
                };
                if let Some(attribute) = node.element.attrs.get(property) {
                    value = Some(attribute.clone());
                    break;
                }
                if index == svg_node_index {
                    break;
                }
                ancestor = node.parent;
            }
            value
        } else {
            None
        };
        if let Some(value) = inherited_css.or(inherited_attribute) {
            declarations.push((property.to_owned(), value));
        }
    }
    if let Some(styles) = css_node_styles.get(node_index) {
        declarations.extend(styles.iter().cloned());
    }
    declarations
}

fn qicut_page_svg_apply_css_presentation_attributes(
    nodes: &mut [QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
) {
    const SVG_CSS_PRESENTATION_ATTRIBUTES: &[&str] = &[
        "clip-path",
        "color",
        "fill",
        "fill-opacity",
        "fill-rule",
        "opacity",
        "stroke",
        "stroke-dasharray",
        "stroke-dashoffset",
        "stroke-linecap",
        "stroke-linejoin",
        "stroke-miterlimit",
        "stroke-opacity",
        "stroke-width",
        "stop-color",
        "stop-opacity",
        "transform",
    ];
    for node_index in 0..nodes.len() {
        if nodes[node_index].element.tag != "svg"
            && !qicut_page_node_is_inside_svg(node_index, nodes)
        {
            continue;
        }
        let Some(declarations) = css_node_styles.get(node_index) else {
            continue;
        };
        for property in SVG_CSS_PRESENTATION_ATTRIBUTES {
            let Some(value) = qicut_page_css_value(declarations, property).map(str::to_owned)
            else {
                continue;
            };
            nodes[node_index]
                .element
                .attrs
                .insert((*property).to_owned(), value);
        }
    }
}

fn qicut_page_svg_css_stroke_trim_animation(
    svg_node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    context: QiCutCssAnimationContext<'_>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Option<QiCutAnimationTrack> {
    const SVG_DRAWING_TAGS: &[&str] = &[
        "path", "rect", "circle", "ellipse", "line", "polyline", "polygon",
    ];
    let drawing_nodes = nodes
        .iter()
        .enumerate()
        .filter(|(node_index, node)| {
            SVG_DRAWING_TAGS.contains(&node.element.tag.as_str())
                && qicut_page_node_svg_ancestor(*node_index, nodes) == Some(svg_node_index)
                && !nodes[*node_index].element.tag.is_empty()
                && !qicut_page_node_is_inside_svg_definition(*node_index, svg_node_index, nodes)
        })
        .map(|(node_index, _)| node_index)
        .collect::<Vec<_>>();
    let trim_nodes = drawing_nodes
        .iter()
        .copied()
        .filter(|node_index| {
            let declarations = qicut_page_svg_shape_declarations(
                *node_index,
                svg_node_index,
                nodes,
                css_node_styles,
            );
            qicut_page_css_value(&declarations, "stroke")
                .is_some_and(|stroke| !stroke.trim().eq_ignore_ascii_case("none"))
                && qicut_page_css_value(&declarations, "stroke-dasharray")
                    .and_then(qicut_parse_css_svg_stroke_dash_length)
                    .is_some()
        })
        .collect::<Vec<_>>();
    if trim_nodes.is_empty() {
        return None;
    }
    if trim_nodes.len() != 1 {
        qicut_push_diagnostic(
            diagnostics,
            "page_svg_stroke_trim_animation_not_imported",
            nodes[svg_node_index].element.line,
            "Animated stroke-dashoffset needs one measurable dashed drawing path per imported SVG layer.",
        );
        return None;
    }
    let node_index = trim_nodes[0];
    let element = &nodes[node_index].element;
    let declarations =
        qicut_page_svg_shape_declarations(node_index, svg_node_index, nodes, css_node_styles);
    let mut child_diagnostics = Vec::new();
    let animations =
        qicut_parse_css_visual_animations(element, &declarations, context, &mut child_diagnostics);
    diagnostics.extend(child_diagnostics);
    animations
        .tracks
        .into_iter()
        .find(|track| track.property == QiCutAnimatedProperty::StrokeTrimPercent)
}

fn qicut_page_node_is_inside_svg_definition(
    node_index: usize,
    svg_node_index: usize,
    nodes: &[QiCutOpenFilmNode],
) -> bool {
    let mut ancestor = nodes.get(node_index).and_then(|node| node.parent);
    while let Some(index) = ancestor {
        let Some(node) = nodes.get(index) else {
            return false;
        };
        if matches!(node.element.tag.as_str(), "defs" | "clipPath") {
            return true;
        }
        if index == svg_node_index {
            break;
        }
        ancestor = node.parent;
    }
    false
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
    page_nodes: Option<&[QiCutOpenFilmNode]>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutCssRule> {
    let mut rules = Vec::new();
    let mut selector_match_budget = QICUT_OPENFILM_MAX_SELECTOR_MATCH_STEPS;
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
            if qicut_css_keyframes_name(selector_list).is_some()
                || qicut_css_registered_gradient_stop_property(selector_list, declaration_text)
                    .is_some()
            {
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
            let parsed_selector = match qicut_css_parse_selector(selector) {
                Ok(selector) => selector,
                Err(reason) => {
                    qicut_push_diagnostic(
                        diagnostics,
                        "complex_css_selector_not_imported",
                        1,
                        format!("CSS selector {selector} was not imported: {reason}."),
                    );
                    continue;
                }
            };
            if parsed_selector.pseudo_element().is_some() && page_nodes.is_none() {
                qicut_push_diagnostic(
                    diagnostics,
                    "css_pseudo_element_requires_static_page",
                    1,
                    format!(
                        "CSS selector {selector} uses a pseudo-element; generated content is only available when importing a static page."
                    ),
                );
                continue;
            }
            if parsed_selector.requires_dom_context() && page_nodes.is_none() {
                qicut_push_diagnostic(
                    diagnostics,
                    "complex_css_selector_not_imported",
                    1,
                    format!(
                        "CSS selector {selector} needs page DOM ancestry; timeline clip styles have no page tree."
                    ),
                );
                continue;
            }
            let declarations = qicut_parse_css_declarations(declaration_text);
            let page_matches = if let Some(nodes) = page_nodes {
                let mut matches = vec![false; nodes.len()];
                for (index, matched) in matches.iter_mut().enumerate() {
                    match qicut_css_selector_matches_nodes_with_budget(
                        &parsed_selector,
                        nodes,
                        index,
                        &mut selector_match_budget,
                    ) {
                        Some(true) => {
                            *matched = true;
                        }
                        Some(false) => {}
                        None => {
                            qicut_push_diagnostic(
                                diagnostics,
                                "css_selector_match_budget_exceeded",
                                1,
                                format!(
                                    "CSS selector {selector} exceeded the bounded DOM matching work budget; this and later page selectors were not imported."
                                ),
                            );
                            return rules;
                        }
                    }
                }
                Some(matches)
            } else {
                None
            };
            let has_matches = page_matches.as_ref().map_or_else(
                || {
                    elements.iter().any(|element| {
                        qicut_css_selector_matches_element(&parsed_selector, element)
                    })
                },
                |matches| matches.iter().any(|matched| *matched),
            );
            if !has_matches {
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
                parsed_selector,
                page_matches,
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
    root_custom_properties: &[(String, String)],
    options: QiCutCssKeyframeOptions,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutCssKeyframes> {
    let QiCutCssKeyframeOptions {
        allow_stroke_trim,
        allow_background_gradient_geometry,
        allow_background_gradient_stops,
        allow_text_color,
        allow_background_color,
    } = options;
    let mut parsed_keyframes = Vec::new();
    for (header, body) in qicut_css_blocks(css) {
        let Some(name) = qicut_css_keyframes_name(header) else {
            continue;
        };
        let mask_tracks = qicut_parse_css_mask_keyframes(body, name, diagnostics);
        let body_without_mask_metadata = qicut_css_strip_mask_key_comments(body);
        // Euler tracks only match the native representation when every non-identity key uses one axis.
        let (contains_3d_axis_rotation, incompatible_3d_transform_keyframes, orthographic_rotation) = {
            let mut rotation_axis = None;
            let mut incompatible = false;
            let mut has_openfilm_stage_camera_channels = false;
            for (_, text) in qicut_css_blocks(&body_without_mask_metadata) {
                let mut declarations = root_custom_properties.to_vec();
                declarations.extend(qicut_parse_css_declarations(text));
                qicut_resolve_css_custom_properties(&mut declarations);
                let local_perspective_keyframe = declarations
                    .iter()
                    .any(|(property, _)| property == "--fx-perspective-strength");
                has_openfilm_stage_camera_channels |= !local_perspective_keyframe
                    && declarations.iter().any(|(property, _)| {
                        matches!(property.as_str(), "--fx-z" | "--fx-rx" | "--fx-ry")
                    });
                let transform_value = declarations
                    .iter()
                    .rev()
                    .find(|(property, _)| property == "transform")
                    .map(|(_, value)| value.as_str());
                let rotate_value = declarations
                    .iter()
                    .rev()
                    .find(|(property, _)| property == "rotate")
                    .map(|(_, value)| value.as_str());
                let parsed_rotation = if let Some(transform_value) = transform_value {
                    if transform_value.trim().eq_ignore_ascii_case("none") {
                        continue;
                    }
                    qicut_parse_css_3d_axis_rotation(transform_value)
                        .and_then(Result::ok)
                        .or_else(|| {
                            qicut_parse_css_perspective_transform(
                                transform_value,
                                (stage_width, stage_height),
                            )
                            .ok()
                            .flatten()
                            .and_then(|transform| {
                                if transform.rotation_x_deg.abs() > f64::EPSILON {
                                    Some((
                                        QiCutAnimatedProperty::RotationXDeg,
                                        transform.rotation_x_deg,
                                    ))
                                } else if transform.rotation_y_deg.abs() > f64::EPSILON {
                                    Some((
                                        QiCutAnimatedProperty::RotationYDeg,
                                        transform.rotation_y_deg,
                                    ))
                                } else {
                                    None
                                }
                            })
                        })
                } else {
                    rotate_value
                        .and_then(qicut_parse_css_individual_3d_rotation)
                        .and_then(Result::ok)
                };
                let Some((property, degrees)) = parsed_rotation else {
                    continue;
                };
                if degrees.abs() <= f64::EPSILON {
                    continue;
                }
                if !matches!(
                    property,
                    QiCutAnimatedProperty::RotationXDeg | QiCutAnimatedProperty::RotationYDeg
                ) || rotation_axis.is_some_and(|axis| axis != property)
                {
                    incompatible = true;
                } else {
                    rotation_axis = Some(property);
                }
            }
            (
                rotation_axis.is_some(),
                incompatible,
                rotation_axis.is_some() && !has_openfilm_stage_camera_channels,
            )
        };
        let mut filter_properties = Vec::new();
        let mut filter_keyframes_invalid = false;
        let mut has_filter_list_keyframes = false;
        let mut has_custom_filter_keyframes = false;
        let mut box_shadow_list_lengths = Vec::new();
        for (_, declaration_text) in qicut_css_blocks(&body_without_mask_metadata) {
            let keyframe_declarations = qicut_parse_css_declarations(declaration_text);
            let mut declarations = root_custom_properties.to_vec();
            declarations.extend(keyframe_declarations.iter().cloned());
            qicut_resolve_css_custom_properties(&mut declarations);
            has_filter_list_keyframes |= keyframe_declarations
                .iter()
                .any(|(property, _)| property == "filter");
            has_custom_filter_keyframes |= keyframe_declarations
                .iter()
                .any(|(property, _)| qicut_is_css_filter_custom_property(property));
            if keyframe_declarations
                .iter()
                .any(|(property, _)| property == "box-shadow")
            {
                let shadow_value = declarations
                    .iter()
                    .rev()
                    .find(|(property, _)| property == "box-shadow")
                    .map(|(_, value)| value.as_str())
                    .unwrap_or("none");
                let layers = qicut_css_split_top_level(shadow_value, ',');
                let shadow_count = if shadow_value.trim().eq_ignore_ascii_case("none") {
                    0
                } else {
                    layers.len()
                };
                if !box_shadow_list_lengths.contains(&shadow_count) {
                    box_shadow_list_lengths.push(shadow_count);
                }
            }
            if let Some((_, filter_value)) = declarations
                .iter()
                .rev()
                .find(|(property, _)| property == "filter")
            {
                match qicut_css_filter_keyframe_signature(filter_value) {
                    Ok(Some(signature)) => {
                        for property in &signature {
                            if !filter_properties.contains(property) {
                                filter_properties.push(*property);
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(_) => filter_keyframes_invalid = true,
                }
            }
        }
        let (box_shadow_properties, box_shadow_keyframes_invalid) =
            match qicut_openfilm_page_shadow::qicut_page_box_shadow_animation_track_count(
                &box_shadow_list_lengths,
            ) {
                Ok(track_count) => (
                    (0..track_count.max(usize::from(!box_shadow_list_lengths.is_empty())))
                        .filter_map(|index| {
                            QiCutAnimatedProperty::drop_shadow_at(
                                qicut_openfilm_page_shadow::
                                    QICUT_PAGE_BOX_SHADOW_ANIMATION_PROPERTY_OFFSET
                                    + index,
                            )
                        })
                        .collect::<Vec<_>>(),
                    false,
                ),
                Err(message) => {
                    qicut_push_diagnostic(
                        diagnostics,
                        "unsupported_css_box_shadow_keyframe",
                        1,
                        format!("@keyframes {name} box-shadow was not converted: {message}."),
                    );
                    (Vec::new(), true)
                }
            };
        if has_filter_list_keyframes && has_custom_filter_keyframes {
            filter_keyframes_invalid = true;
        }
        let mut tracks = Vec::<QiCutCssPropertyKeyframes>::new();
        let mut filter_keyframes = Vec::<QiCutCssFilterKeyframe>::new();
        let mut background_image_keyframes = Vec::<QiCutCssBackgroundImageKeyframe>::new();
        let mut background_image_keyframes_invalid = false;
        let mut clip_path_keyframes = Vec::<QiCutCssClipPathKeyframe>::new();
        let mut clip_path_invalid = false;
        let mut keyframe_timings = Vec::<(f64, QiCutCssAnimationTiming)>::new();
        let mut invalid_properties = Vec::<QiCutAnimatedProperty>::new();
        let mut clip_path_final_crop = None;
        if filter_keyframes_invalid {
            invalid_properties.extend(filter_properties.iter().copied());
            qicut_push_diagnostic(
                diagnostics,
                "incompatible_css_filter_keyframes",
                1,
                format!(
                    "@keyframes {name} contains an unsupported, repeated, or over-limit CSS filter function list, or mixes filter-list keyframes with animated --fx filter properties."
                ),
            );
        }
        for (selectors, declaration_text) in qicut_css_blocks(&body_without_mask_metadata) {
            let keyframe_declarations = qicut_parse_css_declarations(declaration_text);
            let mut declarations = root_custom_properties.to_vec();
            declarations.extend(keyframe_declarations.iter().cloned());
            qicut_resolve_css_custom_properties(&mut declarations);
            let clip_path_value = keyframe_declarations
                .iter()
                .any(|(property, _)| property == "clip-path")
                .then(|| {
                    declarations
                        .iter()
                        .rev()
                        .find(|(property, _)| property == "clip-path")
                        .map(|(_, value)| value.clone())
                })
                .flatten()
                .and_then(|value| {
                    match qicut_parse_openfilm_rect_clip_path_animation_value(
                        &value,
                        (stage_width.max(1), stage_height.max(1)),
                        (stage_width.max(1), stage_height.max(1)),
                    ) {
                        Ok(_) => Some(value),
                        Err(message) => {
                            clip_path_invalid = true;
                            qicut_push_diagnostic(
                                diagnostics,
                                "unsupported_css_clip_path_keyframe",
                                1,
                                format!(
                                    "@keyframes {name} clip-path was not converted: {message}."
                                ),
                            );
                            None
                        }
                    }
                });
            let has_final_selector = qicut_css_split_top_level(selectors, ',')
                .iter()
                .any(|selector| qicut_parse_css_keyframe_progress(selector) == Some(1.0));
            if has_final_selector
                && keyframe_declarations
                    .iter()
                    .any(|(property, _)| property == "clip-path")
            {
                clip_path_final_crop = declarations
                    .iter()
                    .rev()
                    .find(|(property, _)| property == "clip-path")
                    .and_then(|(_, value)| {
                        match qicut_parse_openfilm_clip_path(
                            value,
                            (stage_width.max(1), stage_height.max(1)),
                            (stage_width.max(1), stage_height.max(1)),
                        )
                        .ok()?
                        {
                            QiCutOpenFilmClipPath::None => Some(QiCutCrop::default()),
                            QiCutOpenFilmClipPath::Crop(crop)
                            | QiCutOpenFilmClipPath::RoundedCrop(crop, _) => Some(crop),
                            QiCutOpenFilmClipPath::Mask(_)
                            | QiCutOpenFilmClipPath::ApproximatedPath(_) => None,
                        }
                    });
            }
            for (property, _) in keyframe_declarations.iter().filter(|(property, _)| {
                !matches!(
                    property.as_str(),
                    "translate"
                        | "scale"
                        | "animation-timing-function"
                        | "mask-image"
                        | "mask-composite"
                        | "mask-mode"
                        | "mask-size"
                        | "mask-position"
                        | "mask-repeat"
                        | "mask-origin"
                        | "mask-clip"
                        | "-webkit-mask-image"
                        | "-webkit-mask-composite"
                        | "-webkit-mask-mode"
                        | "-webkit-mask-size"
                        | "-webkit-mask-position"
                        | "-webkit-mask-repeat"
                        | "-webkit-mask-origin"
                        | "-webkit-mask-clip"
                        | "background-position"
                        | "background-size"
                        | "clip-path"
                        | "--fx-ax"
                        | "--fx-ay"
                        | "--fx-z"
                        | "--fx-rx"
                        | "--fx-ry"
                        | "--fx-perspective-strength"
                        | "--fx-brightness"
                        | "--fx-contrast"
                        | "--fx-saturate"
                        | "--fx-hue"
                        | "--fx-grayscale"
                        | "--fx-sepia"
                        | "--fx-invert"
                        | "filter"
                        | "box-shadow"
                        | "rotate"
                        | "visibility"
                        | "opacity"
                        | "border-radius"
                        | "letter-spacing"
                        | "transform"
                ) && !(allow_stroke_trim
                    && matches!(property.as_str(), "--fx-trim" | "stroke-dashoffset"))
                    && !(allow_text_color && property == "color")
                    && !(allow_background_color && property == "background-color")
                    && !(allow_background_gradient_stops
                        && (matches!(property.as_str(), "background" | "background-image")
                            || qicut_css_gradient_stop_custom_property_index(property).is_some()))
                    && qicut_openfilm_face_retouch_parameter(property).is_none()
                    && qicut_openfilm_face_retouch_pigment(property).is_none()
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
                &keyframe_declarations,
                QiCutCssKeyframeParseOptions {
                    animation_name: name,
                    stage_dimensions: (stage_width, stage_height),
                    include_3d_transform_channels: contains_3d_axis_rotation,
                    incompatible_3d_transform_keyframes,
                    filter_properties: &filter_properties,
                    allow_stroke_trim,
                    allow_background_gradient_geometry,
                    allow_background_gradient_stops,
                    allow_text_color,
                    allow_background_color,
                },
                diagnostics,
            );
            let timing_value = declarations
                .iter()
                .rev()
                .find(|(property, _)| property == "animation-timing-function")
                .map(|(_, value)| value.as_str());
            let declared_timing = timing_value.and_then(qicut_parse_css_animation_timing);
            if timing_value.is_some() && declared_timing.is_none() {
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_timing_function",
                    1,
                    format!(
                        "@keyframes {name} has an unsupported animation-timing-function; the CSS default or global timing function is used for that interval."
                    ),
                );
            }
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
                let keyframe_timing = if let Some(timing) = declared_timing {
                    if let Some((_, existing)) = keyframe_timings
                        .iter_mut()
                        .find(|(offset, _)| *offset == progress)
                    {
                        *existing = timing;
                    } else {
                        keyframe_timings.push((progress, timing));
                    }
                    Some(timing)
                } else {
                    keyframe_timings
                        .iter()
                        .find(|(offset, _)| *offset == progress)
                        .map(|(_, timing)| *timing)
                };
                if keyframe_declarations
                    .iter()
                    .any(|(property, _)| property == "box-shadow")
                    && !box_shadow_properties.is_empty()
                    && !box_shadow_keyframes_invalid
                {
                    let shadow_value = declarations
                        .iter()
                        .rev()
                        .find(|(property, _)| property == "box-shadow")
                        .map(|(_, value)| value.as_str())
                        .unwrap_or("none");
                    match qicut_css_box_shadow_keyframe_values(
                        shadow_value,
                        &declarations,
                        (stage_width, stage_height),
                        16.0,
                        &box_shadow_properties,
                    ) {
                        Ok(values) => {
                            for (property, value) in values {
                                qicut_css_push_keyframe(
                                    &mut tracks,
                                    property,
                                    false,
                                    false,
                                    progress,
                                    value,
                                    QiCutCssKeyframeMetadata {
                                        source_is_stroke_dashoffset: false,
                                        translate_percent_axes: 0,
                                        translate_percent_offset_px: (0.0, 0.0),
                                        background_size_contains_auto: false,
                                        background_layer_values: None,
                                        background_gradient_signatures: None,
                                        background_size_auto_layers: None,
                                        deferred_transform_declarations: None,
                                        timing: keyframe_timing,
                                    },
                                );
                            }
                        }
                        Err(message) => {
                            invalid_properties.extend(box_shadow_properties.iter().copied());
                            qicut_push_diagnostic(
                                diagnostics,
                                "unsupported_css_box_shadow_keyframe",
                                1,
                                format!(
                                    "@keyframes {name} box-shadow was not converted: {message}."
                                ),
                            );
                        }
                    }
                }
                if keyframe_declarations
                    .iter()
                    .any(|(property, _)| property == "filter")
                {
                    let filter_value = declarations
                        .iter()
                        .rev()
                        .find(|(property, _)| property == "filter")
                        .map(|(_, value)| value.as_str());
                    let functions = match filter_value {
                        Some(value) if value.trim().eq_ignore_ascii_case("none") => {
                            Some(Vec::new())
                        }
                        Some(value) => match qicut_css_filter_keyframe_signature(value) {
                            Ok(Some(signature)) => signature
                                .into_iter()
                                .map(|property| {
                                    parsed_values
                                        .values
                                        .iter()
                                        .find(|(candidate, _, _)| *candidate == property)
                                        .map(|(_, _, value)| (property, value.clone()))
                                })
                                .collect::<Option<Vec<_>>>(),
                            Ok(None) => Some(Vec::new()),
                            Err(_) => None,
                        },
                        None => None,
                    };
                    if let Some(functions) = functions {
                        filter_keyframes.push(QiCutCssFilterKeyframe {
                            progress,
                            functions,
                            timing: keyframe_timing,
                        });
                    } else {
                        filter_keyframes_invalid = true;
                    }
                }
                if let Some(url_sources) = &parsed_values.background_url_sources {
                    background_image_keyframes.push(QiCutCssBackgroundImageKeyframe {
                        progress,
                        url_sources: url_sources.clone(),
                    });
                }
                if let Some(value) = &clip_path_value {
                    clip_path_keyframes.push(QiCutCssClipPathKeyframe {
                        progress,
                        value: value.clone(),
                        timing: keyframe_timing,
                    });
                }
                for (property, relative_to_base, value) in &parsed_values.values {
                    let source_is_stroke_dashoffset = *property
                        == QiCutAnimatedProperty::StrokeTrimPercent
                        && keyframe_declarations
                            .iter()
                            .any(|(name, _)| name == "stroke-dashoffset")
                        && !keyframe_declarations
                            .iter()
                            .any(|(name, _)| name == "--fx-trim");
                    let from_transform_property = declarations
                        .iter()
                        .any(|(property, _)| property == "transform")
                        && matches!(
                            property,
                            QiCutAnimatedProperty::Position
                                | QiCutAnimatedProperty::Scale
                                | QiCutAnimatedProperty::RotationDeg
                                | QiCutAnimatedProperty::DepthPx
                                | QiCutAnimatedProperty::PerspectiveStrength
                                | QiCutAnimatedProperty::RotationXDeg
                                | QiCutAnimatedProperty::RotationYDeg
                        );
                    let translate_percent_axes = if *property == QiCutAnimatedProperty::Position {
                        parsed_values.translate_percent_axes
                    } else {
                        0
                    };
                    let translate_percent_offset_px =
                        if *property == QiCutAnimatedProperty::Position {
                            parsed_values.translate_percent_offset_px
                        } else {
                            (0.0, 0.0)
                        };
                    let deferred_transform_declarations = if from_transform_property {
                        parsed_values.deferred_transform_declarations.clone()
                    } else {
                        None
                    };
                    qicut_css_push_keyframe(
                        &mut tracks,
                        *property,
                        *relative_to_base,
                        from_transform_property,
                        progress,
                        value.clone(),
                        QiCutCssKeyframeMetadata {
                            source_is_stroke_dashoffset,
                            translate_percent_axes,
                            translate_percent_offset_px,
                            background_size_contains_auto: qicut_page_css_value(
                                &declarations,
                                "background-size",
                            )
                            .is_some_and(|value| {
                                qicut_css_split_top_level(value, ',').iter().any(|layer| {
                                    qicut_page_css_space_tokens(layer)
                                        .iter()
                                        .any(|token| token.eq_ignore_ascii_case("auto"))
                                })
                            }),
                            background_layer_values: parsed_values
                                .background_layer_values
                                .iter()
                                .find(|(layer_property, _)| layer_property == property)
                                .map(|(_, values)| values.clone()),
                            background_gradient_signatures: matches!(
                                property,
                                QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                            )
                            .then(|| parsed_values.background_gradient_signatures.clone())
                            .flatten(),
                            background_size_auto_layers: (*property
                                == QiCutAnimatedProperty::BackgroundGradientSize)
                                .then(|| parsed_values.background_size_auto_layers.clone())
                                .flatten(),
                            deferred_transform_declarations,
                            timing: keyframe_timing,
                        },
                    );
                }
                if let Some(timing) = keyframe_timing {
                    for track in &mut tracks {
                        for frame in track
                            .frames
                            .iter_mut()
                            .filter(|frame| frame.progress == progress)
                        {
                            frame.timing = Some(timing);
                        }
                    }
                }
                invalid_properties.extend(parsed_values.invalid.iter().copied());
            }
        }
        filter_keyframes.sort_by(|left, right| left.progress.total_cmp(&right.progress));
        if filter_keyframes.windows(2).any(|pair| {
            pair[0].progress == pair[1].progress && pair[0].functions != pair[1].functions
        }) {
            filter_keyframes_invalid = true;
            qicut_push_diagnostic(
                diagnostics,
                "duplicate_css_filter_keyframe",
                1,
                format!(
                    "@keyframes {name} defines conflicting filter function lists at the same offset."
                ),
            );
        } else {
            filter_keyframes.dedup_by(|left, right| left.progress == right.progress);
        }
        if filter_keyframes_invalid {
            invalid_properties.extend(filter_properties.iter().copied());
            filter_keyframes.clear();
        }
        for track in &mut tracks {
            track
                .frames
                .sort_by(|left, right| left.progress.total_cmp(&right.progress));
            let conflict = track.frames.windows(2).any(|pair| {
                pair[0].progress == pair[1].progress
                    && (pair[0].value != pair[1].value
                        || pair[0].background_layer_values != pair[1].background_layer_values
                        || pair[0].background_gradient_signatures
                            != pair[1].background_gradient_signatures
                        || pair[0].background_size_auto_layers
                            != pair[1].background_size_auto_layers)
            });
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
        background_image_keyframes.sort_by(|left, right| left.progress.total_cmp(&right.progress));
        if background_image_keyframes.windows(2).any(|pair| {
            pair[0].progress == pair[1].progress && pair[0].url_sources != pair[1].url_sources
        }) {
            qicut_push_diagnostic(
                diagnostics,
                "duplicate_css_background_image_keyframe",
                1,
                format!(
                    "@keyframes {name} defines conflicting background image sources at the same offset."
                ),
            );
            background_image_keyframes.clear();
            background_image_keyframes_invalid = true;
        } else {
            background_image_keyframes.dedup_by(|left, right| left.progress == right.progress);
        }
        clip_path_keyframes.sort_by(|left, right| left.progress.total_cmp(&right.progress));
        let clip_path_conflict = clip_path_keyframes
            .windows(2)
            .any(|pair| pair[0].progress == pair[1].progress && pair[0].value != pair[1].value);
        if clip_path_conflict {
            clip_path_invalid = true;
            qicut_push_diagnostic(
                diagnostics,
                "duplicate_css_clip_path_keyframe",
                1,
                format!(
                    "@keyframes {name} defines conflicting clip-path values at the same offset."
                ),
            );
            clip_path_keyframes.clear();
        } else if !clip_path_invalid {
            clip_path_keyframes.dedup_by(|left, right| left.progress == right.progress);
        }
        if clip_path_invalid {
            clip_path_keyframes.clear();
        }
        tracks.retain(|track| {
            if invalid_properties.contains(&track.property) {
                return false;
            }
            !track.frames.is_empty()
        });
        if !tracks.is_empty()
            || !filter_keyframes.is_empty()
            || !background_image_keyframes.is_empty()
            || !mask_tracks.is_empty()
            || !clip_path_keyframes.is_empty()
            || clip_path_invalid
            || clip_path_final_crop.is_some()
        {
            parsed_keyframes.push(QiCutCssKeyframes {
                name: name.to_owned(),
                tracks,
                filter_keyframes,
                filter_keyframes_invalid,
                background_image_keyframes,
                background_image_keyframes_invalid,
                mask_tracks,
                clip_path_keyframes,
                clip_path_invalid,
                orthographic_rotation,
                clip_path_final_crop,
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
    background_layer_values: Vec<(QiCutAnimatedProperty, QiCutCssBackgroundLayerValues)>,
    background_gradient_signatures: Option<QiCutCssBackgroundGradientSignatures>,
    background_url_sources: Option<QiCutCssBackgroundUrlSources>,
    background_size_auto_layers: Option<Arc<[bool]>>,
    invalid: Vec<QiCutAnimatedProperty>,
    translate_percent_axes: u8,
    translate_percent_offset_px: (f64, f64),
    deferred_transform_declarations: Option<Arc<[(String, String)]>>,
}

struct QiCutCssKeyframeParseOptions<'a> {
    animation_name: &'a str,
    stage_dimensions: (u32, u32),
    include_3d_transform_channels: bool,
    incompatible_3d_transform_keyframes: bool,
    filter_properties: &'a [QiCutAnimatedProperty],
    allow_stroke_trim: bool,
    allow_background_gradient_geometry: bool,
    allow_background_gradient_stops: bool,
    allow_text_color: bool,
    allow_background_color: bool,
}

fn qicut_page_css_gradient_keyframe_layers(
    declarations: &[(String, String)],
    keyframe_declarations: &[(String, String)],
) -> Result<Option<QiCutCssGradientKeyframeLayers>, String> {
    let (property, is_background_shorthand) = if keyframe_declarations
        .iter()
        .any(|(name, _)| name == "background-image")
    {
        ("background-image", false)
    } else if keyframe_declarations
        .iter()
        .any(|(name, _)| name == "background")
    {
        ("background", true)
    } else {
        return Ok(None);
    };
    let Some(value) = declarations
        .iter()
        .rev()
        .find(|(name, _)| name == property)
        .map(|(_, value)| value)
    else {
        return Err(format!("{property} keyframe has no resolved value"));
    };
    if value.eq_ignore_ascii_case("none") {
        return Err(format!(
            "{property}:none cannot preserve an editable gradient layer"
        ));
    }
    let layers = qicut_css_split_top_level(value, ',');
    if layers.is_empty() || layers.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS {
        return Err(format!(
            "{property} keyframes must contain 1-{QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} gradient layers"
        ));
    }
    let mut gradients = Vec::new();
    let mut url_sources = Vec::new();
    for (layer_index, layer) in layers.iter().enumerate() {
        let layer_declarations =
            qicut_page_background_layer_declarations(declarations, layer_index);
        match qicut_page_parse_background_gradient_with_geometry(
            layer,
            &layer_declarations,
            is_background_shorthand,
            None,
        ) {
            Ok(gradient) => gradients.push((layer_index, gradient)),
            Err(_) if !is_background_shorthand => {
                if let Some(source) = qicut_parse_static_css_url(layer)? {
                    url_sources.push((layer_index, source));
                } else {
                    return Err(format!(
                        "background image layer {} is unsupported",
                        layer_index + 1
                    ));
                }
            }
            Err(_) if is_background_shorthand => {
                if let Some(image) = qicut_css_background_shorthand_keyframe_image(layer)? {
                    url_sources.push((layer_index, image.source));
                } else {
                    return Err(format!(
                        "background shorthand layer {} is not a supported local URL image",
                        layer_index + 1
                    ));
                }
            }
            Err(error) => return Err(format!("gradient layer {}: {error}", layer_index + 1)),
        }
    }
    if gradients.is_empty() && url_sources.is_empty() {
        return Err(format!(
            "{property} keyframes must contain a supported gradient or local URL image layer"
        ));
    }
    Ok(Some(QiCutCssGradientKeyframeLayers {
        gradients,
        url_sources,
    }))
}

fn qicut_page_gradient_stop_structure(fill: &QiCutTextGradientFill) -> String {
    let mut structure = fill.clone();
    structure.size_width_percent = 100.0;
    structure.size_height_percent = 100.0;
    structure.position_x_percent = 0.0;
    structure.position_y_percent = 0.0;
    for stop in &mut structure.stops {
        stop.color.clear();
    }
    format!("{structure:?}")
}

fn qicut_parse_css_background_geometry_keyframe_value(
    property: QiCutAnimatedProperty,
    value: &str,
) -> Result<QiCutValue, String> {
    if property == QiCutAnimatedProperty::BackgroundGradientPosition {
        return qicut_page_parse_background_position(value)
            .map(|(x, y)| QiCutValue::Vector2 { x, y })
            .ok_or_else(|| {
                "background-position supports one or two percentages, zero values, or standard position keywords per layer".to_owned()
            });
    }
    let tokens = qicut_page_css_space_tokens(value);
    if !(1..=2).contains(&tokens.len()) {
        return Err(
            "background-size supports one or two percentage or auto dimensions per layer"
                .to_owned(),
        );
    }
    let x = qicut_page_parse_background_size_component(tokens[0]).ok_or_else(|| {
        "background-size width must be auto or a percentage from 0.01% to 10000%".to_owned()
    })?;
    let y = tokens
        .get(1)
        .map_or(Some(100.0), |component| {
            qicut_page_parse_background_size_component(component)
        })
        .ok_or_else(|| {
            "background-size height must be auto or a percentage from 0.01% to 10000%".to_owned()
        })?;
    Ok(QiCutValue::Vector2 { x, y })
}

struct QiCutCssBackgroundShorthandKeyframeGeometry {
    positions: Vec<(usize, QiCutValue)>,
    sizes: Option<Vec<(usize, QiCutValue)>>,
    color: QiCutValue,
}

fn qicut_css_background_shorthand_position_keyframe_values(
    base_declarations: &[(String, String)],
    keyframe_declarations: &[(String, String)],
    allow_background_color: bool,
) -> Result<QiCutCssBackgroundShorthandKeyframeGeometry, String> {
    let background_properties = keyframe_declarations
        .iter()
        .filter(|(property, _)| {
            matches!(
                property.as_str(),
                "background"
                    | "background-attachment"
                    | "background-clip"
                    | "background-color"
                    | "background-image"
                    | "background-origin"
                    | "background-position"
                    | "background-repeat"
                    | "background-size"
            )
        })
        .collect::<Vec<_>>();
    if background_properties.len() != 1 || background_properties[0].0 != "background" {
        return Err(
            "background shorthand keyframes cannot be combined with other background declarations"
                .to_owned(),
        );
    }

    let Some((_, keyframe_background)) = background_properties.first() else {
        return Err("background shorthand keyframe value is missing".to_owned());
    };
    let keyframe_layers = qicut_css_split_top_level(keyframe_background, ',');
    if keyframe_layers.is_empty()
        || keyframe_layers.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS
    {
        return Err(format!(
            "background shorthand keyframes must contain 1-{QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} image layers"
        ));
    }
    let base_sources =
        qicut_static_page_background_image_sources(base_declarations).unwrap_or_default();
    if base_sources.len() != keyframe_layers.len() {
        return Err(
            "background shorthand keyframes must preserve the static image layer count".to_owned(),
        );
    }

    let mut positions = Vec::with_capacity(keyframe_layers.len());
    let mut keyframe_sizes = Vec::with_capacity(keyframe_layers.len());
    let mut size_changed = false;
    let mut keyframe_color = "#00000000".to_owned();
    for (layer_index, layer) in keyframe_layers.iter().enumerate() {
        let image = qicut_css_background_shorthand_keyframe_image(layer)?.ok_or_else(|| {
            format!(
                "background shorthand layer {} has no local URL image",
                layer_index + 1
            )
        })?;
        if let Some(color) = image.color.as_deref() {
            if layer_index + 1 != keyframe_layers.len() {
                return Err(
                    "background shorthand keyframe color must be on the final layer".to_owned(),
                );
            }
            keyframe_color = qicut_page_color_to_native(color).ok_or_else(|| {
                "background shorthand keyframe color is not a supported CSS color".to_owned()
            })?;
        }
        if !base_sources
            .iter()
            .any(|(index, source)| *index == layer_index && source == &image.source)
        {
            return Err(format!(
                "background shorthand keyframe layer {} changes its local image source",
                layer_index + 1
            ));
        }
        let layer_declarations =
            qicut_page_background_layer_declarations(base_declarations, layer_index);
        let base_repeat = qicut_page_css_value(&layer_declarations, "background-repeat")
            .ok_or_else(|| {
                format!(
                    "background shorthand keyframe layer {} requires a static no-repeat base",
                    layer_index + 1
                )
            })?;
        if !qicut_page_css_space_tokens(base_repeat)
            .iter()
            .all(|token| token.eq_ignore_ascii_case("no-repeat"))
        {
            return Err(format!(
                "background shorthand keyframe layer {} requires a static no-repeat base",
                layer_index + 1
            ));
        }
        let base_size =
            qicut_page_css_value(&layer_declarations, "background-size").ok_or_else(|| {
                format!(
                    "background shorthand keyframe layer {} has no supported static size",
                    layer_index + 1
                )
            })?;
        let base_size_tokens = qicut_page_css_space_tokens(base_size);
        let keyframe_size_tokens = qicut_page_css_space_tokens(&image.size);
        let same_size = base_size_tokens.len() == keyframe_size_tokens.len()
            && base_size_tokens
                .iter()
                .zip(&keyframe_size_tokens)
                .all(|(base, keyframe)| base.eq_ignore_ascii_case(keyframe));
        if !same_size {
            let static_size_is_percent_pair = base_size_tokens.len() == 2
                && base_size_tokens[0].eq_ignore_ascii_case("100%")
                && base_size_tokens[1].eq_ignore_ascii_case("100%");
            if !static_size_is_percent_pair {
                return Err(format!(
                    "background shorthand keyframe layer {} changes its size; size animation requires a static 100% 100% base",
                    layer_index + 1
                ));
            }
            qicut_parse_css_background_geometry_keyframe_value(
                QiCutAnimatedProperty::BackgroundGradientSize,
                &image.size,
            )?;
            size_changed = true;
        }
        let position = qicut_page_parse_background_position(&image.position).ok_or_else(|| {
            format!(
                "background shorthand keyframe layer {} has an unsupported position",
                layer_index + 1
            )
        })?;
        positions.push((
            layer_index,
            QiCutValue::Vector2 {
                x: position.0,
                y: position.1,
            },
        ));
        keyframe_sizes.push((layer_index, image.size));
    }

    if !allow_background_color {
        let base_color = qicut_page_background_paints(base_declarations, false)
            .0
            .into_iter()
            .find_map(|paint| match paint {
                QiCutOpenFilmPageBackgroundPaint::Solid(fill) => Some(fill),
                QiCutOpenFilmPageBackgroundPaint::Gradient { .. } => None,
            })
            .unwrap_or_else(|| "#00000000".to_owned());
        if base_color != keyframe_color {
            return Err(
                "background shorthand keyframes change the background color, which is not enabled for this element"
                    .to_owned(),
            );
        }
    }

    let sizes = if size_changed {
        if keyframe_sizes.iter().any(|(layer_index, _)| {
            let layer_declarations =
                qicut_page_background_layer_declarations(base_declarations, *layer_index);
            qicut_page_css_value(&layer_declarations, "background-size").is_none_or(|size| {
                let tokens = qicut_page_css_space_tokens(size);
                tokens.len() != 2
                    || !tokens[0].eq_ignore_ascii_case("100%")
                    || !tokens[1].eq_ignore_ascii_case("100%")
            })
        }) {
            return Err(
                "background shorthand size animation requires every static image layer to use 100% 100%"
                    .to_owned(),
            );
        }
        Some(
            keyframe_sizes
                .into_iter()
                .map(|(layer_index, size)| {
                    qicut_parse_css_background_geometry_keyframe_value(
                        QiCutAnimatedProperty::BackgroundGradientSize,
                        &size,
                    )
                    .map(|value| (layer_index, value))
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
    } else {
        None
    };

    Ok(QiCutCssBackgroundShorthandKeyframeGeometry {
        positions,
        sizes,
        color: QiCutValue::Color {
            value: keyframe_color,
        },
    })
}

fn qicut_css_filter_keyframe_property(
    name: &str,
    drop_shadow_index: usize,
) -> Option<QiCutAnimatedProperty> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "blur" => QiCutAnimatedProperty::FilterBlurPx,
        "brightness" => QiCutAnimatedProperty::FilterBrightness,
        "contrast" => QiCutAnimatedProperty::FilterContrast,
        "drop-shadow" => QiCutAnimatedProperty::drop_shadow_at(drop_shadow_index)?,
        "grayscale" => QiCutAnimatedProperty::FilterGrayscale,
        "hue-rotate" => QiCutAnimatedProperty::FilterHueDeg,
        "invert" => QiCutAnimatedProperty::FilterInvert,
        "saturate" => QiCutAnimatedProperty::FilterSaturation,
        "sepia" => QiCutAnimatedProperty::FilterSepia,
        _ => return None,
    })
}

fn qicut_css_box_shadow_keyframe_values(
    value: &str,
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
    text_font_size_px: f64,
    properties: &[QiCutAnimatedProperty],
) -> Result<Vec<(QiCutAnimatedProperty, QiCutValue)>, String> {
    let target_count = properties
        .iter()
        .filter_map(|property| property.drop_shadow_index())
        .filter_map(|index| {
            index.checked_sub(
                qicut_openfilm_page_shadow::QICUT_PAGE_BOX_SHADOW_ANIMATION_PROPERTY_OFFSET,
            )
        })
        .max()
        .map_or(0, |index| index + 1);
    let effects = if value.trim().eq_ignore_ascii_case("none") {
        Vec::new()
    } else {
        qicut_openfilm_page_shadow::qicut_parse_page_box_shadows(
            value,
            text_font_size_px,
            stage_dimensions,
            qicut_page_css_value(declarations, "color").unwrap_or("black"),
        )?
    };
    let aligned =
        qicut_openfilm_page_shadow::qicut_align_page_box_shadow_list(&effects, target_count)?;
    properties
        .iter()
        .map(|property| {
            let index = property
                .drop_shadow_index()
                .and_then(|index| {
                    index.checked_sub(
                        qicut_openfilm_page_shadow::QICUT_PAGE_BOX_SHADOW_ANIMATION_PROPERTY_OFFSET,
                    )
                })
                .ok_or_else(|| {
                    "box-shadow track index is outside the supported range".to_owned()
                })?;
            let value = match aligned.get(index).and_then(Option::as_ref) {
                Some(effect) => qicut_css_drop_shadow_effect_value(effect.clone())?,
                None => qicut_css_transparent_drop_shadow(),
            };
            Ok((*property, value))
        })
        .collect()
}

fn qicut_css_box_shadow_animation_baseline(
    property: QiCutAnimatedProperty,
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
    text_font_size_px: f64,
) -> QiCutValue {
    let Some(index) = property.drop_shadow_index().and_then(|index| {
        index.checked_sub(
            qicut_openfilm_page_shadow::QICUT_PAGE_BOX_SHADOW_ANIMATION_PROPERTY_OFFSET,
        )
    }) else {
        return qicut_css_transparent_drop_shadow();
    };
    let value = qicut_page_css_value(declarations, "box-shadow").unwrap_or("none");
    if value.trim().eq_ignore_ascii_case("none") {
        return qicut_css_transparent_drop_shadow();
    }
    qicut_openfilm_page_shadow::qicut_parse_page_box_shadows(
        value,
        text_font_size_px,
        stage_dimensions,
        qicut_page_css_value(declarations, "color").unwrap_or("black"),
    )
    .ok()
    .and_then(|effects| (!effects.is_empty()).then(|| effects[index % effects.len()].clone()))
    .and_then(|effect| qicut_css_drop_shadow_effect_value(effect).ok())
    .unwrap_or_else(qicut_css_transparent_drop_shadow)
}

fn qicut_css_align_box_shadow_tracks_to_baseline(
    tracks: &mut Vec<QiCutCssPropertyKeyframes>,
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
    text_font_size_px: f64,
) -> Result<(), String> {
    let property_offset =
        qicut_openfilm_page_shadow::QICUT_PAGE_BOX_SHADOW_ANIMATION_PROPERTY_OFFSET;
    let track_count = tracks
        .iter()
        .filter_map(|track| track.property.drop_shadow_index())
        .filter_map(|index| index.checked_sub(property_offset))
        .max()
        .map_or(0, |index| index + 1);
    if track_count == 0 {
        return Ok(());
    }
    let Some(first_shadow_track) = tracks.iter().find(|track| {
        track
            .property
            .drop_shadow_index()
            .is_some_and(|index| index >= property_offset)
    }) else {
        return Ok(());
    };
    let has_start_keyframe = first_shadow_track
        .frames
        .iter()
        .any(|frame| frame.progress <= f64::EPSILON);
    let has_end_keyframe = first_shadow_track
        .frames
        .iter()
        .any(|frame| frame.progress >= 1.0 - f64::EPSILON);
    if has_start_keyframe && has_end_keyframe {
        return Ok(());
    }

    let shadow_value = qicut_page_css_value(declarations, "box-shadow").unwrap_or("none");
    if shadow_value.trim().eq_ignore_ascii_case("none") {
        return Ok(());
    }
    let baseline_effects = qicut_openfilm_page_shadow::qicut_parse_page_box_shadows(
        shadow_value,
        text_font_size_px,
        stage_dimensions,
        qicut_page_css_value(declarations, "color").unwrap_or("black"),
    )?;
    let target_count = qicut_openfilm_page_shadow::qicut_page_box_shadow_track_count_with_baseline(
        track_count,
        baseline_effects.len(),
    )?;
    if target_count == track_count {
        return Ok(());
    }

    let first_track_index = tracks
        .iter()
        .position(|track| {
            track
                .property
                .drop_shadow_index()
                .is_some_and(|index| index >= property_offset)
        })
        .ok_or_else(|| "box-shadow animation tracks disappeared during alignment".to_owned())?;
    let mut expanded_tracks = Vec::with_capacity(target_count);
    for index in 0..target_count {
        let source_index = index % track_count;
        let source_property = QiCutAnimatedProperty::drop_shadow_at(property_offset + source_index)
            .ok_or_else(|| "box-shadow source track index is out of range".to_owned())?;
        let mut track = tracks
            .iter()
            .find(|track| track.property == source_property)
            .cloned()
            .ok_or_else(|| "box-shadow animation tracks are missing an indexed layer".to_owned())?;
        track.property = QiCutAnimatedProperty::drop_shadow_at(property_offset + index)
            .ok_or_else(|| "expanded box-shadow track index is out of range".to_owned())?;
        expanded_tracks.push(track);
    }
    tracks.retain(|track| !qicut_is_css_box_shadow_animation(track.property));
    tracks.splice(first_track_index..first_track_index, expanded_tracks);
    Ok(())
}

fn qicut_css_transparent_drop_shadow() -> QiCutValue {
    QiCutValue::DropShadow {
        offset_x_px: 0.0,
        offset_y_px: 0.0,
        sigma_px: 0.0,
        spread_px: 0.0,
        red: 0.0,
        green: 0.0,
        blue: 0.0,
        alpha: 0.0,
        inset: false,
    }
}

fn qicut_css_filter_keyframe_signature(
    value: &str,
) -> Result<Option<Vec<QiCutAnimatedProperty>>, String> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let tokens = qicut_css_whitespace_tokens(value);
    if tokens.is_empty() || tokens.len() > 16 {
        return Err("filter keyframes must contain 1-16 supported CSS filter functions".to_owned());
    }
    let mut properties = Vec::with_capacity(tokens.len());
    let mut drop_shadow_index = 0;
    for token in tokens {
        let Some((name, _)) = token.split_once('(') else {
            return Err("filter keyframes must contain supported CSS filter functions".to_owned());
        };
        let Some(property) = qicut_css_filter_keyframe_property(name, drop_shadow_index) else {
            return Err(format!(
                "filter keyframes do not support the {name}() function"
            ));
        };
        if name.trim().eq_ignore_ascii_case("drop-shadow") {
            drop_shadow_index += 1;
        }
        if !token.ends_with(')') || properties.contains(&property) {
            return Err(
                "filter keyframes must close each function and use each supported filter at most once"
                    .to_owned(),
            );
        }
        properties.push(property);
    }
    Ok(Some(properties))
}

fn qicut_css_filter_keyframe_value(
    property: QiCutAnimatedProperty,
    arguments: &str,
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
) -> Result<QiCutValue, String> {
    if property.is_drop_shadow() {
        if qicut_css_whitespace_tokens(arguments).iter().any(|token| {
            let token = token.to_ascii_lowercase();
            token.ends_with("vw")
                || token.ends_with("vh")
                || token.ends_with("vmin")
                || token.ends_with("vmax")
        }) {
            return qicut_parse_page_css_drop_shadow(
                arguments,
                declarations,
                16.0,
                stage_dimensions,
            )
            .and_then(qicut_css_drop_shadow_effect_value);
        }
        return qicut_parse_css_drop_shadow_value(arguments, declarations);
    }
    let (variable, fallback) = match property {
        QiCutAnimatedProperty::FilterBlurPx => {
            let resolved =
                qicut_css_resolve_filter_value(arguments, "--fx-blur", "0px", declarations)?;
            return qicut_parse_openfilm_filter_blur_px(&resolved, stage_dimensions)
                .map(|value| QiCutValue::Scalar { value });
        }
        QiCutAnimatedProperty::FilterBrightness => ("--fx-brightness", "100%"),
        QiCutAnimatedProperty::FilterContrast => ("--fx-contrast", "100%"),
        QiCutAnimatedProperty::FilterGrayscale => ("--fx-grayscale", "0%"),
        QiCutAnimatedProperty::FilterHueDeg => ("--fx-hue", "0deg"),
        QiCutAnimatedProperty::FilterInvert => ("--fx-invert", "0%"),
        QiCutAnimatedProperty::FilterSaturation => ("--fx-saturate", "100%"),
        QiCutAnimatedProperty::FilterSepia => ("--fx-sepia", "0%"),
        _ => return Err("property is not a supported CSS filter animation".to_owned()),
    };
    let resolved = qicut_css_resolve_filter_value(arguments, variable, fallback, declarations)?;
    qicut_parse_css_filter_animation_value(property, &resolved)
        .map(|value| QiCutValue::Scalar { value })
}

fn qicut_parse_css_filter_keyframe_values(
    value: &str,
    declarations: &[(String, String)],
    filter_properties: &[QiCutAnimatedProperty],
    stage_dimensions: (u32, u32),
) -> Result<Vec<(QiCutAnimatedProperty, bool, QiCutValue)>, String> {
    if value.trim().eq_ignore_ascii_case("none") {
        let identity_properties = if filter_properties.is_empty() {
            vec![QiCutAnimatedProperty::FilterDropShadow]
        } else {
            filter_properties.to_vec()
        };
        return Ok(identity_properties
            .into_iter()
            .map(|property| {
                let value = match property {
                    QiCutAnimatedProperty::FilterDropShadow
                    | QiCutAnimatedProperty::FilterDropShadowAt { .. } => QiCutValue::DropShadow {
                        offset_x_px: 0.0,
                        offset_y_px: 0.0,
                        sigma_px: 0.0,
                        spread_px: 0.0,
                        red: 0.0,
                        green: 0.0,
                        blue: 0.0,
                        alpha: 0.0,
                        inset: false,
                    },
                    QiCutAnimatedProperty::FilterHueDeg => QiCutValue::Scalar { value: 0.0 },
                    QiCutAnimatedProperty::FilterBrightness
                    | QiCutAnimatedProperty::FilterContrast
                    | QiCutAnimatedProperty::FilterSaturation => QiCutValue::Scalar { value: 1.0 },
                    _ => QiCutValue::Scalar { value: 0.0 },
                };
                (property, false, value)
            })
            .collect());
    }
    let tokens = qicut_css_whitespace_tokens(value);
    if tokens.is_empty() || tokens.len() > 16 {
        return Err("filter keyframes must contain 1-16 supported CSS filter functions".to_owned());
    }
    let mut values = Vec::with_capacity(tokens.len());
    let mut properties = Vec::with_capacity(tokens.len());
    let mut drop_shadow_index = 0;
    for token in tokens {
        let Some((name, arguments)) = token.split_once('(') else {
            return Err("filter keyframes must contain supported CSS filter functions".to_owned());
        };
        let Some(arguments) = arguments.strip_suffix(')') else {
            return Err(format!("{name}() has no closing parenthesis"));
        };
        let Some(property) = qicut_css_filter_keyframe_property(name, drop_shadow_index) else {
            return Err(format!(
                "filter keyframes do not support the {}() function",
                name.trim()
            ));
        };
        if name.trim().eq_ignore_ascii_case("drop-shadow") {
            drop_shadow_index += 1;
        }
        if properties.contains(&property) {
            return Err(format!(
                "filter keyframes cannot repeat the {property:?} function"
            ));
        }
        let parsed =
            qicut_css_filter_keyframe_value(property, arguments, declarations, stage_dimensions)?;
        properties.push(property);
        values.push((property, false, parsed));
    }
    Ok(values)
}

fn qicut_css_filter_identity_value(property: QiCutAnimatedProperty) -> Option<QiCutValue> {
    Some(match property {
        QiCutAnimatedProperty::FilterBrightness
        | QiCutAnimatedProperty::FilterContrast
        | QiCutAnimatedProperty::FilterSaturation => QiCutValue::Scalar { value: 1.0 },
        QiCutAnimatedProperty::FilterHueDeg
        | QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert
        | QiCutAnimatedProperty::FilterBlurPx
        | QiCutAnimatedProperty::FilterGlowPx => QiCutValue::Scalar { value: 0.0 },
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => QiCutValue::DropShadow {
            offset_x_px: 0.0,
            offset_y_px: 0.0,
            sigma_px: 0.0,
            spread_px: 0.0,
            red: 0.0,
            green: 0.0,
            blue: 0.0,
            alpha: 0.0,
            inset: false,
        },
        _ => return None,
    })
}

fn qicut_css_filter_function_signature(
    functions: &[(QiCutAnimatedProperty, QiCutValue)],
) -> Vec<QiCutAnimatedProperty> {
    functions.iter().map(|(property, _)| *property).collect()
}

fn qicut_css_filter_static_keyframe_functions(
    value: &str,
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
    text_font_size_px: f64,
) -> Result<Vec<(QiCutAnimatedProperty, QiCutValue)>, String> {
    let tokens = qicut_css_whitespace_tokens(value);
    if tokens.is_empty() || tokens.len() > 16 {
        return Err("filter keyframes must contain 1-16 supported CSS filter functions".to_owned());
    }
    let mut functions = Vec::with_capacity(tokens.len());
    let mut drop_shadow_index = 0;
    for token in tokens {
        let Some((name, arguments)) = token.split_once('(') else {
            return Err("filter keyframes must contain supported CSS filter functions".to_owned());
        };
        let Some(arguments) = arguments.strip_suffix(')') else {
            return Err(format!("{}() has no closing parenthesis", name.trim()));
        };
        let Some(property) = qicut_css_filter_keyframe_property(name, drop_shadow_index) else {
            return Err(format!(
                "filter keyframes do not support the {}() function",
                name.trim()
            ));
        };
        if property.is_drop_shadow() {
            drop_shadow_index += 1;
        }
        if functions
            .iter()
            .any(|(candidate, _)| *candidate == property)
        {
            return Err(format!(
                "filter keyframes cannot repeat the {property:?} function"
            ));
        }
        let parsed = if property.is_drop_shadow() {
            qicut_parse_page_css_drop_shadow(
                arguments,
                declarations,
                text_font_size_px,
                stage_dimensions,
            )
            .and_then(qicut_css_drop_shadow_effect_value)?
        } else {
            qicut_css_filter_keyframe_value(property, arguments, declarations, stage_dimensions)?
        };
        functions.push((property, parsed));
    }
    Ok(functions)
}

fn qicut_css_filter_lists_interpolate(
    left: &[(QiCutAnimatedProperty, QiCutValue)],
    right: &[(QiCutAnimatedProperty, QiCutValue)],
) -> bool {
    let shared_length = left.len().min(right.len());
    left.iter()
        .zip(right)
        .take(shared_length)
        .all(|((left_property, _), (right_property, _))| left_property == right_property)
}

fn qicut_css_filter_discrete_switch_fraction(timing: QiCutCssAnimationTiming) -> f64 {
    if let Some(steps) = timing.steps {
        let count = steps.count.max(1) as f64;
        return match steps.position {
            QiCutCssStepPosition::Start => ((count * 0.5).ceil() - 1.0).max(0.0) / count,
            QiCutCssStepPosition::End => (count * 0.5).ceil() / count,
            QiCutCssStepPosition::None => (((count - 1.0) * 0.5).ceil()).max(1.0) / count,
            QiCutCssStepPosition::Both => {
                let step = (((count + 1.0) * 0.5).ceil() - 1.0).max(0.0);
                step / count
            }
        }
        .clamp(0.0, 1.0);
    }
    if timing.easing == QiCutEasing::Linear {
        return 0.5;
    }
    let Some(curve) = timing.bezier else {
        return 1.0;
    };
    let mut left = 0.0;
    for sample_index in 1..=4096 {
        let right = sample_index as f64 / 4096.0;
        if curve.sample(right) < 0.5 {
            left = right;
            continue;
        }
        let mut lower = left;
        let mut upper = right;
        for _ in 0..32 {
            let middle = (lower + upper) * 0.5;
            if curve.sample(middle) < 0.5 {
                lower = middle;
            } else {
                upper = middle;
            }
        }
        return upper;
    }
    1.0
}

fn qicut_css_filter_animation_keyframe_tracks(
    definition: &QiCutCssKeyframes,
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
    text_font_size_px: f64,
    default_timing: QiCutCssAnimationTiming,
) -> Result<QiCutCssFilterAnimationTracks, String> {
    if definition.filter_keyframes_invalid {
        return Err(
            "the CSS filter keyframe list is invalid or mixes filter animation sources".to_owned(),
        );
    }
    if definition.filter_keyframes.is_empty() {
        return Ok(QiCutCssFilterAnimationTracks::default());
    }
    let static_filter = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "filter")
        .map_or("none", |(_, value)| value.as_str());
    let static_functions = if static_filter.trim().eq_ignore_ascii_case("none") {
        Vec::new()
    } else {
        qicut_css_filter_static_keyframe_functions(
            static_filter,
            declarations,
            stage_dimensions,
            text_font_size_px,
        )?
    };
    let static_keyframe = QiCutCssFilterKeyframe {
        progress: 0.0,
        functions: static_functions.clone(),
        timing: None,
    };
    let mut states = definition.filter_keyframes.clone();
    if states
        .first()
        .is_some_and(|keyframe| keyframe.progress > 0.0)
    {
        states.insert(0, static_keyframe.clone());
    }
    if states
        .last()
        .is_some_and(|keyframe| keyframe.progress < 1.0)
    {
        states.push(QiCutCssFilterKeyframe {
            progress: 1.0,
            functions: static_functions.clone(),
            timing: None,
        });
    }
    if states.is_empty() {
        return Ok(QiCutCssFilterAnimationTracks::default());
    }

    let mut order_sequences = Vec::with_capacity(states.len() + 1);
    if !static_functions.is_empty() {
        order_sequences.push(qicut_css_filter_function_signature(&static_functions));
    }
    order_sequences.extend(
        states
            .iter()
            .filter(|state| !state.functions.is_empty())
            .map(|state| qicut_css_filter_function_signature(&state.functions)),
    );
    let chain_order = qicut_css_filter_merge_function_order(&order_sequences)?;
    let properties = chain_order.clone();
    let mut tracks = Vec::with_capacity(properties.len());
    for property in properties {
        let mut frames = Vec::<QiCutCssPropertyKeyframe>::new();
        let value_for = |state: &QiCutCssFilterKeyframe| {
            state
                .functions
                .iter()
                .find(|(candidate, _)| *candidate == property)
                .map_or_else(
                    || qicut_css_filter_identity_value(property),
                    |(_, value)| Some(value.clone()),
                )
                .expect("filter function properties have an identity value")
        };
        for (index, state) in states.iter().enumerate() {
            let next = states.get(index + 1);
            let current_value = value_for(state);
            let current_timing = state.timing.unwrap_or(default_timing);
            let switch_fraction = next
                .filter(|next| {
                    !qicut_css_filter_lists_interpolate(&state.functions, &next.functions)
                })
                .map(|_| qicut_css_filter_discrete_switch_fraction(current_timing));
            if let Some(next) = next {
                if let Some(switch_fraction) = switch_fraction {
                    if switch_fraction <= f64::EPSILON {
                        qicut_css_filter_push_property_keyframe(
                            &mut frames,
                            state.progress,
                            value_for(next),
                            QiCutCssAnimationTiming {
                                easing: QiCutEasing::Hold,
                                bezier: None,
                                steps: None,
                            },
                        );
                    } else {
                        qicut_css_filter_push_property_keyframe(
                            &mut frames,
                            state.progress,
                            current_value,
                            QiCutCssAnimationTiming {
                                easing: QiCutEasing::Hold,
                                bezier: None,
                                steps: None,
                            },
                        );
                        if switch_fraction < 1.0 - f64::EPSILON {
                            let switch_progress =
                                state.progress + (next.progress - state.progress) * switch_fraction;
                            qicut_css_filter_push_property_keyframe(
                                &mut frames,
                                switch_progress,
                                value_for(next),
                                QiCutCssAnimationTiming {
                                    easing: QiCutEasing::Hold,
                                    bezier: None,
                                    steps: None,
                                },
                            );
                        }
                    }
                } else {
                    qicut_css_filter_push_property_keyframe(
                        &mut frames,
                        state.progress,
                        current_value,
                        current_timing,
                    );
                }
            } else {
                qicut_css_filter_push_property_keyframe(
                    &mut frames,
                    state.progress,
                    current_value,
                    current_timing,
                );
            }
        }
        if !frames.is_empty() {
            tracks.push(QiCutCssPropertyKeyframes {
                property,
                relative_to_base: false,
                from_transform_property: false,
                source_is_stroke_dashoffset: false,
                frames,
            });
        }
    }
    Ok(QiCutCssFilterAnimationTracks {
        tracks,
        chain_order,
    })
}

fn qicut_css_filter_push_property_keyframe(
    frames: &mut Vec<QiCutCssPropertyKeyframe>,
    progress: f64,
    value: QiCutValue,
    timing: QiCutCssAnimationTiming,
) {
    let frame = QiCutCssPropertyKeyframe {
        progress,
        value,
        background_layer_values: None,
        background_gradient_signatures: None,
        translate_percent_axes: 0,
        translate_percent_offset_px: (0.0, 0.0),
        background_size_contains_auto: false,
        background_size_auto_layers: None,
        deferred_transform_declarations: None,
        timing: Some(timing),
    };
    if let Some(existing) = frames
        .last_mut()
        .filter(|existing| existing.progress == progress)
    {
        *existing = frame;
    } else {
        frames.push(frame);
    }
}

fn qicut_parse_css_svg_stroke_length(value: &str) -> Option<f64> {
    let value = value.trim();
    let number = value.strip_suffix("px").unwrap_or(value).trim();
    if number.contains('%') || number.is_empty() {
        return None;
    }
    number
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

fn qicut_parse_css_svg_stroke_dash_length(value: &str) -> Option<f64> {
    let mut components = value
        .split(|character: char| character.is_ascii_whitespace() || character == ',')
        .filter(|component| !component.is_empty());
    let first = components.next()?;
    let second = components.next();
    if components.next().is_some() || second.is_some_and(|other| other != first) {
        return None;
    }
    qicut_parse_css_svg_stroke_length(first).filter(|length| *length > 0.0)
}

fn qicut_css_svg_stroke_trim_percent(offset: f64, dash_length: f64) -> Option<f64> {
    (offset.is_finite()
        && dash_length.is_finite()
        && dash_length > 0.0
        && (0.0..=dash_length).contains(&offset))
    .then_some(100.0 * (1.0 - offset / dash_length))
}

fn qicut_css_transform_uses_font_relative_length(declarations: &[(String, String)]) -> bool {
    ["transform", "translate"]
        .iter()
        .filter_map(|property| qicut_page_css_value(declarations, property))
        .any(|value| value.to_ascii_lowercase().contains("em"))
}

fn qicut_css_transform_uses_unresolved_variable(declarations: &[(String, String)]) -> bool {
    ["transform", "translate", "rotate", "scale"]
        .iter()
        .filter_map(|property| qicut_page_css_value(declarations, property))
        .any(|value| value.to_ascii_lowercase().contains("var("))
}

fn qicut_css_transform_references_keyframed_custom_property(
    keyframe_declarations: &[(String, String)],
) -> bool {
    let variables = keyframe_declarations
        .iter()
        .filter(|(property, _)| property.starts_with("--"))
        .map(|(property, _)| property.as_str())
        .collect::<Vec<_>>();
    !variables.is_empty()
        && keyframe_declarations
            .iter()
            .filter(|(property, _)| {
                matches!(
                    property.as_str(),
                    "transform" | "translate" | "rotate" | "scale"
                )
            })
            .any(|(_, value)| {
                value.to_ascii_lowercase().contains("var(")
                    && variables
                        .iter()
                        .any(|variable| qicut_css_value_references_custom_property(value, variable))
            })
}

fn qicut_parse_css_keyframe_values(
    declarations: &[(String, String)],
    keyframe_declarations: &[(String, String)],
    options: QiCutCssKeyframeParseOptions<'_>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> QiCutParsedCssKeyframeValues {
    let QiCutCssKeyframeParseOptions {
        animation_name,
        stage_dimensions,
        include_3d_transform_channels,
        incompatible_3d_transform_keyframes,
        filter_properties,
        allow_stroke_trim,
        allow_background_gradient_geometry,
        allow_background_gradient_stops,
        allow_text_color,
        allow_background_color,
    } = options;
    let declaration = |property: &str| {
        declarations
            .iter()
            .rev()
            .find(|(name, _)| name == property)
            .map(|(_, value)| value.as_str())
    };
    let mut values = Vec::new();
    let mut background_layer_values = Vec::new();
    let mut background_gradient_signatures = None;
    let mut background_url_sources = keyframe_declarations
        .iter()
        .any(|(property, _)| property == "background-image")
        .then(|| {
            QiCutCssBackgroundUrlSources::from(
                qicut_static_page_background_image_sources(declarations).unwrap_or_default(),
            )
        });
    let mut invalid = Vec::new();
    let background_size_auto_layers = declaration("background-size").map(|value| {
        Arc::<[bool]>::from(
            qicut_css_split_top_level(value, ',')
                .iter()
                .map(|layer| {
                    qicut_page_css_space_tokens(layer)
                        .iter()
                        .any(|token| token.eq_ignore_ascii_case("auto"))
                })
                .collect::<Vec<_>>(),
        )
    });
    let mut translate_percent_axes = 0_u8;
    let mut translate_percent_offset_px = (0.0, 0.0);
    let mut deferred_transform_declarations = None;
    let animated_property = QiCutAnimatedProperty::Anchor;
    let first = keyframe_declarations
        .iter()
        .any(|(property, _)| property == "--fx-ax")
        .then(|| declaration("--fx-ax"))
        .flatten();
    let second = keyframe_declarations
        .iter()
        .any(|(property, _)| property == "--fx-ay")
        .then(|| declaration("--fx-ay"))
        .flatten();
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
        (Some(value), None) | (None, Some(value)) => {
            let property = if first.is_some() {
                QiCutAnimatedProperty::AnchorX
            } else {
                QiCutAnimatedProperty::AnchorY
            };
            match qicut_parse_css_length(value) {
                Ok(value) if value.abs() <= 65_536.0 => {
                    values.push((property, false, QiCutValue::Scalar { value }));
                }
                Ok(_) => {
                    invalid.push(property);
                    qicut_push_diagnostic(
                        diagnostics,
                        "invalid_css_keyframe_value",
                        1,
                        format!(
                            "@keyframes {animation_name} {property:?} exceeds QiCut's anchor bound."
                        ),
                    );
                }
                Err(message) => {
                    invalid.push(property);
                    qicut_push_diagnostic(
                        diagnostics,
                        "invalid_css_keyframe_value",
                        1,
                        format!(
                            "@keyframes {animation_name} has an invalid {property:?} value: {message}."
                        ),
                    );
                }
            }
        }
    }
    if allow_stroke_trim
        && keyframe_declarations
            .iter()
            .any(|(property, _)| property == "--fx-trim")
        && let Some(value) = declaration("--fx-trim")
    {
        let property = QiCutAnimatedProperty::StrokeTrimPercent;
        match value.trim().parse::<f64>() {
            Ok(value) if value.is_finite() && (0.0..=100.0).contains(&value) => {
                values.push((property, false, QiCutValue::Scalar { value }));
            }
            _ => {
                invalid.push(property);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an invalid --fx-trim value; use a number from 0 through 100."
                    ),
                );
            }
        }
    }
    if allow_stroke_trim
        && !keyframe_declarations
            .iter()
            .any(|(property, _)| property == "--fx-trim")
        && let Some(value) = keyframe_declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "stroke-dashoffset")
            .map(|(_, value)| value)
    {
        let property = QiCutAnimatedProperty::StrokeTrimPercent;
        match qicut_parse_css_svg_stroke_length(value) {
            Some(value) if value.abs() <= 65_536.0 => {
                values.push((property, false, QiCutValue::Scalar { value }));
            }
            _ => {
                invalid.push(property);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an invalid SVG stroke-dashoffset value; use one finite unitless or px length."
                    ),
                );
            }
        }
    }
    if allow_background_gradient_stops
        && keyframe_declarations
            .iter()
            .any(|(property, _)| matches!(property.as_str(), "background" | "background-image"))
    {
        match qicut_page_css_gradient_keyframe_layers(declarations, keyframe_declarations) {
            Ok(Some(gradient_layers)) => {
                background_url_sources = Some(QiCutCssBackgroundUrlSources::from(
                    gradient_layers.url_sources,
                ));
                let gradient_layers = gradient_layers.gradients;
                if !gradient_layers.is_empty() {
                    let signatures = gradient_layers
                        .iter()
                        .map(|(css_layer_index, gradient)| {
                            (
                                *css_layer_index,
                                qicut_page_gradient_stop_structure(gradient),
                            )
                        })
                        .collect::<Vec<_>>();
                    let stop_count = gradient_layers
                        .first()
                        .map_or(0, |(_, gradient)| gradient.stops.len());
                    if gradient_layers
                        .iter()
                        .any(|(_, gradient)| gradient.stops.len() != stop_count)
                    {
                        let property = QiCutAnimatedProperty::background_gradient_stop_color_at(0)
                            .expect("the first CSS gradient stop is supported");
                        invalid.push(property);
                        qicut_push_diagnostic(
                            diagnostics,
                            "animated_gradient_stop_count_mismatch",
                            1,
                            format!(
                                "@keyframes {animation_name} background image layers must use the same number of color stops to animate them as editable tracks."
                            ),
                        );
                    } else {
                        background_gradient_signatures =
                            Some(QiCutCssBackgroundGradientSignatures::from(signatures));
                        for stop_index in 0..stop_count {
                            let property =
                                QiCutAnimatedProperty::background_gradient_stop_color_at(
                                    stop_index,
                                )
                                .expect("CSS gradients are bounded to sixteen color stops");
                            let layer_values = gradient_layers
                                .iter()
                                .map(|(css_layer_index, gradient)| {
                                    (
                                        *css_layer_index,
                                        QiCutValue::Color {
                                            value: gradient.stops[stop_index].color.clone(),
                                        },
                                    )
                                })
                                .collect::<Vec<_>>();
                            if let Some((_, value)) = layer_values.first() {
                                values.push((property, false, value.clone()));
                            }
                            background_layer_values.push((
                                property,
                                QiCutCssBackgroundLayerValues::from(layer_values),
                            ));
                        }
                    }
                }
            }
            Ok(None) => {}
            Err(message) => {
                let property = QiCutAnimatedProperty::background_gradient_stop_color_at(0)
                    .expect("the first CSS gradient stop is supported");
                invalid.push(property);
                qicut_push_diagnostic(
                    diagnostics,
                    "unsupported_animated_gradient_stops",
                    1,
                    format!(
                        "@keyframes {animation_name} gradient stop colors were not imported: {message}."
                    ),
                );
            }
        }
    }
    if allow_background_gradient_stops {
        for (property_name, value) in keyframe_declarations {
            let Some(stop_index) = qicut_css_gradient_stop_custom_property_index(property_name)
            else {
                continue;
            };
            let property =
                QiCutAnimatedProperty::background_gradient_stop_color_at(usize::from(stop_index))
                    .expect("gradient stop custom property indices are bounded to sixteen");
            if let Some(value) = qicut_page_color_to_native(value) {
                values.push((property, false, QiCutValue::Color { value }));
            } else {
                invalid.push(property);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_animated_gradient_stop_color",
                    1,
                    format!(
                        "@keyframes {animation_name} has an unsupported color for gradient stop {}.",
                        usize::from(stop_index) + 1
                    ),
                );
            }
        }
    }
    if allow_background_gradient_geometry {
        for (css_property, property) in [
            (
                "background-position",
                QiCutAnimatedProperty::BackgroundGradientPosition,
            ),
            (
                "background-size",
                QiCutAnimatedProperty::BackgroundGradientSize,
            ),
        ] {
            if !keyframe_declarations
                .iter()
                .any(|(name, _)| name == css_property)
            {
                continue;
            }
            let Some(value) = declaration(css_property) else {
                continue;
            };
            let layer_values = qicut_css_split_top_level(value, ',');
            let parsed = if layer_values.is_empty()
                || layer_values.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS
            {
                Err(format!(
                    "{css_property} keyframes must contain 1-{QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} layer values"
                ))
            } else {
                layer_values
                    .iter()
                    .map(|layer| {
                        qicut_parse_css_background_geometry_keyframe_value(property, layer)
                    })
                    .collect::<Result<Vec<_>, _>>()
            };
            match parsed {
                Ok(layer_values) => {
                    if let Some(value) = layer_values.first() {
                        values.push((property, false, value.clone()));
                    }
                    if layer_values.len() > 1 {
                        let layer_values = layer_values.into_iter().enumerate().collect::<Vec<_>>();
                        background_layer_values
                            .push((property, QiCutCssBackgroundLayerValues::from(layer_values)));
                    }
                }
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
        if keyframe_declarations
            .iter()
            .any(|(property, _)| property == "background")
            && qicut_static_page_background_image_sources(declarations).is_some()
        {
            match qicut_css_background_shorthand_position_keyframe_values(
                declarations,
                keyframe_declarations,
                allow_background_color,
            ) {
                Ok(layer_values) => {
                    if allow_background_color {
                        values.push((QiCutAnimatedProperty::ShapeColor, false, layer_values.color));
                    }
                    let property = QiCutAnimatedProperty::BackgroundGradientPosition;
                    if let Some((_, value)) = layer_values.positions.first() {
                        values.push((property, false, value.clone()));
                    }
                    if layer_values.positions.len() > 1 {
                        background_layer_values.push((
                            property,
                            QiCutCssBackgroundLayerValues::from(layer_values.positions),
                        ));
                    }
                    if let Some(layer_sizes) = layer_values.sizes {
                        let property = QiCutAnimatedProperty::BackgroundGradientSize;
                        if let Some((_, value)) = layer_sizes.first() {
                            values.push((property, false, value.clone()));
                        }
                        if layer_sizes.len() > 1 {
                            background_layer_values
                                .push((property, QiCutCssBackgroundLayerValues::from(layer_sizes)));
                        }
                    }
                }
                Err(message) => {
                    invalid.push(QiCutAnimatedProperty::BackgroundGradientPosition);
                    invalid.push(QiCutAnimatedProperty::BackgroundGradientSize);
                    if allow_background_color {
                        invalid.push(QiCutAnimatedProperty::ShapeColor);
                    }
                    qicut_push_diagnostic(
                        diagnostics,
                        "unsupported_css_background_shorthand_keyframe",
                        1,
                        format!(
                            "@keyframes {animation_name} background shorthand values were not imported: {message}."
                        ),
                    );
                }
            }
        }
    }
    if allow_text_color
        && keyframe_declarations
            .iter()
            .any(|(property, _)| property == "color")
        && let Some(value) = declaration("color")
    {
        match qicut_openfilm_text_style_color(value) {
            Some(value) => values.push((
                QiCutAnimatedProperty::TextColor,
                false,
                QiCutValue::Color { value },
            )),
            None => {
                invalid.push(QiCutAnimatedProperty::TextColor);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an unsupported text color value; use a CSS named color, hexadecimal color, or supported color function."
                    ),
                );
            }
        }
    }
    if let Some(value) = declaration("letter-spacing") {
        values.push((
            QiCutAnimatedProperty::TextLetterSpacingPx,
            false,
            QiCutValue::Text {
                value: value.trim().to_owned(),
            },
        ));
    }
    if allow_background_color
        && keyframe_declarations
            .iter()
            .any(|(property, _)| property == "background-color")
        && let Some(value) = declaration("background-color")
    {
        match qicut_page_color_to_native(value) {
            Some(value) => values.push((
                QiCutAnimatedProperty::ShapeColor,
                false,
                QiCutValue::Color { value },
            )),
            None => {
                invalid.push(QiCutAnimatedProperty::ShapeColor);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an unsupported background-color value; use a CSS named color, hexadecimal, rgb(), rgba(), hsl(), or hsla() color."
                    ),
                );
            }
        }
    }
    if declaration("transform").is_none()
        && let Some(value) = declaration("translate")
    {
        match qicut_parse_css_translate(value, stage_dimensions) {
            Ok((x, y, percent_axes, pixel_offset_px)) => {
                translate_percent_axes = percent_axes;
                translate_percent_offset_px = pixel_offset_px;
                values.push((
                    QiCutAnimatedProperty::Position,
                    true,
                    QiCutValue::Vector2 { x, y },
                ));
            }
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
    if declaration("transform").is_none()
        && let Some(value) = declaration("scale")
    {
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
    if declaration("transform").is_none()
        && let Some(value) = declaration("rotate")
    {
        let parsed_3d_rotation = include_3d_transform_channels
            .then(|| qicut_parse_css_individual_3d_rotation(value))
            .flatten();
        if let Some(parsed_3d_rotation) = parsed_3d_rotation {
            match parsed_3d_rotation {
                Ok((property, degrees)) if !incompatible_3d_transform_keyframes => {
                    values.push((property, false, QiCutValue::Scalar { value: degrees }));
                }
                Ok((property, degrees)) if degrees.abs() <= f64::EPSILON => {
                    values.push((property, false, QiCutValue::Scalar { value: degrees }));
                }
                Ok((property, _)) => {
                    invalid.push(property);
                    qicut_push_diagnostic(
                        diagnostics,
                        "incompatible_css_3d_rotation_axes",
                        1,
                        format!(
                            "@keyframes {animation_name} changes its 3D rotation axis; use one X or Y axis for the whole animation."
                        ),
                    );
                }
                Err(message) => {
                    invalid.extend([
                        QiCutAnimatedProperty::RotationXDeg,
                        QiCutAnimatedProperty::RotationYDeg,
                    ]);
                    qicut_push_diagnostic(
                        diagnostics,
                        "invalid_css_keyframe_value",
                        1,
                        format!(
                            "@keyframes {animation_name} has an invalid 3D rotate value: {message}."
                        ),
                    );
                }
            }
        } else {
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
    }
    if let Some(value) = declaration("transform") {
        let transform_properties = ["translate", "scale", "rotate"];
        let has_individual_transform = transform_properties
            .iter()
            .any(|property| declaration(property).is_some());
        let has_font_relative_transform_length =
            qicut_css_transform_uses_font_relative_length(declarations);
        let has_unresolved_transform_variable =
            qicut_css_transform_uses_unresolved_variable(declarations);
        let has_keyframed_transform_custom_property =
            qicut_css_transform_references_keyframed_custom_property(keyframe_declarations);
        let has_keyframed_font_size = keyframe_declarations
            .iter()
            .any(|(property, _)| property == "font-size");
        let has_percentage = ["transform", "translate", "rotate", "scale"]
            .iter()
            .filter_map(|property| declaration(property))
            .any(|value| value.contains('%'));
        let reference_dimensions = if has_percentage {
            (0, 0)
        } else {
            stage_dimensions
        };
        let simple_3d_rotation = if has_individual_transform || has_percentage {
            None
        } else {
            qicut_parse_css_3d_axis_rotation(value).and_then(Result::ok)
        };
        let css_perspective_transform = if include_3d_transform_channels {
            qicut_parse_css_perspective_transform(value, stage_dimensions)
        } else {
            Ok(None)
        };
        let identity_transform = value.trim().eq_ignore_ascii_case("none")
            || simple_3d_rotation.is_some_and(|(_, degrees)| degrees.abs() <= f64::EPSILON);
        let has_incompatible_3d_transform = include_3d_transform_channels
            && incompatible_3d_transform_keyframes
            && !identity_transform;
        let parsed_transform = if has_keyframed_transform_custom_property {
            Err("transform depends on a custom property changed by CSS keyframes".to_owned())
        } else if has_unresolved_transform_variable {
            qicut_parse_css_transform("none", stage_dimensions)
        } else if let Err(message) = &css_perspective_transform {
            Err(message.clone())
        } else if has_font_relative_transform_length && has_keyframed_font_size {
            Err(
                "font-relative transform cannot be resolved alongside font-size keyframes"
                    .to_owned(),
            )
        } else if has_incompatible_3d_transform {
            Err("CSS 3D keyframes must use one standalone X or Y rotation axis".to_owned())
        } else if simple_3d_rotation.is_some() || matches!(&css_perspective_transform, Ok(Some(_)))
        {
            qicut_parse_css_transform("none", stage_dimensions)
        } else if has_individual_transform {
            qicut_parse_static_css_transform(declarations, stage_dimensions, reference_dimensions)
                .map_err(|(_, message)| message)
        } else if has_percentage {
            qicut_parse_css_animation_transform_with_reference_dimensions_and_font_size(
                value,
                stage_dimensions,
                reference_dimensions,
                16.0,
            )
        } else {
            qicut_parse_css_animation_transform_with_reference_dimensions_and_font_size(
                value,
                stage_dimensions,
                stage_dimensions,
                16.0,
            )
        };
        match parsed_transform {
            Ok(transform) => {
                if has_percentage
                    || has_font_relative_transform_length
                    || has_unresolved_transform_variable
                {
                    let declarations = ["transform", "translate", "rotate", "scale"]
                        .iter()
                        .filter_map(|property| {
                            declaration(property)
                                .map(|value| ((*property).to_owned(), value.to_owned()))
                        })
                        .collect::<Vec<_>>();
                    deferred_transform_declarations =
                        Some(Arc::from(declarations.into_boxed_slice()));
                }
                values.extend([
                    (
                        QiCutAnimatedProperty::Position,
                        true,
                        QiCutValue::Vector2 {
                            x: transform.translate_x_px,
                            y: transform.translate_y_px,
                        },
                    ),
                    (
                        QiCutAnimatedProperty::Scale,
                        true,
                        QiCutValue::Vector2 {
                            x: transform.scale_x,
                            y: transform.scale_y,
                        },
                    ),
                    (
                        QiCutAnimatedProperty::RotationDeg,
                        false,
                        QiCutValue::Scalar {
                            value: if simple_3d_rotation.is_some_and(|(property, _)| {
                                property == QiCutAnimatedProperty::RotationDeg
                            }) {
                                simple_3d_rotation
                                    .map_or(transform.rotation_deg, |(_, value)| value)
                            } else {
                                transform.rotation_deg
                            },
                        },
                    ),
                ]);
                if include_3d_transform_channels {
                    let css_perspective_transform = css_perspective_transform
                        .as_ref()
                        .ok()
                        .and_then(|transform| *transform);
                    values.extend([
                        (
                            QiCutAnimatedProperty::DepthPx,
                            false,
                            QiCutValue::Scalar { value: 0.0 },
                        ),
                        (
                            QiCutAnimatedProperty::RotationXDeg,
                            false,
                            QiCutValue::Scalar {
                                value: css_perspective_transform.map_or_else(
                                    || {
                                        simple_3d_rotation.map_or(0.0, |(property, value)| {
                                            if property == QiCutAnimatedProperty::RotationXDeg {
                                                value
                                            } else {
                                                0.0
                                            }
                                        })
                                    },
                                    |transform| transform.rotation_x_deg,
                                ),
                            },
                        ),
                        (
                            QiCutAnimatedProperty::RotationYDeg,
                            false,
                            QiCutValue::Scalar {
                                value: css_perspective_transform.map_or_else(
                                    || {
                                        simple_3d_rotation.map_or(0.0, |(property, value)| {
                                            if property == QiCutAnimatedProperty::RotationYDeg {
                                                value
                                            } else {
                                                0.0
                                            }
                                        })
                                    },
                                    |transform| transform.rotation_y_deg,
                                ),
                            },
                        ),
                    ]);
                    if let Some(transform) = css_perspective_transform {
                        values.push((
                            QiCutAnimatedProperty::PerspectiveStrength,
                            false,
                            QiCutValue::Scalar {
                                value: transform.perspective_strength,
                            },
                        ));
                    }
                }
            }
            Err(message) => {
                invalid.extend([
                    QiCutAnimatedProperty::Position,
                    QiCutAnimatedProperty::Scale,
                    QiCutAnimatedProperty::RotationDeg,
                ]);
                if include_3d_transform_channels {
                    invalid.extend([
                        QiCutAnimatedProperty::DepthPx,
                        QiCutAnimatedProperty::PerspectiveStrength,
                        QiCutAnimatedProperty::RotationXDeg,
                        QiCutAnimatedProperty::RotationYDeg,
                    ]);
                }
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_transform",
                    1,
                    format!(
                        "@keyframes {animation_name} has a transform composition that QiCut cannot represent: {message}."
                    ),
                );
            }
        }
    }
    for (css_property, property) in [
        ("--fx-z", QiCutAnimatedProperty::DepthPx),
        (
            "--fx-perspective-strength",
            QiCutAnimatedProperty::PerspectiveStrength,
        ),
        ("--fx-rx", QiCutAnimatedProperty::RotationXDeg),
        ("--fx-ry", QiCutAnimatedProperty::RotationYDeg),
    ] {
        let Some(value) = declaration(css_property) else {
            continue;
        };
        let parsed = if property == QiCutAnimatedProperty::DepthPx {
            qicut_parse_css_length(value)
        } else if property == QiCutAnimatedProperty::PerspectiveStrength {
            value
                .trim()
                .parse::<f64>()
                .map(|coefficient| -coefficient)
                .map_err(|_| "perspective matrix coefficient must be numeric".to_owned())
        } else {
            qicut_parse_css_rotation(value)
        };
        match parsed {
            Ok(value)
                if value.abs()
                    <= if property == QiCutAnimatedProperty::DepthPx {
                        65_536.0
                    } else if property == QiCutAnimatedProperty::PerspectiveStrength {
                        1.0
                    } else {
                        36_000.0
                    } =>
            {
                values.push((property, false, QiCutValue::Scalar { value }))
            }
            Ok(_) => {
                invalid.push(property);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} {css_property} exceeds QiCut's transform bound."
                    ),
                );
            }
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
    if let Some(value) = declaration("visibility") {
        match value.trim().to_ascii_lowercase().as_str() {
            "visible" => values.push((
                QiCutAnimatedProperty::Opacity,
                true,
                QiCutValue::Scalar { value: 1.0 },
            )),
            "hidden" | "collapse" => values.push((
                QiCutAnimatedProperty::Opacity,
                true,
                QiCutValue::Scalar { value: 0.0 },
            )),
            _ => {
                invalid.push(QiCutAnimatedProperty::Opacity);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} visibility must be visible, hidden, or collapse."
                    ),
                );
            }
        }
    }
    let mask_image = declaration("mask-image").or_else(|| declaration("-webkit-mask-image"));
    let mask_composite =
        declaration("mask-composite").or_else(|| declaration("-webkit-mask-composite"));
    let mask_mode = declaration("mask-mode").or_else(|| declaration("-webkit-mask-mode"));
    let mask_size = declaration("mask-size").or_else(|| declaration("-webkit-mask-size"));
    let mask_position =
        declaration("mask-position").or_else(|| declaration("-webkit-mask-position"));
    let mask_repeat = declaration("mask-repeat").or_else(|| declaration("-webkit-mask-repeat"));
    let mask_origin = declaration("mask-origin").or_else(|| declaration("-webkit-mask-origin"));
    let mask_clip = declaration("mask-clip").or_else(|| declaration("-webkit-mask-clip"));
    if mask_image.is_some()
        || mask_composite.is_some()
        || mask_mode.is_some()
        || mask_size.is_some()
        || mask_position.is_some()
        || mask_repeat.is_some()
        || mask_origin.is_some()
        || mask_clip.is_some()
    {
        let image = mask_image.map_or_else(
            || QICUT_CSS_MASK_IMAGE_FROM_BASELINE.to_owned(),
            |value| {
                if matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "initial" | "unset"
                ) {
                    "none".to_owned()
                } else {
                    value.to_owned()
                }
            },
        );
        let layout_value = |value: Option<&str>, initial: &str| {
            value.map(|value| {
                if matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "initial" | "unset"
                ) {
                    initial.to_owned()
                } else {
                    value.to_owned()
                }
            })
        };
        let value = if image.trim().is_empty() {
            invalid.push(QiCutAnimatedProperty::CustomMaskCss);
            qicut_push_diagnostic(
                diagnostics,
                "invalid_css_keyframe_custom_mask",
                1,
                format!("@keyframes {animation_name} has an empty mask-image value."),
            );
            None
        } else {
            Some(QiCutValue::CustomMaskCss {
                value: Some(QiCutCustomMaskCss {
                    image,
                    image_asset_ids: Vec::new(),
                    composite: layout_value(mask_composite, "add"),
                    mode: layout_value(mask_mode, "match-source"),
                    size: layout_value(mask_size, "auto"),
                    position: layout_value(mask_position, "0% 0%"),
                    repeat: layout_value(mask_repeat, "repeat"),
                    origin: layout_value(mask_origin, "border-box"),
                    clip: layout_value(mask_clip, "border-box"),
                }),
            })
        };
        if let Some(value) = value {
            values.push((QiCutAnimatedProperty::CustomMaskCss, false, value));
        }
    }
    if let Some(value) = declaration("border-radius") {
        match qicut_parse_css_keyframe_corner_radii(value, stage_dimensions) {
            Ok(value) => values.push((
                QiCutAnimatedProperty::BorderRadiusPercent,
                false,
                QiCutValue::CornerRadii { value },
            )),
            Err(message) => {
                invalid.push(QiCutAnimatedProperty::BorderRadiusPercent);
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
        ("--fx-sepia", QiCutAnimatedProperty::FilterSepia),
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
    for parameter in QiCutFaceRetouchParameter::ALL {
        let css_property = parameter.openfilm_css_property();
        if !keyframe_declarations
            .iter()
            .any(|(property, _)| property == css_property)
        {
            continue;
        }
        let property = QiCutAnimatedProperty::FaceRetouch { parameter };
        let Some(value) = declaration(css_property) else {
            continue;
        };
        match value.trim().parse::<f64>() {
            Ok(value) if qicut_openfilm_face_retouch_value_in_range(property, value) => {
                values.push((property, false, QiCutValue::Scalar { value }));
            }
            _ => {
                invalid.push(property);
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an invalid {css_property} value; use a finite number within the OpenFilm control range."
                    ),
                );
            }
        }
    }
    for pigment in QiCutFaceRetouchPigment::ALL {
        let css_property = pigment.openfilm_css_property();
        if !keyframe_declarations
            .iter()
            .any(|(property, _)| property == css_property)
        {
            continue;
        }
        let property = QiCutAnimatedProperty::FaceRetouchColor { pigment };
        let Some(value) = declaration(css_property).map(str::trim) else {
            continue;
        };
        let animated_value = QiCutValue::Color {
            value: value.to_owned(),
        };
        if qicut_animated_property_value_is_valid(property, &animated_value) {
            values.push((property, false, animated_value));
        } else {
            invalid.push(property);
            qicut_push_diagnostic(
                diagnostics,
                "invalid_css_keyframe_value",
                1,
                format!(
                    "@keyframes {animation_name} has an invalid {css_property} value; use a #RRGGBB color."
                ),
            );
        }
    }
    if let Some(filter_value) = declaration("filter") {
        match qicut_parse_css_filter_keyframe_values(
            filter_value,
            declarations,
            filter_properties,
            stage_dimensions,
        ) {
            Ok(parsed) => values.extend(parsed),
            Err(message) => {
                if filter_properties.is_empty() {
                    invalid.push(QiCutAnimatedProperty::FilterDropShadow);
                } else {
                    invalid.extend(filter_properties.iter().copied());
                }
                qicut_push_diagnostic(
                    diagnostics,
                    "invalid_css_keyframe_value",
                    1,
                    format!(
                        "@keyframes {animation_name} has an unsupported filter value: {message}."
                    ),
                );
            }
        }
    }
    QiCutParsedCssKeyframeValues {
        values,
        background_layer_values,
        background_gradient_signatures,
        background_url_sources,
        background_size_auto_layers,
        invalid,
        translate_percent_axes,
        translate_percent_offset_px,
        deferred_transform_declarations,
    }
}

fn qicut_css_push_keyframe(
    tracks: &mut Vec<QiCutCssPropertyKeyframes>,
    property: QiCutAnimatedProperty,
    relative_to_base: bool,
    from_transform_property: bool,
    progress: f64,
    value: QiCutValue,
    metadata: QiCutCssKeyframeMetadata,
) {
    let QiCutCssKeyframeMetadata {
        source_is_stroke_dashoffset,
        translate_percent_axes,
        translate_percent_offset_px,
        background_size_contains_auto,
        background_layer_values,
        background_gradient_signatures,
        background_size_auto_layers,
        deferred_transform_declarations,
        timing,
    } = metadata;
    if let Some(track) = tracks.iter_mut().find(|track| {
        track.property == property
            && track.relative_to_base == relative_to_base
            && track.from_transform_property == from_transform_property
            && track.source_is_stroke_dashoffset == source_is_stroke_dashoffset
    }) {
        if property == QiCutAnimatedProperty::CustomMaskCss
            && let Some(existing) = track
                .frames
                .iter_mut()
                .find(|frame| frame.progress == progress)
            && let (
                QiCutValue::CustomMaskCss {
                    value: Some(existing_value),
                },
                QiCutValue::CustomMaskCss {
                    value: Some(next_value),
                },
            ) = (&existing.value, &value)
        {
            existing.value = QiCutValue::CustomMaskCss {
                value: Some(qicut_merge_css_custom_mask_keyframe_values(
                    existing_value,
                    next_value,
                )),
            };
            if timing.is_some() {
                existing.timing = timing;
            }
            return;
        }
        if let Some(existing) = track.frames.iter_mut().find(|frame| {
            frame.progress == progress
                && frame.value == value
                && frame.translate_percent_axes == translate_percent_axes
                && frame.translate_percent_offset_px == translate_percent_offset_px
                && frame.background_size_contains_auto == background_size_contains_auto
                && frame.background_layer_values == background_layer_values
                && frame.background_gradient_signatures == background_gradient_signatures
                && frame.background_size_auto_layers == background_size_auto_layers
                && frame.deferred_transform_declarations == deferred_transform_declarations
        }) {
            if timing.is_some() {
                existing.timing = timing;
            }
            return;
        }
        let frame = QiCutCssPropertyKeyframe {
            progress,
            value,
            background_layer_values,
            background_gradient_signatures,
            translate_percent_axes,
            translate_percent_offset_px,
            background_size_contains_auto,
            background_size_auto_layers,
            deferred_transform_declarations,
            timing,
        };
        track.frames.push(frame);
    } else {
        tracks.push(QiCutCssPropertyKeyframes {
            property,
            relative_to_base,
            from_transform_property,
            source_is_stroke_dashoffset,
            frames: vec![QiCutCssPropertyKeyframe {
                progress,
                value,
                background_layer_values,
                background_gradient_signatures,
                translate_percent_axes,
                translate_percent_offset_px,
                background_size_contains_auto,
                background_size_auto_layers,
                deferred_transform_declarations,
                timing,
            }],
        });
    }
}

fn qicut_merge_css_custom_mask_keyframe_values(
    existing: &QiCutCustomMaskCss,
    next: &QiCutCustomMaskCss,
) -> QiCutCustomMaskCss {
    QiCutCustomMaskCss {
        image: if next.image == QICUT_CSS_MASK_IMAGE_FROM_BASELINE {
            existing.image.clone()
        } else {
            next.image.clone()
        },
        image_asset_ids: if next.image == QICUT_CSS_MASK_IMAGE_FROM_BASELINE {
            existing.image_asset_ids.clone()
        } else {
            next.image_asset_ids.clone()
        },
        composite: next
            .composite
            .clone()
            .or_else(|| existing.composite.clone()),
        mode: next.mode.clone().or_else(|| existing.mode.clone()),
        size: next.size.clone().or_else(|| existing.size.clone()),
        position: next.position.clone().or_else(|| existing.position.clone()),
        repeat: next.repeat.clone().or_else(|| existing.repeat.clone()),
        origin: next.origin.clone().or_else(|| existing.origin.clone()),
        clip: next.clip.clone().or_else(|| existing.clip.clone()),
    }
}

fn qicut_css_keyframes_use_var_functions(css: &str) -> bool {
    qicut_css_blocks(css).into_iter().any(|(header, body)| {
        qicut_css_keyframes_name(header).is_some() && body.to_ascii_lowercase().contains("var(")
    })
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

fn qicut_css_gradient_stop_custom_property_index(property: &str) -> Option<u8> {
    let index = property.strip_prefix("--qicut-gradient-stop-")?;
    if index.len() != 2 || !index.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let index = index.parse::<u8>().ok()?;
    (index <= 15).then_some(index)
}

fn qicut_css_registered_gradient_stop_property(header: &str, body: &str) -> Option<u8> {
    let property = header.strip_prefix("@property")?;
    if !property.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let index = qicut_css_gradient_stop_custom_property_index(property.trim())?;
    let declarations = qicut_parse_css_declarations(body);
    let syntax = qicut_page_css_value(&declarations, "syntax")?
        .trim()
        .trim_matches(['\'', '"']);
    let inherits = qicut_page_css_value(&declarations, "inherits")?;
    let initial_value = qicut_page_css_value(&declarations, "initial-value")?;
    (syntax == "<color>"
        && inherits.trim().eq_ignore_ascii_case("false")
        && qicut_page_color_to_native(initial_value).is_some())
    .then_some(index)
}

fn qicut_parse_css_keyframe_progress(selector: &str) -> Option<f64> {
    let progress = match selector.trim() {
        "from" => 0.0,
        "to" => 100.0,
        value => value.strip_suffix('%')?.trim().parse::<f64>().ok()?,
    };
    (progress.is_finite() && (0.0..=100.0).contains(&progress)).then_some(progress / 100.0)
}

fn qicut_parse_css_keyframe_corner_radii(
    value: &str,
    box_dimensions: (u32, u32),
) -> Result<QiCutCornerRadii, String> {
    let parsed = qicut_parse_css_border_radius(value, box_dimensions, box_dimensions)?;
    Ok(parsed.map_or_else(QiCutCornerRadii::default, |mask| {
        qicut_mask_corner_radii_in_box(&mask, box_dimensions)
    }))
}

fn qicut_parse_css_translate(
    value: &str,
    stage_dimensions: (u32, u32),
) -> Result<(f64, f64, u8, (f64, f64)), String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok((0.0, 0.0, 0, (0.0, 0.0)));
    }
    let parts = qicut_css_whitespace_tokens(value);
    if !(1..=3).contains(&parts.len()) {
        return Err(
            "translate accepts one or two stage-space lengths and an optional zero depth"
                .to_owned(),
        );
    }
    let parse_axis = |part: &str| -> Result<(f64, bool, f64), String> {
        if part.trim().to_ascii_lowercase().starts_with("calc(") {
            let offset =
                qicut_openfilm_page_box::qicut_page_css_length(part, 0, stage_dimensions, 16.0)?;
            let one_percent =
                qicut_openfilm_page_box::qicut_page_css_length(part, 1, stage_dimensions, 16.0)?;
            let fraction = one_percent - offset;
            if !fraction.is_finite() || fraction.abs() > 65_536.0 {
                return Err("translate calc() percentage must stay within ±6553600%".to_owned());
            }
            if fraction.abs() > f64::EPSILON {
                Ok((fraction, true, offset))
            } else {
                Ok((offset, false, 0.0))
            }
        } else if let Some(percent) = part.trim().strip_suffix('%') {
            let fraction = percent
                .trim()
                .parse::<f64>()
                .map_err(|_| "translate percentages must be numeric".to_owned())?
                / 100.0;
            if !fraction.is_finite() || fraction.abs() > 65_536.0 {
                return Err("translate percentage must stay within ±6553600%".to_owned());
            }
            Ok((fraction, true, 0.0))
        } else {
            qicut_parse_css_stage_length(part, stage_dimensions).map(|length| (length, false, 0.0))
        }
    };
    let (x, x_is_percent, x_offset_px) = parse_axis(parts[0])?;
    let (y, y_is_percent, y_offset_px) = parts
        .get(1)
        .map_or(Ok((0.0, false, 0.0)), |part| parse_axis(part))?;
    if let Some(z) = parts.get(2)
        && qicut_parse_css_stage_length(z, stage_dimensions)?.abs() > f64::EPSILON
    {
        return Err("non-zero 3D translate depth is not represented".to_owned());
    }
    let percent_axes = u8::from(x_is_percent) | (u8::from(y_is_percent) << 1);
    Ok((x, y, percent_axes, (x_offset_px, y_offset_px)))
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
    } else if let Some(number) = value.strip_suffix("vmin") {
        (
            number,
            f64::from(stage_dimensions.0.min(stage_dimensions.1)) / 100.0,
        )
    } else if let Some(number) = value.strip_suffix("vmax") {
        (
            number,
            f64::from(stage_dimensions.0.max(stage_dimensions.1)) / 100.0,
        )
    } else {
        return Err(
            "stage-space lengths must use px, vw, vh, vmin, vmax, or unitless zero".to_owned(),
        );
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
    qicut_parse_css_individual_scale(value)
}

fn qicut_parse_css_fixed_canvas_length(
    value: &str,
    stage_dimensions: (u32, u32),
    percentage_reference_px: u32,
) -> Result<f64, String> {
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with('%') || lower.starts_with("calc(") {
        return qicut_openfilm_page_box::qicut_page_css_length(
            trimmed,
            percentage_reference_px,
            stage_dimensions,
            16.0,
        );
    }
    if ["px", "vw", "vh", "vmin", "vmax"]
        .iter()
        .any(|unit| lower.ends_with(unit))
    {
        qicut_parse_css_stage_length(trimmed, stage_dimensions)
    } else {
        qicut_parse_css_length(trimmed)
    }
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
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
            continue;
        }
        if let Some(quote_byte) = quote {
            if byte == quote_byte {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth = depth.saturating_add(1),
            b')' => depth = depth.saturating_sub(1),
            _ if byte == delimiter && depth == 0 => {
                parts.push(qicut_css_trim_escaped_whitespace(&value[start..index]));
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(qicut_css_trim_escaped_whitespace(&value[start..]));
    parts
}

fn qicut_css_is_supported_animation_list_property(property: &str) -> bool {
    matches!(
        property,
        "animation-name"
            | "animation-duration"
            | "animation-timing-function"
            | "animation-fill-mode"
            | "animation-delay"
            | "animation-iteration-count"
            | "animation-direction"
            | "animation-play-state"
    )
}

fn qicut_css_trim_escaped_whitespace(value: &str) -> &str {
    let bytes = value.as_bytes();
    let mut start = 0;
    while start < bytes.len() && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    let mut end = bytes.len();
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        let mut backslashes = 0;
        let mut cursor = end - 1;
        while cursor > start && bytes[cursor - 1] == b'\\' {
            backslashes += 1;
            cursor -= 1;
        }
        if backslashes % 2 == 1 {
            break;
        }
        end -= 1;
    }
    &value[start..end]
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
            position: QiCutCssStepPosition::Start,
        }),
        "step-end" => Some(QiCutCssSteps {
            count: 1,
            position: QiCutCssStepPosition::End,
        }),
        _ => value
            .strip_prefix("steps(")
            .and_then(|content| content.strip_suffix(')'))
            .and_then(|content| {
                let mut arguments = content.split(',').map(str::trim);
                let count = arguments.next()?.parse::<usize>().ok()?;
                let position = match arguments.next().unwrap_or("end") {
                    "start" | "jump-start" => QiCutCssStepPosition::Start,
                    "end" | "jump-end" => QiCutCssStepPosition::End,
                    "jump-none" => QiCutCssStepPosition::None,
                    "jump-both" => QiCutCssStepPosition::Both,
                    _ => return None,
                };
                if arguments.next().is_some()
                    || !(1..=QICUT_OPENFILM_MAX_STEPS_PER_SEGMENT).contains(&count)
                    || (position == QiCutCssStepPosition::None && count < 2)
                {
                    return None;
                }
                Some(QiCutCssSteps { count, position })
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
        && (0.0..=2.0).contains(&curve.y1)
        && (0.0..=1.0).contains(&curve.x2)
        && (0.0..=2.0).contains(&curve.y2))
    .then_some(QiCutCssAnimationTiming {
        easing: QiCutEasing::Bezier,
        bezier: Some(curve),
        steps: None,
    })
}

fn qicut_parse_css_visual_animations(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    context: QiCutCssAnimationContext<'_>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> QiCutCssVisualAnimations {
    let animation_value = declarations
        .iter()
        .rev()
        .find(|(property, _)| matches!(property.as_str(), "animation" | "animation-name"));
    let animation_count = animation_value.map_or_else(
        || {
            declarations
                .iter()
                .filter(|(property, _)| qicut_css_is_supported_animation_list_property(property))
                .map(|(_, value)| qicut_css_split_top_level(value, ',').len())
                .max()
                .unwrap_or(1)
        },
        |(_, value)| qicut_css_split_top_level(value, ',').len(),
    );
    if animation_count > QICUT_OPENFILM_MAX_CSS_ANIMATION_LIST_ITEMS {
        qicut_css_animation_warning(
            element,
            diagnostics,
            &format!(
                "CSS animation lists exceed the {QICUT_OPENFILM_MAX_CSS_ANIMATION_LIST_ITEMS}-item conversion limit"
            ),
        );
        return QiCutCssVisualAnimations::default();
    }
    let mut animation_tracks = Vec::new();
    let mut orthographic_rotation = false;
    for animation_index in 0..animation_count {
        animation_tracks.extend(qicut_parse_css_visual_animation_from_declarations(
            element,
            declarations,
            animation_index,
            &context,
            &mut orthographic_rotation,
            diagnostics,
        ));
    }
    let mut filter_effect_stack = None;
    if animation_tracks
        .iter()
        .any(|animation_track| animation_track.from_filter_list)
    {
        let mut filter_order_sequences = Vec::new();
        let static_filter_order = qicut_css_filter_effect_order(&context.base_visual.effects);
        if !static_filter_order.is_empty() {
            filter_order_sequences.push(static_filter_order);
        }
        let mut collected_animation_indexes = HashSet::new();
        for animation_track in &animation_tracks {
            if animation_track.from_filter_list
                && !animation_track.filter_chain_order.is_empty()
                && collected_animation_indexes.insert(animation_track.effect.animation_index)
            {
                filter_order_sequences.push(animation_track.filter_chain_order.clone());
            }
        }
        let ordered_filter_properties =
            qicut_css_filter_merge_function_order(&filter_order_sequences);
        let effect_stack = ordered_filter_properties
            .and_then(|order| qicut_css_filter_effect_stack(&context.base_visual.effects, &order));
        match effect_stack {
            Ok(effects) => filter_effect_stack = Some(effects),
            Err(message) => {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    &format!(
                        "CSS filter-list animation was not converted because the native filter chain is incompatible: {message}"
                    ),
                );
                animation_tracks.retain(|animation_track| !animation_track.from_filter_list);
            }
        }
    }
    let mut properties = Vec::new();
    for animation_track in &animation_tracks {
        if !properties.contains(&animation_track.track.property) {
            properties.push(animation_track.track.property);
        }
    }
    let mut tracks = Vec::with_capacity(properties.len());
    let mut filter_list_properties = Vec::new();
    for property in properties {
        let mut matching = animation_tracks
            .iter()
            .filter(|animation_track| animation_track.track.property == property)
            .collect::<Vec<_>>();
        matching.sort_by_key(|animation_track| animation_track.effect.animation_index);
        if !matching.is_empty()
            && matching
                .iter()
                .all(|animation_track| animation_track.from_filter_list)
        {
            filter_list_properties.push(property);
        }
        let compose_visibility = property == QiCutAnimatedProperty::Opacity
            && matching
                .iter()
                .any(|animation_track| animation_track.relative_to_base);
        if matching.len() == 1 && !compose_visibility {
            tracks.push(matching[0].track.clone());
        } else if let Some(track) = qicut_compose_css_animation_tracks(
            &matching,
            context.frame_rate,
            context.timeline_start_us,
            context.clip_duration_us,
            context.base_visual.opacity,
        ) {
            tracks.push(track);
        } else if let Some(animation_track) = matching.last() {
            qicut_css_animation_warning(
                element,
                diagnostics,
                &format!(
                    "overlapping CSS animations for {property:?} exceed the native composition frame budget"
                ),
            );
            tracks.push(animation_track.track.clone());
        }
    }
    let filter_value = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "filter")
        .map(|(_, value)| value.as_str());
    let mismatched_filter_properties = tracks
        .iter()
        .filter(|track| qicut_is_css_filter_animation(track.property))
        .filter(|track| !filter_list_properties.contains(&track.property))
        .filter(|track| {
            !filter_value.is_none_or(|filter| {
                filter.trim().eq_ignore_ascii_case("none")
                    || qicut_css_filter_references_property(filter, track.property)
            })
        })
        .map(|track| track.property)
        .collect::<Vec<_>>();
    if !mismatched_filter_properties.is_empty() {
        qicut_push_diagnostic(
            diagnostics,
            "css_filter_chain_approximated",
            element.line,
            format!(
                "CSS filter keyframes for {mismatched_filter_properties:?} replace a different static filter-function list. QiCut retains the editable animated tracks with the static effects active; whole-list replacement and interpolation may render differently."
            ),
        );
    }
    tracks.retain(|track| {
        if !qicut_is_css_filter_animation(track.property) {
            return true;
        }
        filter_list_properties.contains(&track.property)
            || filter_value.is_none_or(|filter| {
                filter.trim().eq_ignore_ascii_case("none")
                    || qicut_css_filter_references_property(filter, track.property)
            })
            || mismatched_filter_properties.contains(&track.property)
    });
    let mut parsed = QiCutCssVisualAnimations::default();
    for track in tracks {
        if track.property == QiCutAnimatedProperty::MaskRadiusPercent {
            let radius_mask_compatible = context.base_visual.mask.is_none_or(|mask| {
                mask.shape == QiCutMaskShape::Rect && qicut_is_full_css_rect_mask(&mask)
            });
            if !radius_mask_compatible {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "border-radius keyframes cannot be combined with a separate non-rectangular or partial geometric mask",
                );
                continue;
            }
        }
        parsed.tracks.push(track);
    }
    parsed.orthographic_rotation = orthographic_rotation
        && parsed.tracks.iter().any(|track| {
            matches!(
                track.property,
                QiCutAnimatedProperty::RotationXDeg | QiCutAnimatedProperty::RotationYDeg
            )
        });
    parsed.filter_list_properties = filter_list_properties;
    parsed.filter_effect_stack = filter_effect_stack;
    parsed
}

fn qicut_compose_css_animation_tracks(
    animation_tracks: &[&QiCutCssAnimationEffectTrack],
    frame_rate: QiCutRational,
    timeline_start_us: u64,
    clip_duration_us: u64,
    base_opacity: f64,
) -> Option<QiCutAnimationTrack> {
    if animation_tracks.is_empty() || clip_duration_us == 0 || !frame_rate.is_valid() {
        return None;
    }
    let property = animation_tracks.first()?.track.property;
    let compose_visibility = property == QiCutAnimatedProperty::Opacity
        && animation_tracks
            .iter()
            .any(|animation_track| animation_track.relative_to_base);
    if animation_tracks.len() < 2 && !compose_visibility {
        return None;
    }
    let frame_denominator = 1_000_000_u128 * u128::from(frame_rate.denominator);
    let frame_numerator = u128::from(frame_rate.numerator);
    let timeline_end_us = timeline_start_us.checked_add(clip_duration_us)?;
    let first_frame_index =
        (u128::from(timeline_start_us) * frame_numerator).div_ceil(frame_denominator);
    let frame_end_exclusive =
        (u128::from(timeline_end_us) * frame_numerator).div_ceil(frame_denominator);
    let last_frame_index = frame_end_exclusive.saturating_sub(1);
    if last_frame_index >= first_frame_index
        && last_frame_index - first_frame_index + 1
            > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES as u128
    {
        return None;
    }

    let mut times = BTreeSet::from([0, clip_duration_us]);
    for animation_track in animation_tracks {
        for keyframe in &animation_track.track.keyframes {
            times.insert(keyframe.at_us.min(clip_duration_us));
            if times.len() > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
                return None;
            }
        }
        let effect = animation_track.effect;
        times.insert(effect.delay_us.min(clip_duration_us));
        times.insert(effect.active_end_us.min(clip_duration_us));
        if effect.active_end_us < clip_duration_us {
            times.insert(effect.active_end_us.checked_add(1)?);
        }
        if times.len() > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
            return None;
        }
    }
    if last_frame_index >= first_frame_index {
        for frame_index in first_frame_index..=last_frame_index {
            let frame_time_us = frame_index
                .checked_mul(frame_denominator)?
                .checked_add(frame_numerator / 2)?
                .checked_div(frame_numerator)?;
            let frame_time_us = u64::try_from(frame_time_us).ok()?;
            if frame_time_us >= timeline_start_us && frame_time_us <= timeline_end_us {
                times.insert(frame_time_us - timeline_start_us);
            }
            if times.len() > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
                return None;
            }
        }
    }

    let mut keyframes = Vec::with_capacity(times.len());
    for at_us in times {
        let value = if compose_visibility {
            let opacity_track = animation_tracks.iter().rev().find(|animation_track| {
                !animation_track.relative_to_base && animation_track.effect.applies_at(at_us)
            });
            let opacity = if let Some(animation_track) = opacity_track {
                let QiCutValue::Scalar { value } = animation_track.track.sample(at_us)? else {
                    return None;
                };
                value
            } else {
                base_opacity
            };
            let visibility_track = animation_tracks.iter().rev().find(|animation_track| {
                animation_track.relative_to_base && animation_track.effect.applies_at(at_us)
            });
            let visibility = if let Some(animation_track) = visibility_track {
                let QiCutValue::Scalar { value } = animation_track.track.sample(at_us)? else {
                    return None;
                };
                if !(0.0..=1.0).contains(&value) {
                    return None;
                }
                value
            } else {
                1.0
            };
            QiCutValue::Scalar {
                value: opacity * visibility,
            }
        } else {
            let source = animation_tracks
                .iter()
                .rev()
                .find(|animation_track| animation_track.effect.applies_at(at_us))
                .copied()
                .or_else(|| animation_tracks.first().copied())?;
            source.track.sample(at_us)?
        };
        keyframes.push(QiCutKeyframe {
            at_us,
            value,
            easing: QiCutEasing::Linear,
            bezier: None,
        });
    }
    Some(QiCutAnimationTrack {
        property,
        keyframes,
    })
}

fn qicut_css_clip_path_animation_definition<'a>(
    declarations: &[(String, String)],
    keyframes: &'a [QiCutCssKeyframes],
    clip_duration_us: u64,
) -> Option<&'a QiCutCssKeyframes> {
    let (property, value) = declarations
        .iter()
        .rev()
        .find(|(property, _)| matches!(property.as_str(), "animation" | "animation-name"))?;
    let animation_names = if property == "animation" {
        qicut_css_split_top_level(value, ',')
            .into_iter()
            .filter_map(|animation| {
                qicut_parse_css_animation_shorthand(animation, clip_duration_us)
                    .ok()
                    .map(|spec| spec.name)
            })
            .collect::<Vec<_>>()
    } else {
        let name = value.trim().trim_matches(['"', '\'']);
        if name.is_empty() || name.eq_ignore_ascii_case("none") || name.contains(',') {
            return None;
        }
        vec![name.to_owned()]
    };
    let active_clip_path_animations = animation_names
        .iter()
        .filter(|name| {
            keyframes.iter().any(|definition| {
                definition.name == **name
                    && (!definition.clip_path_keyframes.is_empty() || definition.clip_path_invalid)
            })
        })
        .count();
    if active_clip_path_animations != 1 {
        return None;
    }
    let active_name = animation_names.iter().find(|name| {
        keyframes.iter().any(|definition| {
            definition.name == **name
                && (!definition.clip_path_keyframes.is_empty() || definition.clip_path_invalid)
        })
    })?;
    keyframes.iter().find(|definition| {
        definition.name == *active_name
            && !definition.clip_path_invalid
            && !definition.clip_path_keyframes.is_empty()
    })
}

fn qicut_prepare_css_clip_path_mask(
    declarations: &[(String, String)],
    keyframes: &[QiCutCssKeyframes],
    clip_duration_us: u64,
    base_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
    crop: &mut QiCutCrop,
    mask: &mut Option<QiCutMask>,
) -> Option<QiCutOpenFilmClipPathRectGeometry> {
    let definition =
        qicut_css_clip_path_animation_definition(declarations, keyframes, clip_duration_us)?;
    let dimensions = (base_dimensions.0.max(1), base_dimensions.1.max(1));
    let has_mask_animation = !definition.mask_tracks.is_empty()
        || definition.tracks.iter().any(|track| {
            matches!(
                track.property,
                QiCutAnimatedProperty::MaskPosition
                    | QiCutAnimatedProperty::MaskSize
                    | QiCutAnimatedProperty::MaskCornerRadiiPercent
            )
        });
    let frame_geometries = definition
        .clip_path_keyframes
        .iter()
        .map(|frame| {
            qicut_parse_openfilm_rect_clip_path_animation_value(
                &frame.value,
                dimensions,
                viewport_dimensions,
            )
        })
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if has_mask_animation
        || ["mask-image", "-webkit-mask-image"].iter().any(|property| {
            qicut_page_css_value(declarations, property)
                .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
        })
    {
        return None;
    }
    let initial_geometry = qicut_page_css_value(declarations, "clip-path")
        .and_then(|value| {
            qicut_parse_openfilm_rect_clip_path_animation_value(
                value,
                dimensions,
                viewport_dimensions,
            )
            .ok()
        })
        .or_else(|| QiCutOpenFilmClipPathRectGeometry::from_crop(*crop).ok())?;
    if frame_geometries
        .iter()
        .any(|geometry| geometry.shape != initial_geometry.shape)
    {
        return None;
    }
    let crop_geometry = QiCutOpenFilmClipPathRectGeometry::from_crop(*crop).ok()?;
    let crop_matches = match initial_geometry.shape {
        QiCutMaskShape::Rect => {
            crop_geometry.center_x_percent == initial_geometry.center_x_percent
                && crop_geometry.center_y_percent == initial_geometry.center_y_percent
                && crop_geometry.width_percent == initial_geometry.width_percent
                && crop_geometry.height_percent == initial_geometry.height_percent
        }
        QiCutMaskShape::Ellipse => *crop == QiCutCrop::default(),
        _ => false,
    };
    if !crop_matches || mask.is_some_and(|existing| existing != initial_geometry.to_mask()) {
        return None;
    }
    *mask = Some(initial_geometry.to_mask());
    *crop = QiCutCrop::default();
    Some(initial_geometry)
}

fn qicut_css_visible_clip_path_animation_end_crop(
    declarations: &[(String, String)],
    keyframes: &[QiCutCssKeyframes],
    initial_crop: QiCutCrop,
) -> Option<QiCutCrop> {
    if !qicut_css_crop_is_fully_clipped(initial_crop) {
        return None;
    }
    let animation = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "animation")
        .map(|(_, value)| value.as_str())?;
    let animation_list = qicut_css_split_top_level(animation, ',');
    if animation_list.len() != 1 {
        return None;
    }
    let animation_tokens = qicut_css_whitespace_tokens(animation_list[0]);
    let crop = keyframes
        .iter()
        .find(|keyframe| {
            animation_tokens
                .iter()
                .any(|token| token.trim_matches(['"', '\'']) == keyframe.name)
        })?
        .clip_path_final_crop?;
    (!qicut_css_crop_is_fully_clipped(crop)).then_some(crop)
}

fn qicut_css_crop_is_fully_clipped(crop: QiCutCrop) -> bool {
    crop.left_percent + crop.right_percent >= 100.0 - f64::EPSILON
        || crop.top_percent + crop.bottom_percent >= 100.0 - f64::EPSILON
}

fn qicut_is_css_filter_animation(property: QiCutAnimatedProperty) -> bool {
    matches!(
        property,
        QiCutAnimatedProperty::FilterBrightness
            | QiCutAnimatedProperty::FilterContrast
            | QiCutAnimatedProperty::FilterSaturation
            | QiCutAnimatedProperty::FilterHueDeg
            | QiCutAnimatedProperty::FilterGrayscale
            | QiCutAnimatedProperty::FilterSepia
            | QiCutAnimatedProperty::FilterInvert
            | QiCutAnimatedProperty::FilterBlurPx
            | QiCutAnimatedProperty::FilterGlowPx
            | QiCutAnimatedProperty::FilterDropShadow
            | QiCutAnimatedProperty::FilterDropShadowAt { .. }
    )
}

fn qicut_is_css_box_shadow_animation(property: QiCutAnimatedProperty) -> bool {
    property.drop_shadow_index().is_some_and(|index| {
        index >= qicut_openfilm_page_shadow::QICUT_PAGE_BOX_SHADOW_ANIMATION_PROPERTY_OFFSET
    })
}

fn qicut_is_css_filter_custom_property(property: &str) -> bool {
    matches!(
        property,
        "--fx-brightness"
            | "--fx-contrast"
            | "--fx-saturate"
            | "--fx-hue"
            | "--fx-grayscale"
            | "--fx-sepia"
            | "--fx-invert"
            | "--fx-blur"
            | "--fx-glow"
    )
}

fn qicut_css_filter_references_property(filter: &str, property: QiCutAnimatedProperty) -> bool {
    let variable = match property {
        QiCutAnimatedProperty::FilterBrightness => "--fx-brightness",
        QiCutAnimatedProperty::FilterContrast => "--fx-contrast",
        QiCutAnimatedProperty::FilterSaturation => "--fx-saturate",
        QiCutAnimatedProperty::FilterHueDeg => "--fx-hue",
        QiCutAnimatedProperty::FilterGrayscale => "--fx-grayscale",
        QiCutAnimatedProperty::FilterSepia => "--fx-sepia",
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

fn qicut_css_animation_active_duration_us(duration_us: u64, iteration_count: f64) -> Option<u64> {
    if !iteration_count.is_finite()
        || !(0.0..=QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES as f64)
            .contains(&iteration_count)
    {
        return None;
    }
    let active_duration_us = duration_us as f64 * iteration_count;
    if !active_duration_us.is_finite() || active_duration_us > u64::MAX as f64 {
        return None;
    }
    let active_duration_us = active_duration_us.round() as u64;
    (iteration_count == 0.0 || active_duration_us > 0).then_some(active_duration_us)
}

fn qicut_css_animation_expansion_cycles(iteration_count: f64, fill_mode: &str) -> usize {
    if iteration_count == 0.0 {
        usize::from(fill_mode != "none")
    } else {
        iteration_count.ceil() as usize
    }
}

fn qicut_css_clip_path_visual_tracks(
    frames: &[QiCutCssClipPathKeyframe],
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
    base_geometry: QiCutOpenFilmClipPathRectGeometry,
) -> Result<Vec<QiCutCssPropertyKeyframes>, String> {
    let mut position_frames = Vec::with_capacity(frames.len());
    let mut size_frames = Vec::with_capacity(frames.len());
    let mut corner_frames = Vec::with_capacity(frames.len());
    let mut has_corner_radii = base_geometry.corner_radii_percent.is_some();
    for frame in frames {
        let QiCutOpenFilmClipPathRectGeometry {
            center_x_percent,
            center_y_percent,
            width_percent,
            height_percent,
            corner_radii_percent,
            shape,
        } = qicut_parse_openfilm_rect_clip_path_animation_value(
            &frame.value,
            (box_dimensions.0.max(1), box_dimensions.1.max(1)),
            viewport_dimensions,
        )?;
        if shape != base_geometry.shape {
            return Err(
                "clip-path keyframes switch between incompatible basic-shape families".to_owned(),
            );
        }
        let keyframe = |value| QiCutCssPropertyKeyframe {
            progress: frame.progress,
            value,
            background_layer_values: None,
            background_gradient_signatures: None,
            translate_percent_axes: 0,
            translate_percent_offset_px: (0.0, 0.0),
            background_size_contains_auto: false,
            background_size_auto_layers: None,
            deferred_transform_declarations: None,
            timing: frame.timing,
        };
        position_frames.push(keyframe(QiCutValue::Vector2 {
            x: center_x_percent,
            y: center_y_percent,
        }));
        size_frames.push(keyframe(QiCutValue::Vector2 {
            x: width_percent,
            y: height_percent,
        }));
        has_corner_radii |= corner_radii_percent.is_some();
        corner_frames.push(keyframe(QiCutValue::CornerRadii {
            value: corner_radii_percent.unwrap_or_default(),
        }));
    }
    let mut tracks = vec![
        QiCutCssPropertyKeyframes {
            property: QiCutAnimatedProperty::MaskPosition,
            relative_to_base: false,
            from_transform_property: false,
            source_is_stroke_dashoffset: false,
            frames: position_frames,
        },
        QiCutCssPropertyKeyframes {
            property: QiCutAnimatedProperty::MaskSize,
            relative_to_base: false,
            from_transform_property: false,
            source_is_stroke_dashoffset: false,
            frames: size_frames,
        },
    ];
    if has_corner_radii {
        tracks.push(QiCutCssPropertyKeyframes {
            property: QiCutAnimatedProperty::MaskCornerRadiiPercent,
            relative_to_base: false,
            from_transform_property: false,
            source_is_stroke_dashoffset: false,
            frames: corner_frames,
        });
    }
    Ok(tracks)
}

fn qicut_parse_css_visual_animation_from_declarations(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    animation_index: usize,
    context: &QiCutCssAnimationContext<'_>,
    orthographic_rotation: &mut bool,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutCssAnimationEffectTrack> {
    let mut effective_declarations = declarations.to_vec();
    if context.allow_text_color
        && qicut_page_css_value(&effective_declarations, "color").is_none()
        && let Some(color) = context.text_color_baseline
    {
        effective_declarations.push(("color".to_owned(), color.to_owned()));
    }
    let declarations = effective_declarations.as_slice();
    let mut animation_name = None;
    let mut duration_us = None;
    let mut delay_us = Some(0_i64);
    let mut timing = None;
    let mut fill_mode = None;
    let mut iteration_count = 1.0_f64;
    let mut iteration_count_infinite = false;
    let mut direction = QiCutCssAnimationDirection::Normal;
    let mut paused = false;
    let mut has_animation = false;
    let mut animation_disabled = false;
    let mut unsupported = None;
    for (property, declared_value) in declarations {
        let value = if property == "animation"
            || qicut_css_is_supported_animation_list_property(property)
        {
            let values = qicut_css_split_top_level(declared_value, ',');
            values[animation_index % values.len()].to_owned()
        } else {
            declared_value.clone()
        };
        match property.as_str() {
            "animation" => {
                has_animation = true;
                if qicut_css_animation_shorthand_is_disabled(&value) {
                    animation_name = None;
                    if let Some(spec) = qicut_parse_disabled_css_animation_shorthand(
                        &value,
                        context.clip_duration_us,
                    ) {
                        duration_us = Some(spec.duration_us);
                        delay_us = Some(spec.delay_us);
                        timing = Some(spec.timing);
                        fill_mode = Some(spec.fill_mode);
                        iteration_count = spec.iteration_count;
                        iteration_count_infinite = spec.iteration_count_infinite;
                        direction = spec.direction;
                        paused = spec.paused;
                    } else {
                        duration_us = Some(0);
                        delay_us = Some(0);
                        timing = qicut_parse_css_animation_timing("ease");
                        fill_mode = Some("none".to_owned());
                        iteration_count = 1.0;
                        iteration_count_infinite = false;
                        direction = QiCutCssAnimationDirection::Normal;
                        paused = false;
                    }
                    animation_disabled = true;
                    unsupported = None;
                    continue;
                }
                match qicut_parse_css_animation_shorthand(&value, context.clip_duration_us) {
                    Ok(spec) => {
                        animation_disabled = false;
                        animation_name = Some(spec.name);
                        duration_us = Some(spec.duration_us);
                        delay_us = Some(spec.delay_us);
                        timing = Some(spec.timing);
                        fill_mode = Some(spec.fill_mode);
                        iteration_count = spec.iteration_count;
                        iteration_count_infinite = spec.iteration_count_infinite;
                        direction = spec.direction;
                        paused = spec.paused;
                    }
                    Err(message) => unsupported = Some(message),
                }
            }
            "animation-name" => {
                has_animation = true;
                let name = value.trim().trim_matches(['"', '\'']);
                if name.eq_ignore_ascii_case("none") {
                    animation_name = None;
                    animation_disabled = true;
                    unsupported = None;
                } else if name.is_empty() || name.contains(',') {
                    unsupported = Some("only one named keyframe animation is supported".to_owned());
                } else {
                    animation_name = Some(name.to_owned());
                    animation_disabled = false;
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
                        "animation timing must be linear, ease, bounded cubic-bezier, step-start, step-end, or bounded steps(n, jump-start|jump-end|jump-none|jump-both); jump-none requires at least two steps".to_owned(),
                    );
                }
            }
            "animation-fill-mode" => {
                has_animation = true;
                let fill = value.trim().to_ascii_lowercase();
                if matches!(fill.as_str(), "none" | "backwards" | "forwards" | "both") {
                    fill_mode = Some(fill);
                } else {
                    unsupported = Some(
                        "animation fill mode must be none, backwards, forwards, or both".to_owned(),
                    );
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
                if value.trim().eq_ignore_ascii_case("infinite") {
                    iteration_count_infinite = true;
                } else {
                    let parsed = value.trim().parse::<f64>().ok().filter(|number| {
                        number.is_finite()
                            && (0.0..=QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS as f64)
                                .contains(number)
                    });
                    if let Some(parsed) = parsed {
                        iteration_count = parsed;
                        iteration_count_infinite = false;
                    } else {
                        unsupported = Some(format!(
                            "animation iteration count must be infinite or a finite number from 0 to {QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS}; negative and out-of-range counts are not converted"
                        ));
                    }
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
                match value.trim().to_ascii_lowercase().as_str() {
                    "running" => paused = false,
                    "paused" => paused = true,
                    _ => {
                        unsupported =
                            Some("animation play state must be running or paused".to_owned())
                    }
                }
            }
            _ => {}
        }
    }
    if !has_animation {
        return Vec::new();
    }
    if animation_disabled {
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
    if duration_us == 0 {
        unsupported.get_or_insert_with(|| {
            "animation duration must be positive after applying CSS longhand declarations"
                .to_owned()
        });
    }
    let parsed_delay_us = delay_us.unwrap_or(0);
    let phase_offset_us = if parsed_delay_us < 0 {
        parsed_delay_us.unsigned_abs()
    } else {
        0
    };
    let delay_us = parsed_delay_us.max(0) as u64;
    if phase_offset_us > 0
        && (!iteration_count_infinite || direction != QiCutCssAnimationDirection::Normal || paused)
    {
        unsupported.get_or_insert_with(|| {
            "negative CSS animation delay currently requires a running infinite normal animation"
                .to_owned()
        });
    }
    let timing = timing.unwrap_or_else(|| {
        qicut_parse_css_animation_timing("ease").expect("CSS ease is a built-in timing curve")
    });
    let (iteration_count, active_duration_us) = if paused {
        if iteration_count_infinite || iteration_count > 0.0 {
            (1.0, Some(duration_us))
        } else {
            (0.0, Some(0))
        }
    } else if phase_offset_us > 0 {
        match phase_offset_us.checked_add(context.clip_duration_us) {
            Some(elapsed_us) => {
                let cycle_count =
                    elapsed_us / duration_us + u64::from(!elapsed_us.is_multiple_of(duration_us));
                if cycle_count > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES as u64 {
                    unsupported.get_or_insert_with(|| {
                        format!(
                            "negative-delay infinite CSS animation exceeds the {QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES}-cycle conversion bound"
                        )
                    });
                    (0.0, None)
                } else {
                    (1.0, Some(context.clip_duration_us))
                }
            }
            None => {
                unsupported.get_or_insert_with(|| {
                    "negative CSS animation delay exceeds the native timeline range".to_owned()
                });
                (0.0, None)
            }
        }
    } else if iteration_count_infinite {
        match context.clip_duration_us.checked_sub(delay_us) {
            Some(active_duration_us) => {
                let complete_cycles = active_duration_us / duration_us;
                let final_cycle_us = active_duration_us % duration_us;
                if complete_cycles > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES as u64 {
                    unsupported.get_or_insert_with(|| {
                        format!(
                            "infinite CSS animation exceeds the {QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES}-cycle conversion bound"
                        )
                    });
                    (0.0, None)
                } else {
                    (
                        complete_cycles as f64 + final_cycle_us as f64 / duration_us as f64,
                        Some(active_duration_us),
                    )
                }
            }
            None => {
                unsupported.get_or_insert_with(|| {
                    "infinite CSS animation delay extends beyond the media clip duration".to_owned()
                });
                (0.0, None)
            }
        }
    } else {
        (
            iteration_count,
            qicut_css_animation_active_duration_us(duration_us, iteration_count),
        )
    };
    let (iteration_count, active_duration_us) =
        if !paused && phase_offset_us == 0 && !iteration_count_infinite && iteration_count > 0.0 {
            let available_duration_us = context.clip_duration_us.saturating_sub(delay_us);
            let clip_iteration_count = available_duration_us as f64 / duration_us as f64;
            if iteration_count > clip_iteration_count {
                (clip_iteration_count, Some(available_duration_us))
            } else {
                (iteration_count, active_duration_us)
            }
        } else {
            (iteration_count, active_duration_us)
        };
    let animation_end_us = active_duration_us.and_then(|active| delay_us.checked_add(active));
    if !paused
        && iteration_count > 0.0
        && animation_end_us.is_none_or(|end| end > context.clip_duration_us)
    {
        unsupported.get_or_insert_with(|| {
            "animation active time is below QiCut's one-microsecond precision or delay plus iterations exceeds the media clip duration".to_owned()
        });
    }
    if let Some(message) = unsupported {
        qicut_css_animation_warning(element, diagnostics, &message);
        return Vec::new();
    }
    let active_duration_us = active_duration_us.unwrap_or_default();
    if iteration_count == 0.0 && fill_mode.as_deref().unwrap_or("none") == "none" {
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
    let base_background_url_sources =
        qicut_static_page_background_image_sources(declarations).unwrap_or_default();
    let background_url_sources_changed = definition.background_image_keyframes_invalid
        || definition
            .background_image_keyframes
            .iter()
            .any(|keyframe| {
                keyframe.url_sources.as_ref() != base_background_url_sources.as_slice()
            });
    if background_url_sources_changed {
        qicut_css_animation_warning(
            element,
            diagnostics,
            "animated URL image asset changes are not imported as native keyframes",
        );
    }
    *orthographic_rotation |= definition.orthographic_rotation;
    let mut filter_chain_order = Vec::new();
    let (mut animation_property_tracks, filter_list_properties) =
        if !definition.filter_keyframes.is_empty() || definition.filter_keyframes_invalid {
            match qicut_css_filter_animation_keyframe_tracks(
                definition,
                declarations,
                context.stage_dimensions,
                context.text_font_size_px,
                timing,
            ) {
                Ok(filter_animation_tracks) => {
                    filter_chain_order = filter_animation_tracks.chain_order;
                    let filter_list_properties = filter_animation_tracks
                        .tracks
                        .iter()
                        .map(|track| track.property)
                        .collect::<Vec<_>>();
                    let mut tracks = definition
                        .tracks
                        .iter()
                        .filter(|track| !filter_list_properties.contains(&track.property))
                        .cloned()
                        .collect::<Vec<_>>();
                    tracks.extend(filter_animation_tracks.tracks);
                    (tracks, filter_list_properties)
                }
                Err(message) => {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        &format!("CSS filter-list animation was not converted: {message}"),
                    );
                    (
                        definition
                            .tracks
                            .iter()
                            .filter(|track| {
                                !qicut_is_css_filter_animation(track.property)
                                    || qicut_is_css_box_shadow_animation(track.property)
                            })
                            .cloned()
                            .collect(),
                        Vec::new(),
                    )
                }
            }
        } else {
            (definition.tracks.clone(), Vec::new())
        };
    if let Err(message) = qicut_css_align_box_shadow_tracks_to_baseline(
        &mut animation_property_tracks,
        declarations,
        context.stage_dimensions,
        context.text_font_size_px,
    ) {
        qicut_push_diagnostic(
            diagnostics,
            "unsupported_css_box_shadow_baseline",
            element.line,
            format!("CSS box-shadow animation was not converted: {message}."),
        );
        animation_property_tracks
            .retain(|track| !qicut_is_css_box_shadow_animation(track.property));
    }
    let input_frame_count = definition
        .mask_tracks
        .iter()
        .filter(|_| !context.background_geometry_only)
        .map(|track| track.frames.len())
        .chain(
            animation_property_tracks
                .iter()
                .filter(|track| {
                    !context.background_geometry_only
                        || matches!(
                            track.property,
                            QiCutAnimatedProperty::BackgroundGradientPosition
                                | QiCutAnimatedProperty::BackgroundGradientSize
                                | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                        )
                })
                .map(|track| track.frames.len().saturating_add(2)),
        )
        .chain(
            (!context.background_geometry_only
                && !definition.clip_path_keyframes.is_empty()
                && context.clip_path_base_geometry.is_some())
            .then_some(
                definition
                    .clip_path_keyframes
                    .len()
                    .saturating_add(2)
                    .saturating_mul(3),
            ),
        )
        .try_fold(0_usize, usize::checked_add);
    let expansion_cycles = qicut_css_animation_expansion_cycles(
        iteration_count,
        fill_mode.as_deref().unwrap_or("none"),
    );
    if input_frame_count
        .and_then(|count| count.checked_mul(expansion_cycles))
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
    let has_static_transform =
        qicut_page_css_value(declarations, "transform").is_some_and(|value| {
            !value.trim().eq_ignore_ascii_case("none")
                && !qicut_openfilm_animation_export::
                    qicut_openfilm_page_3d_transform_css_is_supported(value)
        });
    let has_static_individual_transform = [
        "translate",
        "rotate",
        "scale",
        "--fx-z",
        "--fx-rx",
        "--fx-ry",
    ]
    .into_iter()
    .any(|property| {
        qicut_page_css_value(declarations, property)
            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
    });
    let has_static_translate = qicut_page_css_value(declarations, "translate")
        .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"));
    let has_static_individual_rotation_or_scale = ["rotate", "scale"].into_iter().any(|property| {
        qicut_page_css_value(declarations, property)
            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
    });
    let has_static_individual_3d_transform =
        ["--fx-z", "--fx-rx", "--fx-ry"]
            .into_iter()
            .any(|property| {
                qicut_page_css_value(declarations, property)
                    .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
            });
    let has_anchor_animation = definition.tracks.iter().any(|track| {
        matches!(
            track.property,
            QiCutAnimatedProperty::Anchor
                | QiCutAnimatedProperty::AnchorX
                | QiCutAnimatedProperty::AnchorY
        )
    });
    let mut static_transform_warning_emitted = false;
    let fill_mode = fill_mode.as_deref().unwrap_or("none");
    let animation_effect = QiCutCssAnimationEffect {
        animation_index,
        delay_us,
        active_end_us: if phase_offset_us > 0 || paused {
            context.clip_duration_us
        } else {
            delay_us
                .saturating_add(active_duration_us)
                .min(context.clip_duration_us)
        },
        active_duration_us,
        phase_offset_us,
        fill_backwards: matches!(fill_mode, "backwards" | "both"),
        fill_forwards: matches!(fill_mode, "forwards" | "both"),
        paused,
    };
    let expansion = QiCutCssAnimationExpansion {
        duration_us,
        delay_us,
        phase_offset_us,
        iteration_count,
        active_duration_us,
        direction,
        clip_duration_us: if paused {
            u64::MAX
        } else {
            context.clip_duration_us
        },
        fill_mode,
    };
    let clip_path_visual_tracks = if context.background_geometry_only
        || definition.clip_path_keyframes.is_empty()
    {
        Vec::new()
    } else if let Some(base_geometry) = context.clip_path_base_geometry {
        match qicut_css_clip_path_visual_tracks(
            &definition.clip_path_keyframes,
            context.base_dimensions,
            context.stage_dimensions,
            base_geometry,
        ) {
            Ok(tracks) => tracks,
            Err(message) => {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    &format!("animated clip-path could not be converted: {message}"),
                );
                Vec::new()
            }
        }
    } else {
        let reason = if context.base_visual.mask.is_some() {
            "animated rectangular clip-path cannot be combined with the element's existing geometric mask"
        } else if !definition.mask_tracks.is_empty()
            || definition.tracks.iter().any(|track| {
                matches!(
                    track.property,
                    QiCutAnimatedProperty::MaskPosition
                        | QiCutAnimatedProperty::MaskSize
                        | QiCutAnimatedProperty::MaskCornerRadiiPercent
                )
            })
        {
            "animated CSS clip-path and native mask keyframes cannot share one geometric mask"
        } else {
            "animated rectangular clip-path has unsupported box dimensions or geometry"
        };
        qicut_css_animation_warning(element, diagnostics, reason);
        Vec::new()
    };
    for css_track in definition
        .mask_tracks
        .iter()
        .filter(|_| !context.background_geometry_only)
    {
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
        let baseline = qicut_css_visual_animation_baseline(
            css_track.property,
            false,
            context.base_visual,
            context.base_dimensions,
            declarations,
            context.background_layer_index,
        );
        let mut resolved_frames = Vec::with_capacity(css_track.frames.len().saturating_add(2));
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
        if resolved_frames
            .first()
            .is_some_and(|frame| frame.progress > 0.0)
        {
            resolved_frames.insert(
                0,
                QiCutCssResolvedAnimationKeyframe {
                    progress: 0.0,
                    value: baseline.clone(),
                    timing,
                },
            );
        }
        if resolved_frames
            .last()
            .is_some_and(|frame| frame.progress < 1.0)
        {
            resolved_frames.push(QiCutCssResolvedAnimationKeyframe {
                progress: 1.0,
                value: baseline.clone(),
                timing,
            });
        }
        let converted = qicut_expand_css_animation_keyframes(
            css_track.property,
            &resolved_frames,
            &expansion,
            &baseline,
        );
        match converted {
            Some(converted) if !converted.is_empty() => {
                let converted = if paused {
                    qicut_freeze_css_animation_keyframes(&converted, context.clip_duration_us)
                } else {
                    Some(converted)
                };
                let Some(converted) = converted else {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        "paused mask CSS animation has no initial visual value",
                    );
                    continue;
                };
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
                converted_tracks.push(QiCutCssAnimationEffectTrack {
                    effect: animation_effect,
                    track: QiCutAnimationTrack {
                        property: css_track.property,
                        keyframes: converted,
                    },
                    relative_to_base: false,
                    from_filter_list: false,
                    filter_chain_order: Vec::new(),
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
    for (css_track, is_clip_path_track) in animation_property_tracks
        .iter()
        .filter(|track| {
            !context.background_geometry_only
                || matches!(
                    track.property,
                    QiCutAnimatedProperty::BackgroundGradientPosition
                        | QiCutAnimatedProperty::BackgroundGradientSize
                        | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                )
        })
        .map(|track| (track, false))
        .chain(clip_path_visual_tracks.iter().map(|track| (track, true)))
    {
        let mut css_track = css_track.clone();
        if background_url_sources_changed
            && matches!(
                css_track.property,
                QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
            )
        {
            continue;
        }
        if matches!(
            css_track.property,
            QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
        ) && context.background_layer_index.is_some_and(|layer_index| {
            qicut_page_background_gradient_fill_for_layer(declarations, layer_index).is_none()
        }) {
            continue;
        }
        if let Some(layer_index) = context.background_layer_index {
            for frame in &mut css_track.frames {
                if let Some(values) = frame.background_layer_values.as_deref()
                    && !values.is_empty()
                {
                    let repeated_index = layer_index % values.len();
                    if let Some((_, value)) = values
                        .iter()
                        .find(|(value_index, _)| *value_index == layer_index)
                        .or_else(|| {
                            values
                                .iter()
                                .find(|(value_index, _)| *value_index == repeated_index)
                        })
                    {
                        frame.value = value.clone();
                    }
                }
                if let Some(auto_layers) = frame.background_size_auto_layers.as_deref()
                    && !auto_layers.is_empty()
                {
                    frame.background_size_contains_auto =
                        auto_layers[layer_index % auto_layers.len()];
                }
            }
        } else if matches!(
            css_track.property,
            QiCutAnimatedProperty::BackgroundGradientPosition
                | QiCutAnimatedProperty::BackgroundGradientSize
        ) && css_track.frames.iter().any(|frame| {
            frame
                .background_layer_values
                .as_ref()
                .is_some_and(|values| values.len() > 1)
        }) && !qicut_page_standalone_gradient_geometry_is_supported(declarations, None)
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "per-layer background geometry keyframes require supported local background-image layers",
            );
            continue;
        }
        if let QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } = css_track.property {
            if let Some(layer_index) = context.background_layer_index {
                let Some(base_fill) =
                    qicut_page_background_gradient_fill_for_layer(declarations, layer_index)
                else {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        &format!(
                            "animated gradient stop colors require a supported gradient at background layer {}",
                            layer_index + 1
                        ),
                    );
                    continue;
                };
                if base_fill.stops.get(usize::from(index)).is_none() {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        &format!(
                            "animated gradient stop {} does not exist on background layer {}",
                            index + 1,
                            layer_index + 1
                        ),
                    );
                    continue;
                }
                let base_gradient_layer_count = qicut_page_background_paints(declarations, false)
                    .0
                    .iter()
                    .filter(|paint| {
                        matches!(paint, QiCutOpenFilmPageBackgroundPaint::Gradient { .. })
                    })
                    .count();
                let incompatible = css_track.frames.iter().any(|frame| {
                    frame
                        .background_gradient_signatures
                        .as_deref()
                        .filter(|signatures| !signatures.is_empty())
                        .is_some_and(|signatures| {
                            signatures.len() != base_gradient_layer_count
                                || signatures.iter().any(|(signature_layer_index, signature)| {
                                    qicut_page_background_gradient_fill_for_layer(
                                        declarations,
                                        *signature_layer_index,
                                    )
                                    .is_none_or(|base| {
                                        qicut_page_gradient_stop_structure(&base) != *signature
                                    })
                                })
                        })
                });
                if incompatible {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        &format!(
                            "animated gradient stops on background layer {} must keep the gradient layer count, kind, geometry, stop count, and stop positions unchanged",
                            layer_index + 1
                        ),
                    );
                    continue;
                }
            } else if let Some(base_fill) = qicut_page_text_gradient_fill(declarations) {
                if base_fill.stops.get(usize::from(index)).is_none() {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        &format!(
                            "animated text-gradient stop {} does not exist on the static gradient",
                            index + 1
                        ),
                    );
                    continue;
                }
                let base_signature = qicut_page_gradient_stop_structure(&base_fill);
                let incompatible = css_track.frames.iter().any(|frame| {
                    frame
                        .background_gradient_signatures
                        .as_deref()
                        .is_some_and(|signatures| {
                            signatures.len() != 1
                                || signatures
                                    .first()
                                    .is_none_or(|(_, signature)| signature != &base_signature)
                        })
                });
                if incompatible {
                    qicut_css_animation_warning(
                        element,
                        diagnostics,
                        "animated text-gradient stops must keep the gradient kind, geometry, stop count, and stop positions unchanged",
                    );
                    continue;
                }
                css_track.property = QiCutAnimatedProperty::TextGradientStopColorAt { index };
                // Text gradient layers are represented by one native text fill, not by a
                // background-image layer list. Keep the first CSS gradient's color value.
                for frame in &mut css_track.frames {
                    if let Some(value) = frame
                        .background_layer_values
                        .as_deref()
                        .and_then(|values| values.first())
                        .map(|(_, value)| value)
                    {
                        frame.value = value.clone();
                    }
                    frame.background_layer_values = None;
                }
            } else if qicut_page_background_gradient_fill(declarations).is_some() {
                continue;
            } else {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "animated gradient stop colors require a supported text or box gradient",
                );
                continue;
            }
        }
        if css_track.property == QiCutAnimatedProperty::TextColor && !context.allow_text_color {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "CSS color keyframes are imported only for static page text layers",
            );
            continue;
        }
        if css_track.property == QiCutAnimatedProperty::TextLetterSpacingPx
            && !context.allow_text_letter_spacing
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "letter-spacing keyframes require a non-wrapping native text layer",
            );
            continue;
        }
        if css_track.property == QiCutAnimatedProperty::ShapeColor
            && !context.allow_background_color
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "background-color keyframes with background-clip:text cannot map to a native rectangle background layer",
            );
            continue;
        }
        if matches!(
            css_track.property,
            QiCutAnimatedProperty::BackgroundGradientPosition
                | QiCutAnimatedProperty::BackgroundGradientSize
        ) {
            let Some(property) = qicut_resolve_css_gradient_animation_property(
                css_track.property,
                declarations,
                context.background_layer_index,
            ) else {
                let message = context.background_layer_index.map_or_else(
                    || {
                        "animated background geometry requires a supported standalone or text gradient, or local URL image layers with supported base geometry".to_owned()
                    },
                    |layer_index| {
                        let layer_kind =
                            if qicut_page_background_gradient_fill_for_layer(
                                declarations,
                                layer_index,
                            )
                            .is_some()
                            {
                                "gradient"
                            } else {
                                "local URL image"
                            };
                        format!(
                            "animated background geometry is unsupported for {layer_kind} layer {}",
                            layer_index + 1
                        )
                    },
                );
                qicut_css_animation_warning(element, diagnostics, &message);
                continue;
            };
            css_track.property = property;
        }
        if matches!(
            css_track.property,
            QiCutAnimatedProperty::BackgroundImageSize
                | QiCutAnimatedProperty::BackgroundGradientSize
        ) && css_track
            .frames
            .iter()
            .any(|frame| frame.background_size_contains_auto)
        {
            let message = context.background_layer_index.map_or_else(
                || {
                    "animated image background-size must use percentage width and height values; auto dimensions depend on intrinsic image aspect ratio".to_owned()
                },
                |layer_index| {
                    let layer_kind =
                        if css_track.property == QiCutAnimatedProperty::BackgroundGradientSize {
                            "gradient"
                        } else {
                            "image"
                        };
                    format!(
                        "animated {layer_kind} background-size for layer {} must use percentage width and height values; auto dimensions depend on intrinsic image aspect ratio",
                        layer_index + 1
                    )
                },
            );
            qicut_css_animation_warning(element, diagnostics, &message);
            continue;
        }
        let is_transform_component = matches!(
            css_track.property,
            QiCutAnimatedProperty::Position
                | QiCutAnimatedProperty::Scale
                | QiCutAnimatedProperty::RotationDeg
                | QiCutAnimatedProperty::DepthPx
                | QiCutAnimatedProperty::PerspectiveStrength
                | QiCutAnimatedProperty::RotationXDeg
                | QiCutAnimatedProperty::RotationYDeg
        );
        let is_3d_transform_component = matches!(
            css_track.property,
            QiCutAnimatedProperty::DepthPx
                | QiCutAnimatedProperty::PerspectiveStrength
                | QiCutAnimatedProperty::RotationXDeg
                | QiCutAnimatedProperty::RotationYDeg
        );
        // CSS `translate` and `transform` remain separate native channels only when the transform
        // keyframes contribute identity translation and do not change an individual rotate/scale.
        let static_individual_transform_is_composable = if !has_static_individual_transform
            || has_static_individual_3d_transform
        {
            false
        } else {
            match css_track.property {
                QiCutAnimatedProperty::Position => {
                    let transform_keyframe_position_is_identity = css_track.from_transform_property
                        && css_track.frames.iter().all(|frame| match &frame.value {
                            QiCutValue::Vector2 { x, y } => {
                                x.abs() <= f64::EPSILON && y.abs() <= f64::EPSILON
                            }
                            _ => false,
                        });
                    transform_keyframe_position_is_identity
                        || (!css_track.from_transform_property
                            && css_track.relative_to_base
                            && has_static_translate
                            && !has_static_individual_rotation_or_scale)
                }
                QiCutAnimatedProperty::Scale | QiCutAnimatedProperty::RotationDeg => {
                    css_track.from_transform_property
                        && has_static_translate
                        && !has_static_individual_rotation_or_scale
                }
                _ => false,
            }
        };
        let static_transform_composition_is_unsupported = if is_3d_transform_component {
            has_static_transform || context.static_transform.is_some() || has_anchor_animation
        } else {
            is_transform_component
                && ((has_static_individual_transform && !static_individual_transform_is_composable)
                    || (has_static_transform
                        && (!css_track.from_transform_property
                            || context.static_transform.is_none()
                            || has_anchor_animation)))
        };
        if static_transform_composition_is_unsupported {
            if !static_transform_warning_emitted {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "transform keyframes cannot be composed with static independent transform properties; static transform-property animation requires a converted static transform and unchanged anchor",
                );
                static_transform_warning_emitted = true;
            }
            continue;
        }
        let same_property_tracks = definition
            .tracks
            .iter()
            .filter(|track| track.property == css_track.property)
            .collect::<Vec<_>>();
        let visibility_and_opacity_are_composable = css_track.property
            == QiCutAnimatedProperty::Opacity
            && same_property_tracks.len() == 2
            && same_property_tracks[0].relative_to_base != same_property_tracks[1].relative_to_base;
        if same_property_tracks.len() > 1 && !visibility_and_opacity_are_composable {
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
        if matches!(
            css_track.property,
            QiCutAnimatedProperty::TextGradientPosition | QiCutAnimatedProperty::TextGradientSize
        ) && !qicut_page_text_gradient_is_supported(declarations)
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "animated background geometry is imported only for a supported background-clip:text gradient",
            );
            continue;
        }
        let baseline = if qicut_is_css_box_shadow_animation(css_track.property) {
            qicut_css_box_shadow_animation_baseline(
                css_track.property,
                declarations,
                context.stage_dimensions,
                context.text_font_size_px,
            )
        } else if css_track.property == QiCutAnimatedProperty::TextLetterSpacingPx {
            QiCutValue::Scalar {
                value: context.base_letter_spacing_px,
            }
        } else if is_clip_path_track {
            context
                .clip_path_base_geometry
                .and_then(|geometry| {
                    let value = match css_track.property {
                        QiCutAnimatedProperty::MaskPosition => QiCutValue::Vector2 {
                            x: geometry.center_x_percent,
                            y: geometry.center_y_percent,
                        },
                        QiCutAnimatedProperty::MaskSize => QiCutValue::Vector2 {
                            x: geometry.width_percent,
                            y: geometry.height_percent,
                        },
                        QiCutAnimatedProperty::MaskCornerRadiiPercent => QiCutValue::CornerRadii {
                            value: geometry.corner_radii_percent.unwrap_or_default(),
                        },
                        _ => return None,
                    };
                    Some(value)
                })
                .unwrap_or_else(|| {
                    qicut_css_visual_animation_baseline(
                        css_track.property,
                        css_track.relative_to_base,
                        context.base_visual,
                        context.base_dimensions,
                        declarations,
                        context.background_layer_index,
                    )
                })
        } else {
            qicut_css_visual_animation_baseline(
                css_track.property,
                css_track.relative_to_base,
                context.base_visual,
                context.base_dimensions,
                declarations,
                context.background_layer_index,
            )
        };
        let stroke_dash_length = css_track.source_is_stroke_dashoffset.then(|| {
            qicut_page_css_value(declarations, "stroke-dasharray")
                .and_then(qicut_parse_css_svg_stroke_dash_length)
        });
        let baseline = if css_track.source_is_stroke_dashoffset {
            let Some(dash_length) = stroke_dash_length.flatten() else {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "SVG stroke-dashoffset keyframes need one positive stroke-dasharray length",
                );
                continue;
            };
            let baseline_offset = match qicut_page_css_value(declarations, "stroke-dashoffset") {
                None => Some(0.0),
                Some(value)
                    if matches!(
                        value.trim().to_ascii_lowercase().as_str(),
                        "initial" | "unset"
                    ) =>
                {
                    Some(0.0)
                }
                Some(value) => qicut_parse_css_svg_stroke_length(value),
            };
            let Some(baseline_percent) = baseline_offset
                .and_then(|offset| qicut_css_svg_stroke_trim_percent(offset, dash_length))
            else {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "static SVG stroke-dashoffset must be between zero and its single dash length",
                );
                continue;
            };
            QiCutValue::Scalar {
                value: baseline_percent,
            }
        } else {
            baseline
        };
        let mut frames = css_track.frames.clone();
        if css_track.property == QiCutAnimatedProperty::TextLetterSpacingPx {
            let mut parse_error = None;
            for frame in &mut frames {
                let QiCutValue::Text { value } = &frame.value else {
                    parse_error =
                        Some("letter-spacing keyframes must use CSS length values".to_owned());
                    break;
                };
                match qicut_parse_page_letter_spacing_value(
                    value,
                    context.text_font_size_px,
                    context.base_letter_spacing_px,
                ) {
                    Ok(value) => frame.value = QiCutValue::Scalar { value },
                    Err(message) => {
                        parse_error = Some(message);
                        break;
                    }
                }
            }
            if let Some(message) = parse_error {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    &format!("animated letter spacing was not imported: {message}"),
                );
                continue;
            }
        }
        if css_track.source_is_stroke_dashoffset {
            let dash_length = stroke_dash_length.flatten().unwrap_or_default();
            let mut frames_valid = true;
            for frame in &mut frames {
                let QiCutValue::Scalar { value: offset } = &frame.value else {
                    frames_valid = false;
                    break;
                };
                let Some(trim_percent) = qicut_css_svg_stroke_trim_percent(*offset, dash_length)
                else {
                    frames_valid = false;
                    break;
                };
                frame.value = QiCutValue::Scalar {
                    value: trim_percent,
                };
            }
            if !frames_valid {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "SVG stroke-dashoffset keyframes must stay between zero and the single dash length",
                );
                continue;
            }
        }
        let mut deferred_transform_valid = true;
        if css_track.from_transform_property {
            for frame in &mut frames {
                let Some(transform_declarations) = frame.deferred_transform_declarations.take()
                else {
                    continue;
                };
                let mut resolved_transform_declarations = declarations.to_vec();
                resolved_transform_declarations.extend(transform_declarations.iter().cloned());
                qicut_resolve_css_custom_properties(&mut resolved_transform_declarations);
                let has_individual_transform =
                    ["translate", "rotate", "scale"].iter().any(|property| {
                        qicut_page_css_value(&resolved_transform_declarations, property).is_some()
                    });
                let parsed_transform = if has_individual_transform {
                    qicut_parse_static_css_transform_with_font_size(
                        &resolved_transform_declarations,
                        context.stage_dimensions,
                        context.transform_reference_dimensions,
                        context.text_font_size_px,
                    )
                } else {
                    qicut_page_css_value(&resolved_transform_declarations, "transform")
                        .map_or_else(
                            || qicut_parse_css_animation_transform_with_reference_dimensions_and_font_size(
                                "none",
                                context.stage_dimensions,
                                context.transform_reference_dimensions,
                                context.text_font_size_px,
                            ),
                            |value| qicut_parse_css_animation_transform_with_reference_dimensions_and_font_size(
                                value,
                                context.stage_dimensions,
                                context.transform_reference_dimensions,
                                context.text_font_size_px,
                            ),
                        )
                        .map_err(|message| ("transform".to_owned(), message))
                };
                let transform = match parsed_transform {
                    Ok(transform) => transform,
                    Err((property, message)) => {
                        qicut_css_animation_warning(
                            element,
                            diagnostics,
                            &format!(
                                "CSS {property} transform could not be resolved against the target box: {message}"
                            ),
                        );
                        deferred_transform_valid = false;
                        break;
                    }
                };
                frame.value = match css_track.property {
                    QiCutAnimatedProperty::Position => QiCutValue::Vector2 {
                        x: transform.translate_x_px,
                        y: transform.translate_y_px,
                    },
                    QiCutAnimatedProperty::Scale => QiCutValue::Vector2 {
                        x: transform.scale_x,
                        y: transform.scale_y,
                    },
                    QiCutAnimatedProperty::RotationDeg => QiCutValue::Scalar {
                        value: transform.rotation_deg,
                    },
                    _ => frame.value.clone(),
                };
            }
        }
        if !deferred_transform_valid {
            continue;
        }
        if css_track.property == QiCutAnimatedProperty::Position {
            for frame in &mut frames {
                if frame.translate_percent_axes == 0
                    && frame.translate_percent_offset_px == (0.0, 0.0)
                {
                    continue;
                }
                if let QiCutValue::Vector2 { x, y } = &frame.value {
                    let x = if frame.translate_percent_axes & 0b01 != 0 {
                        x * f64::from(context.transform_reference_dimensions.0)
                    } else {
                        *x
                    } + frame.translate_percent_offset_px.0;
                    let y = if frame.translate_percent_axes & 0b10 != 0 {
                        y * f64::from(context.transform_reference_dimensions.1)
                    } else {
                        *y
                    } + frame.translate_percent_offset_px.1;
                    frame.value = QiCutValue::Vector2 { x, y };
                    frame.translate_percent_axes = 0;
                    frame.translate_percent_offset_px = (0.0, 0.0);
                }
            }
        }
        if css_track.from_transform_property
            && let Some(static_transform) = context.static_transform
        {
            for frame in &mut frames {
                frame.value = match (css_track.property, &frame.value) {
                    (QiCutAnimatedProperty::Position, QiCutValue::Vector2 { x, y }) => {
                        QiCutValue::Vector2 {
                            x: x - static_transform.translate_x_px,
                            y: y - static_transform.translate_y_px,
                        }
                    }
                    (QiCutAnimatedProperty::Scale, QiCutValue::Vector2 { x, y }) => {
                        QiCutValue::Vector2 {
                            x: x / static_transform.scale_x,
                            y: y / static_transform.scale_y,
                        }
                    }
                    (QiCutAnimatedProperty::RotationDeg, QiCutValue::Scalar { value }) => {
                        QiCutValue::Scalar {
                            value: context.base_visual.rotation_deg - static_transform.rotation_deg
                                + value,
                        }
                    }
                    _ => frame.value.clone(),
                };
            }
        }
        if css_track.property == QiCutAnimatedProperty::CustomMaskCss {
            let mut resolved = true;
            for frame in &mut frames {
                let Some(value) =
                    qicut_resolve_css_custom_mask_animation_value(&frame.value, &baseline)
                else {
                    resolved = false;
                    break;
                };
                frame.value = value;
            }
            if !resolved {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "custom CSS mask keyframes contain a value that cannot be combined with the element's base mask",
                );
                continue;
            }
        }
        if frames.first().is_some_and(|frame| frame.progress > 0.0) {
            frames.insert(
                0,
                QiCutCssPropertyKeyframe {
                    progress: 0.0,
                    value: baseline.clone(),
                    background_layer_values: None,
                    background_gradient_signatures: None,
                    translate_percent_axes: 0,
                    translate_percent_offset_px: (0.0, 0.0),
                    background_size_contains_auto: false,
                    background_size_auto_layers: None,
                    deferred_transform_declarations: None,
                    timing: None,
                },
            );
        }
        if frames.last().is_some_and(|frame| frame.progress < 1.0) {
            frames.push(QiCutCssPropertyKeyframe {
                progress: 1.0,
                value: baseline.clone(),
                background_layer_values: None,
                background_gradient_signatures: None,
                translate_percent_axes: 0,
                translate_percent_offset_px: (0.0, 0.0),
                background_size_contains_auto: false,
                background_size_auto_layers: None,
                deferred_transform_declarations: None,
                timing: None,
            });
        }
        if css_track.property == QiCutAnimatedProperty::Opacity
            && css_track.relative_to_base
            && frames.windows(2).any(|pair| {
                pair[0].value != pair[1].value
                    && pair[0]
                        .timing
                        .unwrap_or(timing)
                        .steps
                        .is_none_or(|steps| steps.count != 1)
            })
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "visibility keyframes require step-start, step-end, or steps(1) for exact discrete conversion",
            );
            continue;
        }
        let resolved_frames = frames
            .iter()
            .map(|frame| QiCutCssResolvedAnimationKeyframe {
                progress: frame.progress,
                value: frame.value.clone(),
                timing: frame.timing.unwrap_or(timing),
            })
            .collect::<Vec<_>>();
        let Some(mut converted) = qicut_expand_css_animation_keyframes(
            css_track.property,
            &resolved_frames,
            &expansion,
            &baseline,
        ) else {
            qicut_css_animation_warning(
                element,
                diagnostics,
                &format!(
                    "CSS {:?} animation keyframes collapse or exceed the clip's native time range",
                    css_track.property
                ),
            );
            continue;
        };
        if css_track.property == QiCutAnimatedProperty::CustomMaskCss
            && !qicut_css_custom_mask_animation_within_limits(&converted)
        {
            qicut_css_animation_warning(
                element,
                diagnostics,
                "custom CSS mask animation exceeds the 32-keyframe or 256 KiB native track limit",
            );
            continue;
        }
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
                    if !((0.01..=32.0).contains(x) || *x == 0.0)
                        || !((0.01..=32.0).contains(y) || *y == 0.0)
                    {
                        qicut_css_animation_warning(
                            element,
                            diagnostics,
                            "composed CSS transform scale must remain between 0.01× and 32×",
                        );
                        values_valid = false;
                        break;
                    }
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
            let converted = if paused {
                qicut_freeze_css_animation_keyframes(&converted, context.clip_duration_us)
            } else {
                Some(converted)
            };
            let Some(converted) = converted else {
                qicut_css_animation_warning(
                    element,
                    diagnostics,
                    "paused CSS animation has no initial visual value",
                );
                continue;
            };
            if css_track.property == QiCutAnimatedProperty::ShapeColor
                && converted.iter().all(|keyframe| keyframe.value == baseline)
            {
                continue;
            }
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
            converted_tracks.push(QiCutCssAnimationEffectTrack {
                effect: animation_effect,
                track: QiCutAnimationTrack {
                    property: css_track.property,
                    keyframes: converted,
                },
                relative_to_base: css_track.relative_to_base,
                from_filter_list: filter_list_properties.contains(&css_track.property),
                filter_chain_order: if filter_list_properties.contains(&css_track.property) {
                    filter_chain_order.clone()
                } else {
                    Vec::new()
                },
            });
        }
    }
    converted_tracks
}

fn qicut_expand_css_animation_keyframes(
    property: QiCutAnimatedProperty,
    frames: &[QiCutCssResolvedAnimationKeyframe],
    expansion: &QiCutCssAnimationExpansion<'_>,
    baseline: &QiCutValue,
) -> Option<Vec<QiCutKeyframe>> {
    if expansion.phase_offset_us > 0 {
        return qicut_expand_css_negative_delay_infinite_animation(
            property,
            frames,
            expansion.duration_us,
            expansion.phase_offset_us,
            expansion.clip_duration_us,
        );
    }
    let QiCutCssAnimationExpansion {
        duration_us,
        delay_us,
        iteration_count,
        direction,
        clip_duration_us,
        fill_mode,
        ..
    } = *expansion;
    if iteration_count == 0.0 {
        return qicut_expand_css_zero_iteration_keyframes(
            frames,
            delay_us,
            direction,
            clip_duration_us,
            fill_mode,
            baseline,
        );
    }
    let complete_iterations = iteration_count.floor() as usize;
    let final_iteration_progress = iteration_count - complete_iterations as f64;
    let expansion_cycles = iteration_count.ceil() as usize;
    let expanded_count = frames.len().checked_mul(expansion_cycles)?;
    if expanded_count > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
        return None;
    }
    let mut expanded = Vec::with_capacity(expanded_count);
    for iteration in 0..complete_iterations {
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
                let next_at_us = iteration_start
                    .checked_add((next.progress * duration_us as f64).round() as u64)?;
                let interval_us = next_at_us.checked_sub(at_us)?;
                let jumps_at_start = matches!(
                    steps.position,
                    QiCutCssStepPosition::Start | QiCutCssStepPosition::Both
                );
                if !jumps_at_start {
                    qicut_push_css_animation_keyframe(
                        &mut expanded,
                        at_us,
                        frame.value.clone(),
                        QiCutEasing::Hold,
                        None,
                        clip_duration_us,
                    )?;
                }
                let event_count = match steps.position {
                    QiCutCssStepPosition::Start | QiCutCssStepPosition::End => steps.count,
                    QiCutCssStepPosition::None => steps.count - 1,
                    QiCutCssStepPosition::Both => steps.count + 1,
                };
                for event_index in 0..event_count {
                    let (ratio, offset_us) = match steps.position {
                        QiCutCssStepPosition::Start => (
                            (event_index + 1) as f64 / steps.count as f64,
                            (interval_us as f64 * event_index as f64 / steps.count as f64).round()
                                as u64,
                        ),
                        QiCutCssStepPosition::End => {
                            let step = event_index + 1;
                            (
                                step as f64 / steps.count as f64,
                                (interval_us as f64 * step as f64 / steps.count as f64).round()
                                    as u64,
                            )
                        }
                        QiCutCssStepPosition::None => {
                            let step = event_index + 1;
                            (
                                step as f64 / (steps.count - 1) as f64,
                                (interval_us as f64 * step as f64 / steps.count as f64).round()
                                    as u64,
                            )
                        }
                        QiCutCssStepPosition::Both if event_index == 0 => {
                            (1.0 / (steps.count + 1) as f64, 0)
                        }
                        QiCutCssStepPosition::Both => {
                            let step = event_index;
                            (
                                (step + 1) as f64 / (steps.count + 1) as f64,
                                (interval_us as f64 * step as f64 / steps.count as f64).round()
                                    as u64,
                            )
                        }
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
                        qicut_interpolate_css_animation_value(
                            property,
                            &frame.value,
                            &next.value,
                            ratio,
                        )?,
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
    if final_iteration_progress > 0.0 {
        qicut_expand_css_partial_animation_iteration(
            property,
            frames,
            expansion,
            complete_iterations,
            final_iteration_progress,
            &mut expanded,
        )?;
    }
    if delay_us > 0 && matches!(fill_mode, "none" | "forwards") {
        if expanded.len() >= QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
            return None;
        }
        expanded.insert(
            0,
            QiCutKeyframe {
                at_us: 0,
                value: baseline.clone(),
                easing: QiCutEasing::Hold,
                bezier: None,
            },
        );
    }
    let animation_end_us = delay_us.checked_add(expansion.active_duration_us)?;
    if animation_end_us < clip_duration_us && matches!(fill_mode, "none" | "backwards") {
        let reset_at_us = animation_end_us.checked_add(1)?;
        if reset_at_us <= clip_duration_us {
            qicut_push_css_animation_keyframe(
                &mut expanded,
                reset_at_us,
                baseline.clone(),
                QiCutEasing::Hold,
                None,
                clip_duration_us,
            )?;
        }
    }
    Some(expanded)
}

fn qicut_expand_css_negative_delay_infinite_animation(
    property: QiCutAnimatedProperty,
    frames: &[QiCutCssResolvedAnimationKeyframe],
    duration_us: u64,
    phase_offset_us: u64,
    clip_duration_us: u64,
) -> Option<Vec<QiCutKeyframe>> {
    if frames.len() < 2 || duration_us == 0 || clip_duration_us == 0 {
        return None;
    }
    if frames.iter().any(|frame| frame.timing.steps.is_some()) {
        return None;
    }
    let phase_us = phase_offset_us % duration_us;
    let cycle_count = clip_duration_us / duration_us
        + u64::from(!clip_duration_us.is_multiple_of(duration_us))
        + 1;
    let expected_keyframes = frames
        .len()
        .checked_mul(usize::try_from(cycle_count).ok()?)?
        .checked_add(2)?;
    if expected_keyframes > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
        return None;
    }

    let (initial_value, initial_timing, next_frame_index) =
        qicut_css_animation_value_at_time(property, frames, duration_us, phase_us)?;
    if initial_timing.steps.is_some() {
        return None;
    }
    let first_cycle_end_us = duration_us.checked_sub(phase_us)?;
    let mut expanded = Vec::with_capacity(expected_keyframes);
    qicut_push_css_animation_keyframe(
        &mut expanded,
        0,
        initial_value,
        initial_timing.easing,
        initial_timing.bezier,
        clip_duration_us,
    )?;

    for frame in frames.iter().skip(next_frame_index) {
        let source_at_us = (frame.progress * duration_us as f64).round() as u64;
        if source_at_us <= phase_us {
            continue;
        }
        let at_us = source_at_us - phase_us;
        if at_us >= clip_duration_us {
            break;
        }
        if frame.timing.steps.is_some() {
            return None;
        }
        qicut_push_css_animation_keyframe(
            &mut expanded,
            at_us,
            frame.value.clone(),
            frame.timing.easing,
            frame.timing.bezier,
            clip_duration_us,
        )?;
    }

    let mut cycle_start_us = first_cycle_end_us;
    while cycle_start_us <= clip_duration_us {
        for frame in frames {
            if frame.timing.steps.is_some() {
                return None;
            }
            let offset_us = (frame.progress * duration_us as f64).round() as u64;
            let at_us = cycle_start_us.checked_add(offset_us)?;
            if at_us >= clip_duration_us {
                break;
            }
            qicut_push_css_animation_keyframe(
                &mut expanded,
                at_us,
                frame.value.clone(),
                frame.timing.easing,
                frame.timing.bezier,
                clip_duration_us,
            )?;
        }
        cycle_start_us = cycle_start_us.checked_add(duration_us)?;
    }

    let end_elapsed_us = phase_us.checked_add(clip_duration_us)? % duration_us;
    let (end_value, _, _) =
        qicut_css_animation_value_at_time(property, frames, duration_us, end_elapsed_us)?;
    qicut_push_css_animation_keyframe(
        &mut expanded,
        clip_duration_us,
        end_value,
        QiCutEasing::Hold,
        None,
        clip_duration_us,
    )?;
    Some(expanded)
}

fn qicut_css_animation_value_at_time(
    property: QiCutAnimatedProperty,
    frames: &[QiCutCssResolvedAnimationKeyframe],
    duration_us: u64,
    elapsed_us: u64,
) -> Option<(QiCutValue, QiCutCssAnimationTiming, usize)> {
    let mut previous = frames.first()?;
    let mut previous_at_us = (previous.progress * duration_us as f64).round() as u64;
    if elapsed_us <= previous_at_us {
        return Some((previous.value.clone(), previous.timing, 1));
    }
    for (index, next) in frames.iter().enumerate().skip(1) {
        let next_at_us = (next.progress * duration_us as f64).round() as u64;
        if elapsed_us <= next_at_us {
            if elapsed_us == next_at_us {
                return Some((next.value.clone(), next.timing, index + 1));
            }
            let segment_duration_us = next_at_us.checked_sub(previous_at_us)?;
            if segment_duration_us == 0 {
                previous = next;
                previous_at_us = next_at_us;
                continue;
            }
            let segment_progress =
                (elapsed_us - previous_at_us) as f64 / segment_duration_us as f64;
            let eased_progress =
                qicut_css_animation_timing_value(previous.timing, segment_progress);
            let value = qicut_interpolate_css_animation_value(
                property,
                &previous.value,
                &next.value,
                eased_progress,
            )?;
            let (easing, bezier) = qicut_css_animation_truncated_timing(
                previous.timing,
                segment_progress,
                eased_progress,
            )?;
            return Some((
                value,
                QiCutCssAnimationTiming {
                    easing,
                    bezier,
                    steps: None,
                },
                index,
            ));
        }
        previous = next;
        previous_at_us = next_at_us;
    }
    Some((previous.value.clone(), previous.timing, frames.len()))
}

fn qicut_freeze_css_animation_keyframes(
    keyframes: &[QiCutKeyframe],
    clip_duration_us: u64,
) -> Option<Vec<QiCutKeyframe>> {
    let value = keyframes.first()?.value.clone();
    let mut frozen = Vec::with_capacity(2);
    frozen.push(QiCutKeyframe {
        at_us: 0,
        value: value.clone(),
        easing: QiCutEasing::Hold,
        bezier: None,
    });
    if clip_duration_us > 0 {
        frozen.push(QiCutKeyframe {
            at_us: clip_duration_us,
            value,
            easing: QiCutEasing::Hold,
            bezier: None,
        });
    }
    Some(frozen)
}

fn qicut_expand_css_zero_iteration_keyframes(
    frames: &[QiCutCssResolvedAnimationKeyframe],
    delay_us: u64,
    direction: QiCutCssAnimationDirection,
    clip_duration_us: u64,
    fill_mode: &str,
    baseline: &QiCutValue,
) -> Option<Vec<QiCutKeyframe>> {
    let start_frame = if direction.reverses_iteration(0) {
        frames.last()?
    } else {
        frames.first()?
    };
    if fill_mode == "none" || (fill_mode == "backwards" && delay_us == 0) {
        return Some(Vec::new());
    }
    let mut expanded = Vec::with_capacity(3);
    match fill_mode {
        "both" | "backwards" => {
            qicut_push_css_animation_keyframe(
                &mut expanded,
                0,
                start_frame.value.clone(),
                QiCutEasing::Hold,
                None,
                clip_duration_us,
            )?;
            if fill_mode == "backwards" && delay_us <= clip_duration_us {
                qicut_push_css_animation_keyframe(
                    &mut expanded,
                    delay_us,
                    baseline.clone(),
                    QiCutEasing::Hold,
                    None,
                    clip_duration_us,
                )?;
            }
        }
        "forwards" if delay_us > 0 => {
            qicut_push_css_animation_keyframe(
                &mut expanded,
                0,
                baseline.clone(),
                QiCutEasing::Hold,
                None,
                clip_duration_us,
            )?;
            if delay_us <= clip_duration_us {
                qicut_push_css_animation_keyframe(
                    &mut expanded,
                    delay_us,
                    start_frame.value.clone(),
                    QiCutEasing::Hold,
                    None,
                    clip_duration_us,
                )?;
            }
        }
        "forwards" => {
            qicut_push_css_animation_keyframe(
                &mut expanded,
                0,
                start_frame.value.clone(),
                QiCutEasing::Hold,
                None,
                clip_duration_us,
            )?;
        }
        _ => return None,
    }
    let hold_value = expanded.last()?.value.clone();
    if expanded
        .last()
        .is_some_and(|last| last.at_us < clip_duration_us)
    {
        qicut_push_css_animation_keyframe(
            &mut expanded,
            clip_duration_us,
            hold_value,
            QiCutEasing::Hold,
            None,
            clip_duration_us,
        )?;
    }
    Some(expanded)
}

fn qicut_expand_css_partial_animation_iteration(
    property: QiCutAnimatedProperty,
    frames: &[QiCutCssResolvedAnimationKeyframe],
    expansion: &QiCutCssAnimationExpansion<'_>,
    iteration_index: usize,
    iteration_progress: f64,
    expanded: &mut Vec<QiCutKeyframe>,
) -> Option<()> {
    let QiCutCssAnimationExpansion {
        duration_us,
        delay_us,
        active_duration_us,
        direction,
        clip_duration_us,
        ..
    } = *expansion;
    if frames.is_empty()
        || !iteration_progress.is_finite()
        || !(0.0..=1.0).contains(&iteration_progress)
    {
        return None;
    }
    let reverse = direction.reverses_iteration(iteration_index);
    let ordered_indices = if reverse {
        (0..frames.len()).rev().collect::<Vec<_>>()
    } else {
        (0..frames.len()).collect::<Vec<_>>()
    };
    let iteration_start = delay_us.checked_add(duration_us.checked_mul(iteration_index as u64)?)?;
    let iteration_end = delay_us.checked_add(active_duration_us)?;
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
        let timing = if reverse {
            ordered_indices
                .get(ordered_position + 1)
                .map_or(frame.timing, |next_index| frames[*next_index].timing)
        } else {
            frame.timing
        };
        directed_frames.push(QiCutCssResolvedAnimationKeyframe {
            progress,
            value: frame.value.clone(),
            timing: if reverse {
                qicut_reverse_css_animation_timing(timing)
            } else {
                timing
            },
        });
    }

    let start = directed_frames.first()?;
    let start_at_us =
        iteration_start.checked_add((start.progress * duration_us as f64).round() as u64)?;
    if start.progress > iteration_progress {
        return None;
    }
    if let Some(steps) = start.timing.steps {
        let ratio = qicut_css_step_easing_value(steps, 0.0);
        qicut_push_css_animation_keyframe(
            expanded,
            start_at_us,
            qicut_interpolate_css_animation_value(
                property,
                &start.value,
                &directed_frames.get(1)?.value,
                ratio,
            )?,
            QiCutEasing::Hold,
            None,
            clip_duration_us,
        )?;
    } else {
        qicut_push_css_animation_keyframe(
            expanded,
            start_at_us,
            start.value.clone(),
            start.timing.easing,
            start.timing.bezier,
            clip_duration_us,
        )?;
    }

    for (frame_index, frame) in directed_frames.iter().enumerate() {
        let Some(next) = directed_frames.get(frame_index + 1) else {
            break;
        };
        if iteration_progress <= frame.progress {
            continue;
        }
        if iteration_progress >= next.progress {
            let at_us =
                iteration_start.checked_add((next.progress * duration_us as f64).round() as u64)?;
            qicut_push_css_animation_keyframe(
                expanded,
                at_us,
                next.value.clone(),
                next.timing.easing,
                next.timing.bezier,
                clip_duration_us,
            )?;
            if iteration_progress == next.progress {
                return Some(());
            }
            continue;
        }

        let segment_progress =
            (iteration_progress - frame.progress) / (next.progress - frame.progress);
        if !segment_progress.is_finite() || !(0.0..=1.0).contains(&segment_progress) {
            return None;
        }
        let frame_at_us =
            iteration_start.checked_add((frame.progress * duration_us as f64).round() as u64)?;
        if let Some(steps) = frame.timing.steps {
            if !matches!(
                steps.position,
                QiCutCssStepPosition::Start | QiCutCssStepPosition::Both
            ) {
                qicut_push_css_animation_keyframe(
                    expanded,
                    frame_at_us,
                    frame.value.clone(),
                    QiCutEasing::Hold,
                    None,
                    clip_duration_us,
                )?;
            }
            let event_count = match steps.position {
                QiCutCssStepPosition::Start | QiCutCssStepPosition::End => steps.count,
                QiCutCssStepPosition::None => steps.count - 1,
                QiCutCssStepPosition::Both => steps.count + 1,
            };
            for event_index in 0..event_count {
                let (ratio, event_progress) = match steps.position {
                    QiCutCssStepPosition::Start => (
                        (event_index + 1) as f64 / steps.count as f64,
                        event_index as f64 / steps.count as f64,
                    ),
                    QiCutCssStepPosition::End => {
                        let step = event_index + 1;
                        (
                            step as f64 / steps.count as f64,
                            step as f64 / steps.count as f64,
                        )
                    }
                    QiCutCssStepPosition::None => {
                        let step = event_index + 1;
                        (
                            step as f64 / (steps.count - 1) as f64,
                            step as f64 / steps.count as f64,
                        )
                    }
                    QiCutCssStepPosition::Both if event_index == 0 => {
                        (1.0 / (steps.count + 1) as f64, 0.0)
                    }
                    QiCutCssStepPosition::Both => {
                        let step = event_index;
                        (
                            (step + 1) as f64 / (steps.count + 1) as f64,
                            step as f64 / steps.count as f64,
                        )
                    }
                };
                if event_progress > segment_progress {
                    break;
                }
                let next_at_us = iteration_start
                    .checked_add((next.progress * duration_us as f64).round() as u64)?;
                let interval_us = next_at_us.checked_sub(frame_at_us)?;
                let event_at_us = frame_at_us
                    .checked_add((interval_us as f64 * event_progress).round() as u64)?
                    .min(iteration_end);
                qicut_push_css_animation_keyframe(
                    expanded,
                    event_at_us,
                    qicut_interpolate_css_animation_value(
                        property,
                        &frame.value,
                        &next.value,
                        ratio,
                    )?,
                    QiCutEasing::Hold,
                    None,
                    clip_duration_us,
                )?;
            }
            let terminal_ratio = qicut_css_step_easing_value(steps, segment_progress);
            let terminal_value = qicut_interpolate_css_animation_value(
                property,
                &frame.value,
                &next.value,
                terminal_ratio,
            )?;
            let last_at_us = expanded
                .last()
                .map_or(frame_at_us, |keyframe| keyframe.at_us);
            if last_at_us < iteration_end
                || expanded
                    .last()
                    .is_none_or(|keyframe| keyframe.value != terminal_value)
            {
                qicut_push_css_animation_keyframe(
                    expanded,
                    iteration_end,
                    terminal_value,
                    QiCutEasing::Hold,
                    None,
                    clip_duration_us,
                )?;
            }
        } else {
            let terminal_ratio = qicut_css_animation_timing_value(frame.timing, segment_progress);
            let terminal_value = qicut_interpolate_css_animation_value(
                property,
                &frame.value,
                &next.value,
                terminal_ratio,
            )?;
            let (easing, bezier) = qicut_css_animation_truncated_timing(
                frame.timing,
                segment_progress,
                terminal_ratio,
            )?;
            // A repeated iteration may have changed value at this exact time, so its start
            // was already placed one microsecond later to keep the ordered native track valid.
            if let Some(existing) = expanded.last_mut().filter(|keyframe| {
                frame_at_us.checked_add(1) == Some(keyframe.at_us) && keyframe.value == frame.value
            }) {
                existing.easing = easing;
                existing.bezier = bezier;
            } else {
                qicut_push_css_animation_keyframe(
                    expanded,
                    frame_at_us,
                    frame.value.clone(),
                    easing,
                    bezier,
                    clip_duration_us,
                )?;
            }
            if expanded.last().is_none_or(|keyframe| {
                keyframe.at_us != iteration_end || keyframe.value != terminal_value
            }) {
                qicut_push_css_animation_keyframe(
                    expanded,
                    iteration_end,
                    terminal_value,
                    QiCutEasing::Hold,
                    None,
                    clip_duration_us,
                )?;
            }
        }
        return Some(());
    }

    let final_frame = directed_frames.last()?;
    if iteration_progress > final_frame.progress {
        return None;
    }
    let final_at_us =
        iteration_start.checked_add((iteration_progress * duration_us as f64).round() as u64)?;
    qicut_push_css_animation_keyframe(
        expanded,
        final_at_us,
        final_frame.value.clone(),
        QiCutEasing::Hold,
        None,
        clip_duration_us,
    )?;
    Some(())
}

fn qicut_css_step_easing_value(steps: QiCutCssSteps, progress: f64) -> f64 {
    let scaled = progress.clamp(0.0, 1.0) * steps.count as f64;
    match steps.position {
        QiCutCssStepPosition::Start => (scaled.floor() + 1.0) / steps.count as f64,
        QiCutCssStepPosition::End => scaled.floor() / steps.count as f64,
        QiCutCssStepPosition::None => (scaled.floor() / (steps.count - 1) as f64).clamp(0.0, 1.0),
        QiCutCssStepPosition::Both => (scaled.floor() + 1.0) / (steps.count as f64 + 1.0),
    }
    .clamp(0.0, 1.0)
}

fn qicut_css_animation_timing_value(timing: QiCutCssAnimationTiming, progress: f64) -> f64 {
    match timing.easing {
        QiCutEasing::Hold => 0.0,
        QiCutEasing::Linear => progress,
        QiCutEasing::Bezier => timing
            .bezier
            .unwrap_or_default()
            .sample(progress.clamp(0.0, 1.0)),
    }
}

fn qicut_css_animation_truncated_timing(
    timing: QiCutCssAnimationTiming,
    progress: f64,
    eased_progress: f64,
) -> Option<(QiCutEasing, Option<QiCutBezierCurve>)> {
    if timing.easing != QiCutEasing::Bezier || progress >= 1.0 {
        return Some((timing.easing, timing.bezier));
    }
    let curve = timing.bezier?;
    if eased_progress <= f64::EPSILON {
        return Some((QiCutEasing::Hold, None));
    }
    let mut lower = 0.0;
    let mut upper = 1.0;
    for _ in 0..48 {
        let parameter = (lower + upper) * 0.5;
        if qicut_css_bezier_coordinate(parameter, curve.x1, curve.x2) < progress {
            lower = parameter;
        } else {
            upper = parameter;
        }
    }
    let parameter = (lower + upper) * 0.5;
    let p0 = (0.0, 0.0);
    let p1 = (curve.x1, curve.y1);
    let p2 = (curve.x2, curve.y2);
    let p3 = (1.0, 1.0);
    let q0 = qicut_css_bezier_lerp(p0, p1, parameter);
    let q1 = qicut_css_bezier_lerp(p1, p2, parameter);
    let q2 = qicut_css_bezier_lerp(p2, p3, parameter);
    let r0 = qicut_css_bezier_lerp(q0, q1, parameter);
    let r1 = qicut_css_bezier_lerp(q1, q2, parameter);
    let end = qicut_css_bezier_lerp(r0, r1, parameter);
    if end.0 <= f64::EPSILON || end.1 <= f64::EPSILON {
        return Some((QiCutEasing::Hold, None));
    }
    let truncated = QiCutBezierCurve {
        x1: q0.0 / end.0,
        y1: q0.1 / end.1,
        x2: r0.0 / end.0,
        y2: r0.1 / end.1,
    };
    if !(0.0..=1.0).contains(&truncated.x1)
        || !(0.0..=2.0).contains(&truncated.y1)
        || !(0.0..=1.0).contains(&truncated.x2)
        || !(0.0..=2.0).contains(&truncated.y2)
    {
        return None;
    }
    Some((QiCutEasing::Bezier, Some(truncated)))
}

fn qicut_css_bezier_lerp(start: (f64, f64), end: (f64, f64), amount: f64) -> (f64, f64) {
    (
        start.0 + (end.0 - start.0) * amount,
        start.1 + (end.1 - start.1) * amount,
    )
}

fn qicut_css_bezier_coordinate(parameter: f64, first: f64, second: f64) -> f64 {
    let inverse = 1.0 - parameter;
    3.0 * inverse * inverse * parameter * first
        + 3.0 * inverse * parameter * parameter * second
        + parameter * parameter * parameter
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
    property: QiCutAnimatedProperty,
    start: &QiCutValue,
    end: &QiCutValue,
    progress: f64,
) -> Option<QiCutValue> {
    if !progress.is_finite() || !(0.0..=1.0).contains(&progress) {
        return None;
    }
    if matches!(
        property,
        QiCutAnimatedProperty::FaceRetouch { .. } | QiCutAnimatedProperty::FaceRetouchColor { .. }
    ) {
        return Some(if progress < 0.5 {
            start.clone()
        } else {
            end.clone()
        });
    }
    if property == QiCutAnimatedProperty::TextColor {
        let (QiCutValue::Color { value: start }, QiCutValue::Color { value: end }) = (start, end)
        else {
            return None;
        };
        return qicut_interpolate_css_color(start, end, progress)
            .map(|value| QiCutValue::Color { value });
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
        (QiCutValue::CornerRadii { value: start }, QiCutValue::CornerRadii { value: end }) => {
            let corner = |start: QiCutCornerRadius, end: QiCutCornerRadius| QiCutCornerRadius {
                x_percent: interpolate(start.x_percent, end.x_percent),
                y_percent: interpolate(start.y_percent, end.y_percent),
            };
            Some(QiCutValue::CornerRadii {
                value: QiCutCornerRadii {
                    top_left: corner(start.top_left, end.top_left),
                    top_right: corner(start.top_right, end.top_right),
                    bottom_right: corner(start.bottom_right, end.bottom_right),
                    bottom_left: corner(start.bottom_left, end.bottom_left),
                },
            })
        }
        (
            QiCutValue::DropShadow {
                offset_x_px: start_x,
                offset_y_px: start_y,
                sigma_px: start_sigma,
                spread_px: start_spread,
                red: start_red,
                green: start_green,
                blue: start_blue,
                alpha: start_alpha,
                inset: start_inset,
            },
            QiCutValue::DropShadow {
                offset_x_px: end_x,
                offset_y_px: end_y,
                sigma_px: end_sigma,
                spread_px: end_spread,
                red: end_red,
                green: end_green,
                blue: end_blue,
                alpha: end_alpha,
                inset: end_inset,
            },
        ) => Some(QiCutValue::DropShadow {
            offset_x_px: interpolate(*start_x, *end_x),
            offset_y_px: interpolate(*start_y, *end_y),
            sigma_px: interpolate(*start_sigma, *end_sigma),
            spread_px: interpolate(*start_spread, *end_spread),
            red: interpolate(*start_red, *end_red),
            green: interpolate(*start_green, *end_green),
            blue: interpolate(*start_blue, *end_blue),
            alpha: interpolate(*start_alpha, *end_alpha),
            inset: if progress < 0.5 {
                *start_inset
            } else {
                *end_inset
            },
        }),
        (QiCutValue::CustomMaskCss { value: start }, QiCutValue::CustomMaskCss { value: end }) => {
            Some(QiCutValue::CustomMaskCss {
                value: if progress < 0.5 {
                    start.clone()
                } else {
                    end.clone()
                },
            })
        }
        _ => None,
    }
}

fn qicut_resolve_css_custom_mask_animation_value(
    value: &QiCutValue,
    baseline: &QiCutValue,
) -> Option<QiCutValue> {
    let QiCutValue::CustomMaskCss { value } = value else {
        return None;
    };
    let QiCutValue::CustomMaskCss {
        value: baseline_value,
    } = baseline
    else {
        return None;
    };
    let Some(partial) = value else {
        return Some(QiCutValue::CustomMaskCss { value: None });
    };
    let baseline = baseline_value.as_ref();
    let image = if partial.image == QICUT_CSS_MASK_IMAGE_FROM_BASELINE {
        baseline
            .map_or("none", |mask| mask.image.as_str())
            .to_owned()
    } else {
        partial.image.clone()
    };
    Some(QiCutValue::CustomMaskCss {
        value: Some(QiCutCustomMaskCss {
            image,
            image_asset_ids: baseline
                .filter(|_| partial.image == QICUT_CSS_MASK_IMAGE_FROM_BASELINE)
                .map_or_else(Vec::new, |mask| mask.image_asset_ids.clone()),
            composite: partial
                .composite
                .clone()
                .or_else(|| baseline.and_then(|mask| mask.composite.clone())),
            mode: partial
                .mode
                .clone()
                .or_else(|| baseline.and_then(|mask| mask.mode.clone())),
            size: partial
                .size
                .clone()
                .or_else(|| baseline.and_then(|mask| mask.size.clone())),
            position: partial
                .position
                .clone()
                .or_else(|| baseline.and_then(|mask| mask.position.clone())),
            repeat: partial
                .repeat
                .clone()
                .or_else(|| baseline.and_then(|mask| mask.repeat.clone())),
            origin: partial
                .origin
                .clone()
                .or_else(|| baseline.and_then(|mask| mask.origin.clone())),
            clip: partial
                .clip
                .clone()
                .or_else(|| baseline.and_then(|mask| mask.clip.clone())),
        }),
    })
}

fn qicut_css_custom_mask_animation_within_limits(keyframes: &[QiCutKeyframe]) -> bool {
    if keyframes.len() > QICUT_OPENFILM_CUSTOM_MASK_KEYFRAME_LIMIT {
        return false;
    }
    keyframes
        .iter()
        .try_fold(0_usize, |total, keyframe| {
            let QiCutValue::CustomMaskCss { value: Some(mask) } = &keyframe.value else {
                return Some(total);
            };
            [
                Some(mask.image.len()),
                mask.composite.as_ref().map(String::len),
                mask.mode.as_ref().map(String::len),
                mask.size.as_ref().map(String::len),
                mask.position.as_ref().map(String::len),
                mask.repeat.as_ref().map(String::len),
                mask.origin.as_ref().map(String::len),
                mask.clip.as_ref().map(String::len),
            ]
            .into_iter()
            .flatten()
            .try_fold(total, usize::checked_add)
        })
        .is_some_and(|total| total <= QICUT_OPENFILM_CUSTOM_MASK_CSS_BYTES_LIMIT)
}

fn qicut_reverse_css_animation_timing(timing: QiCutCssAnimationTiming) -> QiCutCssAnimationTiming {
    if let Some(steps) = timing.steps {
        return QiCutCssAnimationTiming {
            easing: QiCutEasing::Hold,
            bezier: None,
            steps: Some(QiCutCssSteps {
                count: steps.count,
                position: match steps.position {
                    QiCutCssStepPosition::Start => QiCutCssStepPosition::End,
                    QiCutCssStepPosition::End => QiCutCssStepPosition::Start,
                    QiCutCssStepPosition::None => QiCutCssStepPosition::None,
                    QiCutCssStepPosition::Both => QiCutCssStepPosition::Both,
                },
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
    declarations: &[(String, String)],
    background_layer_index: Option<usize>,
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
        QiCutAnimatedProperty::AnchorX => QiCutValue::Scalar {
            value: visual.anchor.x_offset_px,
        },
        QiCutAnimatedProperty::AnchorY => QiCutValue::Scalar {
            value: visual.anchor.y_offset_px,
        },
        QiCutAnimatedProperty::RotationDeg => QiCutValue::Scalar {
            value: visual.rotation_deg,
        },
        QiCutAnimatedProperty::DepthPx => QiCutValue::Scalar {
            value: visual.transform_3d.translate_z_px,
        },
        QiCutAnimatedProperty::RotationXDeg => QiCutValue::Scalar {
            value: visual.transform_3d.rotate_x_deg,
        },
        QiCutAnimatedProperty::RotationYDeg => QiCutValue::Scalar {
            value: visual.transform_3d.rotate_y_deg,
        },
        QiCutAnimatedProperty::PerspectiveStrength => QiCutValue::Scalar {
            value: visual.transform_3d.perspective_strength,
        },
        QiCutAnimatedProperty::Opacity if relative_to_base => QiCutValue::Scalar { value: 1.0 },
        QiCutAnimatedProperty::Opacity => QiCutValue::Scalar {
            value: visual.opacity,
        },
        QiCutAnimatedProperty::AudioGain => QiCutValue::Scalar { value: 1.0 },
        QiCutAnimatedProperty::AudioPan => QiCutValue::Scalar { value: 0.0 },
        QiCutAnimatedProperty::TextColor => QiCutValue::Color {
            value: qicut_openfilm_text_style_color(
                qicut_page_css_value(declarations, "color").unwrap_or("black"),
            )
            .unwrap_or_else(|| "#000000".to_owned()),
        },
        QiCutAnimatedProperty::ShapeColor => QiCutValue::Color {
            value: qicut_page_css_value(declarations, "background-color")
                .and_then(qicut_page_color_to_native)
                .or_else(|| {
                    qicut_page_background_paints(declarations, false)
                        .0
                        .into_iter()
                        .find_map(|paint| match paint {
                            QiCutOpenFilmPageBackgroundPaint::Solid(fill) => Some(fill),
                            QiCutOpenFilmPageBackgroundPaint::Gradient { .. } => None,
                        })
                })
                .unwrap_or_else(|| "#00000000".to_owned()),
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
        QiCutAnimatedProperty::BackgroundGradientPosition => {
            let fill = background_layer_index
                .and_then(|layer_index| {
                    qicut_page_background_gradient_fill_for_layer(declarations, layer_index)
                })
                .or_else(|| qicut_page_background_gradient_fill(declarations));
            QiCutValue::Vector2 {
                x: fill
                    .as_ref()
                    .map_or(0.0, |gradient| gradient.position_x_percent),
                y: fill
                    .as_ref()
                    .map_or(0.0, |gradient| gradient.position_y_percent),
            }
        }
        QiCutAnimatedProperty::BackgroundGradientSize => {
            let fill = background_layer_index
                .and_then(|layer_index| {
                    qicut_page_background_gradient_fill_for_layer(declarations, layer_index)
                })
                .or_else(|| qicut_page_background_gradient_fill(declarations));
            QiCutValue::Vector2 {
                x: fill
                    .as_ref()
                    .map_or(100.0, |gradient| gradient.size_width_percent),
                y: fill
                    .as_ref()
                    .map_or(100.0, |gradient| gradient.size_height_percent),
            }
        }
        QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } => {
            let color = background_layer_index
                .and_then(|layer_index| {
                    qicut_page_background_gradient_fill_for_layer(declarations, layer_index)
                })
                .or_else(|| qicut_page_background_gradient_fill(declarations))
                .and_then(|gradient| gradient.stops.get(usize::from(index)).cloned())
                .map_or_else(|| "#00000000".to_owned(), |stop| stop.color);
            QiCutValue::Color { value: color }
        }
        QiCutAnimatedProperty::TextGradientStopColorAt { index } => {
            let color = qicut_page_text_gradient_fill(declarations)
                .and_then(|gradient| gradient.stops.get(usize::from(index)).cloned())
                .map_or_else(|| "#00000000".to_owned(), |stop| stop.color);
            QiCutValue::Color { value: color }
        }
        QiCutAnimatedProperty::BackgroundImagePosition => {
            let layer_declarations = qicut_page_background_layer_declarations(
                declarations,
                background_layer_index.unwrap_or(0),
            );
            let (x, y) = qicut_page_css_value(&layer_declarations, "background-position")
                .and_then(qicut_page_parse_background_position)
                .unwrap_or((0.0, 0.0));
            QiCutValue::Vector2 { x, y }
        }
        QiCutAnimatedProperty::BackgroundImageSize => {
            if !qicut_page_background_image_size_animation_is_supported(
                declarations,
                background_layer_index,
            ) {
                return QiCutValue::Vector2 { x: 100.0, y: 100.0 };
            }
            let layer_declarations = qicut_page_background_layer_declarations(
                declarations,
                background_layer_index.unwrap_or(0),
            );
            let size =
                qicut_page_css_value(&layer_declarations, "background-size").unwrap_or("100% 100%");
            let tokens = qicut_page_css_space_tokens(size);
            let x = qicut_page_parse_background_size_component(tokens[0]).unwrap_or(100.0);
            let y = qicut_page_parse_background_size_component(tokens[1]).unwrap_or(100.0);
            QiCutValue::Vector2 { x, y }
        }
        QiCutAnimatedProperty::TextGradientPosition => {
            let (x, y) = qicut_page_css_value(declarations, "background-position")
                .and_then(qicut_page_parse_background_position)
                .unwrap_or((0.0, 0.0));
            QiCutValue::Vector2 { x, y }
        }
        QiCutAnimatedProperty::TextGradientSize => {
            let size = qicut_page_css_value(declarations, "background-size")
                .and_then(|value| {
                    let tokens = qicut_page_css_space_tokens(value);
                    if !(1..=2).contains(&tokens.len()) {
                        return None;
                    }
                    let width = qicut_page_parse_background_size_component(tokens[0])?;
                    let height = tokens.get(1).map_or(Some(100.0), |component| {
                        qicut_page_parse_background_size_component(component)
                    })?;
                    Some((width, height))
                })
                .unwrap_or((100.0, 100.0));
            QiCutValue::Vector2 {
                x: size.0,
                y: size.1,
            }
        }
        QiCutAnimatedProperty::TextLetterSpacingPx => QiCutValue::Scalar { value: 0.0 },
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
        QiCutAnimatedProperty::MaskCornerRadiiPercent => QiCutValue::CornerRadii {
            value: qicut_mask_corner_radii_in_box(
                &visual.mask.unwrap_or_default(),
                base_dimensions,
            ),
        },
        QiCutAnimatedProperty::BorderRadiusPercent => QiCutValue::CornerRadii {
            value: visual.border_radius_percent.unwrap_or_default(),
        },
        QiCutAnimatedProperty::StrokeTrimPercent => QiCutValue::Scalar { value: 100.0 },
        QiCutAnimatedProperty::FaceRetouch { parameter } => QiCutValue::Scalar {
            value: qicut_openfilm_face_retouch_baseline(visual, parameter),
        },
        QiCutAnimatedProperty::FaceRetouchColor { pigment } => QiCutValue::Color {
            value: qicut_openfilm_face_retouch_color_baseline(visual, pigment),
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
        QiCutAnimatedProperty::FilterSepia => QiCutValue::Scalar {
            value: visual
                .effects
                .iter()
                .find_map(|effect| match effect {
                    qicut_project::QiCutEffect::FilterSepia { amount } => Some(*amount),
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
        property @ (QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. }) => {
            let shadow_index = property.drop_shadow_index().unwrap_or_default();
            let shadow = visual
                .effects
                .iter()
                .filter_map(|effect| match effect {
                    qicut_project::QiCutEffect::CssDropShadow {
                        offset_x_px,
                        offset_y_px,
                        sigma_px,
                        spread_px,
                        inset,
                        color,
                        alpha,
                    } => {
                        let channel = |start| {
                            u8::from_str_radix(color.get(start..start + 2)?, 16)
                                .ok()
                                .map(f64::from)
                        };
                        Some(QiCutValue::DropShadow {
                            offset_x_px: *offset_x_px,
                            offset_y_px: *offset_y_px,
                            sigma_px: *sigma_px,
                            spread_px: *spread_px,
                            red: channel(0)?,
                            green: channel(2)?,
                            blue: channel(4)?,
                            alpha: *alpha,
                            inset: *inset,
                        })
                    }
                    _ => None,
                })
                .nth(shadow_index)
                .or_else(|| {
                    if shadow_index == 0 {
                        visual.effects.iter().find_map(|effect| match effect {
                            qicut_project::QiCutEffect::CssGlow { sigma_px } => {
                                Some(QiCutValue::DropShadow {
                                    offset_x_px: 0.0,
                                    offset_y_px: 0.0,
                                    sigma_px: *sigma_px,
                                    spread_px: 0.0,
                                    red: 255.0,
                                    green: 255.0,
                                    blue: 255.0,
                                    alpha: 0.85,
                                    inset: false,
                                })
                            }
                            _ => None,
                        })
                    } else {
                        None
                    }
                });
            shadow.unwrap_or(QiCutValue::DropShadow {
                offset_x_px: 0.0,
                offset_y_px: 0.0,
                sigma_px: 0.0,
                spread_px: 0.0,
                red: 0.0,
                green: 0.0,
                blue: 0.0,
                alpha: 0.0,
                inset: false,
            })
        }
        QiCutAnimatedProperty::Text => QiCutValue::Text {
            value: String::new(),
        },
        QiCutAnimatedProperty::CustomMaskCss => QiCutValue::CustomMaskCss {
            value: visual.custom_mask_css.clone(),
        },
    }
}

fn qicut_openfilm_face_retouch_baseline(
    visual: &QiCutClipVisual,
    parameter: QiCutFaceRetouchParameter,
) -> f64 {
    visual
        .effects
        .iter()
        .find_map(|effect| parameter.value(effect))
        .unwrap_or_else(|| parameter.default_value())
}

fn qicut_openfilm_face_retouch_color_baseline(
    visual: &QiCutClipVisual,
    pigment: QiCutFaceRetouchPigment,
) -> String {
    visual
        .effects
        .iter()
        .find_map(|effect| pigment.value(effect).map(str::to_owned))
        .unwrap_or_else(|| pigment.default_value().to_owned())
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
    let mut delay: Option<i64> = None;
    let mut timing = None;
    let mut fill = None;
    let mut iteration_count = None;
    let mut iteration_count_infinite = false;
    let mut direction = None;
    let mut paused = false;
    let mut play_state_set = false;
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
        } else if token == "0"
            && duration.is_some()
            && iteration_count.is_none()
            && !iteration_count_infinite
        {
            iteration_count = Some(0.0);
        } else if let Some(time) = qicut_parse_css_signed_time_allow_zero(token) {
            if duration.is_none() && time > 0 {
                duration = Some(time as u64);
            } else if duration.is_some() && delay.is_none() {
                delay = Some(time);
            } else {
                return Err(
                    "animation shorthand supports one positive duration and one delay".to_owned(),
                );
            }
        } else if let Some(parsed_timing) = qicut_parse_css_animation_timing(token) {
            if timing.replace(parsed_timing).is_some() {
                return Err("animation shorthand supports one timing function".to_owned());
            }
        } else if matches!(
            token.to_ascii_lowercase().as_str(),
            "none" | "backwards" | "forwards" | "both"
        ) {
            if fill.replace(token.to_ascii_lowercase()).is_some() {
                return Err("animation shorthand supports one fill mode".to_owned());
            }
        } else if token.eq_ignore_ascii_case("running") || token.eq_ignore_ascii_case("paused") {
            if play_state_set {
                return Err("animation shorthand supports one play state".to_owned());
            }
            paused = token.eq_ignore_ascii_case("paused");
            play_state_set = true;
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
        } else if token.eq_ignore_ascii_case("infinite") {
            if iteration_count.is_some() || iteration_count_infinite {
                return Err("animation shorthand supports one iteration count".to_owned());
            }
            iteration_count_infinite = true;
        } else if token.parse::<f64>().is_ok() {
            if iteration_count_infinite {
                return Err("animation shorthand supports one iteration count".to_owned());
            }
            let count = token
                .parse::<f64>()
                .ok()
                .filter(|number| {
                    number.is_finite()
                        && (0.0..=QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS as f64)
                            .contains(number)
                })
                .ok_or_else(|| {
                    format!(
                        "animation iteration count must be a finite number from 0 to {QICUT_OPENFILM_MAX_ANIMATION_ITERATIONS}"
                    )
                })?;
            if iteration_count.replace(count).is_some() {
                return Err("animation shorthand supports one iteration count".to_owned());
            }
        } else if token.to_ascii_lowercase().starts_with("steps(") {
            return Err("steps() must use one bounded count and jump-start, jump-end, jump-none, or jump-both; jump-none requires at least two steps".to_owned());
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
    let duration = duration.unwrap_or(0);
    let timing = timing.unwrap_or_else(|| {
        qicut_parse_css_animation_timing("ease").expect("CSS ease is a built-in timing curve")
    });
    Ok(QiCutCssAnimationSpec {
        name,
        duration_us: duration,
        delay_us: delay.unwrap_or(0),
        timing,
        fill_mode: fill.unwrap_or_else(|| "none".to_owned()),
        iteration_count: iteration_count.unwrap_or(1.0),
        iteration_count_infinite,
        direction: direction.unwrap_or(QiCutCssAnimationDirection::Normal),
        paused,
    })
}

fn qicut_parse_disabled_css_animation_shorthand(
    value: &str,
    clip_duration_us: u64,
) -> Option<QiCutCssAnimationSpec> {
    const DISABLED_ANIMATION_NAME: &str = "__qicut_disabled_animation__";

    let mut saw_none = false;
    let mut replaced_name = false;
    let tokens = qicut_css_whitespace_tokens(value)
        .into_iter()
        .map(|token| {
            if token.eq_ignore_ascii_case("none") {
                saw_none = true;
                if !replaced_name {
                    replaced_name = true;
                    return DISABLED_ANIMATION_NAME;
                }
            }
            token
        })
        .collect::<Vec<_>>();
    if !saw_none {
        return None;
    }

    let parsed = qicut_parse_css_animation_shorthand(&tokens.join(" "), clip_duration_us).ok()?;
    (parsed.name == DISABLED_ANIMATION_NAME).then_some(parsed)
}

fn qicut_css_animation_shorthand_is_disabled(value: &str) -> bool {
    let mut saw_none = false;
    for token in qicut_css_whitespace_tokens(value) {
        if token.eq_ignore_ascii_case("none") {
            saw_none = true;
            continue;
        }
        if token.eq_ignore_ascii_case("var(--clip-length)")
            || token.to_ascii_lowercase().starts_with("calc(")
            || token.to_ascii_lowercase().starts_with("steps(")
            || qicut_parse_css_signed_time_allow_zero(token).is_some()
            || qicut_parse_css_animation_timing(token).is_some()
            || matches!(
                token.to_ascii_lowercase().as_str(),
                "backwards"
                    | "forwards"
                    | "both"
                    | "running"
                    | "paused"
                    | "normal"
                    | "reverse"
                    | "alternate"
                    | "alternate-reverse"
                    | "infinite"
            )
            || token
                .parse::<f64>()
                .is_ok_and(|count| count.is_finite() && count >= 0.0)
        {
            continue;
        }
        return false;
    }
    saw_none
}

fn qicut_parse_css_animation_delay(value: &str, clip_duration_us: u64) -> Option<i64> {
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
        return i64::try_from(clip_duration_us.checked_sub(offset)?).ok();
    }
    qicut_parse_css_signed_time_allow_zero(value)
}

fn qicut_parse_css_signed_time_allow_zero(value: &str) -> Option<i64> {
    let value = value.trim().to_ascii_lowercase();
    if value == "0" {
        return Some(0);
    }
    let (number, multiplier) = if let Some(number) = value.strip_suffix("ms") {
        (number, 1_000.0_f64)
    } else {
        (value.strip_suffix('s')?, 1_000_000.0_f64)
    };
    let micros = number.trim().parse::<f64>().ok()? * multiplier;
    (micros.is_finite() && (-86_400_000_000.0..=86_400_000_000.0).contains(&micros))
        .then_some(micros.round() as i64)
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
    } else {
        (value.strip_suffix('s')?, 1_000_000.0_f64)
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

fn qicut_push_css_background_layer_animation_diagnostics(
    diagnostics: &mut Vec<QiCutDiagnostic>,
    layer_index: usize,
    layer_diagnostics: Vec<QiCutDiagnostic>,
) {
    let layer_number = layer_index + 1;
    let layer_label = format!("local URL image layer {layer_number}");
    let size_label = format!("background-size for layer {layer_number}");
    diagnostics.extend(layer_diagnostics.into_iter().filter(|diagnostic| {
        diagnostic.message.contains(&layer_label) || diagnostic.message.contains(&size_label)
    }));
}

fn qicut_parse_css_declarations(text: &str) -> Vec<(String, String)> {
    qicut_css_split_top_level(text, ';')
        .into_iter()
        .filter_map(qicut_css_split_declaration)
        .map(|(name, value)| {
            let raw_name = name.trim();
            let decoded_name = qicut_openfilm_stylesheets::qicut_decode_css_escapes(raw_name)
                .unwrap_or_else(|_| raw_name.to_owned());
            let name = decoded_name.as_str();
            let property = if name.starts_with("--") {
                name.to_owned()
            } else {
                name.to_ascii_lowercase()
            };
            let raw_value = value.trim();
            let decoded_value =
                qicut_openfilm_stylesheets::qicut_decode_css_value_escapes(raw_value)
                    .unwrap_or_else(|_| raw_value.to_owned());
            (property, decoded_value)
        })
        .filter(|(name, value)| !name.is_empty() && !value.is_empty())
        .collect()
}

fn qicut_css_split_declaration(declaration: &str) -> Option<(&str, &str)> {
    let mut escaped = false;
    for (index, byte) in declaration.bytes().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
            continue;
        }
        if byte == b':' {
            return Some((&declaration[..index], &declaration[index + 1..]));
        }
    }
    None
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

fn qicut_openfilm_face_retouch_parameter(css_property: &str) -> Option<QiCutAnimatedProperty> {
    QiCutFaceRetouchParameter::ALL
        .into_iter()
        .find(|parameter| parameter.openfilm_css_property() == css_property)
        .map(|parameter| QiCutAnimatedProperty::FaceRetouch { parameter })
}

fn qicut_openfilm_face_retouch_pigment(css_property: &str) -> Option<QiCutAnimatedProperty> {
    QiCutFaceRetouchPigment::ALL
        .into_iter()
        .find(|pigment| pigment.openfilm_css_property() == css_property)
        .map(|pigment| QiCutAnimatedProperty::FaceRetouchColor { pigment })
}

fn qicut_openfilm_face_retouch_value_in_range(property: QiCutAnimatedProperty, value: f64) -> bool {
    let QiCutAnimatedProperty::FaceRetouch { parameter } = property else {
        return false;
    };
    let (minimum, maximum) = parameter.bounds();
    value.is_finite() && (minimum..=maximum).contains(&value)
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
        | QiCutAnimatedProperty::MaskRadiusPercent
        | QiCutAnimatedProperty::MaskCornerRadiiPercent
        | QiCutAnimatedProperty::BorderRadiusPercent => {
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
        QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert => qicut_css_parse_fraction(value),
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

fn qicut_parse_openfilm_filter_blur_px(
    value: &str,
    viewport_dimensions: (u32, u32),
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    let sigma_px = if ["vw", "vh", "vmin", "vmax"]
        .iter()
        .any(|unit| value.ends_with(unit))
    {
        qicut_parse_css_stage_length(&value, viewport_dimensions)?
    } else {
        qicut_parse_css_length(&value)?
    };
    if !(0.0..=64.0).contains(&sigma_px) {
        return Err("blur radius must resolve to a value from 0 to 64 px".to_owned());
    }
    Ok(sigma_px)
}

fn qicut_parse_css_filter_effects(
    value: &str,
    declarations: &[(String, String)],
    element: &QiCutOpenFilmElement,
    diagnostics: &mut Vec<QiCutDiagnostic>,
    text_font_size_px: f64,
    viewport_dimensions: (u32, u32),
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
                .and_then(|resolved| {
                    qicut_parse_openfilm_filter_blur_px(&resolved, viewport_dimensions)
                })
                .map(|sigma_px| QiCutEffect::GaussianBlur { sigma_px }),
            "drop-shadow" => qicut_parse_page_css_drop_shadow(
                arguments,
                declarations,
                text_font_size_px,
                viewport_dimensions,
            ),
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
            "sepia" => qicut_css_resolve_filter_value(arguments, "--fx-sepia", "0%", declarations)
                .and_then(|resolved| qicut_css_parse_fraction(&resolved))
                .map(|amount| QiCutEffect::FilterSepia { amount }),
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
            Ok(effect) if effects.len() < 64 => effects.push(effect),
            Ok(_) => {
                qicut_css_warning(
                    diagnostics,
                    element,
                    "filter",
                    "CSS filter chains are limited to 64 supported effects",
                );
                break;
            }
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

fn qicut_parse_css_object_position(value: &str) -> Option<QiCutObjectPosition> {
    let words = value.trim().to_ascii_lowercase();
    let words = words.split_whitespace().collect::<Vec<_>>();
    if words.is_empty() || words.len() > 2 {
        return None;
    }
    let read = |word: &str| -> Option<f64> {
        let value: f64 = match word {
            "left" | "top" => 0.0,
            "center" => 50.0,
            "right" | "bottom" => 100.0,
            "0" => 0.0,
            percent if percent.ends_with('%') => {
                percent[..percent.len() - 1].parse::<f64>().ok()?
            }
            _ => return None,
        };
        (value.is_finite() && (0.0..=100.0).contains(&value)).then_some(value)
    };
    let axis = |word: &str| match word {
        "left" | "right" => Some('x'),
        "top" | "bottom" => Some('y'),
        _ => None,
    };
    let (x_percent, y_percent) = match words.as_slice() {
        [word] => {
            let value = read(word)?;
            if matches!(*word, "top" | "bottom") {
                (50.0, value)
            } else {
                (value, 50.0)
            }
        }
        [first, second] => {
            let first_value = read(first)?;
            let second_value = read(second)?;
            if axis(first) == Some('y') || axis(second) == Some('x') {
                (second_value, first_value)
            } else {
                (first_value, second_value)
            }
        }
        _ => return None,
    };
    Some(QiCutObjectPosition {
        x_percent,
        y_percent,
    })
}

fn qicut_parse_clip_visual(
    element: &QiCutOpenFilmElement,
    declarations: &[(String, String)],
    lut_import: &mut QiCutOpenFilmLutImport<'_>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
    fallback_dimensions: (u32, u32),
    source_width: Option<u32>,
    source_height: Option<u32>,
) -> (QiCutClipVisual, Option<QiCutOpenFilmTransform>, (u32, u32)) {
    let filter_value = declarations
        .iter()
        .rev()
        .find(|(property, _)| property == "filter")
        .map(|(_, value)| value.clone());
    let mut css_border_radius = None;
    let mut css_clip_path = None;
    let mut css_transform_box = None;
    let mut visual = QiCutClipVisual::default();
    for (property, value) in declarations {
        match property.as_str() {
            "left" => match qicut_parse_css_fixed_canvas_length(
                value,
                fallback_dimensions,
                fallback_dimensions.0,
            ) {
                Ok(length) => visual.x_px = length,
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "top" => match qicut_parse_css_fixed_canvas_length(
                value,
                fallback_dimensions,
                fallback_dimensions.1,
            ) {
                Ok(length) => visual.y_px = length,
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "width" => match qicut_parse_css_stage_dimension(
                value,
                fallback_dimensions,
                fallback_dimensions.0,
            ) {
                Ok(dimension) => visual.width_px = Some(dimension),
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "height" => match qicut_parse_css_stage_dimension(
                value,
                fallback_dimensions,
                fallback_dimensions.1,
            ) {
                Ok(dimension) => visual.height_px = Some(dimension),
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "translate" | "scale" | "rotate" => {}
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
            "--fx-z" => match qicut_parse_css_length(value) {
                Ok(depth) if depth.abs() <= 65_536.0 => {
                    visual.transform_3d.translate_z_px = depth;
                }
                Ok(_) => qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "3D depth must be within -65536..=65536 px",
                ),
                Err(message) => qicut_css_warning(diagnostics, element, property, &message),
            },
            "--fx-rx" | "--fx-ry" => match qicut_parse_css_rotation(value) {
                Ok(degrees) if degrees.abs() <= 36_000.0 => {
                    if property == "--fx-rx" {
                        visual.transform_3d.rotate_x_deg = degrees;
                    } else {
                        visual.transform_3d.rotate_y_deg = degrees;
                    }
                }
                Ok(_) => qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "3D rotation must be within -36000..=36000 degrees",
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
            "object-position" => match qicut_parse_css_object_position(value) {
                Some(position) => visual.object_position = position,
                None => qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "expected one or two CSS keywords or percentages in the 0..=100 range",
                ),
            },
            "clip-path" => css_clip_path = Some(value.clone()),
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
            "filter" | "--of-lut" => {}
            "--fx-blur" | "--fx-brightness" | "--fx-contrast" | "--fx-saturate"
            | "--fx-grayscale" | "--fx-invert" | "--fx-hue" | "--fx-glow" | "--fx-trim" => {}
            "position"
            | "display"
            | "box-sizing"
            | "animation"
            | "animation-name"
            | "animation-duration"
            | "animation-timing-function"
            | "animation-fill-mode"
            | "animation-delay"
            | "animation-iteration-count"
            | "animation-direction"
            | "animation-play-state" => {}
            "overflow" | "margin" | "padding" | "border" | "background" | "color" | "font" => {
                qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "this layout or presentation property is not represented in the native clip model",
                );
            }
            "transform" => {}
            "transform-origin" => {}
            "transform-box" => css_transform_box = Some(value.clone()),
            "mask" => {
                qicut_css_warning(
                    diagnostics,
                    element,
                    property,
                    "dynamic or compositing CSS requires a native QiCut rewrite",
                );
            }
            "mask-image" | "mask-composite" | "-webkit-mask-image" | "-webkit-mask-composite" => {}
            _ if qicut_openfilm_video_vision_property_is_known(property) => {}
            _ => qicut_css_warning(
                diagnostics,
                element,
                property,
                "property is outside the supported static media style subset",
            ),
        }
    }
    let transform_reference_dimensions = qicut_openfilm_visual_dimensions(
        &visual,
        fallback_dimensions.0,
        fallback_dimensions.1,
        source_width,
        source_height,
    );
    let orthographic_rotation = qicut_page_css_value(declarations, "rotate")
        .and_then(qicut_parse_css_individual_orthographic_rotation);
    if let Some((axis, degrees)) = orthographic_rotation {
        if let Err(message) =
            qicut_accumulate_static_css_axis_rotation(&mut visual.transform_3d, axis, degrees)
        {
            qicut_css_warning(diagnostics, element, "rotate", &message);
        }
        let stage_camera_declared = declarations
            .iter()
            .any(|(property, _)| matches!(property.as_str(), "--fx-z" | "--fx-rx" | "--fx-ry"));
        if !stage_camera_declared {
            visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
        }
    }
    let mut applied_static_transform = None;
    let has_static_transform = ["translate", "rotate", "scale", "transform"]
        .into_iter()
        .any(|property| qicut_page_css_value(declarations, property).is_some());
    if has_static_transform {
        let box_is_supported = css_transform_box
            .as_deref()
            .is_none_or(|value| value.trim().eq_ignore_ascii_case("border-box"));
        if !box_is_supported {
            qicut_css_warning(
                diagnostics,
                element,
                "transform-box",
                "only the border-box reference is represented",
            );
        } else {
            let reference_dimensions = qicut_openfilm_visual_dimensions(
                &visual,
                fallback_dimensions.0,
                fallback_dimensions.1,
                source_width,
                source_height,
            );
            let transform_declarations = if orthographic_rotation.is_some() {
                declarations
                    .iter()
                    .filter(|(property, _)| property != "rotate")
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                declarations.to_vec()
            };
            match qicut_parse_static_css_transform(
                &transform_declarations,
                fallback_dimensions,
                reference_dimensions,
            ) {
                Ok(transform) => match qicut_apply_static_css_transform(
                    &mut visual,
                    transform,
                    fallback_dimensions,
                    source_width,
                    source_height,
                ) {
                    Ok(()) => {
                        let transform_property_is_present =
                            qicut_page_css_value(declarations, "transform")
                                .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"));
                        let individual_transform_is_present = ["translate", "rotate", "scale"]
                            .into_iter()
                            .any(|property| {
                                qicut_page_css_value(declarations, property)
                                    .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
                            });
                        if transform_property_is_present && !individual_transform_is_present {
                            applied_static_transform = Some(transform);
                        }
                    }
                    Err(message) => qicut_css_warning(diagnostics, element, "transform", &message),
                },
                Err((property, message)) => {
                    qicut_css_warning(diagnostics, element, &property, &message)
                }
            }
        }
    }
    let mask_box = qicut_openfilm_visual_dimensions(
        &visual,
        fallback_dimensions.0,
        fallback_dimensions.1,
        source_width,
        source_height,
    );
    match qicut_mask_from_css_declarations(declarations, filter_value.as_deref(), mask_box) {
        Ok(mask) => {
            if let Some(mask) = mask {
                visual.mask = mask.mask;
                visual.mask_fade = mask.fade;
                visual.mask_stroke = mask.stroke;
                visual.custom_mask_css = mask.custom_css;
                if let Some(warning) = mask.warning {
                    qicut_css_warning(diagnostics, element, "mask-image", &warning);
                }
            }
        }
        Err(message) => qicut_css_warning(diagnostics, element, "mask-image", &message),
    }
    if let Some(value) = css_clip_path {
        match qicut_apply_static_css_clip_path(
            &value,
            mask_box,
            fallback_dimensions,
            &mut visual.crop,
            &mut visual.mask,
        ) {
            Ok(Some(message)) => {
                qicut_css_approximation_warning(diagnostics, element, "clip-path", message)
            }
            Ok(None) => {}
            Err(message) => qicut_css_warning(diagnostics, element, "clip-path", &message),
        }
    }
    if let Some(value) = css_border_radius {
        match qicut_parse_css_border_radius(&value, mask_box, fallback_dimensions) {
            Ok(Some(radius_mask)) => {
                qicut_merge_css_border_radius(
                    &mut visual.border_radius_percent,
                    radius_mask,
                    mask_box,
                );
            }
            Ok(None) => {}
            Err(message) => qicut_css_warning(diagnostics, element, "border-radius", &message),
        }
    }
    let filter_font_size_px = declarations
        .iter()
        .rev()
        .find(|(property, _)| property.eq_ignore_ascii_case("font-size"))
        .and_then(|(_, value)| qicut_page_parse_font_size(value, 16.0, fallback_dimensions))
        .unwrap_or(16.0);
    let css_filter_effects = filter_value
        .as_deref()
        .map(|filter_value| {
            qicut_parse_css_filter_effects(
                filter_value,
                declarations,
                element,
                diagnostics,
                filter_font_size_px,
                fallback_dimensions,
            )
        })
        .unwrap_or_default();
    let mut openfilm_video_effects = Vec::new();
    if let Some(effect) =
        qicut_parse_openfilm_video_face_retouch(element, declarations, diagnostics)
    {
        openfilm_video_effects.push(effect);
    }
    if let Some(effect) = qicut_parse_openfilm_video_cutout(element, declarations, diagnostics) {
        openfilm_video_effects.push(effect);
    }
    if let Some(lut_chain) = qicut_page_css_value(declarations, "--of-lut") {
        let native_grade = element.attrs.get("id").map(|clip_id| {
            qicut_openfilm_read_native_clip_grade(lut_import.project_root, lut_chain, clip_id)
        });
        let native_grade = match native_grade {
            Some(Ok(adjust)) => adjust,
            Some(Err(message)) => {
                qicut_css_warning(diagnostics, element, "--of-lut", &message);
                None
            }
            None => None,
        };
        let shared_grades = qicut_openfilm_read_shared_color_grades(
            lut_import.project_root,
            lut_chain,
            lut_import.project_color_grade_layers,
            lut_import.used_ids,
        );
        for shared_grade in &shared_grades {
            if !visual
                .color_grade_layer_ids
                .contains(&shared_grade.layer_id)
            {
                visual
                    .color_grade_layer_ids
                    .push(shared_grade.layer_id.clone());
            }
        }
        if let Some(grade) = &native_grade {
            visual.color_adjust = grade.clip_grade.color_adjust.clone();
            visual.color_wheels = Box::new(grade.clip_grade.color_wheels);
            visual
                .effects
                .extend(grade.clip_grade.color_effects.iter().cloned());
        }
        let filter_slot_budget = 64_usize.saturating_sub(
            visual
                .effects
                .len()
                .saturating_add(css_filter_effects.len())
                .saturating_add(openfilm_video_effects.len()),
        );
        let library_filters = qicut_openfilm_extract_trailing_library_filters(
            lut_import.project_root,
            lut_chain,
            filter_slot_budget,
        );
        let remaining_lut_chain = library_filters
            .as_ref()
            .map_or(lut_chain, |filters| filters.remaining_lut_chain.as_str());
        let mut excluded_relative_paths = shared_grades
            .iter()
            .map(|grade| grade.relative_path.clone())
            .collect::<Vec<_>>();
        if let Some(native_grade) = &native_grade {
            excluded_relative_paths.push(native_grade.relative_path.clone());
        }
        let library_filter_count = library_filters
            .as_ref()
            .map_or(0, |filters| filters.effects.len());
        if let Some(library_filters) = &library_filters {
            excluded_relative_paths.extend(library_filters.relative_paths.iter().cloned());
        }
        if !remaining_lut_chain.is_empty() {
            match qicut_openfilm_import_lut_chain(
                lut_import.project_root,
                remaining_lut_chain,
                QiCutOpenFilmLutChainOptions {
                    target: lut_import.target,
                    excluded_relative_paths: &excluded_relative_paths,
                    available_effect_slots: 64_usize.saturating_sub(
                        visual
                            .effects
                            .len()
                            .saturating_add(css_filter_effects.len())
                            .saturating_add(openfilm_video_effects.len())
                            .saturating_add(library_filter_count),
                    ),
                },
                lut_import.project_luts,
                lut_import.used_ids,
                lut_import.created_files,
            ) {
                Ok(effects) => {
                    for effect in effects {
                        match effect {
                            input @ QiCutEffect::ColorInputTransform { .. } => {
                                visual.effects.insert(0, input);
                            }
                            other => visual.effects.push(other),
                        }
                    }
                }
                Err(message) => qicut_css_warning(diagnostics, element, "--of-lut", &message),
            }
        }
        if let Some(library_filters) = library_filters {
            visual.effects.extend(library_filters.effects);
        }
    }
    visual.effects.extend(css_filter_effects);
    if !openfilm_video_effects.is_empty() {
        let input_transform_offset = usize::from(matches!(
            visual.effects.first(),
            Some(QiCutEffect::ColorInputTransform { .. })
        ));
        visual.effects.splice(
            input_transform_offset..input_transform_offset,
            openfilm_video_effects,
        );
    }
    (
        visual,
        applied_static_transform,
        transform_reference_dimensions,
    )
}

#[derive(Clone, Copy)]
struct QiCutCssTransformedGeometry {
    x_px: f64,
    y_px: f64,
    width_px: u32,
    height_px: u32,
    rotation_deg: f64,
    anchor_x_offset_px: f64,
    anchor_y_offset_px: f64,
}

fn qicut_parse_css_transform_origin(
    value: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<(f64, f64), String> {
    #[derive(Clone)]
    enum OriginToken {
        XKeyword(f64),
        YKeyword(f64),
        Center,
        Length(String),
    }

    let mut tokens = qicut_css_whitespace_tokens(value);
    if tokens.len() == 3 {
        let depth = qicut_parse_css_stage_length(tokens[2], viewport_dimensions)?;
        if depth != 0.0 {
            return Err("non-zero 3D transform-origin depth is not represented".to_owned());
        }
        tokens.truncate(2);
    }
    if !(1..=2).contains(&tokens.len()) {
        return Err("transform-origin accepts one or two 2D position values".to_owned());
    }
    let parse_token = |token: &str| {
        let normalized = token.to_ascii_lowercase();
        match normalized.as_str() {
            "left" => OriginToken::XKeyword(0.0),
            "right" => OriginToken::XKeyword(f64::from(box_dimensions.0)),
            "top" => OriginToken::YKeyword(0.0),
            "bottom" => OriginToken::YKeyword(f64::from(box_dimensions.1)),
            "center" => OriginToken::Center,
            _ => OriginToken::Length(token.to_owned()),
        }
    };
    let parsed = tokens
        .iter()
        .map(|token| parse_token(token))
        .collect::<Vec<_>>();
    let mut x = None;
    let mut y = None;
    for token in &parsed {
        match token {
            OriginToken::XKeyword(value) if x.replace(*value).is_some() => {
                return Err("transform-origin contains two horizontal positions".to_owned());
            }
            OriginToken::YKeyword(value) if y.replace(*value).is_some() => {
                return Err("transform-origin contains two vertical positions".to_owned());
            }
            _ => {}
        }
    }
    let mut pending_lengths = Vec::new();
    let mut pending_centers = Vec::new();
    for (index, token) in parsed.iter().enumerate() {
        match token {
            OriginToken::Length(value) => pending_lengths.push((index, value.clone())),
            OriginToken::Center => pending_centers.push(index),
            _ => {}
        }
    }
    if tokens.len() == 1 && matches!(parsed.first(), Some(&OriginToken::Center)) {
        x = Some(f64::from(box_dimensions.0) / 2.0);
        y = Some(f64::from(box_dimensions.1) / 2.0);
    } else {
        for (index, token) in pending_lengths {
            let preferred_axis = if tokens.len() == 1 || index == 0 {
                0
            } else {
                1
            };
            let axis = if preferred_axis == 0 && x.is_none() {
                0
            } else if preferred_axis == 1 && y.is_none() {
                1
            } else if x.is_none() {
                0
            } else if y.is_none() {
                1
            } else {
                return Err("transform-origin contains more than two positions".to_owned());
            };
            let axis_size_px = if axis == 0 {
                box_dimensions.0
            } else {
                box_dimensions.1
            };
            let axis_size = f64::from(axis_size_px);
            let length = if token.to_ascii_lowercase().starts_with("calc(") {
                qicut_openfilm_page_box::qicut_page_css_length(
                    &token,
                    axis_size_px,
                    viewport_dimensions,
                    16.0,
                )?
            } else if let Some(percent) = token.strip_suffix('%') {
                percent
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| "transform-origin percentage must be numeric".to_owned())?
                    * axis_size
                    / 100.0
            } else {
                qicut_parse_css_stage_length(&token, viewport_dimensions)?
            };
            if !length.is_finite() || length.abs() > 65_536.0 {
                return Err("transform-origin position exceeds ±65536 px".to_owned());
            }
            if axis == 0 {
                x = Some(length);
            } else {
                y = Some(length);
            }
        }
        for index in pending_centers {
            let preferred_axis = if tokens.len() == 1 || index == 0 {
                0
            } else {
                1
            };
            let axis = if preferred_axis == 0 && x.is_none() {
                0
            } else if preferred_axis == 1 && y.is_none() {
                1
            } else if x.is_none() {
                0
            } else if y.is_none() {
                1
            } else {
                return Err("transform-origin contains more than two positions".to_owned());
            };
            if axis == 0 {
                x = Some(f64::from(box_dimensions.0) / 2.0);
            } else {
                y = Some(f64::from(box_dimensions.1) / 2.0);
            }
        }
    }
    Ok((
        x.unwrap_or(f64::from(box_dimensions.0) / 2.0),
        y.unwrap_or(f64::from(box_dimensions.1) / 2.0),
    ))
}

fn qicut_css_transform_geometry(
    x_px: f64,
    y_px: f64,
    width_px: u32,
    height_px: u32,
    rotation_deg: f64,
    origin_px: (f64, f64),
    transform: QiCutOpenFilmTransform,
) -> Result<QiCutCssTransformedGeometry, String> {
    let scaled_width = f64::from(width_px) * transform.scale_x;
    let scaled_height = f64::from(height_px) * transform.scale_y;
    if !scaled_width.is_finite()
        || !scaled_height.is_finite()
        || scaled_width > 16_384.0
        || scaled_height > 16_384.0
    {
        return Err("transformed dimensions exceed 16384 px".to_owned());
    }
    let transformed_width = scaled_width.round().clamp(1.0, 16_384.0) as u32;
    let transformed_height = scaled_height.round().clamp(1.0, 16_384.0) as u32;
    let transformed_x = x_px + transform.translate_x_px + origin_px.0 * (1.0 - transform.scale_x);
    let transformed_y = y_px + transform.translate_y_px + origin_px.1 * (1.0 - transform.scale_y);
    let transformed_rotation = rotation_deg + transform.rotation_deg;
    let anchor_x_offset_px = origin_px.0 * transform.scale_x - f64::from(transformed_width) / 2.0;
    let anchor_y_offset_px = origin_px.1 * transform.scale_y - f64::from(transformed_height) / 2.0;
    if !transformed_x.is_finite()
        || !transformed_y.is_finite()
        || transformed_x.abs() > 65_536.0
        || transformed_y.abs() > 65_536.0
        || !transformed_rotation.is_finite()
        || transformed_rotation.abs() > 36_000.0
        || !anchor_x_offset_px.is_finite()
        || !anchor_y_offset_px.is_finite()
        || anchor_x_offset_px.abs() > 65_536.0
        || anchor_y_offset_px.abs() > 65_536.0
    {
        return Err("transformed geometry exceeds QiCut's native bounds".to_owned());
    }
    Ok(QiCutCssTransformedGeometry {
        x_px: transformed_x,
        y_px: transformed_y,
        width_px: transformed_width,
        height_px: transformed_height,
        rotation_deg: transformed_rotation,
        anchor_x_offset_px,
        anchor_y_offset_px,
    })
}

const QICUT_COMPOSED_CSS_TRANSFORM_MAX_BYTES: usize = 4_352;
const QICUT_COMPOSED_CSS_TRANSFORM_MAX_FUNCTIONS: usize = 19;

fn qicut_parse_static_css_transform(
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmTransform, (String, String)> {
    qicut_parse_static_css_transform_with_font_size(
        declarations,
        stage_dimensions,
        reference_dimensions,
        16.0,
    )
}

fn qicut_parse_static_css_transform_with_font_size(
    declarations: &[(String, String)],
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
    font_size_px: f64,
) -> Result<QiCutOpenFilmTransform, (String, String)> {
    // CSS applies the independent properties in translate/rotate/scale order before transform.
    let has_individual_transform = ["translate", "rotate", "scale"]
        .into_iter()
        .any(|property| qicut_page_css_value(declarations, property).is_some());
    let transform_value = qicut_page_css_value(declarations, "transform").unwrap_or("none");
    if !has_individual_transform {
        return qicut_parse_css_transform_with_reference_dimensions_and_font_size(
            transform_value,
            stage_dimensions,
            reference_dimensions,
            font_size_px,
        )
        .map_err(|message| ("transform".to_owned(), message));
    }
    qicut_parse_css_transform_with_reference_dimensions_and_font_size(
        transform_value,
        stage_dimensions,
        reference_dimensions,
        font_size_px,
    )
    .map_err(|message| ("transform".to_owned(), message))?;
    let mut functions = Vec::with_capacity(4);
    if let Some(value) = qicut_page_css_value(declarations, "translate") {
        let (x, y) = qicut_parse_css_individual_translate(
            value,
            stage_dimensions,
            reference_dimensions,
            font_size_px,
        )
        .map_err(|message| ("translate".to_owned(), message))?;
        functions.push(format!("translate({x}px {y}px)"));
    }
    if let Some(value) = qicut_page_css_value(declarations, "rotate") {
        let degrees = qicut_parse_css_individual_rotate(value)
            .map_err(|message| ("rotate".to_owned(), message))?;
        functions.push(format!("rotate({degrees}deg)"));
    }
    if let Some(value) = qicut_page_css_value(declarations, "scale") {
        let (x, y) = qicut_parse_css_individual_scale(value)
            .map_err(|message| ("scale".to_owned(), message))?;
        functions.push(format!("scale({x} {y})"));
    }
    if !transform_value.trim().eq_ignore_ascii_case("none") {
        functions.push(transform_value.to_owned());
    }
    if functions.is_empty() {
        functions.push("none".to_owned());
    }
    let combined = functions.join(" ");
    qicut_parse_css_transform_with_reference_dimensions_and_limits_and_font_size(
        &combined,
        stage_dimensions,
        reference_dimensions,
        QICUT_COMPOSED_CSS_TRANSFORM_MAX_BYTES,
        QICUT_COMPOSED_CSS_TRANSFORM_MAX_FUNCTIONS,
        font_size_px,
    )
    .map_err(|message| ("transform".to_owned(), message))
}

fn qicut_parse_css_individual_translate(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
    font_size_px: f64,
) -> Result<(f64, f64), String> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Ok((0.0, 0.0));
    }
    let parts = qicut_css_whitespace_tokens(value);
    if !(1..=3).contains(&parts.len()) {
        return Err(
            "translate accepts one or two 2D lengths and an optional zero depth".to_owned(),
        );
    }
    let parse_length = |part: &str, reference_extent: u32| {
        let lower = part.trim().to_ascii_lowercase();
        if lower.starts_with("calc(") || lower.ends_with("em") || lower.ends_with("rem") {
            qicut_openfilm_page_box::qicut_page_css_length(
                part,
                reference_extent,
                stage_dimensions,
                font_size_px,
            )
        } else if let Some(percent) = part.trim().strip_suffix('%') {
            let fraction = percent
                .trim()
                .parse::<f64>()
                .map_err(|_| "translate percentages must be numeric".to_owned())?;
            let pixels = fraction * f64::from(reference_extent) / 100.0;
            if !pixels.is_finite() || pixels.abs() > 65_536.0 {
                return Err("translate exceeds ±65536 stage pixels".to_owned());
            }
            Ok(pixels)
        } else {
            qicut_parse_css_stage_length(part, stage_dimensions)
        }
    };
    let x = parse_length(parts[0], reference_dimensions.0)?;
    let y = parts
        .get(1)
        .map_or(Ok(0.0), |part| parse_length(part, reference_dimensions.1))?;
    if let Some(z) = parts.get(2) {
        let z = qicut_parse_css_stage_length(z, stage_dimensions)?;
        if z.abs() > f64::EPSILON {
            return Err("non-zero 3D translate depth is not represented".to_owned());
        }
    }
    Ok((x, y))
}

fn qicut_parse_css_individual_rotate(value: &str) -> Result<f64, String> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Ok(0.0);
    }
    let parts = value.split_ascii_whitespace().collect::<Vec<_>>();
    let degrees = match parts.as_slice() {
        [angle] => qicut_parse_css_angle(angle)?,
        [axis, angle] if axis.eq_ignore_ascii_case("z") => qicut_parse_css_angle(angle)?,
        [axis, angle] if axis.eq_ignore_ascii_case("x") || axis.eq_ignore_ascii_case("y") => {
            let degrees = qicut_parse_css_angle(angle)?;
            if degrees.abs() > f64::EPSILON {
                return Err("non-zero 3D rotate axes are not represented".to_owned());
            }
            0.0
        }
        [x, y, z, angle] => {
            let axis = [x, y, z]
                .into_iter()
                .map(|component| {
                    component
                        .parse::<f64>()
                        .map_err(|_| "rotate axis components must be numeric".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            if axis.iter().any(|component| !component.is_finite())
                || axis.iter().all(|component| component.abs() <= f64::EPSILON)
            {
                return Err("rotate axis must be finite and non-zero".to_owned());
            }
            let degrees = qicut_parse_css_angle(angle)?;
            if degrees.abs() > f64::EPSILON
                && (axis[0].abs() > f64::EPSILON || axis[1].abs() > f64::EPSILON)
            {
                return Err("non-zero 3D rotate axes are not represented".to_owned());
            }
            if axis[2] < 0.0 { -degrees } else { degrees }
        }
        _ => return Err("rotate must be a 2D angle or a representable z-axis rotation".to_owned()),
    };
    if !degrees.is_finite() || degrees.abs() > 36_000.0 {
        return Err("rotation is outside the supported range".to_owned());
    }
    Ok(degrees)
}

fn qicut_parse_css_individual_orthographic_rotation(
    value: &str,
) -> Option<(QiCutAnimatedProperty, f64)> {
    let parts = value.split_ascii_whitespace().collect::<Vec<_>>();
    let [axis, angle] = parts.as_slice() else {
        return None;
    };
    let property = match axis.to_ascii_lowercase().as_str() {
        "x" => QiCutAnimatedProperty::RotationXDeg,
        "y" => QiCutAnimatedProperty::RotationYDeg,
        _ => return None,
    };
    let degrees = qicut_parse_css_angle(angle).ok()?;
    (degrees.abs() <= 36_000.0).then_some((property, degrees))
}

fn qicut_accumulate_static_css_axis_rotation(
    transform: &mut QiCutTransform3d,
    axis: QiCutAnimatedProperty,
    degrees: f64,
) -> Result<(), String> {
    let rotation = match axis {
        QiCutAnimatedProperty::RotationXDeg => &mut transform.rotate_x_deg,
        QiCutAnimatedProperty::RotationYDeg => &mut transform.rotate_y_deg,
        _ => return Err("only the X or Y rotation axis is supported".to_owned()),
    };
    let combined = *rotation + degrees;
    if !combined.is_finite() || combined.abs() > 36_000.0 {
        return Err("combined static and OpenFilm FX rotation exceeds ±36000 degrees".to_owned());
    }
    *rotation = combined;
    Ok(())
}

fn qicut_parse_css_individual_scale(value: &str) -> Result<(f64, f64), String> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Ok((1.0, 1.0));
    }
    let parts = value.split_ascii_whitespace().collect::<Vec<_>>();
    if !(1..=3).contains(&parts.len()) {
        return Err("scale accepts one to three positive factors".to_owned());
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
    if let Some(z) = parts.get(2)
        && (parse_factor(z)? - 1.0).abs() > f64::EPSILON
    {
        return Err("non-unit 3D scale is not represented".to_owned());
    }
    Ok((x, y))
}

fn qicut_apply_static_css_transform(
    visual: &mut QiCutClipVisual,
    transform: QiCutOpenFilmTransform,
    fallback_dimensions: (u32, u32),
    source_width: Option<u32>,
    source_height: Option<u32>,
) -> Result<(), String> {
    let (base_width, base_height) = qicut_openfilm_visual_dimensions(
        visual,
        fallback_dimensions.0,
        fallback_dimensions.1,
        source_width,
        source_height,
    );
    let geometry = qicut_css_transform_geometry(
        visual.x_px,
        visual.y_px,
        base_width,
        base_height,
        visual.rotation_deg,
        (
            f64::from(base_width) / 2.0 + visual.anchor.x_offset_px,
            f64::from(base_height) / 2.0 + visual.anchor.y_offset_px,
        ),
        transform,
    )?;
    visual.x_px = geometry.x_px;
    visual.y_px = geometry.y_px;
    visual.width_px = Some(geometry.width_px);
    visual.height_px = Some(geometry.height_px);
    visual.rotation_deg = geometry.rotation_deg;
    visual.anchor.x_offset_px = geometry.anchor_x_offset_px;
    visual.anchor.y_offset_px = geometry.anchor_y_offset_px;
    Ok(())
}

fn qicut_mask_from_css_declarations(
    declarations: &[(String, String)],
    filter: Option<&str>,
    dimensions: (u32, u32),
) -> Result<Option<qicut_openfilm_mask::QiCutOpenFilmMask>, String> {
    let image = qicut_page_css_value(declarations, "mask-image")
        .or_else(|| qicut_page_css_value(declarations, "-webkit-mask-image"));
    let Some(image) = image
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("none"))
    else {
        return qicut_parse_openfilm_mask_css(
            image,
            qicut_page_css_value(declarations, "mask-composite")
                .or_else(|| qicut_page_css_value(declarations, "-webkit-mask-composite")),
            filter,
            dimensions.0,
            dimensions.1,
        );
    };
    let property = |standard: &str, prefixed: &str| {
        qicut_page_css_value(declarations, standard)
            .or_else(|| qicut_page_css_value(declarations, prefixed))
            .map(str::to_owned)
    };
    let custom_css = QiCutCustomMaskCss {
        image: image.to_owned(),
        image_asset_ids: Vec::new(),
        composite: property("mask-composite", "-webkit-mask-composite"),
        mode: property("mask-mode", "-webkit-mask-mode"),
        size: property("mask-size", "-webkit-mask-size"),
        position: property("mask-position", "-webkit-mask-position"),
        repeat: property("mask-repeat", "-webkit-mask-repeat"),
        origin: property("mask-origin", "-webkit-mask-origin"),
        clip: property("mask-clip", "-webkit-mask-clip"),
    };
    if custom_css.mode.is_some()
        || custom_css.size.is_some()
        || custom_css.position.is_some()
        || custom_css.repeat.is_some()
        || custom_css.origin.is_some()
        || custom_css.clip.is_some()
    {
        return Ok(Some(qicut_openfilm_custom_mask_result(custom_css, None)));
    }
    let parsed = qicut_parse_openfilm_mask_css(
        Some(&custom_css.image),
        custom_css.composite.as_deref(),
        filter,
        dimensions.0,
        dimensions.1,
    );
    match parsed {
        Ok(Some(mask)) => Ok(Some(mask)),
        Ok(None) => Ok(None),
        Err(message) => Ok(Some(qicut_openfilm_custom_mask_result(
            custom_css,
            Some(format!(
                "{message}; the original CSS is retained for native mask rendering"
            )),
        ))),
    }
}

fn qicut_openfilm_custom_mask_result(
    custom_css: QiCutCustomMaskCss,
    warning: Option<String>,
) -> qicut_openfilm_mask::QiCutOpenFilmMask {
    qicut_openfilm_mask::QiCutOpenFilmMask {
        mask: None,
        fade: None,
        stroke: None,
        custom_css: Some(custom_css),
        warning,
    }
}

fn qicut_css_element_declarations(
    element: &QiCutOpenFilmElement,
    rules: &[QiCutCssRule],
    root_custom_properties: &[(String, String)],
) -> Vec<(String, String)> {
    let mut declarations = root_custom_properties.to_vec();
    declarations.extend(qicut_css_element_local_declarations(element, rules));
    qicut_resolve_css_custom_properties(&mut declarations);
    declarations
}

fn qicut_css_custom_property_scope(declarations: &[(String, String)]) -> Vec<(String, String)> {
    let mut variables = HashMap::<String, String>::new();
    for (property, value) in declarations
        .iter()
        .filter(|(property, _)| property.starts_with("--"))
    {
        variables.insert(property.clone(), value.clone());
    }
    let mut scope = variables.into_iter().collect::<Vec<_>>();
    scope.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    scope
}

fn qicut_css_root_custom_properties(
    elements: &[QiCutOpenFilmElement],
    rules: &[QiCutCssRule],
) -> Vec<(String, String)> {
    let Some(root) = elements.iter().find(|element| element.tag == "html") else {
        return Vec::new();
    };
    let mut declarations = qicut_css_element_local_declarations(root, rules);
    qicut_resolve_css_custom_properties(&mut declarations);
    declarations
        .into_iter()
        .filter(|(property, _)| property.starts_with("--"))
        .collect()
}

fn qicut_css_element_local_declarations(
    element: &QiCutOpenFilmElement,
    rules: &[QiCutCssRule],
) -> Vec<(String, String)> {
    let mut matching_rules = Vec::new();
    for (order, rule) in rules.iter().enumerate() {
        if rule.parsed_selector.pseudo_element().is_none()
            && qicut_css_selector_matches_element(&rule.parsed_selector, element)
        {
            matching_rules.push((
                qicut_css_specificity(&rule.parsed_selector),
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

fn qicut_css_page_node_styles(
    nodes: &[QiCutOpenFilmNode],
    rules: &[QiCutCssRule],
) -> Vec<Vec<(String, String)>> {
    let mut styles = Vec::with_capacity(nodes.len());
    for node_index in 0..nodes.len() {
        let parent_styles = nodes[node_index]
            .parent
            .and_then(|parent_index| styles.get(parent_index));
        let inherited_quotes = parent_styles
            .and_then(|parent: &Vec<(String, String)>| qicut_page_css_value(parent, "quotes"))
            .map(str::to_owned);
        let mut declarations: Vec<(String, String)> = nodes[node_index]
            .parent
            .and_then(|parent_index| styles.get(parent_index))
            .map(|parent: &Vec<(String, String)>| {
                parent
                    .iter()
                    .filter(|(property, _)| property.starts_with("--") || property == "quotes")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        declarations.extend(qicut_css_page_node_local_declarations(
            node_index, nodes, rules,
        ));
        qicut_resolve_css_custom_properties(&mut declarations);
        declarations = qicut_expand_page_font_shorthand(declarations);
        qicut_resolve_css_custom_properties(&mut declarations);
        qicut_page_resolve_quotes_keyword(&mut declarations, inherited_quotes.as_deref());
        styles.push(declarations);
    }
    styles
}

fn qicut_page_resolve_quotes_keyword(
    declarations: &mut [(String, String)],
    inherited_quotes: Option<&str>,
) {
    let Some((_, value)) = declarations
        .iter_mut()
        .rev()
        .find(|(property, _)| property == "quotes")
    else {
        return;
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "inherit" | "unset" => {
            *value = inherited_quotes.unwrap_or("auto").to_owned();
        }
        "initial" | "revert" | "revert-layer" => *value = "auto".to_owned(),
        _ => {}
    }
}

struct QiCutStaticPagePseudoLayerContext<'a> {
    nodes: &'a [QiCutOpenFilmNode],
    node_styles: &'a [Vec<(String, String)>],
    counter_snapshots: &'a QiCutStaticPageCounterSnapshots,
    rules: &'a [QiCutCssRule],
    keyframes: &'a [QiCutCssKeyframes],
    duration_us: u64,
    frame_rate: QiCutRational,
    timeline_start_us: u64,
    viewport_dimensions: (u32, u32),
    font_database: &'a QiCutOpenFilmPageFontDatabase,
}

struct QiCutStaticPageImageAssetContext<'a> {
    root: &'a Path,
    page_dir: &'a Path,
    url_base_directories: &'a HashMap<String, BTreeSet<PathBuf>>,
    inline_url_base_directory: Option<&'a Path>,
    media_probe: &'a QiCutMediaProbe,
    assets: &'a mut Vec<QiCutAsset>,
    asset_indices: &'a mut HashMap<String, usize>,
    media_infos: &'a mut HashMap<String, QiCutMediaInfo>,
}

async fn qicut_append_static_page_pseudo_layers(
    context: QiCutStaticPagePseudoLayerContext<'_>,
    asset_context: QiCutStaticPageImageAssetContext<'_>,
    layers: &mut Vec<QiCutLayer>,
    layer_node_indexes: &mut Vec<(usize, u8)>,
    used_ids: &mut BTreeSet<String>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    let QiCutStaticPagePseudoLayerContext {
        nodes,
        node_styles,
        counter_snapshots,
        rules,
        keyframes,
        duration_us,
        frame_rate,
        timeline_start_us,
        viewport_dimensions,
        font_database,
    } = context;
    let mut asset_context = asset_context;
    for (node_index, node) in nodes.iter().enumerate() {
        if matches!(
            node.element.tag.as_str(),
            "html"
                | "head"
                | "body"
                | "style"
                | "script"
                | "meta"
                | "title"
                | "br"
                | "img"
                | "input"
                | "link"
        ) || qicut_page_node_is_inside_svg(node_index, nodes)
        {
            continue;
        }
        for (pseudo_element, paint_slot, label) in [
            (QiCutCssPseudoElement::Before, 1_u8, "before"),
            (QiCutCssPseudoElement::After, 3_u8, "after"),
        ] {
            let earlier_pseudo_layer_indexes = layer_node_indexes
                .iter()
                .enumerate()
                .filter_map(|(layer_index, (host_node_index, earlier_paint_slot))| {
                    (*host_node_index == node_index && matches!(*earlier_paint_slot, 1 | 3))
                        .then_some(layer_index)
                })
                .collect::<Vec<_>>();
            let declarations =
                qicut_css_page_pseudo_declarations(node_index, pseudo_element, node_styles, rules);
            if declarations.is_empty()
                || qicut_page_css_value(&declarations, "display")
                    .is_some_and(|value| value.eq_ignore_ascii_case("none"))
                || qicut_page_css_value(&declarations, "visibility")
                    .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
            {
                continue;
            }
            let Some(content_value) = qicut_page_css_value(&declarations, "content") else {
                // ::before/::after do not create a box when content is omitted (the CSS initial
                // value is normal). The inherited host declarations alone are not a pseudo-element.
                continue;
            };
            let counters = match pseudo_element {
                QiCutCssPseudoElement::Before => counter_snapshots.before.get(node_index),
                QiCutCssPseudoElement::After => counter_snapshots.after.get(node_index),
            }
            .cloned()
            .unwrap_or_default();
            let generated_content = match qicut_parse_static_page_generated_content(
                content_value,
                &node.element.attrs,
                &counters,
                match pseudo_element {
                    QiCutCssPseudoElement::Before => {
                        counter_snapshots.before_quote_depth.get(node_index)
                    }
                    QiCutCssPseudoElement::After => {
                        counter_snapshots.after_quote_depth.get(node_index)
                    }
                }
                .copied()
                .unwrap_or_default(),
                qicut_page_css_value(&declarations, "quotes"),
                qicut_static_page_quote_language(nodes, node_index).as_deref(),
            ) {
                Ok(Some((content, _))) => content,
                Ok(None) => continue,
                Err(reason) => {
                    qicut_css_warning(diagnostics, &node.element, "content", &reason);
                    continue;
                }
            };
            let generated_text = match &generated_content {
                QiCutStaticPageGeneratedContent::Text(text) => Some(text.as_str()),
                QiCutStaticPageGeneratedContent::Image(_) => None,
            };
            if generated_text.is_some_and(|text| text.len() > 16_384) {
                qicut_css_warning(
                    diagnostics,
                    &node.element,
                    "content",
                    "generated text exceeds the 16384-byte native text-layer limit",
                );
                continue;
            }
            let content_image_source = match &generated_content {
                QiCutStaticPageGeneratedContent::Image(source) => Some(source.as_str()),
                QiCutStaticPageGeneratedContent::Text(_) => None,
            };
            let background_image_sources =
                qicut_static_page_background_image_sources(&declarations);
            let background_style_declarations = declarations.clone();
            let has_text = generated_text.is_some_and(|text| !text.is_empty());
            let has_animated_background_color = qicut_page_has_animated_background_color(
                &declarations,
                keyframes,
                duration_us,
                has_text,
            );
            let (estimated_background_paints, _) =
                qicut_page_background_paints(&background_style_declarations, has_text);
            let needs_animated_background_base = has_animated_background_color
                && !estimated_background_paints
                    .iter()
                    .any(|paint| matches!(paint, QiCutOpenFilmPageBackgroundPaint::Solid(_)));
            let has_background =
                qicut_page_has_background(&declarations, has_text) || has_animated_background_color;
            let has_border = declarations
                .iter()
                .any(|(property, _)| qicut_page_has_border_declaration(property));
            if !has_text && content_image_source.is_none() && !has_background && !has_border {
                continue;
            }
            let shadow_layers =
                if estimated_background_paints.is_empty() && !has_animated_background_color {
                    0
                } else {
                    qicut_page_css_value(&declarations, "box-shadow")
                        .filter(|value| !value.trim().eq_ignore_ascii_case("none"))
                        .map(|value| qicut_css_split_top_level(value, ',').len().min(8))
                        .unwrap_or_default()
                };
            if background_image_sources
                .as_ref()
                .is_some_and(|sources| sources.len() > QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS)
            {
                qicut_css_warning(
                    diagnostics,
                    &node.element,
                    "background-image",
                    &format!(
                        "local CSS background images are limited to {QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS} layers"
                    ),
                );
            }
            let required_layers = estimated_background_paints.len()
                + usize::from(needs_animated_background_base)
                + background_image_sources.as_ref().map_or(0, |sources| {
                    sources
                        .len()
                        .min(QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS)
                })
                + usize::from(has_text)
                + usize::from(content_image_source.is_some())
                + usize::from(has_border)
                + shadow_layers;
            if layers.len().saturating_add(required_layers) > QICUT_OPENFILM_MAX_PAGE_LAYERS {
                qicut_push_diagnostic(
                    diagnostics,
                    "page_layer_limit_reached",
                    node.element.line,
                    "Static page conversion is limited to 4096 native composition layers.",
                );
                return;
            }
            if qicut_page_has_unsupported_ancestor_effects(
                node_index,
                nodes,
                node_styles,
                false,
                false,
            ) {
                qicut_css_warning(
                    diagnostics,
                    &node.element,
                    "layout",
                    "pseudo-element is inside an offset, transformed, composited, or nested CSS stacking-context ancestor",
                );
                continue;
            }
            let text_font_size_px = qicut_page_pseudo_font_size_px(
                node_index,
                nodes,
                node_styles,
                &declarations,
                viewport_dimensions,
            )
            .unwrap_or(32.0);
            let host_styles = node_styles
                .get(node_index)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let host_position = qicut_page_css_value(host_styles, "position")
                .unwrap_or("static")
                .trim()
                .to_ascii_lowercase();
            let host_position_supported = matches!(
                host_position.as_str(),
                "static" | "relative" | "absolute" | "fixed"
            );
            let host_positioned = !host_position.eq_ignore_ascii_case("static");
            let pseudo_is_absolute = qicut_page_css_value(&declarations, "position")
                .is_some_and(|value| value.eq_ignore_ascii_case("absolute"));
            let host_has_static_transform = ["transform", "translate", "rotate", "scale"]
                .into_iter()
                .any(|property| {
                    qicut_page_css_value(host_styles, property)
                        .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
                });
            let host_has_unsupported_group_effect = [
                ("opacity", "1"),
                ("filter", "none"),
                ("clip-path", "none"),
                ("mask", "none"),
                ("mask-image", "none"),
                ("mix-blend-mode", "normal"),
                ("isolation", "auto"),
            ]
            .into_iter()
            .any(|(property, default)| {
                qicut_page_css_value(host_styles, property)
                    .is_some_and(|value| !value.trim().eq_ignore_ascii_case(default))
            });
            let host_has_animation = ["animation", "animation-name"].into_iter().any(|property| {
                qicut_page_css_value(host_styles, property)
                    .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
            });
            let host_motion = qicut_static_page_pseudo_host_motion(
                node_index,
                nodes,
                node_styles,
                viewport_dimensions,
                layers,
                layer_node_indexes,
            );
            let inline_pseudo_layout = if matches!(
                pseudo_element,
                QiCutCssPseudoElement::Before | QiCutCssPseudoElement::After
            ) && host_position == "static"
                && !pseudo_is_absolute
            {
                host_motion.as_ref().and_then(|host_motion| {
                    qicut_static_page_inline_pseudo_layout(
                        node_index,
                        QiCutStaticPageInlinePseudoContext {
                            nodes,
                            node_styles,
                            declarations: &declarations,
                            host_visual: &host_motion.visual,
                            pseudo_is_before: pseudo_element == QiCutCssPseudoElement::Before,
                            viewport_dimensions,
                            font_database,
                        },
                    )
                })
            } else {
                None
            };
            let host_has_animated_transform = host_motion.as_ref().is_some_and(|motion| {
                motion.animation_tracks.iter().any(|track| {
                    matches!(
                        track.property,
                        QiCutAnimatedProperty::Position
                            | QiCutAnimatedProperty::Scale
                            | QiCutAnimatedProperty::RotationDeg
                    )
                })
            });
            let host_has_runtime_transform = node.scale != 1.0
                || node.rotation_deg != 0.0
                || node.translate_x_px != 0.0
                || node.translate_y_px != 0.0
                || node.text_animation.is_some()
                || !node.script_animations.is_empty();
            let host_has_relative_offset = host_position == "relative"
                && ["top", "right", "bottom", "left"]
                    .into_iter()
                    .filter_map(|edge| qicut_page_position_value(host_styles, edge))
                    .filter(|value| !value.eq_ignore_ascii_case("auto"))
                    .any(|value| {
                        qicut_page_css_length(
                            &value,
                            viewport_dimensions.0,
                            viewport_dimensions,
                            16.0,
                        )
                        .map_or(true, |length| length.abs() > f64::EPSILON)
                    });
            let host_is_flex_or_grid_item = node
                .parent
                .and_then(|parent| node_styles.get(parent))
                .and_then(|styles| qicut_page_css_value(styles, "display"))
                .is_some_and(|display| {
                    matches!(
                        display.to_ascii_lowercase().as_str(),
                        "flex" | "inline-flex" | "grid" | "inline-grid"
                    )
                });
            let host_has_stacking_z_index = host_is_flex_or_grid_item
                && qicut_page_css_value(host_styles, "z-index")
                    .and_then(qicut_parse_page_z_index)
                    .is_some();
            let pseudo_has_stacking_z_index = qicut_page_css_value(&declarations, "z-index")
                .and_then(qicut_parse_page_z_index)
                .is_some();
            if !host_position_supported
                || host_has_relative_offset
                || host_has_unsupported_group_effect
                || (host_has_animation && host_motion.is_none())
                || host_has_runtime_transform
                || ((host_positioned || host_has_static_transform)
                    && !pseudo_is_absolute
                    && inline_pseudo_layout.is_none())
                || host_has_stacking_z_index
                || pseudo_has_stacking_z_index
            {
                qicut_css_warning(
                    diagnostics,
                    &node.element,
                    "layout",
                    "pseudo-elements on positioned, stacked, or composited host elements need browser layout/group compositing and were not imported",
                );
                continue;
            }
            let pseudo_layout_box = if let Some(inline_layout) = &inline_pseudo_layout {
                Some(inline_layout.box_px)
            } else if host_positioned || host_has_static_transform {
                let Some((host_x, host_y, host_width, host_height)) = qicut_page_resolve_layout_box(
                    node_index,
                    nodes,
                    node_styles,
                    viewport_dimensions,
                    None,
                    Some(font_database),
                ) else {
                    qicut_css_warning(
                        diagnostics,
                        &node.element,
                        "layout",
                        "pseudo-element host containing box could not be resolved",
                    );
                    continue;
                };
                match qicut_page_resolve_box(
                    &node.element,
                    &background_style_declarations,
                    (host_width, host_height),
                    text_font_size_px,
                    generated_text.filter(|text| !text.is_empty()),
                    viewport_dimensions,
                ) {
                    Ok((x, y, width, height)) => Some((host_x + x, host_y + y, width, height)),
                    Err(message) => {
                        qicut_css_warning(diagnostics, &node.element, "layout", &message);
                        continue;
                    }
                }
            } else {
                None
            };
            let QiCutOpenFilmPageLayerVisual {
                mut visual,
                mut clip_visual,
                text_insets_px,
                border,
                box_shadow_effects,
                static_transform,
                transform_reference_dimensions,
            } = match qicut_parse_page_layer_visual(
                &node.element,
                &background_style_declarations,
                QiCutOpenFilmPageLayerLayout {
                    viewport_dimensions,
                    text_font_size_px,
                    text: generated_text.filter(|text| !text.is_empty()),
                    current_color: qicut_page_inherited_css_value(
                        node_index,
                        nodes,
                        node_styles,
                        &declarations,
                        "color",
                    )
                    .unwrap_or_else(|| "black".to_owned()),
                    flex_item_box: pseudo_layout_box,
                    stage_dimensions: viewport_dimensions,
                    is_pseudo_element: true,
                },
                diagnostics,
            ) {
                Ok(visual) => visual,
                Err(message) => {
                    qicut_css_warning(diagnostics, &node.element, "layout", &message);
                    continue;
                }
            };
            let host_transform_will_be_transferred = host_has_animated_transform;
            if (host_positioned || host_has_static_transform) && !host_transform_will_be_transferred
            {
                if let Err(message) = qicut_page_apply_static_transform_node(
                    node_index,
                    nodes,
                    node_styles,
                    viewport_dimensions,
                    font_database,
                    &mut visual,
                )
                .and_then(|()| {
                    qicut_page_apply_ancestor_static_transforms(
                        node_index,
                        nodes,
                        node_styles,
                        viewport_dimensions,
                        font_database,
                        &mut visual,
                    )
                }) {
                    qicut_css_warning(diagnostics, &node.element, "transform", &message);
                    continue;
                }
                clip_visual.x_px = visual.x_px;
                clip_visual.y_px = visual.y_px;
                clip_visual.width_px = visual.width_px;
                clip_visual.height_px = visual.height_px;
                clip_visual.rotation_deg = visual.rotation_deg;
                clip_visual.anchor = visual.anchor;
                clip_visual.transform_3d = visual.transform_3d;
                clip_visual.opacity = visual.opacity;
                clip_visual.mask = visual.mask;
                clip_visual.custom_mask_css = visual.custom_mask_css.clone();
                clip_visual.border_radius_percent = visual.border_radius_percent;
                clip_visual.mask_fade = visual.mask_fade;
                clip_visual.mask_stroke = visual.mask_stroke.clone();
                clip_visual.effects.clone_from(&visual.effects);
            }
            if let Some(mask_image_sources) =
                match qicut_static_page_mask_image_sources(&declarations) {
                    Ok(sources) => sources,
                    Err(message) => {
                        qicut_css_warning(diagnostics, &node.element, "mask-image", &message);
                        None
                    }
                }
            {
                if mask_image_sources.len() <= 8 {
                    let asset_checkpoint = asset_context.assets.len();
                    let mut asset_ids = Vec::with_capacity(mask_image_sources.len());
                    for image_source in &mask_image_sources {
                        match qicut_static_page_image_asset_id(
                            &mut asset_context,
                            image_source,
                            used_ids,
                        )
                        .await
                        {
                            Ok(asset_id) => asset_ids.push(asset_id),
                            Err(message) => {
                                qicut_static_page_rollback_image_assets(
                                    &mut asset_context,
                                    asset_checkpoint,
                                    used_ids,
                                );
                                qicut_css_warning(
                                    diagnostics,
                                    &node.element,
                                    "mask-image",
                                    &message,
                                );
                                asset_ids.clear();
                                break;
                            }
                        }
                    }
                    if asset_ids.len() == mask_image_sources.len() {
                        if let Some(mask) = visual.custom_mask_css.as_mut() {
                            mask.image_asset_ids.clone_from(&asset_ids);
                        }
                        if let Some(mask) = clip_visual.custom_mask_css.as_mut() {
                            mask.image_asset_ids = asset_ids;
                        }
                    }
                } else {
                    qicut_css_warning(
                        diagnostics,
                        &node.element,
                        "mask-image",
                        "static page pseudo-elements support up to eight local URL mask images",
                    );
                }
            }
            visual.x_px += node.translate_x_px;
            visual.y_px += node.translate_y_px;
            visual.rotation_deg += node.rotation_deg;
            if (node.scale - 1.0).abs() > f64::EPSILON {
                visual.width_px = visual.width_px.map(|value| {
                    (f64::from(value) * node.scale).round().clamp(1.0, 16_384.0) as u32
                });
                visual.height_px = visual.height_px.map(|value| {
                    (f64::from(value) * node.scale).round().clamp(1.0, 16_384.0) as u32
                });
            }
            let background_box_dimensions = (
                visual.width_px.unwrap_or(viewport_dimensions.0).max(1),
                visual.height_px.unwrap_or(viewport_dimensions.1).max(1),
            );
            let (mut background_paints, background_error) = qicut_page_background_paints_for_box(
                &background_style_declarations,
                has_text,
                background_box_dimensions,
                viewport_dimensions,
            );
            if let Some(message) = background_error {
                qicut_css_warning(diagnostics, &node.element, "background", &message);
            }
            if needs_animated_background_base
                && !background_paints
                    .iter()
                    .any(|paint| matches!(paint, QiCutOpenFilmPageBackgroundPaint::Solid(_)))
            {
                background_paints.insert(
                    0,
                    QiCutOpenFilmPageBackgroundPaint::Solid("#00000000".to_owned()),
                );
            }
            let color = qicut_page_inherited_css_value(
                node_index,
                nodes,
                node_styles,
                &declarations,
                "color",
            )
            .unwrap_or_else(|| "black".to_owned());
            let color = qicut_page_color_to_native(&color).unwrap_or(color);
            if has_text && !qicut_page_color_is_valid(&color) {
                qicut_css_warning(
                    diagnostics,
                    &node.element,
                    "color",
                    "text color must be a CSS name, hexadecimal, rgb(), rgba(), hsl(), or hsla() value",
                );
                continue;
            }
            let (text_fill_color, text_gradient_fill) = match qicut_resolve_page_text_fills(
                node_index,
                nodes,
                node_styles,
                &declarations,
                (
                    visual.width_px.unwrap_or(viewport_dimensions.0).max(1),
                    visual.height_px.unwrap_or(viewport_dimensions.1).max(1),
                ),
                viewport_dimensions,
            ) {
                Ok(fill) => fill,
                Err(message) => {
                    qicut_css_warning(
                        diagnostics,
                        &node.element,
                        "-webkit-text-fill-color",
                        &message,
                    );
                    (
                        Some(if qicut_page_color_is_transparent(&color) {
                            "black".to_owned()
                        } else {
                            color.clone()
                        }),
                        None,
                    )
                }
            };
            let font_family = qicut_page_inherited_css_value(
                node_index,
                nodes,
                node_styles,
                &declarations,
                "font-family",
            )
            .as_deref()
            .map(qicut_page_font_family)
            .unwrap_or_else(|| "Times New Roman".to_owned());
            if content_image_source.is_some()
                && qicut_page_css_value(&declarations, "object-fit").is_none()
            {
                visual.fit = QiCutObjectFit::Fill;
            }
            let font_size_px = text_font_size_px;
            let line_height_px = match qicut_resolve_page_line_height(
                node_index,
                nodes,
                node_styles,
                &declarations,
                font_size_px,
            ) {
                Ok(line_height_px) => line_height_px,
                Err(message) => {
                    qicut_css_warning(diagnostics, &node.element, "line-height", &message);
                    None
                }
            };
            let letter_spacing_px = match qicut_resolve_page_letter_spacing(
                node_index,
                nodes,
                node_styles,
                &declarations,
                font_size_px,
            ) {
                Ok(letter_spacing_px) => letter_spacing_px,
                Err(message) => {
                    qicut_css_warning(diagnostics, &node.element, "letter-spacing", &message);
                    None
                }
            };
            let (text_outline_width_px, text_outline_color) = match qicut_resolve_page_text_outline(
                node_index,
                nodes,
                node_styles,
                &declarations,
                font_size_px,
                viewport_dimensions,
                &color,
            ) {
                Ok(outline) => outline,
                Err(message) => {
                    qicut_css_warning(diagnostics, &node.element, "-webkit-text-stroke", &message);
                    (None, None)
                }
            };
            let text_shadows = match qicut_resolve_page_text_shadow(
                node_index,
                nodes,
                node_styles,
                &declarations,
                font_size_px,
                viewport_dimensions,
                &color,
            ) {
                Ok(shadow) => shadow,
                Err(message) => {
                    qicut_css_warning(diagnostics, &node.element, "text-shadow", &message);
                    Vec::new()
                }
            };
            let font_weight = qicut_page_inherited_css_value(
                node_index,
                nodes,
                node_styles,
                &declarations,
                "font-weight",
            )
            .as_deref()
            .and_then(qicut_parse_page_font_weight)
            .unwrap_or(400.0);
            let font_style = qicut_page_inherited_css_value(
                node_index,
                nodes,
                node_styles,
                &declarations,
                "font-style",
            )
            .as_deref()
            .and_then(qicut_parse_page_font_style)
            .unwrap_or_default();
            let text_align = qicut_page_inherited_css_value(
                node_index,
                nodes,
                node_styles,
                &declarations,
                "text-align",
            )
            .as_deref()
            .and_then(qicut_parse_page_text_align)
            .unwrap_or_default();
            let white_space = qicut_page_inherited_css_value(
                node_index,
                nodes,
                node_styles,
                &declarations,
                "white-space",
            )
            .as_deref()
            .and_then(qicut_parse_page_text_white_space)
            .unwrap_or(QiCutTextWhiteSpace::Normal);
            let text_transform = qicut_page_inherited_css_value(
                node_index,
                nodes,
                node_styles,
                &declarations,
                "text-transform",
            )
            .as_deref()
            .and_then(qicut_parse_page_text_transform)
            .unwrap_or_default();
            let animation_context = QiCutCssAnimationContext {
                keyframes,
                clip_duration_us: duration_us,
                frame_rate,
                timeline_start_us,
                stage_dimensions: viewport_dimensions,
                base_dimensions: (
                    visual.width_px.unwrap_or(viewport_dimensions.0),
                    visual.height_px.unwrap_or(viewport_dimensions.1),
                ),
                transform_reference_dimensions,
                base_visual: &clip_visual,
                clip_path_base_geometry: None,
                static_transform,
                allow_text_color: has_text,
                allow_background_color: background_paints
                    .iter()
                    .any(|paint| matches!(paint, QiCutOpenFilmPageBackgroundPaint::Solid(_)))
                    || has_animated_background_color,
                text_color_baseline: has_text.then_some(color.as_str()),
                background_layer_index: qicut_static_page_background_image_sources(&declarations)
                    .and_then(|sources| sources.first().map(|(index, _)| *index)),
                background_geometry_only: false,
                allow_text_letter_spacing: has_text
                    && !white_space.wraps()
                    && nodes[node_index].text_animation.is_none(),
                text_font_size_px,
                base_letter_spacing_px: qicut_resolve_page_letter_spacing(
                    node_index,
                    nodes,
                    node_styles,
                    &declarations,
                    text_font_size_px,
                )
                .ok()
                .flatten()
                .unwrap_or(0.0),
            };
            let resolved_animation_declarations = qicut_page_resolve_animation_delay_inheritance(
                Some(node_index),
                nodes,
                node_styles,
                &declarations,
                duration_us,
            );
            let animation_declarations = resolved_animation_declarations
                .as_deref()
                .unwrap_or(&declarations);
            let animation_result = qicut_parse_css_visual_animations(
                &node.element,
                animation_declarations,
                animation_context,
                diagnostics,
            );
            let background_gradient_animations = qicut_page_parse_background_gradient_animations(
                &node.element,
                animation_declarations,
                animation_context,
                &background_paints,
                diagnostics,
            );
            if let Some(effects) = animation_result.filter_effect_stack.clone() {
                visual.effects = effects.clone();
                clip_visual.effects = effects;
            }
            if animation_result.orthographic_rotation {
                visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
                clip_visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
            }
            let mut page_animation_tracks = animation_result.tracks;
            if let Some(host_motion) = host_motion.as_ref()
                && (host_has_animation || host_positioned || host_has_static_transform)
            {
                let mut composed_host_visual = host_motion.visual.clone();
                let mut composed_host_tracks = host_motion.animation_tracks.clone();
                if let Some(inline_layout) = &inline_pseudo_layout {
                    composed_host_visual.x_px += inline_layout.host_x_shift_px;
                    composed_host_visual.width_px = composed_host_visual.width_px.map(|width| {
                        (f64::from(width) + inline_layout.host_width_delta_px)
                            .round()
                            .clamp(1.0, 16_384.0) as u32
                    });
                    for track in &mut composed_host_tracks {
                        if track.property != QiCutAnimatedProperty::Position {
                            continue;
                        }
                        for keyframe in &mut track.keyframes {
                            if let QiCutValue::Vector2 { x, .. } = &mut keyframe.value {
                                *x += inline_layout.host_x_shift_px;
                            }
                        }
                    }
                }
                if qicut_static_page_pseudo_compose_host_motion(
                    &composed_host_visual,
                    &composed_host_tracks,
                    &mut visual,
                    &mut page_animation_tracks,
                    duration_us,
                    frame_rate,
                    timeline_start_us,
                )
                .is_none()
                {
                    qicut_css_warning(
                        diagnostics,
                        &node.element,
                        "animation",
                        "the pseudo-element's independent animation could not be composed with its host transform within the native frame budget",
                    );
                    continue;
                }
                clip_visual.x_px = visual.x_px;
                clip_visual.y_px = visual.y_px;
                clip_visual.width_px = visual.width_px;
                clip_visual.height_px = visual.height_px;
                clip_visual.rotation_deg = visual.rotation_deg;
                clip_visual.anchor = visual.anchor;
                clip_visual.opacity = visual.opacity;
            }
            let animations = qicut_openfilm_import_animated_url_mask_tracks(
                page_animation_tracks,
                &node.element,
                &mut asset_context,
                used_ids,
                diagnostics,
            )
            .await;
            let content_animations = animations
                .iter()
                .filter(|track| {
                    !matches!(
                        track.property,
                        QiCutAnimatedProperty::BackgroundImagePosition
                            | QiCutAnimatedProperty::BackgroundImageSize
                    )
                })
                .cloned()
                .collect::<Vec<_>>();
            if !background_paints.is_empty() {
                qicut_page_push_background_layers(
                    layers,
                    layer_node_indexes,
                    diagnostics,
                    used_ids,
                    QiCutOpenFilmPageBackgroundLayer {
                        node_index,
                        paint_slot,
                        id_prefix: &format!("page_{node_index}_{label}_background"),
                        name: &format!("{} ::{label} background", node.element.tag),
                        viewport_dimensions,
                        visual: &visual,
                        shadow_effects: &box_shadow_effects,
                        animations: &content_animations,
                        gradient_animations: &background_gradient_animations,
                        line: node.element.line,
                    },
                    &background_paints,
                );
            }
            if let Some(image_sources) = background_image_sources.as_deref() {
                let shared_image_animations = animations
                    .iter()
                    .filter(|track| {
                        !matches!(
                            track.property,
                            QiCutAnimatedProperty::Text
                                | QiCutAnimatedProperty::TextColor
                                | QiCutAnimatedProperty::ShapeColor
                                | QiCutAnimatedProperty::StrokeTrimPercent
                                | QiCutAnimatedProperty::BackgroundGradientPosition
                                | QiCutAnimatedProperty::BackgroundGradientSize
                                | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                                | QiCutAnimatedProperty::BackgroundImagePosition
                                | QiCutAnimatedProperty::BackgroundImageSize
                        )
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                for (image_index, image_source) in image_sources
                    .iter()
                    .take(QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS)
                    .rev()
                {
                    let image_index = *image_index;
                    let mut image_animations = shared_image_animations.clone();
                    let layer_geometry_animations = if image_index == 0 {
                        animations
                            .iter()
                            .filter(|track| {
                                matches!(
                                    track.property,
                                    QiCutAnimatedProperty::BackgroundImagePosition
                                        | QiCutAnimatedProperty::BackgroundImageSize
                                )
                            })
                            .cloned()
                            .collect::<Vec<_>>()
                    } else {
                        let mut layer_diagnostics = Vec::new();
                        let layer_tracks = qicut_parse_css_visual_animations(
                            &node.element,
                            animation_declarations,
                            QiCutCssAnimationContext {
                                keyframes,
                                clip_duration_us: duration_us,
                                frame_rate,
                                timeline_start_us,
                                stage_dimensions: viewport_dimensions,
                                base_dimensions: (
                                    visual.width_px.unwrap_or(viewport_dimensions.0),
                                    visual.height_px.unwrap_or(viewport_dimensions.1),
                                ),
                                transform_reference_dimensions,
                                base_visual: &clip_visual,
                                clip_path_base_geometry: None,
                                static_transform,
                                allow_text_color: has_text,
                                allow_background_color: false,
                                text_color_baseline: has_text.then_some(color.as_str()),
                                background_layer_index: Some(image_index),
                                background_geometry_only: true,
                                allow_text_letter_spacing: false,
                                text_font_size_px,
                                base_letter_spacing_px: 0.0,
                            },
                            &mut layer_diagnostics,
                        )
                        .tracks;
                        qicut_push_css_background_layer_animation_diagnostics(
                            diagnostics,
                            image_index,
                            layer_diagnostics,
                        );
                        layer_tracks
                            .into_iter()
                            .filter(|track| {
                                matches!(
                                    track.property,
                                    QiCutAnimatedProperty::BackgroundImagePosition
                                        | QiCutAnimatedProperty::BackgroundImageSize
                                )
                            })
                            .collect()
                    };
                    image_animations.extend(layer_geometry_animations);
                    let layer_declarations =
                        qicut_page_background_layer_declarations(&declarations, image_index);
                    let background_visual = match qicut_static_page_background_image_visual(
                        &layer_declarations,
                        &visual,
                    ) {
                        Ok(visual) => visual,
                        Err(message) => {
                            qicut_css_warning(
                                diagnostics,
                                &node.element,
                                "background-image",
                                &format!("background layer {}: {message}", image_index + 1),
                            );
                            continue;
                        }
                    };
                    let inline_svg = match qicut_decode_css_svg_data_url(image_source) {
                        Ok(svg) => svg,
                        Err(message) => {
                            qicut_css_warning(
                                diagnostics,
                                &node.element,
                                "background-image",
                                &format!("background layer {}: {message}", image_index + 1),
                            );
                            continue;
                        }
                    };
                    if let Some(svg) = inline_svg {
                        let id = qicut_unique_id(
                            "layer",
                            &format!("page_{node_index}_{label}_background_svg_{image_index}"),
                            used_ids,
                        );
                        let layer_name = format!("{} ::{label} background image", node.element.tag);
                        layers.push(QiCutLayer {
                            id,
                            name: if image_sources.len() == 1 {
                                layer_name
                            } else {
                                format!("{layer_name} {}", image_index + 1)
                            },
                            content: QiCutLayerContent::Svg {
                                svg,
                                background_gradient: None,
                            },
                            visual: background_visual,
                            animations: image_animations,
                            text_animation: None,
                            render_shadow_only: false,
                        });
                        layer_node_indexes.push((node_index, paint_slot));
                        continue;
                    }
                    match qicut_static_page_image_asset_id(
                        &mut asset_context,
                        image_source,
                        used_ids,
                    )
                    .await
                    {
                        Ok(asset_id) => {
                            let id = qicut_unique_id(
                                "layer",
                                &format!(
                                    "page_{node_index}_{label}_background_image_{image_index}"
                                ),
                                used_ids,
                            );
                            let layer_name =
                                format!("{} ::{label} background image", node.element.tag);
                            layers.push(QiCutLayer {
                                id,
                                name: if image_sources.len() == 1 {
                                    layer_name
                                } else {
                                    format!("{layer_name} {}", image_index + 1)
                                },
                                content: QiCutLayerContent::Asset { asset_id },
                                visual: background_visual,
                                animations: image_animations.clone(),
                                text_animation: None,
                                render_shadow_only: false,
                            });
                            layer_node_indexes.push((node_index, paint_slot));
                        }
                        Err(message) => qicut_css_warning(
                            diagnostics,
                            &node.element,
                            "background-image",
                            &format!("background layer {}: {message}", image_index + 1),
                        ),
                    }
                }
                qicut_page_reorder_background_paint_layers(
                    layers,
                    layer_node_indexes,
                    node_index,
                    &format!("page_{node_index}_{label}_background"),
                );
            }
            if let Some(image_source) = content_image_source {
                match qicut_static_page_image_asset_id(&mut asset_context, image_source, used_ids)
                    .await
                {
                    Ok(asset_id) => {
                        let id = qicut_unique_id(
                            "layer",
                            &format!("page_{node_index}_{label}_image"),
                            used_ids,
                        );
                        layers.push(QiCutLayer {
                            id,
                            name: format!("{} ::{label} image", node.element.tag),
                            content: QiCutLayerContent::Asset { asset_id },
                            visual: visual.clone(),
                            animations: content_animations
                                .iter()
                                .filter(|track| track.property != QiCutAnimatedProperty::ShapeColor)
                                .cloned()
                                .collect(),
                            text_animation: None,
                            render_shadow_only: false,
                        });
                        layer_node_indexes.push((node_index, paint_slot));
                    }
                    Err(message) => {
                        qicut_css_warning(diagnostics, &node.element, "content", &message);
                    }
                }
            }
            if has_text {
                let id = qicut_unique_id(
                    "layer",
                    &format!("page_{node_index}_{label}_text"),
                    used_ids,
                );
                let mut text_layer_visual = visual.clone();
                text_layer_visual.text_insets_px = text_insets_px;
                layers.push(QiCutLayer {
                    id,
                    name: format!("{} ::{label} text", node.element.tag),
                    content: QiCutLayerContent::Text {
                        text: generated_text.unwrap_or_default().to_owned(),
                        font_family,
                        font_size_px,
                        line_height_px,
                        letter_spacing_px,
                        paragraph_spacing_px: None,
                        text_outline_width_px,
                        text_outline_color,
                        text_shadows,
                        font_weight,
                        font_style,
                        color,
                        text_fill_color,
                        text_gradient_fill: text_gradient_fill.map(Box::new),
                        text_align,
                        white_space,
                        text_transform,
                    },
                    visual: text_layer_visual,
                    animations: content_animations
                        .iter()
                        .filter(|track| track.property != QiCutAnimatedProperty::ShapeColor)
                        .cloned()
                        .collect(),
                    text_animation: None,
                    render_shadow_only: false,
                });
                layer_node_indexes.push((node_index, paint_slot));
            }
            if let Some(border) = border {
                let width = visual.width_px.unwrap_or(viewport_dimensions.0);
                let height = visual.height_px.unwrap_or(viewport_dimensions.1);
                match qicut_page_border_svg(width, height, visual.border_radius_percent, &border) {
                    Ok(svg) => {
                        let id = qicut_unique_id(
                            "layer",
                            &format!("page_{node_index}_{label}_border"),
                            used_ids,
                        );
                        layers.push(QiCutLayer {
                            id,
                            name: format!("{} ::{label} border", node.element.tag),
                            content: QiCutLayerContent::Svg {
                                svg,
                                background_gradient: None,
                            },
                            visual,
                            animations: content_animations
                                .iter()
                                .filter(|track| {
                                    !matches!(
                                        track.property,
                                        QiCutAnimatedProperty::Text
                                            | QiCutAnimatedProperty::TextColor
                                            | QiCutAnimatedProperty::ShapeColor
                                            | QiCutAnimatedProperty::StrokeTrimPercent
                                    )
                                })
                                .cloned()
                                .collect(),
                            text_animation: None,
                            render_shadow_only: false,
                        });
                        layer_node_indexes.push((node_index, paint_slot));
                    }
                    Err(message) => {
                        qicut_css_warning(diagnostics, &node.element, "border", &message)
                    }
                }
            }
            if let Some(inline_layout) = inline_pseudo_layout
                && let Some(current_host_motion) = qicut_static_page_pseudo_host_motion(
                    node_index,
                    nodes,
                    node_styles,
                    viewport_dimensions,
                    layers,
                    layer_node_indexes,
                )
            {
                qicut_static_page_pseudo_reflow_host_layers(
                    layers,
                    &current_host_motion,
                    inline_layout.host_width_delta_px,
                    inline_layout.host_x_shift_px,
                    inline_layout.host_text_inset_left_delta_px,
                    &earlier_pseudo_layer_indexes,
                );
            }
        }
    }
}

fn qicut_css_page_pseudo_declarations(
    node_index: usize,
    pseudo_element: QiCutCssPseudoElement,
    node_styles: &[Vec<(String, String)>],
    rules: &[QiCutCssRule],
) -> Vec<(String, String)> {
    let Some(computed_node_styles) = node_styles.get(node_index) else {
        return Vec::new();
    };
    let inherited_quotes = qicut_page_css_value(computed_node_styles, "quotes").map(str::to_owned);
    let mut declarations = computed_node_styles
        .iter()
        .filter(|(property, _)| {
            property.starts_with("--")
                || matches!(
                    property.as_str(),
                    "color"
                        | "font"
                        | "font-family"
                        | "font-size"
                        | "font-style"
                        | "font-weight"
                        | "line-height"
                        | "text-align"
                        | "text-transform"
                        | "white-space"
                        | "word-spacing"
                        | "letter-spacing"
                        | "-webkit-text-stroke"
                        | "-webkit-text-stroke-width"
                        | "-webkit-text-stroke-color"
                        | "paint-order"
                        | "text-shadow"
                        | "direction"
                        | "quotes"
                )
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut matching_rules = Vec::new();
    for (order, rule) in rules.iter().enumerate() {
        if rule.parsed_selector.pseudo_element() != Some(pseudo_element) {
            continue;
        }
        let matches = rule
            .page_matches
            .as_ref()
            .is_some_and(|matches| matches.get(node_index).copied().unwrap_or(false));
        if matches {
            matching_rules.push((
                qicut_css_specificity(&rule.parsed_selector),
                order,
                &rule.declarations,
            ));
        }
    }
    // No matching pseudo rule means the browser creates no pseudo-element. In particular, do not
    // treat inherited host text styles or custom properties as evidence of a generated layer.
    if matching_rules.is_empty() {
        return Vec::new();
    }
    matching_rules.sort_by_key(|(specificity, order, _)| (*specificity, *order));
    declarations.extend(
        matching_rules
            .into_iter()
            .flat_map(|(_, _, declarations)| declarations.iter().cloned()),
    );
    qicut_resolve_css_custom_properties(&mut declarations);
    qicut_page_resolve_quotes_keyword(&mut declarations, inherited_quotes.as_deref());
    declarations
}

fn qicut_parse_static_css_url(value: &str) -> Result<Option<String>, String> {
    let value = value.trim();
    let Some(name) = value.get(..3) else {
        return Ok(None);
    };
    if !name.eq_ignore_ascii_case("url") {
        return Ok(None);
    }
    let Some(arguments) = value.get(3..) else {
        return Ok(None);
    };
    let Some(arguments) = arguments.strip_prefix('(') else {
        return Ok(None);
    };
    let Some(arguments) = arguments.strip_suffix(')') else {
        return Err("CSS url() content is missing its closing parenthesis".to_owned());
    };
    let arguments = arguments.trim();
    let raw_source = if let Some(quote) = arguments
        .as_bytes()
        .first()
        .copied()
        .filter(|quote| matches!(quote, b'\'' | b'"'))
    {
        let mut cursor = 1;
        let mut closing_quote = None;
        while cursor < arguments.len() {
            let byte = arguments.as_bytes()[cursor];
            if byte == b'\\' {
                cursor += 1;
                if cursor < arguments.len() {
                    cursor += arguments[cursor..].chars().next().map_or(1, char::len_utf8);
                }
            } else if byte == quote {
                closing_quote = Some(cursor);
                break;
            } else {
                cursor += arguments[cursor..].chars().next().map_or(1, char::len_utf8);
            }
        }
        let end = closing_quote.ok_or_else(|| "CSS url() path has an unclosed quote".to_owned())?;
        if !arguments[end + 1..].trim().is_empty() {
            return Err("CSS url() contains text after its quoted path".to_owned());
        }
        &arguments[1..end]
    } else {
        let mut cursor = 0;
        while cursor < arguments.len() {
            let character = arguments[cursor..]
                .chars()
                .next()
                .ok_or_else(|| "CSS url() path contains invalid UTF-8".to_owned())?;
            if character == '\\' {
                cursor += character.len_utf8();
                if cursor == arguments.len() {
                    return Err("CSS url() path ends in an incomplete CSS escape".to_owned());
                }
                cursor += arguments[cursor..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            if character.is_ascii_whitespace() || matches!(character, '\'' | '"' | '(' | ')') {
                return Err(
                    "unquoted CSS url() paths cannot contain whitespace or quotes".to_owned(),
                );
            }
            cursor += character.len_utf8();
        }
        if arguments.is_empty() {
            return Err("unquoted CSS url() paths cannot contain whitespace or quotes".to_owned());
        }
        arguments
    };
    let source = qicut_openfilm_stylesheets::qicut_decode_css_escapes(raw_source)?;
    if source.is_empty() || source.len() > 4_096 {
        return Err("CSS url() image paths must contain 1 to 4096 UTF-8 bytes".to_owned());
    }
    Ok(Some(source))
}

#[derive(Clone, Debug)]
struct QiCutStaticPageBackgroundShorthandImage {
    source: String,
    position: String,
    size: String,
    repeat: String,
    color: Option<String>,
}

fn qicut_static_page_background_shorthand_layers(
    value: &str,
) -> Vec<Option<QiCutStaticPageBackgroundShorthandImage>> {
    qicut_css_split_top_level(value, ',')
        .into_iter()
        .map(|layer| {
            qicut_static_page_background_shorthand_image(layer)
                .ok()
                .flatten()
        })
        .collect()
}

fn qicut_static_page_background_shorthand_image(
    value: &str,
) -> Result<Option<QiCutStaticPageBackgroundShorthandImage>, String> {
    qicut_page_background_shorthand_image(value, false)
}

fn qicut_css_background_shorthand_keyframe_image(
    value: &str,
) -> Result<Option<QiCutStaticPageBackgroundShorthandImage>, String> {
    qicut_page_background_shorthand_image(value, true)
}

fn qicut_page_background_shorthand_image(
    value: &str,
    allow_percentage_keyframe_size: bool,
) -> Result<Option<QiCutStaticPageBackgroundShorthandImage>, String> {
    let slash_parts = qicut_css_split_top_level(value, '/');
    let head = slash_parts.first().copied().unwrap_or_default();
    let head_tokens = qicut_page_css_space_tokens(head);
    let tail_tokens = slash_parts
        .get(1)
        .map(|tail| qicut_page_css_space_tokens(tail))
        .unwrap_or_default();
    let mut source = None;
    let mut position_tokens = Vec::new();
    let mut size_tokens = Vec::new();
    let mut repeat_tokens = Vec::new();
    let mut color = None;

    for (is_size, tokens) in [
        (false, head_tokens.as_slice()),
        (true, tail_tokens.as_slice()),
    ] {
        for token in tokens {
            if let Some(image_source) = qicut_parse_static_css_url(token)? {
                if source.replace(image_source).is_some() {
                    return Err(
                        "a background shorthand layer can contain only one local url() image"
                            .to_owned(),
                    );
                }
                continue;
            }
            if token.eq_ignore_ascii_case("no-repeat") {
                repeat_tokens.push(*token);
                continue;
            }
            if qicut_page_color_to_native(token).is_some() {
                if color.replace(token.to_string()).is_some() {
                    return Err(
                        "a background shorthand layer can contain only one background color"
                            .to_owned(),
                    );
                }
                continue;
            }
            if is_size {
                size_tokens.push(*token);
            } else {
                position_tokens.push(*token);
            }
        }
    }

    let Some(source) = source else {
        return Ok(None);
    };
    if slash_parts.len() != 2 {
        return Err("local CSS background shorthand images require an explicit / size".to_owned());
    }
    if repeat_tokens.is_empty() || repeat_tokens.len() > 2 {
        return Err("local CSS background shorthand images require no-repeat".to_owned());
    }
    if position_tokens.len() > 2 {
        return Err("background shorthand image positions support one or two percentage or edge-keyword values".to_owned());
    }
    let position = if position_tokens.is_empty() {
        "0% 0%".to_owned()
    } else {
        position_tokens.join(" ")
    };
    if qicut_page_parse_background_position(&position).is_none() {
        return Err("background shorthand image positions support percentages, zero, and standard edge keywords".to_owned());
    }
    let size = size_tokens.join(" ");
    let size_tokens = qicut_page_css_space_tokens(&size);
    let supported_percentage_size = allow_percentage_keyframe_size
        && matches!(size_tokens.as_slice(), [width, height]
            if width.ends_with('%')
                && height.ends_with('%')
                && qicut_page_parse_background_size_component(width).is_some()
                && qicut_page_parse_background_size_component(height).is_some());
    let supported_size = match size_tokens.as_slice() {
        [keyword] => {
            keyword.eq_ignore_ascii_case("cover") || keyword.eq_ignore_ascii_case("contain")
        }
        [width, height] => *width == "100%" && *height == "100%",
        _ => false,
    } || supported_percentage_size;
    if !supported_size {
        return Err(if allow_percentage_keyframe_size {
            "local CSS background shorthand size supports cover, contain, or two percentage dimensions"
                .to_owned()
        } else {
            "local CSS background shorthand size supports cover, contain, or 100% 100%".to_owned()
        });
    }
    let repeat = if repeat_tokens.len() == 1 {
        "no-repeat".to_owned()
    } else {
        "no-repeat no-repeat".to_owned()
    };
    Ok(Some(QiCutStaticPageBackgroundShorthandImage {
        source,
        position,
        size,
        repeat,
        color,
    }))
}

fn qicut_static_page_background_image_value(
    declarations: &[(String, String)],
) -> Option<(bool, &str)> {
    let background_index = declarations
        .iter()
        .rposition(|(property, _)| property == "background");
    let background_image_index = declarations
        .iter()
        .rposition(|(property, _)| property == "background-image");
    if background_index
        .is_some_and(|background| background_image_index.is_none_or(|image| background > image))
    {
        return qicut_page_css_value(declarations, "background").map(|value| (true, value));
    }
    if let Some(background_image) = qicut_page_css_value(declarations, "background-image") {
        return Some((false, background_image));
    }
    qicut_page_css_value(declarations, "background").map(|value| (true, value))
}

fn qicut_static_page_background_shorthand_color(
    declarations: &[(String, String)],
) -> Option<String> {
    let background_index = declarations
        .iter()
        .rposition(|(property, _)| property == "background")?;
    let background_color_index = declarations
        .iter()
        .rposition(|(property, _)| property == "background-color");
    if background_color_index.is_some_and(|color| color > background_index) {
        return None;
    }
    let background = qicut_page_css_value(declarations, "background")?;
    let final_layer = qicut_css_split_top_level(background, ',').last()?.trim();
    let color = qicut_static_page_background_shorthand_image(final_layer)
        .ok()
        .flatten()
        .and_then(|image| image.color)
        .or_else(|| qicut_page_color_to_native(final_layer).map(|_| final_layer.to_owned()))?;
    let fill = qicut_page_color_to_native(&color)?;
    (!qicut_page_color_is_transparent(&fill)).then_some(fill)
}

fn qicut_static_page_background_image_sources(
    declarations: &[(String, String)],
) -> Option<Vec<(usize, String)>> {
    let (is_shorthand, image) = qicut_static_page_background_image_value(declarations)?;
    let image = image.trim();
    if is_shorthand {
        let sources = qicut_css_split_top_level(image, ',')
            .into_iter()
            .enumerate()
            .take(QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS)
            .filter_map(|(css_layer_index, layer)| {
                qicut_static_page_background_shorthand_image(layer)
                    .ok()
                    .flatten()
                    .map(|image| (css_layer_index, image.source))
            })
            .collect::<Vec<_>>();
        return (!sources.is_empty()).then_some(sources);
    }
    if image.is_empty() || image.eq_ignore_ascii_case("none") {
        return None;
    }
    let sources = qicut_css_split_top_level(image, ',')
        .into_iter()
        .enumerate()
        .take(QICUT_OPENFILM_MAX_BACKGROUND_IMAGE_LAYERS)
        .filter_map(|(css_layer_index, image)| {
            qicut_parse_static_css_url(image.trim())
                .ok()
                .flatten()
                .map(|source| (css_layer_index, source))
        })
        .collect::<Vec<_>>();
    (!sources.is_empty()).then_some(sources)
}

fn qicut_static_page_mask_image_sources(
    declarations: &[(String, String)],
) -> Result<Option<Vec<String>>, String> {
    let Some(image) = qicut_page_css_value(declarations, "mask-image")
        .or_else(|| qicut_page_css_value(declarations, "-webkit-mask-image"))
    else {
        return Ok(None);
    };
    let image = image.trim();
    if image.is_empty() || image.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let layers = qicut_css_split_top_level(image, ',');
    if layers.is_empty() || layers.len() > 8 {
        return Err("static page CSS masks support one to eight local URL image layers".to_owned());
    }
    qicut_openfilm_mask_url_sources(image)
}

async fn qicut_openfilm_import_static_clip_mask_image(
    element: &QiCutOpenFilmElement,
    visual: &mut QiCutClipVisual,
    asset_context: &mut QiCutStaticPageImageAssetContext<'_>,
    used_ids: &mut BTreeSet<String>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) {
    let Some(mask) = visual.custom_mask_css.as_mut() else {
        return;
    };
    if !mask.image_asset_ids.is_empty() {
        return;
    }
    let image_sources = match qicut_openfilm_mask_url_sources(&mask.image) {
        Ok(Some(image_sources)) => image_sources,
        Ok(None) => return,
        Err(message) => {
            qicut_css_warning(diagnostics, element, "mask-image", &message);
            return;
        }
    };
    if image_sources.len() > 8 {
        qicut_css_warning(
            diagnostics,
            element,
            "mask-image",
            "timeline clip CSS masks support up to eight local URL image layers",
        );
        return;
    }
    let asset_checkpoint = asset_context.assets.len();
    let mut asset_ids = Vec::with_capacity(image_sources.len());
    for image_source in &image_sources {
        match qicut_static_page_image_asset_id(asset_context, image_source, used_ids).await {
            Ok(asset_id) => asset_ids.push(asset_id),
            Err(message) => {
                qicut_static_page_rollback_image_assets(asset_context, asset_checkpoint, used_ids);
                qicut_css_warning(diagnostics, element, "mask-image", &message);
                return;
            }
        }
    }
    mask.image_asset_ids = asset_ids;
}

fn qicut_openfilm_mask_url_sources(image: &str) -> Result<Option<Vec<String>>, String> {
    let layers = qicut_css_split_top_level(image, ',');
    if layers.is_empty() || layers.len() > 8 {
        return Err("CSS masks support one to eight image layers".to_owned());
    }
    if !image.to_ascii_lowercase().contains("url(") {
        return Ok(None);
    }
    let mut has_url_layer = false;
    let mut image_sources = Vec::new();
    for layer in layers {
        match qicut_parse_static_css_url(layer.trim())? {
            Some(source) => {
                has_url_layer = true;
                if qicut_decode_css_svg_data_url(&source)?.is_none() {
                    image_sources.push(source);
                }
            }
            None if layer.to_ascii_lowercase().contains("url(") => {
                return Err(
                    "CSS mask image URLs must be direct local url() layers, not nested functions"
                        .to_owned(),
                );
            }
            None => {}
        }
    }
    if !has_url_layer {
        return Err("CSS mask image URL layers are not supported".to_owned());
    }
    Ok(Some(image_sources))
}

async fn qicut_openfilm_import_animated_url_mask_tracks(
    animations: Vec<QiCutAnimationTrack>,
    element: &QiCutOpenFilmElement,
    asset_context: &mut QiCutStaticPageImageAssetContext<'_>,
    used_ids: &mut BTreeSet<String>,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Vec<QiCutAnimationTrack> {
    let mut registered_tracks = Vec::with_capacity(animations.len());
    for mut track in animations {
        if track.property != QiCutAnimatedProperty::CustomMaskCss {
            registered_tracks.push(track);
            continue;
        }
        let asset_checkpoint = asset_context.assets.len();
        let mut failure = None;
        for keyframe in &mut track.keyframes {
            let QiCutValue::CustomMaskCss { value: Some(mask) } = &mut keyframe.value else {
                continue;
            };
            let image_sources = match qicut_openfilm_mask_url_sources(&mask.image) {
                Ok(Some(image_sources)) => image_sources,
                Ok(None) => {
                    mask.image_asset_ids.clear();
                    continue;
                }
                Err(message) => {
                    failure = Some(message);
                    break;
                }
            };
            if mask.image_asset_ids.len() == image_sources.len() {
                continue;
            }
            let mut asset_ids = Vec::with_capacity(image_sources.len());
            for image_source in &image_sources {
                match qicut_static_page_image_asset_id(asset_context, image_source, used_ids).await
                {
                    Ok(asset_id) => asset_ids.push(asset_id),
                    Err(message) => {
                        failure = Some(message);
                        break;
                    }
                }
            }
            if failure.is_some() {
                break;
            }
            mask.image_asset_ids = asset_ids;
        }
        if let Some(message) = failure {
            qicut_static_page_rollback_image_assets(asset_context, asset_checkpoint, used_ids);
            qicut_css_animation_warning(
                element,
                diagnostics,
                &format!(
                    "animated CSS mask image could not be registered: {message}; the complete mask track was omitted"
                ),
            );
        } else {
            registered_tracks.push(track);
        }
    }
    registered_tracks
}

fn qicut_static_page_inline_mask_image_declared(element: &QiCutOpenFilmElement) -> bool {
    element.attrs.get("style").is_some_and(|style| {
        let declarations = qicut_parse_css_declarations(style);
        qicut_page_css_value(&declarations, "mask-image").is_some()
            || qicut_page_css_value(&declarations, "-webkit-mask-image").is_some()
    })
}

fn qicut_static_page_inline_background_image_declared(element: &QiCutOpenFilmElement) -> bool {
    element.attrs.get("style").is_some_and(|style| {
        let declarations = qicut_parse_css_declarations(style);
        qicut_page_css_value(&declarations, "background-image").is_some()
            || qicut_static_page_background_image_sources(&declarations).is_some()
    })
}

fn qicut_static_page_background_image_visual(
    declarations: &[(String, String)],
    visual: &QiCutLayerVisual,
) -> Result<QiCutLayerVisual, String> {
    if qicut_page_css_value(declarations, "background").is_some_and(|value| {
        qicut_page_color_to_native(value).is_none()
            && qicut_static_page_background_image_sources(declarations).is_none()
    }) {
        return Err(
            "URL images combined with non-color background shorthand values are not imported"
                .to_owned(),
        );
    }
    let repeat = qicut_page_css_value(declarations, "background-repeat").unwrap_or("repeat");
    let repeat_tokens = qicut_page_css_space_tokens(repeat);
    if !(repeat_tokens.len() == 1 || repeat_tokens.len() == 2)
        || repeat_tokens
            .iter()
            .any(|token| !token.eq_ignore_ascii_case("no-repeat"))
    {
        return Err("local CSS background images require background-repeat: no-repeat".to_owned());
    }
    let size = qicut_page_css_value(declarations, "background-size").ok_or_else(|| {
        "local CSS background images require background-size: cover, contain, or 100% 100%"
            .to_owned()
    })?;
    let size_tokens = qicut_page_css_space_tokens(size);
    let fit = match size_tokens.as_slice() {
        [keyword] if keyword.eq_ignore_ascii_case("cover") => QiCutObjectFit::Cover,
        [keyword] if keyword.eq_ignore_ascii_case("contain") => QiCutObjectFit::Contain,
        [width, height] if *width == "100%" && *height == "100%" => QiCutObjectFit::Fill,
        _ => {
            return Err(
                "local CSS background-size supports cover, contain, or 100% 100%".to_owned(),
            );
        }
    };
    let object_position = qicut_page_css_value(declarations, "background-position")
        .map(|value| {
            qicut_parse_css_object_position(value).ok_or_else(|| {
                "background-position must use supported 0–100% or edge keywords".to_owned()
            })
        })
        .transpose()?
        .unwrap_or(QiCutObjectPosition {
            x_percent: 0.0,
            y_percent: 0.0,
        });
    let clip = qicut_page_css_value(declarations, "background-clip");
    if clip.is_some_and(|value| !value.trim().eq_ignore_ascii_case("border-box")) {
        return Err("local CSS background images require background-clip: border-box".to_owned());
    }
    let origin = qicut_page_css_value(declarations, "background-origin");
    if origin.is_some_and(|value| !value.trim().eq_ignore_ascii_case("border-box"))
        || (origin.is_none()
            && declarations.iter().any(|(property, _)| {
                qicut_page_has_border_declaration(property)
                    || property.starts_with("padding-")
                    || property == "padding"
            }))
    {
        return Err(
            "local CSS background images require border-box image geometry; set background-origin: border-box when the box has border or padding"
                .to_owned(),
        );
    }
    let mut background_visual = visual.clone();
    background_visual.fit = fit;
    background_visual.object_position = object_position;
    Ok(background_visual)
}

async fn qicut_static_page_image_asset_id(
    context: &mut QiCutStaticPageImageAssetContext<'_>,
    image_source: &str,
    used_ids: &mut BTreeSet<String>,
) -> Result<String, String> {
    let (project_relative_image, image_path) = qicut_static_page_image_path(context, image_source)?;
    let media_probe = context.media_probe;
    let assets = &mut *context.assets;
    let asset_indices = &mut *context.asset_indices;
    let media_infos = &mut *context.media_infos;
    let asset_key = format!("{project_relative_image}:{:?}", QiCutAssetKind::Image);
    if let Some(index) = asset_indices.get(&asset_key).copied() {
        return assets
            .get(index)
            .map(|asset| asset.id.clone())
            .ok_or_else(|| "the existing page image asset index is invalid".to_owned());
    }
    let media = media_probe
        .probe_file(&image_path)
        .await
        .map_err(|error| format!("could not inspect {project_relative_image}: {error}"))?;
    let Some(stream) = media.video_streams.first() else {
        return Err(format!(
            "{project_relative_image} is not a supported visual image"
        ));
    };
    let asset = QiCutAsset {
        id: qicut_unique_id("asset", &format!("page_{project_relative_image}"), used_ids),
        relative_path: project_relative_image,
        kind: QiCutAssetKind::Image,
        duration_us: media.duration_us.filter(|duration| *duration > 0),
        folder_id: None,
        metadata: Default::default(),
        linked_source_path: None,
        provenance: None,
        media_dimensions: stream
            .width
            .zip(stream.height)
            .map(|(width, height)| QiCutAssetDimensions { width, height }),
        media_probe: Some((&media).into()),
    };
    let asset_id = asset.id.clone();
    let asset_index = assets.len();
    assets.push(asset);
    asset_indices.insert(asset_key.clone(), asset_index);
    media_infos.insert(asset_key, media);
    Ok(asset_id)
}

fn qicut_static_page_rollback_image_assets(
    context: &mut QiCutStaticPageImageAssetContext<'_>,
    asset_checkpoint: usize,
    used_ids: &mut BTreeSet<String>,
) {
    for asset in context.assets.drain(asset_checkpoint..) {
        used_ids.remove(&asset.id);
    }
    context
        .asset_indices
        .retain(|_, asset_index| *asset_index < asset_checkpoint);
    let asset_indices = &context.asset_indices;
    context
        .media_infos
        .retain(|asset_key, _| asset_indices.contains_key(asset_key));
}

fn qicut_static_page_image_path(
    context: &QiCutStaticPageImageAssetContext<'_>,
    image_source: &str,
) -> Result<(String, PathBuf), String> {
    if let Some(directory) = context.inline_url_base_directory {
        return qicut_resolve_openfilm_page_media(context.root, directory, image_source);
    }
    let Some(stylesheet_directories) = context.url_base_directories.get(image_source) else {
        return qicut_resolve_openfilm_page_media(context.root, context.page_dir, image_source);
    };
    let mut resolved = stylesheet_directories
        .iter()
        .map(|directory| qicut_resolve_openfilm_page_media(context.root, directory, image_source));
    let first = resolved
        .next()
        .ok_or_else(|| "the CSS image source has no stylesheet directory".to_owned())??;
    if resolved.any(|candidate| match candidate {
        Ok(candidate) => candidate.1 != first.1,
        Err(_) => true,
    }) {
        return Err(
            "the same CSS url() image is declared from stylesheets with different local paths"
                .to_owned(),
        );
    }
    Ok(first)
}

fn qicut_static_page_url_base_directories(
    root: &Path,
    stylesheet_documents: &[QiCutOpenFilmCssDocument],
) -> HashMap<String, BTreeSet<PathBuf>> {
    let mut directories_by_source = HashMap::<String, BTreeSet<PathBuf>>::new();
    for document in stylesheet_documents {
        let source_path = root.join(&document.relative_path);
        let source_path = fs::canonicalize(&source_path).unwrap_or(source_path);
        let Some(directory) = source_path.parent() else {
            continue;
        };
        for image_source in qicut_static_page_css_url_sources(&document.css) {
            directories_by_source
                .entry(image_source)
                .or_default()
                .insert(directory.to_path_buf());
        }
    }
    directories_by_source
}

fn qicut_static_page_css_url_sources(css: &str) -> HashSet<String> {
    let css = qicut_strip_css_comments(css);
    let bytes = css.as_bytes();
    let lowercase = css.to_ascii_lowercase();
    let mut image_sources = HashSet::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if matches!(byte, b'\'' | b'"') {
            let quote = byte;
            cursor += 1;
            while cursor < bytes.len() {
                if bytes[cursor] == b'\\' {
                    cursor += 1;
                    if cursor < bytes.len() {
                        cursor += css[cursor..].chars().next().map_or(1, char::len_utf8);
                    }
                } else if bytes[cursor] == quote {
                    cursor += 1;
                    break;
                } else {
                    cursor += css[cursor..].chars().next().map_or(1, char::len_utf8);
                }
            }
            continue;
        }
        let has_url_function = lowercase[cursor..].starts_with("url(");
        let has_identifier_boundary = cursor == 0
            || !matches!(
                bytes[cursor - 1],
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b'\\' | 0x80..=0xff
            );
        if has_url_function && has_identifier_boundary {
            let function_start = cursor;
            let mut function_cursor = cursor + 4;
            let mut quote = None;
            while function_cursor < bytes.len() {
                let byte = bytes[function_cursor];
                if byte == b'\\' {
                    function_cursor += 1;
                    if function_cursor < bytes.len() {
                        function_cursor += css[function_cursor..]
                            .chars()
                            .next()
                            .map_or(1, char::len_utf8);
                    }
                    continue;
                }
                if let Some(active_quote) = quote {
                    if byte == active_quote {
                        quote = None;
                    }
                } else if matches!(byte, b'\'' | b'"') {
                    quote = Some(byte);
                } else if byte == b')' {
                    if let Ok(Some(source)) =
                        qicut_parse_static_css_url(&css[function_start..=function_cursor])
                    {
                        image_sources.insert(source);
                    }
                    cursor = function_cursor + 1;
                    break;
                }
                function_cursor += css[function_cursor..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            }
            if function_cursor >= bytes.len() {
                break;
            }
            continue;
        }
        cursor += css[cursor..].chars().next().map_or(1, char::len_utf8);
    }
    image_sources
}

fn qicut_css_page_node_local_declarations(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    rules: &[QiCutCssRule],
) -> Vec<(String, String)> {
    let Some(node) = nodes.get(node_index) else {
        return Vec::new();
    };
    let mut matching_rules = Vec::new();
    for (order, rule) in rules.iter().enumerate() {
        if rule.parsed_selector.pseudo_element().is_some() {
            continue;
        }
        let matches = rule.page_matches.as_ref().map_or_else(
            || qicut_css_selector_matches_element(&rule.parsed_selector, &node.element),
            |matches| matches.get(node_index).copied().unwrap_or(false),
        );
        if matches {
            matching_rules.push((
                qicut_css_specificity(&rule.parsed_selector),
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
    if let Some(inline) = node.element.attrs.get("style") {
        declarations.extend(qicut_parse_css_declarations(inline));
    }
    declarations
}

fn qicut_apply_static_css_clip_path(
    value: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
    crop: &mut QiCutCrop,
    mask: &mut Option<QiCutMask>,
) -> Result<Option<&'static str>, String> {
    let approximated_path = match qicut_parse_openfilm_clip_path(
        value,
        box_dimensions,
        viewport_dimensions,
    )? {
        QiCutOpenFilmClipPath::None => {
            *crop = QiCutCrop::default();
            return Ok(None);
        }
        QiCutOpenFilmClipPath::Crop(value) => {
            *crop = value;
            return Ok(None);
        }
        QiCutOpenFilmClipPath::RoundedCrop(value, rounded_mask) if mask.is_none() => {
            *crop = value;
            *mask = Some(rounded_mask);
            return Ok(None);
        }
        QiCutOpenFilmClipPath::RoundedCrop(_, _) => {
            return Err(
                "rounded inset() cannot be combined with another geometric mask in QiCut's native mask model"
                    .to_owned(),
            );
        }
        QiCutOpenFilmClipPath::Mask(value) if mask.is_none() => {
            *mask = Some(value);
            false
        }
        QiCutOpenFilmClipPath::ApproximatedPath(value) if mask.is_none() => {
            *mask = Some(value);
            true
        }
        QiCutOpenFilmClipPath::Mask(_) | QiCutOpenFilmClipPath::ApproximatedPath(_) => {
            return Err(
                "clip-path shapes cannot be combined with another geometric mask in QiCut's native mask model"
                    .to_owned(),
            );
        }
    };
    Ok(approximated_path.then_some(
        "path() curves and arcs are sampled into a bounded native polygon (four samples per curve and up to four per arc quadrant)",
    ))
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

fn qicut_css_approximation_warning(
    diagnostics: &mut Vec<QiCutDiagnostic>,
    element: &QiCutOpenFilmElement,
    property: &str,
    message: &str,
) {
    qicut_push_diagnostic(
        diagnostics,
        "css_property_approximated",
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
    qicut_css_dimension_from_length(qicut_parse_css_length(value)?)
}

fn qicut_parse_css_stage_dimension(
    value: &str,
    stage_dimensions: (u32, u32),
    percentage_reference_px: u32,
) -> Result<u32, String> {
    let dimension =
        qicut_parse_css_fixed_canvas_length(value, stage_dimensions, percentage_reference_px)?;
    qicut_css_dimension_from_length(dimension)
}

fn qicut_css_dimension_from_length(dimension: f64) -> Result<u32, String> {
    if !(1.0..=16_384.0).contains(&dimension) {
        return Err("dimension must be between 1 and 16384 px".to_owned());
    }
    Ok(dimension.round() as u32)
}

fn qicut_parse_css_rotation(value: &str) -> Result<f64, String> {
    qicut_parse_css_individual_rotate(value)
}

fn qicut_parse_css_individual_3d_rotation(
    value: &str,
) -> Option<Result<(QiCutAnimatedProperty, f64), String>> {
    let parts = qicut_css_whitespace_tokens(value);
    let [axis, angle] = parts.as_slice() else {
        return None;
    };
    let property = if axis.eq_ignore_ascii_case("x") {
        QiCutAnimatedProperty::RotationXDeg
    } else if axis.eq_ignore_ascii_case("y") {
        QiCutAnimatedProperty::RotationYDeg
    } else {
        return None;
    };
    Some(qicut_parse_css_angle(angle).and_then(|degrees| {
        if degrees.abs() > 36_000.0 {
            Err("3D rotate angle must be within ±36000 degrees".to_owned())
        } else {
            Ok((property, degrees))
        }
    }))
}

fn qicut_parse_css_3d_axis_rotation(
    value: &str,
) -> Option<Result<(QiCutAnimatedProperty, f64), String>> {
    let value = value.trim();
    let open = value.find('(')?;
    if !value.ends_with(')') || value[open + 1..value.len() - 1].contains(['(', ')']) {
        return None;
    }
    let function = value[..open].trim().to_ascii_lowercase();
    let arguments = value[open + 1..value.len() - 1].trim();
    match function.as_str() {
        "rotatex" | "rotatey" => Some(qicut_parse_css_rotation(arguments).map(|degrees| {
            (
                if function == "rotatex" {
                    QiCutAnimatedProperty::RotationXDeg
                } else {
                    QiCutAnimatedProperty::RotationYDeg
                },
                degrees,
            )
        })),
        "rotate3d" => {
            let parts = qicut_css_split_top_level(arguments, ',');
            if parts.len() != 4 {
                return Some(Err(
                    "rotate3d() needs three numeric axis values and one angle".to_owned(),
                ));
            }
            let axis = parts[..3]
                .iter()
                .map(|part| part.trim().parse::<f64>())
                .collect::<Result<Vec<_>, _>>();
            let axis = match axis {
                Ok(axis)
                    if axis
                        .iter()
                        .all(|component| component.is_finite() && component.abs() <= 65_536.0) =>
                {
                    axis
                }
                _ => {
                    return Some(Err(
                        "rotate3d() axis values must be finite and bounded".to_owned()
                    ));
                }
            };
            let active_axis = axis
                .iter()
                .enumerate()
                .filter(|(_, component)| component.abs() > f64::EPSILON)
                .collect::<Vec<_>>();
            if active_axis.len() != 1 {
                return Some(Err(
                    "rotate3d() is supported only for a pure X, Y, or Z axis".to_owned(),
                ));
            }
            let (axis_index, component) = active_axis[0];
            Some(qicut_parse_css_rotation(parts[3].trim()).map(|degrees| {
                let property = match axis_index {
                    0 => QiCutAnimatedProperty::RotationXDeg,
                    1 => QiCutAnimatedProperty::RotationYDeg,
                    _ => QiCutAnimatedProperty::RotationDeg,
                };
                (property, degrees * component.signum())
            }))
        }
        _ => None,
    }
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

/// Resolve a page-relative URL while keeping the canonical file inside the film root.
fn qicut_resolve_openfilm_page_media(
    root: &Path,
    page_dir: &Path,
    source: &str,
) -> Result<(String, PathBuf), String> {
    let path_part = source.split(['#', '?']).next().unwrap_or_default();
    let decoded = qicut_percent_decode(path_part)?;
    let relative = Path::new(&decoded);
    if decoded.is_empty()
        || decoded.contains([':', '\\'])
        || relative.is_absolute()
        || relative.components().any(|c| {
            !matches!(
                c,
                Component::Normal(_) | Component::ParentDir | Component::CurDir
            )
        })
    {
        return Err("page media source must be a relative local path".to_owned());
    }
    let canonical = fs::canonicalize(page_dir.join(relative))
        .map_err(|_| format!("media file does not exist: {decoded}"))?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err("page media resolves outside the OpenFilm project or is not a file".to_owned());
    }
    let path = canonical
        .strip_prefix(root)
        .map_err(|_| "media source resolves outside the OpenFilm project".to_owned())?
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Ok((path, canonical))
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

fn qicut_openfilm_link_group_id(
    element: &QiCutOpenFilmElement,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> Option<String> {
    let link_group_id = element.attrs.get("data-link")?;
    if !link_group_id.trim().is_empty()
        && link_group_id.chars().count() <= 128
        && !link_group_id.chars().any(char::is_control)
    {
        return Some(link_group_id.clone());
    }
    qicut_push_diagnostic(
        diagnostics,
        "invalid_clip_link_group",
        element.line,
        "The data-link clip group is empty, longer than 128 characters, or contains control characters; it was not imported.",
    );
    None
}
