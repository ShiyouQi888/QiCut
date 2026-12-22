//! Native WebVTT caption styling for the QiCut renderer.
//!
//! OpenFilm stores caption appearance in WebVTT `STYLE` blocks. The native renderer translates
//! the static WebVTT CSS subset that can be represented by ASS/libass, plus bounded `::cue`
//! opacity, font-family, font-size, font-stretch, letter-spacing, color, background-color,
//! solid-color background shorthand, text-shadow, text-transform, font-style, text-decoration,
//! cue text alignment,
//! threshold-mapped font-weight keyframes, bounded static cue-box padding, plus bounded static 2D scale/rotation transforms,
//! rather than relying on a browser
//! subtitle renderer. Explicit CSS line-height is rendered for static multiline
//! cues whose lines fit within the cue width
//! by placing each line as an independent ASS event; animated and boxed multiline cues retain the
//! ASS default. Static transforms, shadows, blur, and region layouts also use default line spacing.
//! Unsupported animated CSS declarations are intentionally ignored.

use std::collections::{HashMap, HashSet};

use qicut_project::{
    QiCutCaptionCue, QiCutRational, QiCutWebVttDocument, qicut_caption_font_stretch_percent,
};
#[path = "QiCutCaptionAnimation.rs"]
mod qicut_caption_animation;
use qicut_caption_animation::{
    QiCutCaptionAnimation, QiCutCaptionAnimationShadowTarget,
    qicut_caption_animation_discrete_boundaries, qicut_caption_animation_for_cue,
    qicut_caption_animation_static_transform, qicut_caption_animation_tags,
    qicut_caption_animation_transform_translation_at,
    qicut_caption_animation_transform_translation_ranges, qicut_caption_has_state_animation,
    qicut_caption_important_animation_properties, qicut_caption_keyframes,
    qicut_caption_root_transform_is_important,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum QiCutCaptionTextTransform {
    #[default]
    None,
    Capitalize,
    Uppercase,
    Lowercase,
}

impl QiCutCaptionTextTransform {
    fn apply(self, text: &str) -> String {
        match self {
            Self::None => text.to_owned(),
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
                        at_word_start = true;
                    }
                }
                transformed
            }
            Self::Uppercase => text.chars().flat_map(char::to_uppercase).collect(),
            Self::Lowercase => text.chars().flat_map(char::to_lowercase).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum QiCutCaptionTextAlign {
    Left,
    Center,
    Right,
}

impl QiCutCaptionTextAlign {
    fn parse_css(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "left" | "start" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" | "end" => Some(Self::Right),
            _ => None,
        }
    }

    fn ass_horizontal_alignment(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Center => 2,
            Self::Right => 3,
        }
    }

    fn anchor_x(self, left: f64, right: f64) -> f64 {
        match self {
            Self::Left => left,
            Self::Center => (left + right) / 2.0,
            Self::Right => right,
        }
    }
}

const QICUT_CAPTION_MAX_TEXT_RUNS: usize = 16_384;
const QICUT_CAPTION_MAX_SEGMENTS_PER_CUE: usize = 4_096;
const QICUT_CAPTION_MAX_ASS_BYTES: usize = 16 * 1024 * 1024;
const QICUT_CAPTION_MAX_TEXT_SHADOW_LAYERS: usize = 8;
const QICUT_CAPTION_MAX_EXPLICIT_LINE_HEIGHT_LINES: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct QiCutCaptionColor {
    red: u8,
    green: u8,
    blue: u8,
    alpha: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct QiCutCaptionStaticShadow {
    blur_px: u8,
    offset_x_px: i8,
    offset_y_px: i8,
    color: QiCutCaptionColor,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct QiCutCaptionStyle {
    font_family: String,
    font_size_px: u32,
    font_stretch_percent: u8,
    canvas_width_px: u32,
    canvas_height_px: u32,
    text_align: Option<QiCutCaptionTextAlign>,
    line_height_css: Option<String>,
    letter_spacing_hundredths_px: i32,
    letter_spacing_css: Option<String>,
    color: QiCutCaptionColor,
    opacity: u8,
    background: Option<QiCutCaptionColor>,
    background_box_may_be_used: bool,
    background_padding_x_css: Option<String>,
    background_padding_y_css: Option<String>,
    background_radius_css: Option<String>,
    outline_color: QiCutCaptionColor,
    outline_px: u8,
    shadows: Vec<QiCutCaptionStaticShadow>,
    blur_hundredths_px: u16,
    bold: bool,
    italic: bool,
    small_caps: bool,
    text_transform: QiCutCaptionTextTransform,
    underline: bool,
    strike: bool,
    wrap_mode: u8,
    static_transform_tags: Option<String>,
    static_transform_scale_x_hundredths_percent: u32,
    static_transform_translate_x_hundredths_px: i32,
    static_transform_translate_y_hundredths_px: i32,
}

impl QiCutCaptionStyle {
    fn default_for_canvas(width: u32, height: u32) -> Self {
        Self {
            font_family: "Arial".to_owned(),
            font_size_px: (f64::from(height) * 0.05).round().clamp(6.0, 400.0) as u32,
            font_stretch_percent: 100,
            canvas_width_px: width,
            canvas_height_px: height,
            text_align: None,
            line_height_css: None,
            letter_spacing_hundredths_px: 0,
            letter_spacing_css: None,
            color: QiCutCaptionColor {
                red: 255,
                green: 255,
                blue: 255,
                alpha: 255,
            },
            opacity: 255,
            background: None,
            background_box_may_be_used: false,
            background_padding_x_css: None,
            background_padding_y_css: None,
            background_radius_css: None,
            outline_color: QiCutCaptionColor::default(),
            outline_px: 2,
            shadows: Vec::new(),
            blur_hundredths_px: 0,
            bold: false,
            italic: false,
            small_caps: false,
            text_transform: QiCutCaptionTextTransform::None,
            underline: false,
            strike: false,
            wrap_mode: 0,
            static_transform_tags: None,
            static_transform_scale_x_hundredths_percent: 10_000,
            static_transform_translate_x_hundredths_px: 0,
            static_transform_translate_y_hundredths_px: 0,
        }
    }

    fn apply_declarations(&mut self, declarations: &[(String, String)], base_size: u32) {
        for (property, value) in declarations {
            match property.as_str() {
                "color" => {
                    if let Some(color) = qicut_parse_css_color(value) {
                        self.color = color;
                    }
                }
                "opacity" => {
                    if let Ok(opacity) = value.parse::<f64>()
                        && opacity.is_finite()
                        && (0.0..=1.0).contains(&opacity)
                    {
                        self.opacity = (opacity * 255.0).round() as u8;
                    }
                }
                "background" | "background-color" => {
                    if value == "transparent" || value == "none" {
                        self.background = None;
                    } else if let Some(color) = qicut_parse_css_color(value) {
                        self.background = (color.alpha > 0).then_some(color);
                    }
                }
                "padding" => {
                    let values = qicut_caption_css_top_level_words(value);
                    if values.len() == 1 && qicut_caption_padding_length_is_supported(values[0]) {
                        self.background_padding_x_css = Some(values[0].to_owned());
                        self.background_padding_y_css = Some(values[0].to_owned());
                    } else if values.len() == 2
                        && values
                            .iter()
                            .all(|value| qicut_caption_padding_length_is_supported(value))
                    {
                        self.background_padding_y_css = Some(values[0].to_owned());
                        self.background_padding_x_css = Some(values[1].to_owned());
                    }
                }
                "border-radius" => {
                    let lengths = qicut_caption_css_top_level_words(value);
                    if lengths.len() == 1 && qicut_caption_padding_length_is_supported(lengths[0]) {
                        self.background_radius_css = Some(lengths[0].to_owned());
                    }
                }
                "font-family" => {
                    if let Some(family) = qicut_css_font_family(value) {
                        self.font_family = family;
                    }
                }
                "font-size" => {
                    if let Some(size) = qicut_css_font_size_for_canvas(
                        value,
                        base_size,
                        self.canvas_width_px,
                        self.canvas_height_px,
                    ) {
                        self.font_size_px = size;
                    }
                }
                "font-stretch" => {
                    if let Some(percent) = qicut_caption_font_stretch_percent(value) {
                        self.font_stretch_percent = percent;
                    }
                }
                "line-height" => {
                    if value.trim().eq_ignore_ascii_case("normal") {
                        self.line_height_css = None;
                    } else if qicut_css_line_height_px(value, self.font_size_px).is_some() {
                        self.line_height_css = Some(value.clone());
                    }
                }
                "text-align" => {
                    if let Some(text_align) = QiCutCaptionTextAlign::parse_css(value) {
                        self.text_align = Some(text_align);
                    }
                }
                "font-style" => match value.as_str() {
                    "italic" | "oblique" => self.italic = true,
                    "normal" => self.italic = false,
                    _ => {}
                },
                "font-variant" | "font-variant-caps" => {
                    match value.trim().to_ascii_lowercase().as_str() {
                        "small-caps" => self.small_caps = true,
                        "normal" => self.small_caps = false,
                        _ => {}
                    }
                }
                "text-transform" => match value.trim().to_ascii_lowercase().as_str() {
                    "none" => self.text_transform = QiCutCaptionTextTransform::None,
                    "uppercase" => self.text_transform = QiCutCaptionTextTransform::Uppercase,
                    "lowercase" => self.text_transform = QiCutCaptionTextTransform::Lowercase,
                    _ => {}
                },
                "font-weight" => match value.as_str() {
                    "bold" | "bolder" => self.bold = true,
                    "normal" | "lighter" => self.bold = false,
                    numeric => {
                        if let Some(weight) = numeric
                            .parse::<u16>()
                            .ok()
                            .filter(|weight| (1..=1000).contains(weight))
                        {
                            self.bold = weight >= 600;
                        }
                    }
                },
                "font" => qicut_apply_font_shorthand(self, value, base_size),
                "text-decoration" => {
                    self.underline = value
                        .split_ascii_whitespace()
                        .any(|part| part == "underline");
                    self.strike = value
                        .split_ascii_whitespace()
                        .any(|part| part == "line-through");
                }
                "filter" => {
                    if let Some(blur_px) = qicut_caption_filter_blur_px(value, base_size) {
                        self.blur_hundredths_px =
                            (blur_px * 100.0).round().clamp(0.0, 6_400.0) as u16;
                    }
                }
                "-webkit-text-stroke" => {
                    if let Some((outline_px, color)) =
                        qicut_caption_parse_text_stroke(value, self.font_size_px)
                    {
                        self.outline_px = outline_px;
                        self.outline_color = color;
                    }
                }
                "outline" => {
                    for part in qicut_caption_css_top_level_words(value) {
                        if let Some(color) = qicut_parse_css_color(part) {
                            self.outline_color = color;
                        }
                        if let Some(size) = qicut_caption_shadow_length_px(part, self.font_size_px)
                            .filter(|size| size.is_finite() && (0.0..=16.0).contains(size))
                        {
                            self.outline_px = size.round() as u8;
                        }
                    }
                }
                "white-space" => match value.as_str() {
                    "pre" | "nowrap" => self.wrap_mode = 2,
                    "normal" | "pre-wrap" | "pre-line" => self.wrap_mode = 0,
                    _ => {}
                },
                "transform" if value.eq_ignore_ascii_case("none") => {
                    self.static_transform_tags = None;
                    self.static_transform_scale_x_hundredths_percent = 10_000;
                    self.static_transform_translate_x_hundredths_px = 0;
                    self.static_transform_translate_y_hundredths_px = 0;
                }
                "transform" => {
                    if let Some((tags, scale_x_percent, translate_x_px, translate_y_px)) =
                        qicut_caption_animation_static_transform(value)
                    {
                        self.static_transform_tags = Some(tags);
                        self.static_transform_scale_x_hundredths_percent =
                            (scale_x_percent * 100.0).round().clamp(0.0, 100_000.0) as u32;
                        self.static_transform_translate_x_hundredths_px =
                            (translate_x_px * 100.0).round() as i32;
                        self.static_transform_translate_y_hundredths_px =
                            (translate_y_px * 100.0).round() as i32;
                    }
                }
                _ => {}
            }
        }
        if let Some((_, value)) = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "text-shadow")
            && let Some(shadows) = qicut_parse_caption_static_shadows(value, self.font_size_px)
        {
            self.shadows = shadows;
        }
        if let Some((_, value)) = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "letter-spacing")
            && qicut_css_letter_spacing(value, self.font_size_px).is_some()
        {
            self.letter_spacing_css = Some(value.clone());
        }
        if let Some(value) = self.letter_spacing_css.as_deref()
            && let Some(letter_spacing) = qicut_css_letter_spacing(value, self.font_size_px)
        {
            self.letter_spacing_hundredths_px = letter_spacing;
        }
    }

    fn ass_override(&self) -> String {
        let mut tags = format!(
            "\\fn{}\\fscx{}\\fs{}\\fsp{:.2}\\b{}\\i{}\\scaps{}\\u{}\\s{}\\q{}\\1c{}\\1a&H{:02X}&\\3c{}\\bord{}",
            qicut_ass_field(&self.font_family),
            self.font_stretch_percent,
            self.font_size_px,
            f64::from(self.letter_spacing_hundredths_px) / 100.0,
            i32::from(self.bold),
            i32::from(self.italic),
            i32::from(self.small_caps),
            i32::from(self.underline),
            i32::from(self.strike),
            self.wrap_mode,
            self.color.ass_bgr(),
            255_u8.saturating_sub(qicut_multiply_alpha(self.color.alpha, self.opacity)),
            self.outline_color.ass_bgr(),
            self.outline_px,
        );
        if self.background.is_some() || self.background_box_may_be_used {
            let horizontal = self
                .background_padding_x_css
                .as_deref()
                .and_then(|padding| qicut_caption_background_padding_px(padding, self.font_size_px))
                .unwrap_or_default();
            let vertical = self
                .background_padding_y_css
                .as_deref()
                .and_then(|padding| qicut_caption_background_padding_px(padding, self.font_size_px))
                .unwrap_or_default();
            tags.push_str(&format!("\\xbord{horizontal:.2}\\ybord{vertical:.2}"));
        }
        if let Some(shadow) = self.shadows.first().copied()
            && !self.background_box_may_be_used
            && self.background.is_none()
        {
            tags.push_str(&format!(
                "\\4c{}\\4a&H{:02X}&\\xshad{}\\yshad{}",
                shadow.color.ass_bgr(),
                255_u8.saturating_sub(qicut_multiply_alpha(shadow.color.alpha, self.opacity)),
                shadow.offset_x_px,
                shadow.offset_y_px,
            ));
            if shadow.blur_px > 0 {
                tags.push_str(&format!("\\be{}", shadow.blur_px));
            }
        }
        if let Some(background) = self.background {
            tags.push_str(&format!(
                "\\4c{}\\4a&H{:02X}&",
                background.ass_bgr(),
                255_u8.saturating_sub(qicut_multiply_alpha(background.alpha, self.opacity))
            ));
        }
        if let Some(transform_tags) = &self.static_transform_tags {
            tags.push_str(transform_tags);
        }
        if self.blur_hundredths_px > 0 {
            tags.push_str(&format!(
                "\\blur{:.2}",
                f64::from(self.blur_hundredths_px) / 100.0
            ));
        }
        tags
    }

    fn ass_shadow_only_override(&self) -> String {
        "\\1a&HFF&\\3a&HFF&\\bord0\\u0\\s0".to_owned()
    }

    fn ass_style_line(&self, name: &str, default_alignment: u8, default_margin: u32) -> String {
        let mut primary = self.color;
        primary.alpha = qicut_multiply_alpha(primary.alpha, self.opacity);
        let background = self
            .background
            .map_or_else(QiCutCaptionColor::default, |mut color| {
                color.alpha = qicut_multiply_alpha(color.alpha, self.opacity);
                color
            });
        // BorderStyle 3 gives cue backgrounds a box; BorderStyle 1 reserves BackColour for
        // the independently colored drop shadow when the stylesheet has no cue backgrounds.
        let border_style = if self.background.is_some() || self.background_box_may_be_used {
            3
        } else {
            1
        };
        format!(
            "Style: {name},{},{},{},{},{},{},{},{},{},{},{},100,{:.2},0,{border_style},{},{},{default_alignment},40,40,{default_margin},1\n",
            qicut_ass_field(&self.font_family),
            self.font_size_px,
            primary.ass_ass(),
            primary.ass_ass(),
            self.outline_color.ass_ass(),
            background.ass_ass(),
            i32::from(self.bold),
            i32::from(self.italic),
            i32::from(self.underline),
            i32::from(self.strike),
            self.font_stretch_percent,
            f64::from(self.letter_spacing_hundredths_px) / 100.0,
            self.outline_px,
            0,
        )
    }
}

impl QiCutCaptionColor {
    fn ass_bgr(self) -> String {
        format!("&H{:02X}{:02X}{:02X}&", self.blue, self.green, self.red)
    }

    fn ass_ass(self) -> String {
        format!(
            "&H{:02X}{:02X}{:02X}{:02X}&",
            255_u8.saturating_sub(self.alpha),
            self.blue,
            self.green,
            self.red
        )
    }
}

#[derive(Clone, Debug, Default)]
struct QiCutCaptionSelector {
    cue_id: Option<String>,
    tag: Option<String>,
    class: Option<String>,
    voice: Option<String>,
    language: Option<String>,
    state: Option<QiCutCaptionPseudoState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutCaptionPseudoState {
    Past,
    Future,
    Current,
}

#[derive(Clone, Debug)]
struct QiCutCaptionTextSpan {
    tag: String,
    classes: Vec<String>,
    annotation: String,
}

#[derive(Clone, Debug)]
struct QiCutCaptionTextRun {
    text: String,
    timestamp_us: Option<u64>,
    spans: Vec<QiCutCaptionTextSpan>,
}

#[derive(Clone, Copy)]
struct QiCutCaptionRunContext<'a> {
    cue: &'a QiCutCaptionCue,
    cue_style: &'a QiCutCaptionStyle,
    cue_style_name: &'a str,
    shadow_style_name: Option<&'a str>,
    shadow_layer_index: Option<usize>,
    rules: &'a [QiCutCaptionRule],
    cue_id: &'a str,
    sample_us: u64,
    has_timed_text: bool,
    current_timestamp_us: Option<u64>,
    current_preamble_active: bool,
    animations: &'a [QiCutCaptionAnimation],
    past_animations: &'a [QiCutCaptionAnimation],
    future_animations: &'a [QiCutCaptionAnimation],
    past_animation_is_word_scoped: bool,
    future_animation_is_word_scoped: bool,
}

impl QiCutCaptionSelector {
    fn is_cue_selector(&self) -> bool {
        self.is_root_selector() && self.state.is_none()
    }

    fn is_root_selector(&self) -> bool {
        self.tag.is_none()
            && self.class.is_none()
            && self.voice.is_none()
            && self.language.is_none()
    }

    fn matches_cue(&self, cue_id: &str) -> bool {
        self.cue_id.as_deref().is_none_or(|id| id == cue_id)
    }

    fn matches_span(
        &self,
        tag: &str,
        classes: &[String],
        annotation: &str,
        active_state: Option<QiCutCaptionPseudoState>,
        is_current: bool,
    ) -> bool {
        self.tag.as_deref().is_none_or(|expected| expected == tag)
            && self
                .class
                .as_deref()
                .is_none_or(|expected| classes.iter().any(|class| class == expected))
            && self
                .voice
                .as_deref()
                .is_none_or(|expected| tag == "v" && annotation.eq_ignore_ascii_case(expected))
            && self
                .language
                .as_deref()
                .is_none_or(|expected| tag == "lang" && annotation.eq_ignore_ascii_case(expected))
            && self.state.is_none_or(|expected| {
                qicut_caption_pseudo_state_matches(expected, active_state, is_current)
            })
    }
}

#[derive(Clone, Debug)]
struct QiCutCaptionRule {
    selector: QiCutCaptionSelector,
    specificity: (u8, u8, u8),
    declarations: Vec<(String, String)>,
    important_declarations: Vec<(String, String)>,
}

type QiCutCaptionCascadeDeclarations = (Vec<(String, String)>, Vec<(String, String)>);

#[derive(Clone, Copy, Debug)]
struct QiCutCaptionRegion {
    width_percent: f64,
    lines: u32,
    scroll_up: bool,
    region_anchor_x: f64,
    region_anchor_y: f64,
    viewport_anchor_x: f64,
    viewport_anchor_y: f64,
}

#[derive(Clone, Copy, Debug)]
struct QiCutCaptionRegionScrollCue {
    start_us: u64,
    cue_index: usize,
    explicit_lines: u32,
    lines_before: u64,
}

#[derive(Clone, Debug)]
struct QiCutCaptionPlacement {
    override_tags: String,
    margin_left: u32,
    margin_right: u32,
    position: Option<(u32, u32, u8)>,
}

/// Convert a WebVTT document into one self-contained ASS stream using the supported CSS subset
/// supported by libass. Cue identifiers and the OpenFilm `::cue` selector forms for cue IDs,
/// tags, classes, voices, and languages are resolved before FFmpeg renders the subtitle track.
pub(super) fn qicut_webvtt_to_ass(
    document: &QiCutWebVttDocument,
    canvas_width: u32,
    canvas_height: u32,
    frame_rate: QiCutRational,
    track_index: usize,
) -> Result<String, String> {
    if canvas_width == 0 || canvas_height == 0 || !frame_rate.is_valid() {
        return Err(
            "caption canvas dimensions and sequence frame rate must be positive".to_owned(),
        );
    }
    let mut default_style = QiCutCaptionStyle::default_for_canvas(canvas_width, canvas_height);
    let rules = qicut_caption_rules(&document.styles);
    default_style.background_box_may_be_used = rules.iter().any(|rule| {
        rule.declarations
            .iter()
            .chain(&rule.important_declarations)
            .any(|(property, value)| {
                matches!(property.as_str(), "background" | "background-color")
                    && qicut_parse_css_color(value).is_some_and(|color| color.alpha > 0)
            })
    });
    let keyframe_styles = qicut_caption_keyframes(&document.styles);
    let regions = qicut_caption_regions(&document.regions);
    let cue_line_counts = document
        .cues
        .iter()
        .map(|cue| qicut_caption_explicit_line_count(&cue.text))
        .collect::<Vec<_>>();
    let (scroll_cues_by_region, scroll_cue_positions) =
        qicut_caption_region_scroll_cues(document, &regions, &cue_line_counts);
    let default_margin = ((track_index as u32).saturating_add(1))
        .saturating_mul(default_style.font_size_px.saturating_add(8))
        .saturating_add(12);
    let mut style_names = HashMap::<QiCutCaptionStyle, String>::new();
    let mut styles = String::new();
    let mut events = String::new();
    let mut rendered_ass_bytes = 0_usize;
    let has_timestamp_state_rules = rules.iter().any(|rule| rule.selector.state.is_some());
    for (cue_index, cue) in document.cues.iter().enumerate() {
        if cue.end_us <= cue.start_us {
            continue;
        }
        let source_id = cue.webvtt_id.as_deref().unwrap_or(&cue.id);
        let cue_style = qicut_resolve_cue_style(&default_style, &rules, source_id);
        let has_static_shadow_layer_style = !cue_style.shadows.is_empty()
            || rules
                .iter()
                .filter(|rule| rule.selector.matches_cue(source_id))
                .any(|rule| {
                    rule.declarations
                        .iter()
                        .chain(&rule.important_declarations)
                        .any(|(property, value)| {
                            property == "text-shadow"
                                && qicut_parse_caption_static_shadows(value, cue_style.font_size_px)
                                    .is_some_and(|shadows| !shadows.is_empty())
                        })
                });
        let animations = qicut_caption_animation_for_cue(
            &rules,
            &keyframe_styles,
            source_id,
            &cue_style,
            cue.end_us - cue.start_us,
            None,
        );
        let cue_transform_is_important =
            qicut_caption_root_transform_is_important(&rules, source_id, &cue_style);
        let past_style = qicut_caption_state_style(
            &cue_style,
            &rules,
            source_id,
            Some(QiCutCaptionPseudoState::Past),
        );
        let future_style = qicut_caption_state_style(
            &cue_style,
            &rules,
            source_id,
            Some(QiCutCaptionPseudoState::Future),
        );
        let past_animations = qicut_caption_animation_for_cue(
            &rules,
            &keyframe_styles,
            source_id,
            &past_style,
            cue.end_us - cue.start_us,
            Some(QiCutCaptionPseudoState::Past),
        );
        let future_animations = qicut_caption_animation_for_cue(
            &rules,
            &keyframe_styles,
            source_id,
            &future_style,
            cue.end_us - cue.start_us,
            Some(QiCutCaptionPseudoState::Future),
        );
        let needs_shadow_layer_style = has_static_shadow_layer_style
            || [
                (&animations, &cue_style),
                (&past_animations, &past_style),
                (&future_animations, &future_style),
            ]
            .iter()
            .any(|(animations, style)| {
                animations.iter().any(|animation| {
                    animation.animate_text_shadow
                        && (animation.text_shadow_layer_count > 1
                            || animation.animate_background_color
                            || style.background.is_some()
                            || style.background_box_may_be_used)
                })
            });
        let past_animation_is_word_scoped =
            qicut_caption_has_state_animation(&rules, source_id, QiCutCaptionPseudoState::Past);
        let future_animation_is_word_scoped =
            qicut_caption_has_state_animation(&rules, source_id, QiCutCaptionPseudoState::Future);
        let style_name = if let Some(name) = style_names.get(&cue_style) {
            name.clone()
        } else {
            let name = format!("QiCutCue{:05}", style_names.len() + 1);
            styles.push_str(&cue_style.ass_style_line(&name, 2, default_margin));
            style_names.insert(cue_style.clone(), name.clone());
            name
        };
        let shadow_style_name = if needs_shadow_layer_style {
            let mut shadow_style = cue_style.clone();
            shadow_style.background = None;
            shadow_style.background_box_may_be_used = false;
            shadow_style.shadows.clear();
            Some(if let Some(name) = style_names.get(&shadow_style) {
                name.clone()
            } else {
                let name = format!("QiCutCue{:05}", style_names.len() + 1);
                styles.push_str(&shadow_style.ass_style_line(&name, 2, default_margin));
                style_names.insert(shadow_style, name.clone());
                name
            })
        } else {
            None
        };
        let runs = qicut_caption_text_runs(&cue.text)?;
        if runs.len() > QICUT_CAPTION_MAX_TEXT_RUNS {
            return Err(format!(
                "caption {} exceeds the {QICUT_CAPTION_MAX_TEXT_RUNS} text-run rendering limit",
                cue.id
            ));
        }
        let has_timed_text = runs.iter().any(|run| run.timestamp_us.is_some());
        let region_id = qicut_caption_region_id(cue);
        let scroll_events = region_id
            .and_then(|id| regions.get(id).filter(|region| region.scroll_up))
            .and_then(|_| region_id.and_then(|id| scroll_cues_by_region.get(id)));
        let scroll_position = scroll_cue_positions.get(cue_index).copied().flatten();
        let mut segment_starts = vec![cue.start_us];
        for animation in &animations {
            let animation_start = cue.start_us.saturating_add(animation.delay_us);
            let animation_end = animation_start.saturating_add(animation.active_duration_us);
            if animation_start > cue.start_us && animation_start < cue.end_us {
                segment_starts.push(animation_start);
            }
            if animation_end > cue.start_us && animation_end < cue.end_us {
                segment_starts.push(animation_end);
            }
        }
        let animation_discrete_boundaries =
            qicut_caption_animation_discrete_boundaries(&animations);
        let past_discrete_boundaries =
            qicut_caption_animation_discrete_boundaries(&past_animations);
        let future_discrete_boundaries =
            qicut_caption_animation_discrete_boundaries(&future_animations);
        let transform_translation_ranges =
            qicut_caption_animation_transform_translation_ranges(&animations);
        let mut segment_start_set = segment_starts.iter().copied().collect::<HashSet<_>>();
        let add_discrete_animation_boundaries = |segment_starts: &mut Vec<u64>,
                                                 segment_start_set: &mut HashSet<u64>,
                                                 boundaries: &[u64],
                                                 base_us: u64|
         -> bool {
            for relative_us in boundaries {
                let absolute_us = base_us.saturating_add(*relative_us);
                if absolute_us > cue.start_us
                    && absolute_us < cue.end_us
                    && segment_start_set.insert(absolute_us)
                {
                    segment_starts.push(absolute_us);
                    if segment_starts.len() > QICUT_CAPTION_MAX_SEGMENTS_PER_CUE {
                        return false;
                    }
                }
            }
            true
        };
        if !add_discrete_animation_boundaries(
            &mut segment_starts,
            &mut segment_start_set,
            &animation_discrete_boundaries,
            cue.start_us,
        ) {
            return Err(format!(
                "caption {} exceeds the {QICUT_CAPTION_MAX_SEGMENTS_PER_CUE} timed style segments",
                cue.id
            ));
        }
        for (state_boundaries, is_word_scoped) in [
            (&past_discrete_boundaries, past_animation_is_word_scoped),
            (&future_discrete_boundaries, future_animation_is_word_scoped),
        ] {
            if is_word_scoped {
                for run in &runs {
                    let base_us = run.timestamp_us.unwrap_or(cue.start_us);
                    if !add_discrete_animation_boundaries(
                        &mut segment_starts,
                        &mut segment_start_set,
                        state_boundaries,
                        base_us,
                    ) {
                        return Err(format!(
                            "caption {} exceeds the {QICUT_CAPTION_MAX_SEGMENTS_PER_CUE} timed style segments",
                            cue.id
                        ));
                    }
                }
            } else if !add_discrete_animation_boundaries(
                &mut segment_starts,
                &mut segment_start_set,
                state_boundaries,
                cue.start_us,
            ) {
                return Err(format!(
                    "caption {} exceeds the {QICUT_CAPTION_MAX_SEGMENTS_PER_CUE} timed style segments",
                    cue.id
                ));
            }
        }
        if has_timed_text && has_timestamp_state_rules {
            segment_starts.extend(runs.iter().filter_map(|run| {
                run.timestamp_us
                    .filter(|timestamp| *timestamp > cue.start_us && *timestamp < cue.end_us)
            }));
        }
        if let (Some(events), Some(position)) = (scroll_events, scroll_position) {
            segment_starts.extend(
                events
                    .iter()
                    .skip(position.saturating_add(1))
                    .take_while(|event| event.start_us < cue.end_us)
                    .filter(|event| event.start_us > cue.start_us)
                    .map(|event| event.start_us),
            );
        }
        qicut_caption_add_transform_translation_frame_samples(
            &mut segment_starts,
            cue.start_us,
            cue.end_us,
            frame_rate,
            &transform_translation_ranges,
            &cue.id,
        )?;
        segment_starts.sort_unstable();
        segment_starts.dedup();
        if segment_starts.len() > QICUT_CAPTION_MAX_SEGMENTS_PER_CUE {
            return Err(format!(
                "caption {} exceeds the {QICUT_CAPTION_MAX_SEGMENTS_PER_CUE} timed style segments",
                cue.id
            ));
        }
        let layer_base = u32::try_from(track_index.min(9_999))
            .unwrap_or(9_999)
            .saturating_mul((QICUT_CAPTION_MAX_TEXT_SHADOW_LAYERS as u32).saturating_add(2));
        let layer = layer_base
            .saturating_add((QICUT_CAPTION_MAX_TEXT_SHADOW_LAYERS as u32).saturating_add(1));
        for (segment_index, segment_start_us) in segment_starts.iter().copied().enumerate() {
            let segment_end_us = segment_starts
                .get(segment_index + 1)
                .copied()
                .unwrap_or(cue.end_us);
            if segment_end_us <= segment_start_us
                || qicut_ass_timestamp(segment_end_us) <= qicut_ass_timestamp(segment_start_us)
            {
                continue;
            }
            let mut payload = String::new();
            let run_context = QiCutCaptionRunContext {
                cue,
                cue_style: &cue_style,
                cue_style_name: &style_name,
                shadow_style_name: shadow_style_name.as_deref(),
                shadow_layer_index: None,
                rules: &rules,
                cue_id: source_id,
                sample_us: segment_start_us,
                has_timed_text,
                current_timestamp_us: runs
                    .iter()
                    .filter_map(|run| run.timestamp_us)
                    .filter(|timestamp_us| *timestamp_us <= segment_start_us)
                    .max(),
                current_preamble_active: has_timed_text
                    && !runs.iter().any(|run| {
                        run.timestamp_us
                            .is_some_and(|timestamp_us| timestamp_us <= segment_start_us)
                    })
                    && runs.iter().any(|run| run.timestamp_us.is_none()),
                animations: &animations,
                past_animations: &past_animations,
                future_animations: &future_animations,
                past_animation_is_word_scoped,
                future_animation_is_word_scoped,
            };
            for run in &runs {
                qicut_append_vtt_text_run(run, &run_context, &mut payload)?;
            }
            if payload.is_empty() {
                continue;
            }
            let scroll_placement = match (scroll_events, scroll_position) {
                (Some(events), Some(position)) => {
                    let rows = qicut_caption_region_scroll_rows(
                        events,
                        position,
                        segment_start_us,
                        cue.end_us,
                    );
                    let Some(region) = region_id.and_then(|id| regions.get(id)) else {
                        continue;
                    };
                    if rows.saturating_add(cue_line_counts[cue_index]) > region.lines {
                        continue;
                    }
                    let previous_rows = qicut_caption_region_scroll_rows(
                        events,
                        position,
                        segment_start_us.saturating_sub(1),
                        cue.end_us,
                    );
                    let scroll_event = segment_start_us > cue.start_us
                        && qicut_caption_region_has_scroll_event_at(
                            events,
                            position,
                            segment_start_us,
                            cue.end_us,
                        );
                    Some((rows, previous_rows, scroll_event))
                }
                _ => None,
            };
            let placement = qicut_ass_placement(
                cue,
                (canvas_width, canvas_height),
                &cue_style,
                track_index,
                &regions,
                scroll_placement,
                qicut_caption_animation_transform_translation_at(
                    &cue_style,
                    &cue_style,
                    &animations,
                    segment_start_us.saturating_sub(cue.start_us),
                    cue_transform_is_important,
                ),
            );
            let rounded_box_clip = if cue_style.background.is_some()
                && cue_style.background_radius_css.is_some()
                && cue_style.shadows.is_empty()
                && cue_style.blur_hundredths_px == 0
                && cue_style.static_transform_tags.is_none()
                && !cue_style.small_caps
                && cue_style.line_height_css.is_none()
                && animations.is_empty()
                && past_animations.is_empty()
                && future_animations.is_empty()
                && !has_timestamp_state_rules
                && !has_timed_text
                && region_id.is_none()
                && !cue
                    .settings
                    .split_ascii_whitespace()
                    .any(|setting| setting.starts_with("vertical:"))
                && runs.len() == 1
                && runs[0].timestamp_us.is_none()
                && runs[0].spans.is_empty()
                && !runs[0].text.contains('\n')
                && !runs[0].text.contains('\r')
            {
                qicut_caption_rounded_box_clip(&runs[0].text, &cue_style, &placement, canvas_width)
            } else {
                None
            };
            let start = qicut_ass_timestamp(segment_start_us);
            let end = qicut_ass_timestamp(segment_end_us);
            if let Some(line_height_px) = qicut_caption_explicit_line_height_px(&cue_style)
                && cue_style.background.is_none()
                && !cue_style.background_box_may_be_used
                && cue_style.shadows.is_empty()
                && cue_style.blur_hundredths_px == 0
                && cue_style.static_transform_tags.is_none()
                && !needs_shadow_layer_style
                && animations.is_empty()
                && past_animations.is_empty()
                && future_animations.is_empty()
                && !has_timestamp_state_rules
                && region_id.is_none()
                && runs.len() == 1
                && !has_timed_text
                && runs[0].spans.is_empty()
                && cue_line_counts[cue_index] > 1
                && cue_line_counts[cue_index] as usize
                    <= QICUT_CAPTION_MAX_EXPLICIT_LINE_HEIGHT_LINES
            {
                let normalized_text = runs[0].text.replace("\r\n", "\n").replace('\r', "\n");
                let lines = normalized_text.split('\n').collect::<Vec<_>>();
                if lines.len() > 1
                    && lines.len() <= QICUT_CAPTION_MAX_EXPLICIT_LINE_HEIGHT_LINES
                    && qicut_caption_lines_fit_without_wrapping(
                        &lines,
                        &placement,
                        canvas_width,
                        &cue_style,
                    )
                    && let Some(line_placements) =
                        qicut_caption_line_placements(&placement, lines.len(), line_height_px)
                {
                    for (line, line_placement) in lines.iter().zip(line_placements) {
                        if line.is_empty() {
                            continue;
                        }
                        let line_run = QiCutCaptionTextRun {
                            text: (*line).to_owned(),
                            timestamp_us: None,
                            spans: Vec::new(),
                        };
                        let mut line_payload = String::new();
                        qicut_append_vtt_text_run(&line_run, &run_context, &mut line_payload)?;
                        if line_payload.is_empty() {
                            continue;
                        }
                        let line_event = format!(
                            "Dialogue: {layer},{start},{end},{style_name},,{},{},{default_margin},,{}{line_payload}\n",
                            placement.margin_left, placement.margin_right, line_placement,
                        );
                        rendered_ass_bytes = rendered_ass_bytes.saturating_add(line_event.len());
                        if rendered_ass_bytes > QICUT_CAPTION_MAX_ASS_BYTES {
                            return Err(format!(
                                "caption rendering exceeds the {QICUT_CAPTION_MAX_ASS_BYTES} byte ASS limit"
                            ));
                        }
                        events.push_str(&line_event);
                    }
                    continue;
                }
            }
            if let Some(clip) = rounded_box_clip.as_deref() {
                let background_tags = qicut_ass_placement_with_clip(&placement.override_tags, clip);
                let background_tags =
                    qicut_ass_append_override_tags(&background_tags, "\\1a&HFF&\\3a&HFF&");
                let background_event = format!(
                    "Dialogue: {layer},{start},{end},{style_name},,{},{},{default_margin},,{background_tags}{payload}\n",
                    placement.margin_left, placement.margin_right,
                );
                rendered_ass_bytes = rendered_ass_bytes.saturating_add(background_event.len());
                if rendered_ass_bytes > QICUT_CAPTION_MAX_ASS_BYTES {
                    return Err(format!(
                        "caption rendering exceeds the {QICUT_CAPTION_MAX_ASS_BYTES} byte ASS limit"
                    ));
                }
                events.push_str(&background_event);
            }
            let placement_tags = if rounded_box_clip.is_some() {
                qicut_ass_append_override_tags(&placement.override_tags, "\\4a&HFF&")
            } else {
                placement.override_tags.clone()
            };
            let event = format!(
                "Dialogue: {layer},{start},{end},{style_name},,{},{},{default_margin},,{}{payload}\n",
                placement.margin_left, placement.margin_right, placement_tags,
            );
            rendered_ass_bytes = rendered_ass_bytes.saturating_add(event.len());
            if rendered_ass_bytes > QICUT_CAPTION_MAX_ASS_BYTES {
                return Err(format!(
                    "caption rendering exceeds the {QICUT_CAPTION_MAX_ASS_BYTES} byte ASS limit"
                ));
            }
            events.push_str(&event);
            if let Some(shadow_style_name) = shadow_style_name.as_deref() {
                for shadow_index in (0..QICUT_CAPTION_MAX_TEXT_SHADOW_LAYERS).rev() {
                    let shadow_context = QiCutCaptionRunContext {
                        shadow_style_name: Some(shadow_style_name),
                        shadow_layer_index: Some(shadow_index),
                        ..run_context
                    };
                    let mut shadow_payload = String::new();
                    let mut has_shadow = false;
                    for run in &runs {
                        has_shadow |=
                            qicut_append_vtt_text_run(run, &shadow_context, &mut shadow_payload)?;
                    }
                    if !has_shadow || shadow_payload.is_empty() {
                        continue;
                    }
                    let shadow_layer = layer_base.saturating_add(
                        (QICUT_CAPTION_MAX_TEXT_SHADOW_LAYERS as u32)
                            .saturating_sub(shadow_index as u32),
                    );
                    let shadow_event = format!(
                        "Dialogue: {shadow_layer},{start},{end},{shadow_style_name},,{},{},{default_margin},,{}{shadow_payload}\n",
                        placement.margin_left, placement.margin_right, placement.override_tags,
                    );
                    rendered_ass_bytes = rendered_ass_bytes.saturating_add(shadow_event.len());
                    if rendered_ass_bytes > QICUT_CAPTION_MAX_ASS_BYTES {
                        return Err(format!(
                            "caption rendering exceeds the {QICUT_CAPTION_MAX_ASS_BYTES} byte ASS limit"
                        ));
                    }
                    events.push_str(&shadow_event);
                }
            }
        }
        if cue_index >= 20_000 {
            return Err("caption document exceeds the 20000 cue render limit".to_owned());
        }
    }

    let mut output = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {canvas_width}\nPlayResY: {canvas_height}\nScaledBorderAndShadow: yes\nWrapStyle: 2\nYCbCr Matrix: TV.709\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
    );
    if styles.is_empty() {
        styles.push_str(&default_style.ass_style_line("QiCutDefault", 2, default_margin));
    }
    output.push_str(&styles);
    output.push_str("\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
    output.push_str(&events);
    Ok(output)
}

fn qicut_caption_add_transform_translation_frame_samples(
    segment_starts: &mut Vec<u64>,
    cue_start_us: u64,
    cue_end_us: u64,
    frame_rate: QiCutRational,
    animation_ranges: &[(u64, u64)],
    cue_id: &str,
) -> Result<(), String> {
    if animation_ranges.is_empty() {
        return Ok(());
    }
    let frame_rate_numerator = u128::from(frame_rate.numerator);
    let frame_period_numerator = u128::from(frame_rate.denominator) * 1_000_000;
    let mut frame_samples = HashSet::new();
    for (animation_start_us, animation_end_us) in animation_ranges {
        let start_us = cue_start_us.saturating_add(*animation_start_us);
        let end_us = cue_start_us
            .saturating_add(*animation_end_us)
            .min(cue_end_us);
        if end_us <= start_us {
            continue;
        }
        let mut frame_index =
            (u128::from(start_us) * frame_rate_numerator).div_ceil(frame_period_numerator);
        loop {
            let frame_time_numerator = frame_index
                .checked_mul(frame_period_numerator)
                .and_then(|time| time.checked_add(frame_rate_numerator / 2))
                .ok_or_else(|| {
                    format!("caption {cue_id} has a transform sample outside the supported range")
                })?;
            let frame_time_us = u64::try_from(frame_time_numerator / frame_rate_numerator)
                .map_err(|_| {
                    format!("caption {cue_id} has a transform sample outside the supported range")
                })?;
            if frame_time_us >= end_us {
                break;
            }
            if frame_time_us > cue_start_us && frame_time_us < cue_end_us {
                frame_samples.insert(frame_time_us);
                if frame_samples.len().saturating_add(segment_starts.len())
                    > QICUT_CAPTION_MAX_SEGMENTS_PER_CUE
                {
                    return Err(format!(
                        "caption {cue_id} exceeds the {QICUT_CAPTION_MAX_SEGMENTS_PER_CUE} timed style segments"
                    ));
                }
            }
            frame_index = frame_index.checked_add(1).ok_or_else(|| {
                format!("caption {cue_id} has a transform sample outside the supported range")
            })?;
        }
    }
    segment_starts.extend(frame_samples);
    Ok(())
}

fn qicut_resolve_cue_style(
    default: &QiCutCaptionStyle,
    rules: &[QiCutCaptionRule],
    cue_id: &str,
) -> QiCutCaptionStyle {
    let mut style = default.clone();
    let cue_rules = rules
        .iter()
        .filter(|rule| {
            rule.selector.is_cue_selector()
                && rule.selector.state.is_none()
                && rule.selector.matches_cue(cue_id)
        })
        .collect::<Vec<_>>();
    qicut_apply_caption_rules(&mut style, cue_rules, default.font_size_px);
    style
}

fn qicut_caption_state_style(
    cue_style: &QiCutCaptionStyle,
    rules: &[QiCutCaptionRule],
    cue_id: &str,
    state: Option<QiCutCaptionPseudoState>,
) -> QiCutCaptionStyle {
    let mut style = cue_style.clone();
    let state_rules = rules
        .iter()
        .filter(|rule| {
            rule.selector.is_root_selector()
                && rule.selector.matches_cue(cue_id)
                && rule.selector.state == state
                && state.is_some()
        })
        .collect::<Vec<_>>();
    qicut_apply_caption_rules(&mut style, state_rules, cue_style.font_size_px);
    style
}

fn qicut_apply_caption_rules(
    style: &mut QiCutCaptionStyle,
    mut rules: Vec<&QiCutCaptionRule>,
    base_font_size: u32,
) {
    // Importance is resolved before specificity; the stable sort keeps source order for ties.
    rules.sort_by_key(|rule| rule.specificity);
    for rule in &rules {
        style.apply_declarations(&rule.declarations, base_font_size);
    }
    for rule in rules {
        style.apply_declarations(&rule.important_declarations, base_font_size);
    }
}

pub(super) fn qicut_caption_filter_blur_px(value: &str, base_size: u32) -> Option<f64> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    let argument = value
        .get(..5)
        .filter(|prefix| prefix.eq_ignore_ascii_case("blur("))
        .and_then(|_| value.strip_suffix(')'))?
        .get(5..)?
        .trim();
    let (number, multiplier) = if let Some(number) = argument.strip_suffix("px") {
        (number.trim(), 1.0)
    } else if let Some(number) = argument.strip_suffix("em") {
        (number.trim(), f64::from(base_size))
    } else if argument == "0" {
        ("0", 1.0)
    } else {
        return None;
    };
    let blur = number.parse::<f64>().ok()? * multiplier;
    (blur.is_finite() && (0.0..=64.0).contains(&blur)).then_some(blur)
}

fn qicut_caption_rules(styles: &[String]) -> Vec<QiCutCaptionRule> {
    let mut rules = Vec::new();
    for stylesheet in styles {
        let cleaned = qicut_strip_css_comments(stylesheet);
        let bytes = cleaned.as_bytes();
        let mut cursor = 0;
        while cursor < bytes.len() {
            let Some(open_relative) = cleaned[cursor..].find('{') else {
                break;
            };
            let open = cursor + open_relative;
            let selector_text = cleaned[cursor..open].trim();
            let mut depth = 1_u32;
            let mut end = open + 1;
            while end < bytes.len() && depth > 0 {
                match bytes[end] {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                end += 1;
            }
            if depth != 0 {
                break;
            }
            let declaration_text = &cleaned[open + 1..end - 1];
            let (declarations, important_declarations) =
                qicut_css_rule_declarations(declaration_text);
            for selector in qicut_split_css_selectors(selector_text) {
                if let Some(selector) = qicut_parse_caption_selector(&selector)
                    && (!declarations.is_empty() || !important_declarations.is_empty())
                {
                    let specificity = qicut_selector_specificity(&selector);
                    rules.push(QiCutCaptionRule {
                        selector,
                        specificity,
                        declarations: declarations.clone(),
                        important_declarations: important_declarations.clone(),
                    });
                }
            }
            cursor = end;
        }
    }
    rules
}

fn qicut_split_css_selectors(input: &str) -> Vec<String> {
    let mut selectors = Vec::new();
    let mut start = 0;
    let mut depth = 0_i32;
    let mut quote = None;
    for (index, character) in input.char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                selectors.push(input[start..index].trim().to_owned());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    selectors.push(input[start..].trim().to_owned());
    selectors
}

fn qicut_parse_caption_selector(input: &str) -> Option<QiCutCaptionSelector> {
    let selector = input.trim().strip_prefix("::cue")?.trim();
    if selector.is_empty() {
        return Some(QiCutCaptionSelector::default());
    }
    let selector = selector.strip_prefix('(')?.strip_suffix(')')?.trim();
    let (selector, state) = selector
        .rsplit_once(':')
        .map_or((selector, None), |(body, pseudo)| {
            let state = match pseudo.trim() {
                "past" => Some(QiCutCaptionPseudoState::Past),
                "future" => Some(QiCutCaptionPseudoState::Future),
                "current" => Some(QiCutCaptionPseudoState::Current),
                _ => None,
            };
            if state.is_some() {
                (body.trim(), state)
            } else {
                (selector, None)
            }
        });
    let mut parsed = QiCutCaptionSelector {
        state,
        ..QiCutCaptionSelector::default()
    };
    if let Some(id) = selector.strip_prefix('#') {
        if qicut_css_identifier(id) {
            parsed.cue_id = Some(id.to_owned());
            return Some(parsed);
        }
        return None;
    }
    if let Some(language) = selector
        .strip_prefix("lang(")
        .and_then(|language| language.strip_suffix(')'))
    {
        return Some(QiCutCaptionSelector {
            language: Some(language.trim().to_owned()),
            state,
            ..QiCutCaptionSelector::default()
        });
    }
    let (tag, remainder) = selector.find(['.', '[']).map_or((selector, ""), |index| {
        (&selector[..index], &selector[index..])
    });
    if !tag.is_empty() {
        parsed.tag = Some(tag.to_ascii_lowercase());
    }
    let mut rest = remainder;
    if let Some(after_class) = rest.strip_prefix('.') {
        let end = after_class.find('[').unwrap_or(after_class.len());
        let class = &after_class[..end];
        if qicut_css_identifier(class) {
            parsed.class = Some(class.to_owned());
        }
        rest = &after_class[end..];
    }
    if let Some(attribute) = rest.strip_prefix("[voice=") {
        let value = attribute.strip_suffix(']')?.trim();
        parsed.voice = Some(qicut_strip_css_quotes(value).to_owned());
        rest = "";
    }
    if rest.is_empty()
        && (parsed.tag.is_some()
            || parsed.class.is_some()
            || parsed.voice.is_some()
            || selector.is_empty())
    {
        Some(parsed)
    } else {
        None
    }
}

fn qicut_css_declarations(input: &str) -> Vec<(String, String)> {
    qicut_css_rule_declarations(input).0
}

fn qicut_css_rule_declarations(input: &str) -> QiCutCaptionCascadeDeclarations {
    let mut declarations = Vec::new();
    let mut important_declarations = Vec::new();
    for declaration in qicut_split_css_tokens(input, ';') {
        let Some((property, raw_value)) = declaration.split_once(':') else {
            continue;
        };
        let property = property.trim().to_ascii_lowercase();
        let raw_value = raw_value.trim();
        let important_suffix = "!important";
        let is_important = raw_value
            .len()
            .checked_sub(important_suffix.len())
            .and_then(|suffix_start| raw_value.get(suffix_start..))
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(important_suffix));
        let value = if is_important {
            raw_value[..raw_value.len() - important_suffix.len()].trim()
        } else {
            raw_value
        };
        if !property.is_empty() && !value.is_empty() && value.len() <= 1_024 {
            let parsed = (property, value.to_owned());
            if is_important {
                important_declarations.push(parsed);
            } else {
                declarations.push(parsed);
            }
        }
    }
    (declarations, important_declarations)
}

fn qicut_split_css_tokens(input: &str, separator: char) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut depth = 0_i32;
    let mut quote = None;
    for (index, character) in input.char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth += 1,
            ')' => depth -= 1,
            found if found == separator && depth == 0 => {
                tokens.push(input[start..index].trim().to_owned());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    tokens.push(input[start..].trim().to_owned());
    tokens
}

fn qicut_strip_css_comments(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("/*") {
        output.push_str(&rest[..start]);
        let after_start = &rest[start + 2..];
        let Some(end) = after_start.find("*/") else {
            return output;
        };
        rest = &after_start[end + 2..];
    }
    output.push_str(rest);
    output
}

fn qicut_css_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn qicut_selector_specificity(selector: &QiCutCaptionSelector) -> (u8, u8, u8) {
    let id = u8::from(selector.cue_id.is_some());
    let class = u8::from(selector.class.is_some())
        + u8::from(selector.voice.is_some())
        + u8::from(selector.language.is_some())
        + u8::from(selector.state.is_some());
    let tag = u8::from(selector.tag.is_some());
    (id, class, tag.saturating_add(1))
}

fn qicut_strip_css_quotes(value: &str) -> &str {
    value
        .strip_prefix('\'')
        .and_then(|value| value.strip_suffix('\''))
        .or_else(|| {
            value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
        })
        .unwrap_or(value)
}

fn qicut_apply_font_shorthand(style: &mut QiCutCaptionStyle, value: &str, base_size: u32) {
    let Some(font) = qicut_caption_animation::qicut_caption_animation_font_shorthand(value) else {
        return;
    };
    let Some(font_size_px) = qicut_css_font_size_for_canvas(
        &font.font_size_css,
        base_size,
        style.canvas_width_px,
        style.canvas_height_px,
    ) else {
        return;
    };
    style.font_family = font.font_family;
    style.font_size_px = font_size_px;
    style.font_stretch_percent = font.font_stretch_percent.round() as u8;
    style.italic = font.italic;
    style.small_caps = font.small_caps;
    style.bold = font.font_weight >= 600;
    style.line_height_css = font
        .line_height_css
        .filter(|line_height| !line_height.eq_ignore_ascii_case("normal"))
        .filter(|line_height| qicut_css_line_height_px(line_height, font_size_px).is_some());
}

fn qicut_css_font_family(value: &str) -> Option<String> {
    let family = qicut_strip_css_quotes(value.split(',').next()?.trim()).trim();
    if family.is_empty()
        || family.len() > 80
        || family
            .chars()
            .any(|character| !(character.is_alphanumeric() || matches!(character, ' ' | '-' | '_')))
    {
        return None;
    }
    Some(family.to_owned())
}

fn qicut_ass_field(value: &str) -> String {
    value
        .chars()
        .filter(|character| {
            character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '_')
        })
        .collect()
}

fn qicut_css_font_size(value: &str, base_size: u32) -> Option<u32> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(multiplier) = qicut_css_font_size_keyword_multiplier(&value) {
        let size = f64::from(base_size) * multiplier;
        return (size.is_finite() && (6.0..=400.0).contains(&size)).then_some(size.round() as u32);
    }
    let (number, multiplier) = if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("pt") {
        (number, 96.0 / 72.0)
    } else if let Some(number) = value.strip_suffix("em") {
        (number, f64::from(base_size))
    } else {
        (value.strip_suffix('%')?, f64::from(base_size) / 100.0)
    };
    let size = number.parse::<f64>().ok()? * multiplier;
    (size.is_finite() && (6.0..=400.0).contains(&size)).then_some(size.round() as u32)
}

pub(super) fn qicut_css_font_size_keyword_multiplier(value: &str) -> Option<f64> {
    match value.trim().to_ascii_lowercase().as_str() {
        "xx-small" => Some(3.0 / 5.0),
        "x-small" => Some(3.0 / 4.0),
        "small" => Some(8.0 / 9.0),
        "medium" => Some(1.0),
        "large" => Some(6.0 / 5.0),
        "x-large" => Some(3.0 / 2.0),
        "xx-large" => Some(2.0),
        "xxx-large" => Some(3.0),
        "smaller" => Some(8.0 / 9.0),
        "larger" => Some(6.0 / 5.0),
        _ => None,
    }
}

pub(super) fn qicut_css_font_size_for_canvas(
    value: &str,
    base_size: u32,
    canvas_width_px: u32,
    canvas_height_px: u32,
) -> Option<u32> {
    let lower = value.trim().to_ascii_lowercase();
    let canvas_short_edge_px = canvas_width_px.min(canvas_height_px);
    let canvas_long_edge_px = canvas_width_px.max(canvas_height_px);
    let container_units = [
        ("cqmin", canvas_short_edge_px),
        ("cqmax", canvas_long_edge_px),
        ("cqw", canvas_width_px),
        ("cqh", canvas_height_px),
        ("cqi", canvas_width_px),
        ("cqb", canvas_height_px),
        ("vmin", canvas_short_edge_px),
        ("vmax", canvas_long_edge_px),
        ("vw", canvas_width_px),
        ("vh", canvas_height_px),
    ];
    let Some((number, reference_edge_px)) = container_units
        .iter()
        .find_map(|(unit, edge)| lower.strip_suffix(unit).map(|number| (number, *edge)))
    else {
        return qicut_css_font_size(value, base_size);
    };
    let size = number.parse::<f64>().ok()? * f64::from(reference_edge_px) / 100.0;
    (size.is_finite() && (6.0..=400.0).contains(&size)).then_some(size.round() as u32)
}

fn qicut_css_letter_spacing(value: &str, font_size_px: u32) -> Option<i32> {
    let value = value.trim().to_ascii_lowercase();
    if value == "normal" {
        return Some(0);
    }
    let (number, multiplier) = if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("pt") {
        (number, 96.0 / 72.0)
    } else if let Some(number) = value.strip_suffix("em") {
        (number, f64::from(font_size_px))
    } else if value.parse::<f64>().is_ok_and(|number| number == 0.0) {
        return Some(0);
    } else {
        return None;
    };
    let spacing_px = number.parse::<f64>().ok()? * multiplier;
    (spacing_px.is_finite() && (-64.0..=64.0).contains(&spacing_px))
        .then_some((spacing_px * 100.0).round() as i32)
}

fn qicut_parse_caption_static_shadows(
    value: &str,
    font_size_px: u32,
) -> Option<Vec<QiCutCaptionStaticShadow>> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }

    let mut layers = Vec::new();
    let mut depth = 0_u32;
    let mut start = 0_usize;
    for (index, character) in value.char_indices() {
        match character {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                layers.push(value[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    layers.push(value[start..].trim());
    if layers.is_empty() || layers.len() > QICUT_CAPTION_MAX_TEXT_SHADOW_LAYERS {
        return None;
    }

    layers
        .into_iter()
        .map(|layer| qicut_parse_caption_static_shadow_layer(layer, font_size_px))
        .collect()
}

fn qicut_parse_caption_static_shadow_layer(
    layer: &str,
    font_size_px: u32,
) -> Option<QiCutCaptionStaticShadow> {
    let parts = qicut_caption_css_top_level_words(layer);
    let color_index = parts
        .iter()
        .position(|part| qicut_parse_css_color(part).is_some())?;
    let color = qicut_parse_css_color(parts[color_index])?;
    let lengths = parts
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != color_index)
        .filter_map(|(_, part)| qicut_caption_shadow_length_px(part, font_size_px))
        .collect::<Vec<_>>();
    if lengths.len() < 2 {
        return None;
    }
    let blur_px = lengths.get(2).copied().unwrap_or_default();
    if blur_px < 0.0 {
        return None;
    }
    Some(QiCutCaptionStaticShadow {
        blur_px: blur_px.round().clamp(0.0, 8.0) as u8,
        offset_x_px: lengths[0].round().clamp(-8.0, 8.0) as i8,
        offset_y_px: lengths[1].round().clamp(-8.0, 8.0) as i8,
        color,
    })
}

fn qicut_caption_css_top_level_words(value: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut depth = 0_u32;
    let mut start = None;
    for (index, character) in value.char_indices() {
        if character.is_ascii_whitespace() && depth == 0 {
            if let Some(word_start) = start.take() {
                words.push(&value[word_start..index]);
            }
            continue;
        }
        if start.is_none() {
            start = Some(index);
        }
        match character {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if let Some(word_start) = start {
        words.push(&value[word_start..]);
    }
    words
}

fn qicut_caption_shadow_length_px(value: &str, font_size_px: u32) -> Option<f64> {
    if value == "0" {
        return Some(0.0);
    }
    let value = value.to_ascii_lowercase();
    let (number, multiplier) = if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("em") {
        (number, f64::from(font_size_px))
    } else {
        (value.strip_suffix("pt")?, 96.0 / 72.0)
    };
    let number = number.parse::<f64>().ok()? * multiplier;
    number.is_finite().then_some(number)
}

fn qicut_caption_padding_length_is_supported(value: &str) -> bool {
    if value == "0" {
        return true;
    }
    let value = value.to_ascii_lowercase();
    let number = value
        .strip_suffix("px")
        .or_else(|| value.strip_suffix("em"))
        .or_else(|| value.strip_suffix("pt"));
    number
        .and_then(|number| number.trim().parse::<f64>().ok())
        .is_some_and(|number| number.is_finite() && number >= 0.0)
}

fn qicut_caption_background_padding_px(value: &str, font_size_px: u32) -> Option<f64> {
    let padding = qicut_caption_shadow_length_px(value, font_size_px)?;
    (padding.is_finite() && (0.0..=f64::from(font_size_px) * 2.0).contains(&padding))
        .then_some(padding)
}

fn qicut_caption_background_radius_px(value: &str, font_size_px: u32) -> Option<f64> {
    let radius = qicut_caption_shadow_length_px(value, font_size_px)?;
    (radius.is_finite() && (0.0..=f64::from(font_size_px) * 1.5).contains(&radius))
        .then_some(radius)
}

fn qicut_caption_parse_text_stroke(
    value: &str,
    font_size_px: u32,
) -> Option<(u8, QiCutCaptionColor)> {
    let parts = qicut_caption_css_top_level_words(value.trim());
    let color_index = parts
        .iter()
        .position(|part| qicut_parse_css_color(part).is_some())?;
    let color = qicut_parse_css_color(parts[color_index])?;
    let width_px = parts
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != color_index)
        .find_map(|(_, part)| qicut_caption_shadow_length_px(part, font_size_px))?;
    (width_px.is_finite() && (0.0..=16.0).contains(&width_px))
        .then_some((width_px.round() as u8, color))
}

fn qicut_parse_css_color(value: &str) -> Option<QiCutCaptionColor> {
    let value = value.trim().to_ascii_lowercase();
    let named = match value.as_str() {
        "white" => Some((255, 255, 255, 255)),
        "black" => Some((0, 0, 0, 255)),
        "red" => Some((255, 0, 0, 255)),
        "green" => Some((0, 128, 0, 255)),
        "blue" => Some((0, 0, 255, 255)),
        "yellow" => Some((255, 255, 0, 255)),
        "cyan" | "aqua" => Some((0, 255, 255, 255)),
        "magenta" | "fuchsia" => Some((255, 0, 255, 255)),
        "lime" => Some((0, 255, 0, 255)),
        "gray" | "grey" => Some((128, 128, 128, 255)),
        "silver" => Some((192, 192, 192, 255)),
        "navy" => Some((0, 0, 128, 255)),
        "orange" => Some((255, 165, 0, 255)),
        "purple" => Some((128, 0, 128, 255)),
        "transparent" => Some((0, 0, 0, 0)),
        _ => None,
    };
    if let Some((red, green, blue, alpha)) = named {
        return Some(QiCutCaptionColor {
            red,
            green,
            blue,
            alpha,
        });
    }
    if let Some(hex) = value.strip_prefix('#') {
        let byte = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).ok();
        return match hex.len() {
            3 => Some(QiCutCaptionColor {
                red: u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?,
                green: u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?,
                blue: u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?,
                alpha: 255,
            }),
            4 => Some(QiCutCaptionColor {
                red: u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?,
                green: u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?,
                blue: u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?,
                alpha: u8::from_str_radix(&hex[3..4].repeat(2), 16).ok()?,
            }),
            6 => Some(QiCutCaptionColor {
                red: byte(0)?,
                green: byte(2)?,
                blue: byte(4)?,
                alpha: 255,
            }),
            8 => Some(QiCutCaptionColor {
                red: byte(0)?,
                green: byte(2)?,
                blue: byte(4)?,
                alpha: byte(6)?,
            }),
            _ => None,
        };
    }
    let (function, values) = value.split_once('(')?;
    if !matches!(function, "rgb" | "rgba") {
        return None;
    }
    let parts = values
        .trim_end_matches(')')
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>();
    if parts.len() < 3 {
        return None;
    }
    let parse_channel = |value: &str| {
        if let Some(percent) = value.strip_suffix('%') {
            percent
                .parse::<f64>()
                .ok()
                .filter(|number| number.is_finite() && (0.0..=100.0).contains(number))
                .map(|number| (number * 2.55).round() as u8)
        } else {
            value.parse::<u8>().ok()
        }
    };
    let alpha = parts.get(3).map_or(Some(255), |value| {
        let alpha = value.parse::<f64>().ok()?;
        (alpha.is_finite() && (0.0..=1.0).contains(&alpha)).then_some((alpha * 255.0).round() as u8)
    })?;
    Some(QiCutCaptionColor {
        red: parse_channel(parts[0])?,
        green: parse_channel(parts[1])?,
        blue: parse_channel(parts[2])?,
        alpha,
    })
}

fn qicut_caption_text_runs(text: &str) -> Result<Vec<QiCutCaptionTextRun>, String> {
    if text.len() > QICUT_CAPTION_MAX_ASS_BYTES {
        return Err(format!(
            "caption text exceeds the {QICUT_CAPTION_MAX_ASS_BYTES} byte parsing limit"
        ));
    }
    let mut runs = Vec::new();
    let mut spans = Vec::<QiCutCaptionTextSpan>::new();
    let mut timestamp_us = None;
    let mut cursor = 0;
    while cursor < text.len() {
        let Some(relative_open) = text[cursor..].find('<') else {
            qicut_push_caption_text_run(&mut runs, &text[cursor..], timestamp_us, &spans)?;
            break;
        };
        let open = cursor + relative_open;
        qicut_push_caption_text_run(&mut runs, &text[cursor..open], timestamp_us, &spans)?;
        let Some(relative_close) = text[open..].find('>') else {
            qicut_push_caption_text_run(&mut runs, &text[open..], timestamp_us, &spans)?;
            break;
        };
        let close = open + relative_close;
        let tag_text = text[open + 1..close].trim();
        cursor = close + 1;
        if let Some(parsed_timestamp) = qicut_parse_vtt_timestamp(tag_text) {
            timestamp_us = Some(parsed_timestamp);
            continue;
        }
        if let Some(closing_tag) = tag_text.strip_prefix('/') {
            let closing_tag = closing_tag.trim().to_ascii_lowercase();
            if let Some(index) = spans.iter().rposition(|span| span.tag == closing_tag) {
                spans.truncate(index);
            }
            continue;
        }
        if tag_text.eq_ignore_ascii_case("br") || tag_text.eq_ignore_ascii_case("br/") {
            qicut_push_caption_text_run(&mut runs, "\n", timestamp_us, &spans)?;
            continue;
        }
        let Some((tag, classes, annotation)) = qicut_vtt_tag_parts(tag_text) else {
            continue;
        };
        if spans.len() >= 128 {
            return Err("caption markup exceeds the 128 nested span limit".to_owned());
        }
        spans.push(QiCutCaptionTextSpan {
            tag,
            classes,
            annotation,
        });
    }
    Ok(runs)
}

fn qicut_push_caption_text_run(
    runs: &mut Vec<QiCutCaptionTextRun>,
    text: &str,
    timestamp_us: Option<u64>,
    spans: &[QiCutCaptionTextSpan],
) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    if runs.len() >= QICUT_CAPTION_MAX_TEXT_RUNS {
        return Err(format!(
            "caption exceeds the {QICUT_CAPTION_MAX_TEXT_RUNS} text-run parsing limit"
        ));
    }
    runs.push(QiCutCaptionTextRun {
        text: text.to_owned(),
        timestamp_us,
        spans: spans.to_vec(),
    });
    Ok(())
}

fn qicut_parse_vtt_timestamp(value: &str) -> Option<u64> {
    let mut parts = value.split(':').collect::<Vec<_>>();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let seconds_part = parts.pop()?;
    let (seconds, fraction) = seconds_part.split_once('.')?;
    if fraction.is_empty()
        || fraction.len() > 3
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        || !seconds.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let seconds = seconds.parse::<u64>().ok()?;
    if seconds >= 60 {
        return None;
    }
    let millis = match fraction.len() {
        1 => fraction.parse::<u64>().ok()?.checked_mul(100)?,
        2 => fraction.parse::<u64>().ok()?.checked_mul(10)?,
        3 => fraction.parse::<u64>().ok()?,
        _ => return None,
    };
    let (hours, minutes) = if parts.len() == 2 {
        let hours = parts[0].parse::<u64>().ok()?;
        let minutes = parts[1].parse::<u64>().ok()?;
        if minutes >= 60 {
            return None;
        }
        (hours, minutes)
    } else {
        let minutes = parts[0].parse::<u64>().ok()?;
        if minutes >= 60 {
            return None;
        }
        (0, minutes)
    };
    if parts
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    hours
        .checked_mul(3_600_000_000)?
        .checked_add(minutes.checked_mul(60_000_000)?)?
        .checked_add(seconds.checked_mul(1_000_000)?)?
        .checked_add(millis.checked_mul(1_000)?)
}

fn qicut_caption_pseudo_state_matches(
    expected: QiCutCaptionPseudoState,
    active_state: Option<QiCutCaptionPseudoState>,
    is_current: bool,
) -> bool {
    match expected {
        QiCutCaptionPseudoState::Past => active_state == Some(QiCutCaptionPseudoState::Past),
        QiCutCaptionPseudoState::Future => active_state == Some(QiCutCaptionPseudoState::Future),
        QiCutCaptionPseudoState::Current => is_current,
    }
}

fn qicut_append_vtt_text_run(
    run: &QiCutCaptionTextRun,
    context: &QiCutCaptionRunContext<'_>,
    output: &mut String,
) -> Result<bool, String> {
    let active_state = context.has_timed_text.then(|| {
        if run.timestamp_us.unwrap_or(context.cue.start_us) <= context.sample_us {
            QiCutCaptionPseudoState::Past
        } else {
            QiCutCaptionPseudoState::Future
        }
    });
    let is_current = context.has_timed_text
        && context.current_timestamp_us.map_or_else(
            || context.current_preamble_active && run.timestamp_us.is_none(),
            |timestamp_us| run.timestamp_us.unwrap_or(context.cue.start_us) == timestamp_us,
        );
    let mut style = context.cue_style.clone();
    let root_rules = context
        .rules
        .iter()
        .filter(|rule| {
            rule.selector.is_root_selector()
                && rule.selector.state.is_some()
                && rule.selector.matches_cue(context.cue_id)
                && rule.selector.state.is_some_and(|expected| {
                    qicut_caption_pseudo_state_matches(expected, active_state, is_current)
                })
        })
        .collect::<Vec<_>>();
    qicut_apply_caption_rules(&mut style, root_rules, context.cue_style.font_size_px);
    let animation_base_style = style.clone();
    let (animations, word_scoped) = match active_state {
        Some(QiCutCaptionPseudoState::Past) if context.past_animation_is_word_scoped => {
            (context.past_animations, true)
        }
        Some(QiCutCaptionPseudoState::Future) if context.future_animation_is_word_scoped => {
            (context.future_animations, true)
        }
        _ => (context.animations, false),
    };
    let animation_base_style = if word_scoped {
        &animation_base_style
    } else {
        context.cue_style
    };
    let animation_elapsed_us = if word_scoped {
        context
            .sample_us
            .saturating_sub(run.timestamp_us.unwrap_or(context.cue.start_us))
    } else {
        context.sample_us.saturating_sub(context.cue.start_us)
    };
    for span in &run.spans {
        match span.tag.as_str() {
            "b" => style.bold = true,
            "i" => style.italic = true,
            "u" => style.underline = true,
            _ => {}
        }
        let span_rules = context
            .rules
            .iter()
            .filter(|rule| {
                rule.selector.matches_cue(context.cue_id)
                    && !rule.selector.is_root_selector()
                    && rule.selector.state.is_none_or(|expected| {
                        qicut_caption_pseudo_state_matches(expected, active_state, is_current)
                    })
                    && rule.selector.matches_span(
                        &span.tag,
                        &span.classes,
                        &span.annotation,
                        active_state,
                        is_current,
                    )
            })
            .collect::<Vec<_>>();
        qicut_apply_caption_rules(&mut style, span_rules, context.cue_style.font_size_px);
    }
    let selected_shadow = context
        .shadow_layer_index
        .and_then(|shadow_index| style.shadows.get(shadow_index).copied());
    let mut animation_style = style.clone();
    if context.shadow_layer_index.is_some() {
        style.shadows.clear();
        if let Some(shadow) = selected_shadow {
            style.shadows.push(shadow);
        }
        style.background = None;
        style.background_box_may_be_used = false;
        animation_style = style.clone();
    } else if context.shadow_style_name.is_some() {
        style.shadows.clear();
    }
    let important_animation_properties = qicut_caption_important_animation_properties(
        context.rules,
        context.cue_id,
        &run.spans,
        active_state,
        is_current,
        &style,
    );
    let has_animated_shadow = context.shadow_layer_index.is_some_and(|shadow_index| {
        !important_animation_properties.text_shadow
            && animations.iter().any(|animation| {
                animation.animate_text_shadow && shadow_index < animation.text_shadow_layer_count
            })
    });
    let has_shadow = selected_shadow.is_some() || has_animated_shadow;
    let mut animated_text_transform = None;
    let animation_tags = qicut_caption_animation_tags(
        &animation_style,
        animation_base_style,
        animations,
        animation_elapsed_us,
        important_animation_properties,
        context.shadow_layer_index.map_or_else(
            || {
                if context.shadow_style_name.is_some() {
                    QiCutCaptionAnimationShadowTarget::SplitMain
                } else {
                    QiCutCaptionAnimationShadowTarget::Main
                }
            },
            QiCutCaptionAnimationShadowTarget::Layer,
        ),
        &mut animated_text_transform,
    );
    let run_style_name = if context.shadow_layer_index.is_some() {
        context.shadow_style_name.unwrap_or(context.cue_style_name)
    } else {
        context.cue_style_name
    };
    let shadow_only_tags = context
        .shadow_layer_index
        .map_or_else(String::new, |_| style.ass_shadow_only_override());
    output.push_str(&format!(
        "{{\\r{}{}{}}}",
        run_style_name,
        style.ass_override(),
        animation_tags
    ));
    qicut_ass_escape_text(
        &run.text,
        animated_text_transform.unwrap_or(style.text_transform),
        output,
    )?;
    if !shadow_only_tags.is_empty() {
        let insertion = output
            .rfind('}')
            .ok_or_else(|| "caption override tag was not closed".to_owned())?;
        output.insert_str(insertion, &shadow_only_tags);
    }
    Ok(has_shadow)
}

fn qicut_vtt_tag_parts(tag: &str) -> Option<(String, Vec<String>, String)> {
    let mut parts = tag.split_ascii_whitespace();
    let head = parts.next()?;
    let annotation = parts.collect::<Vec<_>>().join(" ");
    let mut head_parts = head.split('.');
    let name = head_parts.next()?.to_ascii_lowercase();
    if !matches!(
        name.as_str(),
        "b" | "i" | "u" | "c" | "v" | "lang" | "ruby" | "rt"
    ) {
        return None;
    }
    let classes = head_parts.map(str::to_owned).collect();
    Some((name, classes, annotation))
}

fn qicut_ass_escape_text(
    input: &str,
    text_transform: QiCutCaptionTextTransform,
    output: &mut String,
) -> Result<(), String> {
    let decoded = qicut_decode_vtt_entities(input);
    for character in text_transform.apply(&decoded).chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '{' => output.push_str("\\{"),
            '}' => output.push_str("\\}"),
            '\n' | '\r' => output.push_str("\\N"),
            _ => output.push(character),
        }
        if output.len() > QICUT_CAPTION_MAX_ASS_BYTES {
            return Err(format!(
                "caption payload exceeds the {QICUT_CAPTION_MAX_ASS_BYTES} byte ASS limit"
            ));
        }
    }
    Ok(())
}

fn qicut_decode_vtt_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&lrm;", "‎")
        .replace("&rlm;", "‏")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn qicut_ass_placement(
    cue: &QiCutCaptionCue,
    canvas_size: (u32, u32),
    style: &QiCutCaptionStyle,
    track_index: usize,
    regions: &HashMap<String, QiCutCaptionRegion>,
    scroll_rows: Option<(u32, u32, bool)>,
    animated_transform_translation: (f64, f64),
) -> QiCutCaptionPlacement {
    let (canvas_width, canvas_height) = canvas_size;
    let translation_x = f64::from(style.static_transform_translate_x_hundredths_px) / 100.0
        + animated_transform_translation.0;
    let translation_y = f64::from(style.static_transform_translate_y_hundredths_px) / 100.0
        + animated_transform_translation.1;
    let settings = cue
        .settings
        .split_ascii_whitespace()
        .filter_map(|setting| setting.split_once(':'))
        .collect::<HashMap<_, _>>();
    if let Some(region) = settings.get("region").and_then(|id| regions.get(*id)) {
        let region_width = f64::from(canvas_width) * region.width_percent / 100.0;
        let region_height =
            f64::from(region.lines) * f64::from(style.font_size_px.saturating_add(8));
        let viewport_x = f64::from(canvas_width) * region.viewport_anchor_x / 100.0;
        let viewport_y = f64::from(canvas_height) * region.viewport_anchor_y / 100.0;
        let region_left = viewport_x - region_width * region.region_anchor_x / 100.0;
        let region_right = region_left + region_width;
        let top = viewport_y - region_height * region.region_anchor_y / 100.0;
        let right = region_right.clamp(0.0, f64::from(canvas_width));
        let bottom = (top + region_height).clamp(0.0, f64::from(canvas_height));
        let left = region_left.clamp(0.0, f64::from(canvas_width));
        let top = top.clamp(0.0, f64::from(canvas_height));
        let cue_text_align = settings
            .get("align")
            .and_then(|value| QiCutCaptionTextAlign::parse_css(value))
            .unwrap_or(QiCutCaptionTextAlign::Center);
        let text_align = style.text_align.unwrap_or(cue_text_align);
        let horizontal = text_align.ass_horizontal_alignment();
        let vertical = if region.scroll_up {
            0
        } else if region.region_anchor_y <= 0.0 {
            6
        } else if region.region_anchor_y >= 100.0 {
            0
        } else {
            3
        };
        let position_tag = if region.scroll_up {
            let line_height = f64::from(style.font_size_px.saturating_add(8));
            let region_top = viewport_y - region_height * region.region_anchor_y / 100.0;
            let region_bottom = region_top + region_height;
            let (rows, previous_rows, animate) = scroll_rows.unwrap_or_default();
            let position_y = (region_bottom - f64::from(rows) * line_height)
                .clamp(region_top, region_bottom)
                + translation_y;
            let position_y = position_y.round() as i32;
            let previous_y = (region_bottom - f64::from(previous_rows) * line_height)
                .clamp(region_top, region_bottom)
                + translation_y;
            let previous_y = previous_y.round() as i32;
            let position_x =
                (text_align.anchor_x(region_left, region_right) + translation_x).round() as i32;
            if animate && previous_y != position_y {
                format!("\\move({position_x},{previous_y},{position_x},{position_y},0,180)")
            } else {
                format!("\\pos({position_x},{position_y})")
            }
        } else {
            let position_x =
                (text_align.anchor_x(region_left, region_right) + translation_x).round() as i32;
            let position_y = (viewport_y + translation_y).round() as i32;
            format!("\\pos({position_x},{position_y})")
        };
        return QiCutCaptionPlacement {
            override_tags: format!(
                "{{\\an{}{position_tag}\\clip({},{},{},{})\\scaps{}\\q{}}}",
                vertical + horizontal,
                left.round() as u32,
                top.round() as u32,
                right.round() as u32,
                bottom.round() as u32,
                i32::from(style.small_caps),
                style.wrap_mode,
            ),
            margin_left: left.round() as u32,
            margin_right: (f64::from(canvas_width) - right).max(0.0).round() as u32,
            position: None,
        };
    }
    let cue_text_align = settings
        .get("align")
        .and_then(|value| QiCutCaptionTextAlign::parse_css(value))
        .unwrap_or(QiCutCaptionTextAlign::Center);
    let horizontal = settings
        .get("position")
        .and_then(|position| position.split(',').next())
        .and_then(qicut_percentage)
        .unwrap_or(match cue_text_align {
            QiCutCaptionTextAlign::Left => 0.0,
            QiCutCaptionTextAlign::Center => 50.0,
            QiCutCaptionTextAlign::Right => 100.0,
        });
    let vertical = settings
        .get("line")
        .and_then(|line| line.split(',').next())
        .and_then(|line| {
            let anchor = settings
                .get("line")
                .and_then(|line| line.split_once(',').map(|(_, anchor)| anchor));
            if let Some(percent) = qicut_percentage(line) {
                Some((
                    percent,
                    match anchor.unwrap_or("start") {
                        "end" => 0,
                        "center" => 3,
                        _ => 6,
                    },
                ))
            } else {
                let line = line.parse::<i32>().ok()?;
                let line_height = style.font_size_px.saturating_add(8) as f64;
                if line < 0 {
                    Some((
                        100.0 + f64::from(line) * line_height * 100.0 / f64::from(canvas_height),
                        0,
                    ))
                } else {
                    Some((
                        f64::from(line + 1) * line_height * 100.0 / f64::from(canvas_height),
                        6,
                    ))
                }
            }
        })
        .unwrap_or(((92.0 - (track_index as f64 * 6.0)).max(35.0), 0));
    let position_alignment = settings
        .get("position")
        .and_then(|position| position.split_once(',').map(|(_, align)| align))
        .unwrap_or(match cue_text_align {
            QiCutCaptionTextAlign::Left => "line-left",
            QiCutCaptionTextAlign::Center => "center",
            QiCutCaptionTextAlign::Right => "line-right",
        });
    let text_align = style.text_align.unwrap_or(cue_text_align);
    let vertical_anchor = vertical.1;
    let alignment = vertical_anchor + text_align.ass_horizontal_alignment();
    let position_x = horizontal.clamp(0.0, 100.0) * f64::from(canvas_width) / 100.0;
    let y = vertical.0.clamp(0.0, 100.0) * f64::from(canvas_height) / 100.0;
    let available_width = settings
        .get("size")
        .and_then(|size| qicut_percentage(size))
        .filter(|size| *size > 0.0 && *size <= 100.0)
        .map_or(f64::from(canvas_width), |size| {
            f64::from(canvas_width) * size / 100.0
        });
    let box_left = match position_alignment {
        "start" | "line-left" | "left" => position_x,
        "end" | "line-right" | "right" => position_x - available_width,
        _ => position_x - available_width / 2.0,
    };
    let box_left = box_left.clamp(0.0, f64::from(canvas_width) - available_width);
    let box_right = (box_left + available_width).min(f64::from(canvas_width));
    let x = (text_align.anchor_x(box_left, box_right) + translation_x).round() as i32;
    let y = (y + translation_y).round() as i32;
    QiCutCaptionPlacement {
        override_tags: format!(
            "{{\\an{alignment}\\pos({x},{y})\\scaps{}\\q{}}}",
            i32::from(style.small_caps),
            style.wrap_mode,
        ),
        margin_left: box_left.round() as u32,
        margin_right: (f64::from(canvas_width) - box_right).round() as u32,
        position: Some((x.max(0) as u32, y.max(0) as u32, alignment)),
    }
}

fn qicut_ass_placement_with_clip(placement_tags: &str, clip_path: &str) -> String {
    qicut_ass_append_override_tags(placement_tags, &format!("\\clip(1,{clip_path})"))
}

fn qicut_ass_append_override_tags(placement_tags: &str, additional_tags: &str) -> String {
    placement_tags.strip_suffix('}').map_or_else(
        || placement_tags.to_owned(),
        |tags| format!("{tags}{additional_tags}}}"),
    )
}

fn qicut_caption_rounded_box_clip(
    text: &str,
    style: &QiCutCaptionStyle,
    placement: &QiCutCaptionPlacement,
    canvas_width: u32,
) -> Option<String> {
    let (anchor_x, anchor_y, alignment) = placement.position?;
    let radius = style
        .background_radius_css
        .as_deref()
        .and_then(|radius| qicut_caption_background_radius_px(radius, style.font_size_px))?
        .max(0.0);
    if radius <= 0.0 || text.is_empty() {
        return None;
    }
    if !qicut_caption_lines_fit_without_wrapping(&[text], placement, canvas_width, style) {
        return None;
    }
    let displayed = style.text_transform.apply(&qicut_decode_vtt_entities(text));
    let font_style = if style.italic {
        super::QiCutFontStyle::Italic
    } else {
        super::QiCutFontStyle::Normal
    };
    let text_width = super::qicut_text_font_metrics(
        &style.font_family,
        &displayed,
        f64::from(style.font_size_px),
        f64::from(style.letter_spacing_hundredths_px) / 100.0,
        f64::from(style.outline_px),
        if style.bold { 700.0 } else { 400.0 },
        font_style,
        None,
    )?
    .measure(&displayed)
        * f64::from(style.font_stretch_percent)
        / 100.0;
    let horizontal_padding = style
        .background_padding_x_css
        .as_deref()
        .and_then(|padding| qicut_caption_background_padding_px(padding, style.font_size_px))
        .unwrap_or_default();
    let vertical_padding = style
        .background_padding_y_css
        .as_deref()
        .and_then(|padding| qicut_caption_background_padding_px(padding, style.font_size_px))
        .unwrap_or_default();
    let width = text_width + horizontal_padding * 2.0 + 2.0;
    let height = f64::from(style.font_size_px) * 1.2 + vertical_padding * 2.0 + 2.0;
    let available_width = f64::from(
        canvas_width.saturating_sub(placement.margin_left.saturating_add(placement.margin_right)),
    );
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || width > available_width
        || width > f64::from(canvas_width).max(1.0) * 2.0
    {
        return None;
    }
    let horizontal_alignment = alignment % 3;
    let left = match horizontal_alignment {
        1 => f64::from(anchor_x),
        2 => f64::from(anchor_x) - width / 2.0,
        _ => f64::from(anchor_x) - width,
    };
    let top = match alignment {
        7..=9 => f64::from(anchor_y),
        4..=6 => f64::from(anchor_y) - height / 2.0,
        _ => f64::from(anchor_y) - height,
    };
    let right = left + width;
    let bottom = top + height;
    let radius = radius.min(width / 2.0).min(height / 2.0);
    let tangent = radius * 0.552_284_75;
    Some(format!(
        "m {:.2} {:.2} l {:.2} {:.2} b {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} l {:.2} {:.2} b {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} l {:.2} {:.2} b {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} l {:.2} {:.2} b {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        left + radius,
        top,
        right - radius,
        top,
        right - radius + tangent,
        top,
        right,
        top + radius - tangent,
        right,
        top + radius,
        right,
        bottom - radius,
        right,
        bottom - radius + tangent,
        right - radius + tangent,
        bottom,
        right - radius,
        bottom,
        left + radius,
        bottom,
        left + radius - tangent,
        bottom,
        left,
        bottom - radius + tangent,
        left,
        bottom - radius,
        left,
        top + radius,
        left,
        top + radius - tangent,
        left + radius - tangent,
        top,
        left + radius,
        top,
    ))
}

fn qicut_percentage(value: &str) -> Option<f64> {
    value
        .strip_suffix('%')
        .and_then(|number| number.parse::<f64>().ok())
        .filter(|number| number.is_finite())
}

pub(super) fn qicut_css_line_height_px(value: &str, font_size_px: u32) -> Option<u32> {
    let value = value.trim().to_ascii_lowercase();
    let font_size = f64::from(font_size_px);
    let pixels = if let Some(number) = value.strip_suffix("px") {
        number.trim().parse::<f64>().ok()?
    } else if let Some(number) = value.strip_suffix("em") {
        number.trim().parse::<f64>().ok()? * font_size
    } else if let Some(number) = value.strip_suffix('%') {
        number.trim().parse::<f64>().ok()? * font_size / 100.0
    } else {
        value.parse::<f64>().ok()? * font_size
    };
    (pixels.is_finite() && (font_size * 0.5..=font_size * 5.0).contains(&pixels))
        .then_some(pixels.round() as u32)
}

fn qicut_caption_explicit_line_height_px(style: &QiCutCaptionStyle) -> Option<u32> {
    style
        .line_height_css
        .as_deref()
        .and_then(|value| qicut_css_line_height_px(value, style.font_size_px))
}

fn qicut_caption_lines_fit_without_wrapping(
    lines: &[&str],
    placement: &QiCutCaptionPlacement,
    canvas_width: u32,
    style: &QiCutCaptionStyle,
) -> bool {
    let available_width =
        canvas_width.saturating_sub(placement.margin_left.saturating_add(placement.margin_right));
    let font_size = f64::from(style.font_size_px);
    lines.iter().all(|line| {
        let displayed = style.text_transform.apply(&qicut_decode_vtt_entities(line));
        let characters = displayed.chars().collect::<Vec<_>>();
        let letter_spacing = f64::from(style.letter_spacing_hundredths_px) / 100.0;
        let font_style = if style.italic {
            super::QiCutFontStyle::Italic
        } else {
            super::QiCutFontStyle::Normal
        };
        let measured_width = super::qicut_text_font_metrics(
            &style.font_family,
            &displayed,
            font_size,
            letter_spacing,
            f64::from(style.outline_px),
            if style.bold { 700.0 } else { 400.0 },
            font_style,
            None,
        )
        .map(|metrics| metrics.measure(&displayed));
        let width = measured_width.unwrap_or_else(|| {
            let advance = characters
                .iter()
                .map(|character| {
                    if matches!(
                        *character as u32,
                        0x0300..=0x036F | 0x0591..=0x05C7 | 0x064B..=0x065F
                    ) {
                        0.0
                    } else if matches!(*character as u32, 0x1F000..=0x1FAFF) {
                        font_size * 2.0
                    } else {
                        font_size
                    }
                })
                .sum::<f64>();
            let spacing = characters.len().saturating_sub(1) as f64 * letter_spacing.max(0.0);
            advance + spacing + f64::from(style.outline_px) * 2.0
        });
        width + (width * 0.05).max(1.0) <= f64::from(available_width)
    })
}

fn qicut_caption_line_placements(
    placement: &QiCutCaptionPlacement,
    line_count: usize,
    line_height_px: u32,
) -> Option<Vec<String>> {
    if line_count == 0 {
        return None;
    }
    let alignment_start = placement.override_tags.find("\\an")?.checked_add(3)?;
    let alignment = placement
        .override_tags
        .as_bytes()
        .get(alignment_start)?
        .checked_sub(b'0')?;
    if !(1..=9).contains(&alignment) {
        return None;
    }
    let position_start = placement.override_tags.find("\\pos(")?;
    let coordinates_start = position_start.checked_add("\\pos(".len())?;
    let coordinates_end =
        placement.override_tags[coordinates_start..].find(')')? + coordinates_start;
    let (x, y) = placement.override_tags[coordinates_start..coordinates_end].split_once(',')?;
    let x = x.parse::<u32>().ok()?;
    let y = y.parse::<u32>().ok()?;
    let last_index = (line_count - 1) as f64;
    let vertical_anchor = match alignment {
        1..=3 => 0_u8,
        4..=6 => 1,
        7..=9 => 2,
        _ => return None,
    };
    Some(
        (0..line_count)
            .map(|line_index| {
                let line_index = line_index as f64;
                let offset = match vertical_anchor {
                    0 => line_index - last_index,
                    1 => line_index - last_index / 2.0,
                    _ => line_index,
                } * f64::from(line_height_px);
                let line_y = (f64::from(y) + offset)
                    .round()
                    .clamp(0.0, f64::from(u32::MAX)) as u32;
                format!(
                    "{}\\pos({x},{line_y}){}",
                    &placement.override_tags[..position_start],
                    &placement.override_tags[coordinates_end + 1..],
                )
            })
            .collect(),
    )
}

fn qicut_caption_regions(regions: &[String]) -> HashMap<String, QiCutCaptionRegion> {
    let mut parsed_regions = HashMap::new();
    for block in regions {
        let mut id = None;
        let mut width_percent = 100.0;
        let mut lines = 3_u32;
        let mut scroll_up = false;
        let mut region_anchor = (0.0, 100.0);
        let mut viewport_anchor = (0.0, 100.0);
        for (name, value) in block.lines().filter_map(|line| line.split_once(':')) {
            match name.trim() {
                "id" if qicut_css_identifier(value.trim()) => {
                    id = Some(value.trim().to_owned());
                }
                "width" => {
                    width_percent = qicut_percentage(value.trim())
                        .filter(|width| *width > 0.0 && *width <= 100.0)
                        .unwrap_or(width_percent);
                }
                "lines" => {
                    lines = value
                        .trim()
                        .parse::<u32>()
                        .ok()
                        .filter(|count| (1..=20).contains(count))
                        .unwrap_or(lines);
                }
                "regionanchor" => {
                    if let Some(anchor) = qicut_region_anchor(value) {
                        region_anchor = anchor;
                    }
                }
                "viewportanchor" => {
                    if let Some(anchor) = qicut_region_anchor(value) {
                        viewport_anchor = anchor;
                    }
                }
                "scroll" => scroll_up = value.trim().eq_ignore_ascii_case("up"),
                _ => {}
            }
        }
        if let Some(id) = id {
            parsed_regions.insert(
                id,
                QiCutCaptionRegion {
                    width_percent,
                    lines,
                    scroll_up,
                    region_anchor_x: region_anchor.0,
                    region_anchor_y: region_anchor.1,
                    viewport_anchor_x: viewport_anchor.0,
                    viewport_anchor_y: viewport_anchor.1,
                },
            );
        }
    }
    parsed_regions
}

fn qicut_caption_region_id(cue: &QiCutCaptionCue) -> Option<&str> {
    cue.settings
        .split_ascii_whitespace()
        .filter_map(|setting| setting.split_once(':'))
        .find_map(|(name, value)| (name == "region").then_some(value))
}

fn qicut_caption_explicit_line_count(text: &str) -> u32 {
    let mut line_breaks = text.chars().filter(|character| *character == '\n').count();
    for (open, _) in text.match_indices('<') {
        let Some(relative_close) = text[open..].find('>') else {
            continue;
        };
        let close = open + relative_close;
        let Some(tag) = text.get(open + 1..close) else {
            continue;
        };
        if tag.trim().eq_ignore_ascii_case("br") || tag.trim().eq_ignore_ascii_case("br/") {
            line_breaks = line_breaks.saturating_add(1);
        }
    }
    u32::try_from(line_breaks.saturating_add(1)).unwrap_or(u32::MAX)
}

fn qicut_caption_region_scroll_cues(
    document: &QiCutWebVttDocument,
    regions: &HashMap<String, QiCutCaptionRegion>,
    cue_line_counts: &[u32],
) -> (
    HashMap<String, Vec<QiCutCaptionRegionScrollCue>>,
    Vec<Option<usize>>,
) {
    let mut events_by_region = HashMap::<String, Vec<QiCutCaptionRegionScrollCue>>::new();
    let mut positions_by_cue = vec![None; document.cues.len()];
    for (cue_index, cue) in document.cues.iter().enumerate() {
        if cue.end_us <= cue.start_us {
            continue;
        }
        let Some(region_id) = qicut_caption_region_id(cue) else {
            continue;
        };
        if !regions
            .get(region_id)
            .is_some_and(|region| region.scroll_up)
        {
            continue;
        }
        events_by_region
            .entry(region_id.to_owned())
            .or_default()
            .push(QiCutCaptionRegionScrollCue {
                start_us: cue.start_us,
                cue_index,
                explicit_lines: cue_line_counts.get(cue_index).copied().unwrap_or(1),
                lines_before: 0,
            });
    }
    for events in events_by_region.values_mut() {
        events.sort_by_key(|event| (event.start_us, event.cue_index));
        let mut lines_before = 0_u64;
        for (position, event) in events.iter_mut().enumerate() {
            event.lines_before = lines_before;
            lines_before = lines_before.saturating_add(u64::from(event.explicit_lines));
            if let Some(cue_position) = positions_by_cue.get_mut(event.cue_index) {
                *cue_position = Some(position);
            }
        }
    }
    (events_by_region, positions_by_cue)
}

fn qicut_caption_region_scroll_rows(
    events: &[QiCutCaptionRegionScrollCue],
    cue_position: usize,
    sample_us: u64,
    cue_end_us: u64,
) -> u32 {
    if events.get(cue_position).is_none() {
        return 0;
    }
    let last_active_start = sample_us.min(cue_end_us.saturating_sub(1));
    let end_position = events.partition_point(|event| event.start_us <= last_active_start);
    let later_start = cue_position.saturating_add(1);
    if end_position <= later_start {
        return 0;
    }
    let Some(first_later) = events.get(later_start) else {
        return 0;
    };
    let lines_before_end = events.get(end_position).map_or_else(
        || {
            events.last().map_or(first_later.lines_before, |last| {
                last.lines_before
                    .saturating_add(u64::from(last.explicit_lines))
            })
        },
        |event| event.lines_before,
    );
    u32::try_from(lines_before_end.saturating_sub(first_later.lines_before)).unwrap_or(u32::MAX)
}

fn qicut_caption_region_has_scroll_event_at(
    events: &[QiCutCaptionRegionScrollCue],
    cue_position: usize,
    sample_us: u64,
    cue_end_us: u64,
) -> bool {
    if sample_us >= cue_end_us {
        return false;
    }
    let first_at_time = events.partition_point(|event| event.start_us < sample_us);
    let end_at_time = events.partition_point(|event| event.start_us <= sample_us);
    first_at_time.max(cue_position.saturating_add(1)) < end_at_time
}

fn qicut_region_anchor(value: &str) -> Option<(f64, f64)> {
    let (x, y) = value.split_once(',')?;
    Some((qicut_percentage(x.trim())?, qicut_percentage(y.trim())?))
}

fn qicut_ass_timestamp(microseconds: u64) -> String {
    let centiseconds = microseconds.saturating_add(5_000) / 10_000;
    let hours = centiseconds / 360_000;
    let minutes = (centiseconds / 6_000) % 60;
    let seconds = (centiseconds / 100) % 60;
    let centiseconds = centiseconds % 100;
    format!("{hours}:{minutes:02}:{seconds:02}.{centiseconds:02}")
}

fn qicut_multiply_alpha(left: u8, right: u8) -> u8 {
    ((u16::from(left) * u16::from(right) + 127) / 255) as u8
}
