//! Bounded WebVTT cue animation parser and ASS transform compiler.
//! Text-shadow and outline keyframes preserve bounded layers and interpolate through ASS tags.

use std::collections::HashMap;

use super::{
    QiCutCaptionColor, QiCutCaptionPseudoState, QiCutCaptionRule, QiCutCaptionStyle,
    QiCutCaptionTextTransform, qicut_ass_field as qicut_caption_style_ass_field,
    qicut_caption_css_top_level_words as qicut_caption_style_css_top_level_words,
    qicut_caption_filter_blur_px,
    qicut_caption_parse_text_stroke as qicut_caption_style_parse_text_stroke,
    qicut_caption_shadow_length_px as qicut_caption_style_shadow_length_px,
    qicut_css_declarations as qicut_caption_style_css_declarations,
    qicut_css_font_family as qicut_caption_style_css_font_family,
    qicut_css_font_size_for_canvas as qicut_caption_style_css_font_size,
    qicut_css_font_size_keyword_multiplier as qicut_caption_style_font_size_keyword_multiplier,
    qicut_css_identifier as qicut_caption_style_css_identifier,
    qicut_css_letter_spacing as qicut_caption_style_css_letter_spacing,
    qicut_multiply_alpha as qicut_caption_style_multiply_alpha,
    qicut_parse_css_color as qicut_caption_style_parse_css_color, qicut_split_css_selectors,
    qicut_split_css_tokens as qicut_caption_style_css_split_tokens,
    qicut_strip_css_comments as qicut_caption_style_strip_css_comments,
};

const QICUT_CAPTION_MAX_KEYFRAME_STYLESHEETS: usize = 64;
const QICUT_CAPTION_MAX_KEYFRAME_STOPS: usize = 64;
const QICUT_CAPTION_MAX_ANIMATIONS: usize = 8;
const QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE: usize = 512;
const QICUT_CAPTION_ANIMATION_SAMPLES_PER_STOP: usize = 4;
const QICUT_CAPTION_MAX_STEPS: u8 = 64;
const QICUT_CAPTION_ANIMATION_ITERATION_SCALE: u64 = 1_000;
const QICUT_CAPTION_MAX_ANIMATION_ITERATION_COUNT_MILLI: u32 = 100_000;
const QICUT_CAPTION_MAX_ACTIVE_ANIMATION_US: u64 = 86_400_000_000;
const QICUT_CAPTION_MAX_ANIMATED_TEXT_SHADOW_LAYERS: usize = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutCaptionAnimationFill {
    None,
    Forwards,
    Backwards,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutCaptionAnimationDirection {
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutCaptionAnimationPlayState {
    Running,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutCaptionIterationCount {
    Finite(u32),
    Infinite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutCaptionStepPosition {
    Start,
    End,
    None,
    Both,
}

#[derive(Clone, Copy, Debug)]
enum QiCutCaptionTimingFunction {
    CubicBezier(QiCutCaptionBezier),
    Steps {
        count: u8,
        position: QiCutCaptionStepPosition,
    },
}

#[derive(Clone, Debug)]
struct QiCutCaptionAnimationSpec {
    name: Option<String>,
    duration_us: u64,
    delay_us: u64,
    fill: QiCutCaptionAnimationFill,
    timing_function: QiCutCaptionTimingFunction,
    iteration_count: QiCutCaptionIterationCount,
    direction: QiCutCaptionAnimationDirection,
    play_state: QiCutCaptionAnimationPlayState,
}

impl Default for QiCutCaptionAnimationSpec {
    fn default() -> Self {
        Self {
            name: None,
            duration_us: 0,
            delay_us: 0,
            fill: QiCutCaptionAnimationFill::None,
            timing_function: QiCutCaptionTimingFunction::CubicBezier(qicut_caption_default_bezier()),
            iteration_count: QiCutCaptionIterationCount::Finite(1_000),
            direction: QiCutCaptionAnimationDirection::Normal,
            play_state: QiCutCaptionAnimationPlayState::Running,
        }
    }
}

struct QiCutCaptionAnimationDeclarations {
    names: Vec<Option<String>>,
    durations_us: Vec<u64>,
    delays_us: Vec<u64>,
    fills: Vec<QiCutCaptionAnimationFill>,
    timing_functions: Vec<QiCutCaptionTimingFunction>,
    iteration_counts: Vec<QiCutCaptionIterationCount>,
    directions: Vec<QiCutCaptionAnimationDirection>,
    play_states: Vec<QiCutCaptionAnimationPlayState>,
}

impl Default for QiCutCaptionAnimationDeclarations {
    fn default() -> Self {
        Self {
            names: vec![None],
            durations_us: vec![0],
            delays_us: vec![0],
            fills: vec![QiCutCaptionAnimationFill::None],
            timing_functions: vec![QiCutCaptionTimingFunction::CubicBezier(
                qicut_caption_default_bezier(),
            )],
            iteration_counts: vec![QiCutCaptionIterationCount::Finite(1_000)],
            directions: vec![QiCutCaptionAnimationDirection::Normal],
            play_states: vec![QiCutCaptionAnimationPlayState::Running],
        }
    }
}

impl QiCutCaptionAnimationDeclarations {
    fn set_shorthand(&mut self, value: &str) -> Option<()> {
        let items = qicut_caption_style_css_split_tokens(value, ',');
        if items.is_empty() || items.len() > QICUT_CAPTION_MAX_ANIMATIONS {
            return None;
        }
        let specs = items
            .iter()
            .map(|item| qicut_caption_parse_animation_shorthand(item))
            .collect::<Option<Vec<_>>>()?;
        self.names = specs.iter().map(|spec| spec.name.clone()).collect();
        self.durations_us = specs.iter().map(|spec| spec.duration_us).collect();
        self.delays_us = specs.iter().map(|spec| spec.delay_us).collect();
        self.fills = specs.iter().map(|spec| spec.fill).collect();
        self.timing_functions = specs.iter().map(|spec| spec.timing_function).collect();
        self.iteration_counts = specs.iter().map(|spec| spec.iteration_count).collect();
        self.directions = specs.iter().map(|spec| spec.direction).collect();
        self.play_states = specs.iter().map(|spec| spec.play_state).collect();
        Some(())
    }

    fn set_names(&mut self, value: &str) -> Option<()> {
        self.names = qicut_caption_parse_animation_values(value, |token| {
            if token.eq_ignore_ascii_case("none") {
                Some(None)
            } else {
                qicut_caption_style_css_identifier(token).then(|| Some(token.to_owned()))
            }
        })?;
        Some(())
    }

    fn set_durations(&mut self, value: &str) -> Option<()> {
        self.durations_us = qicut_caption_parse_animation_values(value, |token| {
            qicut_caption_animation_time(token)
        })?;
        Some(())
    }

    fn set_delays(&mut self, value: &str) -> Option<()> {
        self.delays_us = qicut_caption_parse_animation_values(value, |token| {
            qicut_caption_animation_time(token)
        })?;
        Some(())
    }

    fn set_timing_functions(&mut self, value: &str) -> Option<()> {
        self.timing_functions = qicut_caption_parse_animation_values(value, |token| {
            qicut_caption_animation_timing_function(token)
        })?;
        Some(())
    }

    fn set_fill_modes(&mut self, value: &str) -> Option<()> {
        self.fills = qicut_caption_parse_animation_values(value, |token| {
            match token.to_ascii_lowercase().as_str() {
                "none" => Some(QiCutCaptionAnimationFill::None),
                "forwards" => Some(QiCutCaptionAnimationFill::Forwards),
                "backwards" => Some(QiCutCaptionAnimationFill::Backwards),
                "both" => Some(QiCutCaptionAnimationFill::Both),
                _ => None,
            }
        })?;
        Some(())
    }

    fn set_iteration_counts(&mut self, value: &str) -> Option<()> {
        self.iteration_counts = qicut_caption_parse_animation_values(value, |token| {
            qicut_caption_parse_iteration_count(token)
        })?;
        Some(())
    }

    fn set_directions(&mut self, value: &str) -> Option<()> {
        self.directions = qicut_caption_parse_animation_values(value, |token| {
            match token.to_ascii_lowercase().as_str() {
                "normal" => Some(QiCutCaptionAnimationDirection::Normal),
                "reverse" => Some(QiCutCaptionAnimationDirection::Reverse),
                "alternate" => Some(QiCutCaptionAnimationDirection::Alternate),
                "alternate-reverse" => Some(QiCutCaptionAnimationDirection::AlternateReverse),
                _ => None,
            }
        })?;
        Some(())
    }

    fn set_play_states(&mut self, value: &str) -> Option<()> {
        self.play_states = qicut_caption_parse_animation_values(value, |token| {
            match token.to_ascii_lowercase().as_str() {
                "running" => Some(QiCutCaptionAnimationPlayState::Running),
                "paused" => Some(QiCutCaptionAnimationPlayState::Paused),
                _ => None,
            }
        })?;
        Some(())
    }

    fn resolved_specs(&self) -> Option<Vec<QiCutCaptionAnimationSpec>> {
        let count = self.names.len();
        if count == 0
            || count > QICUT_CAPTION_MAX_ANIMATIONS
            || self.durations_us.is_empty()
            || self.delays_us.is_empty()
            || self.fills.is_empty()
            || self.timing_functions.is_empty()
            || self.iteration_counts.is_empty()
            || self.directions.is_empty()
            || self.play_states.is_empty()
        {
            return None;
        }
        let specs = (0..count)
            .map(|index| QiCutCaptionAnimationSpec {
                name: self.names[index].clone(),
                duration_us: self.durations_us[index % self.durations_us.len()],
                delay_us: self.delays_us[index % self.delays_us.len()],
                fill: self.fills[index % self.fills.len()],
                timing_function: self.timing_functions[index % self.timing_functions.len()],
                iteration_count: self.iteration_counts[index % self.iteration_counts.len()],
                direction: self.directions[index % self.directions.len()],
                play_state: self.play_states[index % self.play_states.len()],
            })
            .collect::<Vec<_>>();
        specs
            .iter()
            .all(|spec| match spec.iteration_count {
                QiCutCaptionIterationCount::Finite(count_milli) => {
                    spec.duration_us
                        .saturating_mul(u64::from(count_milli))
                        .div_ceil(QICUT_CAPTION_ANIMATION_ITERATION_SCALE)
                        .saturating_add(spec.delay_us)
                        <= QICUT_CAPTION_MAX_ACTIVE_ANIMATION_US
                }
                QiCutCaptionIterationCount::Infinite => {
                    spec.delay_us <= QICUT_CAPTION_MAX_ACTIVE_ANIMATION_US
                }
            })
            .then_some(specs)
    }
}

#[derive(Clone, Copy, Debug)]
struct QiCutCaptionBezier {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutCaptionAnimationKeyframe {
    progress: f64,
    timing_function: Option<QiCutCaptionTimingFunction>,
    font_family: Option<String>,
    font_stretch_percent: Option<f64>,
    italic: Option<bool>,
    text_decoration: Option<QiCutCaptionTextDecoration>,
    text_transform: Option<QiCutCaptionTextTransform>,
    small_caps: Option<bool>,
    font_weight: Option<u16>,
    opacity: Option<f64>,
    font_size_px: Option<f64>,
    font_size_css: Option<String>,
    letter_spacing_px: Option<f64>,
    letter_spacing_css: Option<String>,
    color: Option<QiCutCaptionColor>,
    background_color: Option<QiCutCaptionColor>,
    outline: Option<QiCutCaptionStroke>,
    outline_width_css: Option<String>,
    text_shadow: Option<QiCutCaptionTextShadowList>,
    filter_css: Option<String>,
    blur_px: Option<f64>,
    transform: Option<QiCutCaptionTransform>,
}

#[derive(Clone, Debug, Default)]
struct QiCutCaptionAnimationFontDeclarations {
    font_family: Option<String>,
    font_stretch_percent: Option<f64>,
    italic: Option<bool>,
    small_caps: Option<bool>,
    font_weight: Option<u16>,
    font_size_css: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutCaptionAnimationFontShorthand {
    pub(super) font_family: String,
    pub(super) font_stretch_percent: f64,
    pub(super) italic: bool,
    pub(super) small_caps: bool,
    pub(super) font_weight: u16,
    pub(super) font_size_css: String,
    pub(super) line_height_css: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct QiCutCaptionTextDecoration {
    underline: bool,
    strike: bool,
}

#[derive(Clone, Copy, Debug)]
struct QiCutCaptionTransform {
    scale_x_percent: f64,
    scale_y_percent: f64,
    rotation_deg: f64,
    translate_x_px: f64,
    translate_y_px: f64,
}

impl QiCutCaptionTransform {
    const IDENTITY: Self = Self {
        scale_x_percent: 100.0,
        scale_y_percent: 100.0,
        rotation_deg: 0.0,
        translate_x_px: 0.0,
        translate_y_px: 0.0,
    };
}

#[derive(Clone, Copy, Debug, Default)]
struct QiCutCaptionTextShadow {
    blur_px: f64,
    shadow_x_px: f64,
    shadow_y_px: f64,
    color: QiCutCaptionColor,
}

#[derive(Clone, Copy, Debug, Default)]
struct QiCutCaptionTextShadowList {
    layers: [QiCutCaptionTextShadow; QICUT_CAPTION_MAX_ANIMATED_TEXT_SHADOW_LAYERS],
    len: usize,
}

impl QiCutCaptionTextShadowList {
    fn get(self, index: usize) -> Option<QiCutCaptionTextShadow> {
        (index < self.len).then(|| self.layers[index])
    }

    fn from_layers(layers: &[QiCutCaptionTextShadow]) -> Option<Self> {
        if layers.len() > QICUT_CAPTION_MAX_ANIMATED_TEXT_SHADOW_LAYERS {
            return None;
        }
        let mut result = Self {
            len: layers.len(),
            ..Self::default()
        };
        result.layers[..layers.len()].copy_from_slice(layers);
        Some(result)
    }

    fn padded_to(self, len: usize) -> Option<Self> {
        if len > QICUT_CAPTION_MAX_ANIMATED_TEXT_SHADOW_LAYERS || (self.len != 0 && self.len != len)
        {
            return None;
        }
        let mut result = Self {
            len,
            ..Self::default()
        };
        result.layers[..self.len].copy_from_slice(&self.layers[..self.len]);
        Some(result)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct QiCutCaptionStroke {
    width_px: Option<f64>,
    color: Option<QiCutCaptionColor>,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutCaptionAnimation {
    pub(super) duration_us: u64,
    pub(super) delay_us: u64,
    pub(super) active_duration_us: u64,
    has_iterations: bool,
    fill: QiCutCaptionAnimationFill,
    timing_function: QiCutCaptionTimingFunction,
    direction: QiCutCaptionAnimationDirection,
    play_state: QiCutCaptionAnimationPlayState,
    keyframes: Vec<QiCutCaptionAnimationKeyframe>,
    animate_italic: bool,
    animate_text_decoration: bool,
    animate_text_transform: bool,
    animate_small_caps: bool,
    animate_font_family: bool,
    animate_font_stretch: bool,
    animate_font_weight: bool,
    animate_opacity: bool,
    animate_font_size: bool,
    animate_letter_spacing: bool,
    animate_color: bool,
    pub(super) animate_background_color: bool,
    animate_outline_color: bool,
    animate_outline_width: bool,
    pub(super) animate_text_shadow: bool,
    pub(super) text_shadow_layer_count: usize,
    animate_blur: bool,
    animate_transform: bool,
}

#[derive(Clone, Debug)]
struct QiCutCaptionAnimationValues {
    font_family: String,
    italic: bool,
    text_decoration: QiCutCaptionTextDecoration,
    text_transform: QiCutCaptionTextTransform,
    small_caps: bool,
    bold: bool,
    opacity: f64,
    font_size_px: f64,
    font_stretch_percent: f64,
    letter_spacing_px: f64,
    color: QiCutCaptionColor,
    background_color: QiCutCaptionColor,
    outline_color: QiCutCaptionColor,
    outline_width_px: f64,
    text_shadow: QiCutCaptionTextShadowList,
    blur_px: f64,
    transform: QiCutCaptionTransform,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct QiCutCaptionAnimationProperties {
    italic: bool,
    text_decoration: bool,
    text_transform: bool,
    small_caps: bool,
    font_family: bool,
    font_stretch: bool,
    font_weight: bool,
    opacity: bool,
    font_size: bool,
    letter_spacing: bool,
    color: bool,
    background_color: bool,
    outline_color: bool,
    outline_width: bool,
    pub(super) text_shadow: bool,
    blur: bool,
    transform: bool,
}

impl QiCutCaptionAnimationProperties {
    fn include(&mut self, animation: &QiCutCaptionAnimation) {
        self.italic |= animation.animate_italic;
        self.text_decoration |= animation.animate_text_decoration;
        self.text_transform |= animation.animate_text_transform;
        self.small_caps |= animation.animate_small_caps;
        self.font_family |= animation.animate_font_family;
        self.font_stretch |= animation.animate_font_stretch;
        self.font_weight |= animation.animate_font_weight;
        self.opacity |= animation.animate_opacity;
        self.font_size |= animation.animate_font_size;
        self.letter_spacing |= animation.animate_letter_spacing;
        self.color |= animation.animate_color;
        self.background_color |= animation.animate_background_color;
        self.outline_color |= animation.animate_outline_color;
        self.outline_width |= animation.animate_outline_width;
        self.text_shadow |= animation.animate_text_shadow;
        self.blur |= animation.animate_blur;
        self.transform |= animation.animate_transform;
    }

    fn is_empty(self) -> bool {
        !self.italic
            && !self.text_decoration
            && !self.text_transform
            && !self.small_caps
            && !self.font_family
            && !self.font_stretch
            && !self.font_weight
            && !self.opacity
            && !self.font_size
            && !self.letter_spacing
            && !self.color
            && !self.background_color
            && !self.outline_color
            && !self.outline_width
            && !self.text_shadow
            && !self.blur
            && !self.transform
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum QiCutCaptionAnimationShadowTarget {
    Main,
    SplitMain,
    Layer(usize),
}

pub(super) fn qicut_caption_important_animation_properties(
    rules: &[QiCutCaptionRule],
    cue_id: &str,
    spans: &[super::QiCutCaptionTextSpan],
    active_state: Option<QiCutCaptionPseudoState>,
    is_current: bool,
    base_style: &super::QiCutCaptionStyle,
) -> QiCutCaptionAnimationProperties {
    let mut properties = QiCutCaptionAnimationProperties::default();
    for rule in rules {
        if !rule.selector.matches_cue(cue_id) {
            continue;
        }
        let selector_applies = if rule.selector.is_root_selector() {
            rule.selector.state.is_none_or(|expected| {
                super::qicut_caption_pseudo_state_matches(expected, active_state, is_current)
            })
        } else {
            spans.iter().any(|span| {
                rule.selector.matches_span(
                    &span.tag,
                    &span.classes,
                    &span.annotation,
                    active_state,
                    is_current,
                )
            })
        };
        if !selector_applies {
            continue;
        }
        for (property, value) in &rule.important_declarations {
            match property.as_str() {
                "font-family" if qicut_caption_style_css_font_family(value).is_some() => {
                    properties.font_family = true;
                }
                "font-stretch" if qicut_caption_animation_font_stretch_percent(value).is_some() => {
                    properties.font_stretch = true;
                }
                "font-style" if qicut_caption_animation_italic(value).is_some() => {
                    properties.italic = true;
                }
                "text-decoration" if qicut_caption_animation_text_decoration(value).is_some() => {
                    properties.text_decoration = true;
                }
                "text-transform" if qicut_caption_animation_text_transform(value).is_some() => {
                    properties.text_transform = true;
                }
                "font-variant" | "font-variant-caps"
                    if qicut_caption_animation_small_caps(value).is_some() =>
                {
                    properties.small_caps = true;
                }
                "font-weight" if qicut_caption_animation_font_weight(value).is_some() => {
                    properties.font_weight = true;
                }
                "opacity"
                    if value
                        .parse::<f64>()
                        .is_ok_and(|value| value.is_finite() && (0.0..=1.0).contains(&value)) =>
                {
                    properties.opacity = true;
                }
                "font-size"
                    if qicut_caption_style_css_font_size(
                        value,
                        base_style.font_size_px,
                        base_style.canvas_width_px,
                        base_style.canvas_height_px,
                    )
                    .is_some() =>
                {
                    properties.font_size = true;
                }
                "font"
                    if qicut_caption_animation_font_shorthand(value).is_some_and(|font| {
                        qicut_caption_style_css_font_size(
                            &font.font_size_css,
                            base_style.font_size_px,
                            base_style.canvas_width_px,
                            base_style.canvas_height_px,
                        )
                        .is_some()
                    }) =>
                {
                    properties.font_family = true;
                    properties.font_stretch = true;
                    properties.italic = true;
                    properties.small_caps = true;
                    properties.font_weight = true;
                    properties.font_size = true;
                }
                "letter-spacing"
                    if qicut_caption_style_css_letter_spacing(value, base_style.font_size_px)
                        .is_some() =>
                {
                    properties.letter_spacing = true;
                }
                "color" if qicut_caption_style_parse_css_color(value).is_some() => {
                    properties.color = true;
                }
                "background" | "background-color"
                    if qicut_caption_animation_background_color(value).is_some() =>
                {
                    properties.background_color = true;
                }
                "outline"
                | "outline-color"
                | "-webkit-text-stroke"
                | "-webkit-text-stroke-color"
                    if qicut_caption_animation_outline_color(property, value).is_some() =>
                {
                    properties.outline_color = true;
                }
                "outline"
                | "outline-width"
                | "-webkit-text-stroke"
                | "-webkit-text-stroke-width"
                    if qicut_caption_animation_outline_width(
                        property,
                        value,
                        base_style.font_size_px,
                    )
                    .is_some() =>
                {
                    properties.outline_width = true;
                }
                "text-shadow"
                    if value.eq_ignore_ascii_case("none")
                        || qicut_caption_animation_parse_text_shadow_list(value).is_some() =>
                {
                    properties.text_shadow = true;
                }
                "filter"
                    if value.eq_ignore_ascii_case("none")
                        || qicut_caption_filter_blur_px(value, base_style.font_size_px)
                            .is_some() =>
                {
                    properties.blur = true;
                }
                "transform"
                    if value.eq_ignore_ascii_case("none")
                        || qicut_caption_animation_static_transform(value).is_some() =>
                {
                    properties.transform = true;
                }
                _ => {}
            }
        }
    }
    properties
}

pub(super) fn qicut_caption_keyframes(
    styles: &[String],
) -> HashMap<String, Vec<QiCutCaptionAnimationKeyframe>> {
    let mut animations = HashMap::new();
    for stylesheet in styles {
        let cleaned = qicut_caption_style_strip_css_comments(stylesheet);
        let lowercase = cleaned.to_ascii_lowercase();
        let mut cursor = 0;
        while animations.len() < QICUT_CAPTION_MAX_KEYFRAME_STYLESHEETS {
            let Some(relative_at) = lowercase[cursor..].find("@keyframes") else {
                break;
            };
            let at = cursor + relative_at;
            let after_at = at + "@keyframes".len();
            let Some(open_relative) = cleaned[after_at..].find('{') else {
                break;
            };
            let open = after_at + open_relative;
            let Some(name) = cleaned[after_at..open]
                .split_ascii_whitespace()
                .next()
                .filter(|name| qicut_caption_style_css_identifier(name))
            else {
                cursor = open.saturating_add(1);
                continue;
            };
            let Some(close) = qicut_css_matching_brace(&cleaned, open) else {
                break;
            };
            let mut keyframes = qicut_caption_parse_keyframe_body(&cleaned[open + 1..close]);
            keyframes.sort_by(|left, right| left.progress.total_cmp(&right.progress));
            if !keyframes.is_empty() {
                animations.insert(name.to_owned(), keyframes);
            }
            cursor = close.saturating_add(1);
            if cursor >= cleaned.len() {
                break;
            }
        }
    }
    animations
}

fn qicut_caption_animation_outline_color(property: &str, value: &str) -> Option<QiCutCaptionColor> {
    match property {
        "outline-color" | "-webkit-text-stroke-color" => qicut_caption_style_parse_css_color(value),
        "-webkit-text-stroke" | "outline" => qicut_caption_style_css_top_level_words(value)
            .into_iter()
            .find_map(qicut_caption_style_parse_css_color),
        _ => None,
    }
}

fn qicut_caption_animation_outline_width(
    property: &str,
    value: &str,
    font_size_px: u32,
) -> Option<f64> {
    let width_px = match property {
        "outline-width" | "-webkit-text-stroke-width" => {
            qicut_caption_style_shadow_length_px(value, font_size_px)?
        }
        "-webkit-text-stroke" => {
            f64::from(qicut_caption_style_parse_text_stroke(value, font_size_px)?.0)
        }
        "outline" if value.trim().eq_ignore_ascii_case("none") => 0.0,
        "outline" => qicut_caption_style_css_top_level_words(value)
            .into_iter()
            .find_map(|part| qicut_caption_style_shadow_length_px(part, font_size_px))?,
        _ => return None,
    };
    (width_px.is_finite() && (0.0..=16.0).contains(&width_px)).then_some(width_px)
}

fn qicut_caption_animation_outline_width_css(property: &str, value: &str) -> Option<String> {
    let is_length = |part: &str| {
        let part = part.trim().to_ascii_lowercase();
        if part == "0" {
            return true;
        }
        ["px", "em", "pt"].iter().any(|suffix| {
            part.strip_suffix(suffix)
                .and_then(|number| number.parse::<f64>().ok())
                .is_some_and(f64::is_finite)
        })
    };
    match property {
        "outline-width" | "-webkit-text-stroke-width" => Some(value.trim().to_owned()),
        "outline" if value.trim().eq_ignore_ascii_case("none") => Some("0".to_owned()),
        "-webkit-text-stroke" | "outline" => qicut_caption_style_css_top_level_words(value)
            .into_iter()
            .find(|part| is_length(part))
            .map(str::to_owned),
        _ => None,
    }
}

fn qicut_caption_animation_merge_stroke(
    previous: Option<QiCutCaptionStroke>,
    next: Option<QiCutCaptionStroke>,
) -> Option<QiCutCaptionStroke> {
    let next = next?;
    let previous = previous.unwrap_or_default();
    Some(QiCutCaptionStroke {
        width_px: next.width_px.or(previous.width_px),
        color: next.color.or(previous.color),
    })
}

fn qicut_caption_animation_font_stretch_percent(value: &str) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    let percent = match value.as_str() {
        "ultra-condensed" => 50.0,
        "extra-condensed" => 62.5,
        "condensed" => 75.0,
        "semi-condensed" => 87.5,
        "normal" => 100.0,
        "semi-expanded" => 112.5,
        "expanded" => 125.0,
        "extra-expanded" => 150.0,
        "ultra-expanded" => 200.0,
        value => value.strip_suffix('%')?.trim().parse::<f64>().ok()?,
    };
    (percent.is_finite() && (50.0..=200.0).contains(&percent)).then_some(percent)
}

fn qicut_caption_animation_background_color(value: &str) -> Option<QiCutCaptionColor> {
    if value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("transparent") {
        Some(QiCutCaptionColor::default())
    } else {
        qicut_caption_style_parse_css_color(value)
    }
}

impl QiCutCaptionAnimationFontDeclarations {
    fn apply(&mut self, property: &str, value: &str) {
        match property {
            "font" => {
                let Some(font) = qicut_caption_animation_font_shorthand(value) else {
                    return;
                };
                self.font_family = Some(font.font_family);
                self.font_stretch_percent = Some(font.font_stretch_percent);
                self.italic = Some(font.italic);
                self.small_caps = Some(font.small_caps);
                self.font_weight = Some(font.font_weight);
                self.font_size_css = Some(font.font_size_css);
            }
            "font-family" => {
                if let Some(family) = qicut_caption_style_css_font_family(value) {
                    self.font_family = Some(family);
                }
            }
            "font-stretch" => {
                if let Some(percent) = qicut_caption_animation_font_stretch_percent(value) {
                    self.font_stretch_percent = Some(percent);
                }
            }
            "font-style" => {
                if let Some(italic) = qicut_caption_animation_italic(value) {
                    self.italic = Some(italic);
                }
            }
            "font-variant" | "font-variant-caps" => {
                if let Some(small_caps) = qicut_caption_animation_small_caps(value) {
                    self.small_caps = Some(small_caps);
                }
            }
            "font-weight" => {
                if let Some(weight) = qicut_caption_animation_font_weight(value) {
                    self.font_weight = Some(weight);
                }
            }
            "font-size" if qicut_caption_animation_font_size_token(value).is_some() => {
                self.font_size_css = Some(value.to_owned());
            }
            _ => {}
        }
    }
}

pub(super) fn qicut_caption_animation_font_shorthand(
    value: &str,
) -> Option<QiCutCaptionAnimationFontShorthand> {
    let words = qicut_caption_animation_css_words(value)?;
    let (size_index, size_css, inline_line_height) =
        words.iter().enumerate().find_map(|(index, word)| {
            let (size, line_height) = word
                .split_once('/')
                .map_or((*word, None), |(size, line_height)| {
                    (size, Some(line_height))
                });
            qicut_caption_animation_font_size_token(size)
                .map(|_| (index, size.to_owned(), line_height.map(str::to_owned)))
        })?;

    let mut italic = false;
    let mut italic_seen = false;
    let mut small_caps = false;
    let mut small_caps_seen = false;
    let mut font_weight = 400;
    let mut font_weight_seen = false;
    let mut font_stretch_percent = 100.0;
    let mut font_stretch_seen = false;
    for word in &words[..size_index] {
        let normalized = word.to_ascii_lowercase();
        if normalized == "normal" {
            continue;
        }
        if let Some(value) = qicut_caption_animation_italic(word) {
            if italic_seen {
                return None;
            }
            italic = value;
            italic_seen = true;
            continue;
        }
        if let Some(value) = qicut_caption_animation_small_caps(word) {
            if small_caps_seen {
                return None;
            }
            small_caps = value;
            small_caps_seen = true;
            continue;
        }
        if let Some(value) = qicut_caption_animation_font_weight(word) {
            if font_weight_seen {
                return None;
            }
            font_weight = value;
            font_weight_seen = true;
            continue;
        }
        if let Some(value) = qicut_caption_animation_font_stretch_percent(word) {
            if font_stretch_seen {
                return None;
            }
            font_stretch_percent = value;
            font_stretch_seen = true;
            continue;
        }
        return None;
    }

    let mut family_start = size_index.saturating_add(1);
    let mut line_height = inline_line_height;
    if words.get(family_start).is_some_and(|word| *word == "/") {
        family_start = family_start.saturating_add(1);
        if line_height.is_some() {
            return None;
        }
        line_height = Some(words.get(family_start)?.to_string());
        family_start = family_start.saturating_add(1);
    } else if words
        .get(family_start)
        .is_some_and(|word| word.starts_with('/') && word.len() > 1)
    {
        if line_height.is_some() {
            return None;
        }
        line_height = Some(words[family_start][1..].to_owned());
        family_start = family_start.saturating_add(1);
    }
    if words
        .get(family_start..)?
        .iter()
        .any(|word| qicut_caption_animation_font_size_unit_token(word).is_some())
    {
        return None;
    }
    if let Some(line_height) = line_height.as_deref()
        && !qicut_caption_animation_font_line_height(line_height)
    {
        return None;
    }
    let family = words.get(family_start..)?.join(" ");
    let font_family = qicut_caption_style_css_font_family(&family)?;

    Some(QiCutCaptionAnimationFontShorthand {
        font_family,
        font_stretch_percent,
        italic,
        small_caps,
        font_weight,
        font_size_css: size_css,
        line_height_css: line_height,
    })
}

fn qicut_caption_animation_font_size_token(value: &str) -> Option<()> {
    let normalized = value.trim().to_ascii_lowercase();
    if qicut_caption_style_font_size_keyword_multiplier(&normalized).is_some() {
        return Some(());
    }
    qicut_caption_animation_font_size_unit_token(&normalized)
}

fn qicut_caption_animation_font_size_unit_token(value: &str) -> Option<()> {
    let number = [
        "cqmin", "cqmax", "cqw", "cqh", "cqi", "cqb", "vmin", "vmax", "vw", "vh", "px", "pt", "em",
        "%",
    ]
    .iter()
    .find_map(|unit| value.strip_suffix(unit))?;
    number
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite() && *number > 0.0 && *number <= 100_000.0)
        .map(|_| ())
}

fn qicut_caption_animation_font_line_height(value: &str) -> bool {
    if value.eq_ignore_ascii_case("normal") {
        return true;
    }
    let number = ["px", "em", "%"]
        .iter()
        .find_map(|unit| value.strip_suffix(unit))
        .unwrap_or(value);
    number
        .parse::<f64>()
        .is_ok_and(|number| number.is_finite() && (0.0..=100_000.0).contains(&number))
}

fn qicut_caption_animation_css_words(value: &str) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    let mut quote = None;
    let mut depth = 0_u32;
    let mut start = None;
    let mut escaped = false;
    for (index, character) in value.char_indices() {
        if let Some(active_quote) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == active_quote {
                quote = None;
            }
            continue;
        }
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
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.checked_add(1)?,
            ')' => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    if quote.is_some() || escaped || depth != 0 {
        return None;
    }
    if let Some(word_start) = start {
        words.push(&value[word_start..]);
    }
    (!words.is_empty()).then_some(words)
}

fn qicut_caption_parse_keyframe_body(body: &str) -> Vec<QiCutCaptionAnimationKeyframe> {
    let mut keyframes = Vec::<QiCutCaptionAnimationKeyframe>::new();
    let mut cursor = 0;
    while cursor < body.len() && keyframes.len() < QICUT_CAPTION_MAX_KEYFRAME_STOPS {
        let Some(open_relative) = body[cursor..].find('{') else {
            break;
        };
        let open = cursor + open_relative;
        let Some(close) = qicut_css_matching_brace(body, open) else {
            break;
        };
        let selectors = qicut_split_css_selectors(&body[cursor..open]);
        let declarations = qicut_caption_style_css_declarations(&body[open + 1..close]);
        let timing_function = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "animation-timing-function")
            .and_then(|(_, value)| qicut_caption_animation_timing_function(value));
        let mut font = QiCutCaptionAnimationFontDeclarations::default();
        for (property, value) in &declarations {
            font.apply(property, value);
        }
        let font_family = font.font_family;
        let font_stretch_percent = font.font_stretch_percent;
        let italic = font.italic;
        let text_decoration = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "text-decoration")
            .and_then(|(_, value)| qicut_caption_animation_text_decoration(value));
        let text_transform = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "text-transform")
            .and_then(|(_, value)| qicut_caption_animation_text_transform(value));
        let small_caps = font.small_caps;
        let font_weight = font.font_weight;
        let opacity = declarations.iter().rev().find_map(|(property, value)| {
            (property == "opacity")
                .then(|| value.parse::<f64>().ok())
                .flatten()
                .filter(|opacity| opacity.is_finite() && (0.0..=1.0).contains(opacity))
        });
        let font_size_css = font.font_size_css;
        let letter_spacing_css = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "letter-spacing")
            .map(|(_, value)| value.clone());
        let color = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "color")
            .and_then(|(_, value)| qicut_caption_style_parse_css_color(value));
        let background_color = declarations.iter().rev().find_map(|(property, value)| {
            if matches!(property.as_str(), "background" | "background-color") {
                qicut_caption_animation_background_color(value)
            } else {
                None
            }
        });
        let outline_color = declarations
            .iter()
            .rev()
            .find_map(|(property, value)| qicut_caption_animation_outline_color(property, value));
        let outline_width_css = declarations.iter().rev().find_map(|(property, value)| {
            qicut_caption_animation_outline_width_css(property, value)
        });
        let outline = (outline_color.is_some() || outline_width_css.is_some()).then_some(
            QiCutCaptionStroke {
                width_px: None,
                color: outline_color,
            },
        );
        let text_shadow = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "text-shadow")
            .and_then(|(_, value)| qicut_caption_animation_parse_text_shadow_list(value));
        let filter_css = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "filter")
            .map(|(_, value)| value.clone());
        let transform = declarations
            .iter()
            .rev()
            .find(|(property, _)| property == "transform")
            .and_then(|(_, value)| qicut_caption_animation_transform(value));
        if font_family.is_some()
            || font_stretch_percent.is_some()
            || italic.is_some()
            || text_decoration.is_some()
            || text_transform.is_some()
            || small_caps.is_some()
            || font_weight.is_some()
            || opacity.is_some()
            || font_size_css.is_some()
            || letter_spacing_css.is_some()
            || color.is_some()
            || background_color.is_some()
            || outline.is_some()
            || text_shadow.is_some()
            || filter_css.is_some()
            || transform.is_some()
        {
            for selector in selectors {
                let Some(progress) = qicut_caption_keyframe_progress(&selector) else {
                    continue;
                };
                if let Some(existing) = keyframes
                    .iter_mut()
                    .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
                {
                    existing.italic = italic.or(existing.italic);
                    existing.font_family = font_family.clone().or(existing.font_family.take());
                    existing.font_stretch_percent =
                        font_stretch_percent.or(existing.font_stretch_percent);
                    existing.text_decoration = text_decoration.or(existing.text_decoration);
                    existing.text_transform = text_transform.or(existing.text_transform);
                    existing.small_caps = small_caps.or(existing.small_caps);
                    existing.font_weight = font_weight.or(existing.font_weight);
                    existing.opacity = opacity.or(existing.opacity);
                    existing.timing_function = timing_function.or(existing.timing_function);
                    existing.font_size_css =
                        font_size_css.clone().or(existing.font_size_css.take());
                    existing.letter_spacing_css = letter_spacing_css
                        .clone()
                        .or(existing.letter_spacing_css.take());
                    existing.color = color.or(existing.color);
                    existing.background_color = background_color.or(existing.background_color);
                    existing.outline =
                        qicut_caption_animation_merge_stroke(existing.outline, outline);
                    existing.outline_width_css = outline_width_css
                        .clone()
                        .or(existing.outline_width_css.take());
                    existing.text_shadow = text_shadow.or(existing.text_shadow);
                    existing.filter_css = filter_css.clone().or(existing.filter_css.take());
                    existing.transform = transform.or(existing.transform);
                } else if keyframes.len() < QICUT_CAPTION_MAX_KEYFRAME_STOPS {
                    keyframes.push(QiCutCaptionAnimationKeyframe {
                        progress,
                        timing_function,
                        font_family: font_family.clone(),
                        font_stretch_percent,
                        italic,
                        text_decoration,
                        text_transform,
                        small_caps,
                        font_weight,
                        opacity,
                        font_size_px: None,
                        font_size_css: font_size_css.clone(),
                        letter_spacing_px: None,
                        letter_spacing_css: letter_spacing_css.clone(),
                        color,
                        background_color,
                        outline,
                        outline_width_css: outline_width_css.clone(),
                        text_shadow,
                        filter_css: filter_css.clone(),
                        blur_px: None,
                        transform,
                    });
                }
            }
        }
        cursor = close.saturating_add(1);
    }
    keyframes
}

fn qicut_caption_animation_parse_text_shadow_list(
    value: &str,
) -> Option<QiCutCaptionTextShadowList> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Some(QiCutCaptionTextShadowList::default());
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
    if layers.is_empty() || layers.len() > QICUT_CAPTION_MAX_ANIMATED_TEXT_SHADOW_LAYERS {
        return None;
    }
    let layers = layers
        .into_iter()
        .map(qicut_caption_animation_parse_text_shadow_layer)
        .collect::<Option<Vec<_>>>()?;
    QiCutCaptionTextShadowList::from_layers(&layers)
}

fn qicut_caption_animation_parse_text_shadow_layer(layer: &str) -> Option<QiCutCaptionTextShadow> {
    let parts = qicut_caption_style_css_top_level_words(layer);
    let color_index = parts
        .iter()
        .position(|part| qicut_caption_style_parse_css_color(part).is_some())?;
    let color = qicut_caption_style_parse_css_color(parts[color_index])?;
    let lengths = parts
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != color_index)
        .filter_map(|(_, part)| qicut_caption_animation_shadow_length_px(part))
        .collect::<Vec<_>>();
    if lengths.len() < 2 {
        return None;
    }
    let blur_px = lengths.get(2).copied().unwrap_or_default();
    if blur_px < 0.0 {
        return None;
    }
    Some(QiCutCaptionTextShadow {
        blur_px: blur_px.clamp(0.0, 8.0),
        shadow_x_px: lengths[0].clamp(-8.0, 8.0),
        shadow_y_px: lengths[1].clamp(-8.0, 8.0),
        color,
    })
}

fn qicut_caption_animation_shadow_length_px(value: &str) -> Option<f64> {
    if value == "0" {
        return Some(0.0);
    }
    let value = value.to_ascii_lowercase();
    let number = value.strip_suffix("px")?;
    let number = number.parse::<f64>().ok()?;
    number.is_finite().then_some(number)
}

fn qicut_caption_normalize_text_shadow_keyframes(
    keyframes: &mut [QiCutCaptionAnimationKeyframe],
    base_style: &QiCutCaptionStyle,
) -> usize {
    if !keyframes.iter().any(|frame| frame.text_shadow.is_some()) {
        return 0;
    }
    let mut explicit_layer_count = None;
    for layer_count in keyframes
        .iter()
        .filter_map(|frame| frame.text_shadow.map(|shadow| shadow.len))
        .filter(|layer_count| *layer_count > 0)
    {
        if explicit_layer_count.is_some_and(|existing| existing != layer_count) {
            keyframes
                .iter_mut()
                .for_each(|frame| frame.text_shadow = None);
            return 0;
        }
        explicit_layer_count = Some(layer_count);
    }
    let base_layer_count = base_style.shadows.len();
    let target_layer_count = explicit_layer_count.unwrap_or_else(|| base_layer_count.max(1));
    if explicit_layer_count.is_some()
        && base_layer_count != 0
        && base_layer_count != target_layer_count
    {
        keyframes
            .iter_mut()
            .for_each(|frame| frame.text_shadow = None);
        return 0;
    }
    let has_incompatible_keyframe = keyframes.iter().any(|frame| {
        frame
            .text_shadow
            .is_some_and(|shadow| shadow.len != 0 && shadow.len != target_layer_count)
    });
    if has_incompatible_keyframe {
        keyframes
            .iter_mut()
            .for_each(|frame| frame.text_shadow = None);
        return 0;
    }
    for frame in keyframes.iter_mut() {
        if let Some(shadow) = frame.text_shadow {
            frame.text_shadow = shadow.padded_to(target_layer_count);
        }
    }
    target_layer_count
}

fn qicut_caption_animation_italic(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(false),
        "italic" | "oblique" => Some(true),
        _ => None,
    }
}

fn qicut_caption_animation_font_weight(value: &str) -> Option<u16> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" | "lighter" => Some(400),
        "bold" | "bolder" => Some(700),
        numeric => numeric
            .parse::<u16>()
            .ok()
            .filter(|weight| (1..=1_000).contains(weight)),
    }
}

fn qicut_caption_animation_text_decoration(value: &str) -> Option<QiCutCaptionTextDecoration> {
    let mut decoration = QiCutCaptionTextDecoration {
        underline: false,
        strike: false,
    };
    let mut saw_none = false;
    let mut saw_supported = false;
    for token in value.split_ascii_whitespace() {
        match token.to_ascii_lowercase().as_str() {
            "none" => saw_none = true,
            "underline" => {
                decoration.underline = true;
                saw_supported = true;
            }
            "line-through" => {
                decoration.strike = true;
                saw_supported = true;
            }
            _ => return None,
        }
    }
    if saw_none && saw_supported || !saw_none && !saw_supported {
        None
    } else {
        Some(decoration)
    }
}

fn qicut_caption_animation_text_transform(value: &str) -> Option<QiCutCaptionTextTransform> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(QiCutCaptionTextTransform::None),
        "capitalize" => Some(QiCutCaptionTextTransform::Capitalize),
        "uppercase" => Some(QiCutCaptionTextTransform::Uppercase),
        "lowercase" => Some(QiCutCaptionTextTransform::Lowercase),
        _ => None,
    }
}

fn qicut_caption_animation_small_caps(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(false),
        "small-caps" => Some(true),
        _ => None,
    }
}

fn qicut_caption_animation_transform(value: &str) -> Option<QiCutCaptionTransform> {
    // Accept only bounded 2D transforms that can be represented by libass scale and rotation tags.
    let value = value.trim();
    if value.len() > 512 {
        return None;
    }
    if value.eq_ignore_ascii_case("none") {
        return Some(QiCutCaptionTransform::IDENTITY);
    }

    let mut matrix = [1.0_f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    // A matrix loses full turns, so retain explicit rotate() winding for keyframe interpolation.
    let mut rotation_hint_deg = 0.0;
    let mut cursor = 0;
    let mut function_count = 0;
    while cursor < value.len() {
        let remaining = &value[cursor..];
        let whitespace = remaining.len() - remaining.trim_ascii_start().len();
        cursor = cursor.checked_add(whitespace)?;
        if cursor == value.len() {
            break;
        }
        let name_start = cursor;
        while cursor < value.len() {
            let byte = value.as_bytes()[cursor];
            if byte.is_ascii_alphabetic() || byte == b'-' {
                cursor += 1;
            } else {
                break;
            }
        }
        if cursor == name_start {
            return None;
        }
        let name = value.get(name_start..cursor)?.to_ascii_lowercase();
        let after_name = &value[cursor..];
        let whitespace = after_name.len() - after_name.trim_ascii_start().len();
        cursor = cursor.checked_add(whitespace)?;
        if value.as_bytes().get(cursor) != Some(&b'(') {
            return None;
        }
        let argument_start = cursor.checked_add(1)?;
        let close_relative = value[argument_start..].find(')')?;
        let close = argument_start.checked_add(close_relative)?;
        let arguments = value.get(argument_start..close)?.trim();
        let operation = qicut_caption_animation_transform_function(&name, arguments)?;
        match name.as_str() {
            "rotate" | "rotatez" => {
                rotation_hint_deg += qicut_caption_animation_angle_degrees(arguments)?;
            }
            "matrix" => {
                rotation_hint_deg += operation[1].atan2(operation[0]).to_degrees();
            }
            _ => {}
        }
        matrix = qicut_caption_animation_matrix_multiply(matrix, operation);
        cursor = close.checked_add(1)?;
        function_count += 1;
        if function_count > 16 {
            return None;
        }
    }
    if function_count == 0 {
        return None;
    }

    let mut transform = qicut_caption_animation_decompose_transform(matrix)?;
    let turns = ((rotation_hint_deg - transform.rotation_deg) / 360.0).round();
    transform.rotation_deg += turns * 360.0;
    (transform.rotation_deg.is_finite() && transform.rotation_deg.abs() <= 36_000.0)
        .then_some(transform)
}

pub(super) fn qicut_caption_animation_static_transform(
    value: &str,
) -> Option<(String, f64, f64, f64)> {
    let transform = qicut_caption_animation_transform(value)?;
    Some((
        format!(
            "\\fscx{:.2}\\fscy{:.2}\\frz{:.2}",
            transform.scale_x_percent, transform.scale_y_percent, transform.rotation_deg,
        ),
        transform.scale_x_percent,
        transform.translate_x_px,
        transform.translate_y_px,
    ))
}

fn qicut_caption_animation_transform_function(name: &str, arguments: &str) -> Option<[f64; 6]> {
    let values = if arguments.contains(',') {
        arguments.split(',').map(str::trim).collect::<Vec<_>>()
    } else {
        arguments.split_ascii_whitespace().collect::<Vec<_>>()
    };
    match name {
        "scale" | "scalex" | "scaley" | "matrix" => {
            let numbers = values
                .iter()
                .map(|value| value.parse::<f64>().ok().filter(|value| value.is_finite()))
                .collect::<Option<Vec<_>>>()?;
            match name {
                "scale" if (1..=2).contains(&numbers.len()) => {
                    let scale_x = numbers[0];
                    let scale_y = numbers.get(1).copied().unwrap_or(scale_x);
                    if !(0.0..=10.0).contains(&scale_x) || !(0.0..=10.0).contains(&scale_y) {
                        return None;
                    }
                    Some([scale_x, 0.0, 0.0, scale_y, 0.0, 0.0])
                }
                "scalex" if numbers.len() == 1 && (0.0..=10.0).contains(&numbers[0]) => {
                    Some([numbers[0], 0.0, 0.0, 1.0, 0.0, 0.0])
                }
                "scaley" if numbers.len() == 1 && (0.0..=10.0).contains(&numbers[0]) => {
                    Some([1.0, 0.0, 0.0, numbers[0], 0.0, 0.0])
                }
                "matrix" if numbers.len() == 6 => {
                    if numbers[4].abs() > 16_384.0 || numbers[5].abs() > 16_384.0 {
                        return None;
                    }
                    Some([
                        numbers[0], numbers[1], numbers[2], numbers[3], numbers[4], numbers[5],
                    ])
                }
                _ => None,
            }
        }
        "rotate" | "rotatez" if values.len() == 1 => {
            let rotation_deg = qicut_caption_animation_angle_degrees(values[0])?;
            let radians = rotation_deg.to_radians();
            Some([
                radians.cos(),
                radians.sin(),
                -radians.sin(),
                radians.cos(),
                0.0,
                0.0,
            ])
        }
        "translate" if (1..=2).contains(&values.len()) => {
            let translate_x = qicut_caption_animation_translate_length_px(values[0])?;
            let translate_y = values.get(1).map_or(Some(0.0), |value| {
                qicut_caption_animation_translate_length_px(value)
            })?;
            Some([1.0, 0.0, 0.0, 1.0, translate_x, translate_y])
        }
        "translatex" if values.len() == 1 => Some([
            1.0,
            0.0,
            0.0,
            1.0,
            qicut_caption_animation_translate_length_px(values[0])?,
            0.0,
        ]),
        "translatey" if values.len() == 1 => Some([
            1.0,
            0.0,
            0.0,
            1.0,
            0.0,
            qicut_caption_animation_translate_length_px(values[0])?,
        ]),
        "translatez" | "translate3d" => None,
        _ => None,
    }
}

fn qicut_caption_animation_translate_length_px(value: &str) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    let length = if let Some(px) = value.strip_suffix("px") {
        px.trim().parse::<f64>().ok()?
    } else if value == "0" {
        0.0
    } else {
        return None;
    };
    (length.is_finite() && length.abs() <= 16_384.0).then_some(length)
}

fn qicut_caption_animation_matrix_multiply(left: [f64; 6], right: [f64; 6]) -> [f64; 6] {
    // Matrices store CSS matrix(a,b,c,d,tx,ty) in the order used by the 2D affine transform.
    [
        left[0] * right[0] + left[2] * right[1],
        left[1] * right[0] + left[3] * right[1],
        left[0] * right[2] + left[2] * right[3],
        left[1] * right[2] + left[3] * right[3],
        left[0] * right[4] + left[2] * right[5] + left[4],
        left[1] * right[4] + left[3] * right[5] + left[5],
    ]
}

fn qicut_caption_animation_decompose_transform(matrix: [f64; 6]) -> Option<QiCutCaptionTransform> {
    // Reject reflections and skew because ASS has independent scale and rotation tags only.
    if matrix.iter().any(|value| !value.is_finite())
        || matrix[4].abs() > 16_384.0
        || matrix[5].abs() > 16_384.0
    {
        return None;
    }
    let scale_x = matrix[0].hypot(matrix[1]);
    let determinant = matrix[0] * matrix[3] - matrix[1] * matrix[2];
    if scale_x <= f64::EPSILON || determinant <= f64::EPSILON {
        return None;
    }
    let scale_y = determinant / scale_x;
    if scale_y <= f64::EPSILON {
        return None;
    }
    let normalized_skew = (matrix[0] * matrix[2] + matrix[1] * matrix[3]) / (scale_x * scale_y);
    let scale_x_percent = scale_x * 100.0;
    let scale_y_percent = scale_y * 100.0;
    let rotation_deg = matrix[1].atan2(matrix[0]).to_degrees();
    if normalized_skew.abs() > 1e-4
        || scale_x_percent > 1_000.0
        || scale_y_percent > 1_000.0
        || !rotation_deg.is_finite()
    {
        return None;
    }
    Some(QiCutCaptionTransform {
        scale_x_percent,
        scale_y_percent,
        rotation_deg,
        translate_x_px: matrix[4],
        translate_y_px: matrix[5],
    })
}
fn qicut_caption_animation_angle_degrees(value: &str) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    let angle = if let Some(value) = value.strip_suffix("deg") {
        value.trim().parse::<f64>().ok()?
    } else if let Some(value) = value.strip_suffix("rad") {
        value.trim().parse::<f64>().ok()?.to_degrees()
    } else if let Some(value) = value.strip_suffix("turn") {
        value.trim().parse::<f64>().ok()? * 360.0
    } else if value == "0" {
        0.0
    } else {
        return None;
    };
    (angle.is_finite() && angle.abs() <= 36_000.0).then_some(angle)
}

fn qicut_caption_keyframe_progress(selector: &str) -> Option<f64> {
    match selector.trim().to_ascii_lowercase().as_str() {
        "from" => Some(0.0),
        "to" => Some(1.0),
        percentage => percentage
            .strip_suffix('%')
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
            .map(|value| value / 100.0),
    }
}

pub(super) fn qicut_caption_animation_for_cue(
    rules: &[QiCutCaptionRule],
    keyframe_styles: &HashMap<String, Vec<QiCutCaptionAnimationKeyframe>>,
    cue_id: &str,
    base_style: &QiCutCaptionStyle,
    cue_duration_us: u64,
    active_state: Option<QiCutCaptionPseudoState>,
) -> Vec<QiCutCaptionAnimation> {
    let state_scoped =
        active_state.is_some_and(|state| qicut_caption_has_state_animation(rules, cue_id, state));
    let selector_state = state_scoped.then_some(active_state).flatten();
    let mut cue_rules = rules
        .iter()
        .filter(|rule| {
            rule.selector.is_root_selector()
                && rule.selector.state == selector_state
                && rule.selector.matches_cue(cue_id)
        })
        .collect::<Vec<_>>();
    cue_rules.sort_by_key(|rule| rule.specificity);
    let mut declarations = QiCutCaptionAnimationDeclarations::default();
    let mut has_animation_declaration = false;
    for rule_declarations in cue_rules
        .iter()
        .map(|rule| &rule.declarations)
        .chain(cue_rules.iter().map(|rule| &rule.important_declarations))
    {
        for (property, value) in rule_declarations {
            let result = match property.as_str() {
                "animation" => declarations.set_shorthand(value),
                "animation-name" => declarations.set_names(value),
                "animation-duration" => declarations.set_durations(value),
                "animation-delay" => declarations.set_delays(value),
                "animation-timing-function" => declarations.set_timing_functions(value),
                "animation-fill-mode" => declarations.set_fill_modes(value),
                "animation-iteration-count" => declarations.set_iteration_counts(value),
                "animation-direction" => declarations.set_directions(value),
                "animation-play-state" => declarations.set_play_states(value),
                "animation-composition" => {
                    qicut_caption_validate_animation_values(value, |token| {
                        token.eq_ignore_ascii_case("replace")
                    })
                }
                property if property.starts_with("animation-") => return Vec::new(),
                _ => continue,
            };
            has_animation_declaration = true;
            if result.is_none() {
                return Vec::new();
            }
        }
    }
    if !has_animation_declaration {
        return Vec::new();
    }
    let Some(specs) = declarations.resolved_specs() else {
        return Vec::new();
    };
    let has_infinite_animation = specs
        .iter()
        .any(|spec| spec.iteration_count == QiCutCaptionIterationCount::Infinite);
    let mut animations = Vec::with_capacity(specs.len());
    // CSS replace animations are stacked in declaration order; later effects win only while they apply.
    for spec in specs {
        if spec.name.is_none() || spec.duration_us == 0 {
            continue;
        }
        let Some(mut keyframes) = spec
            .name
            .as_ref()
            .and_then(|name| keyframe_styles.get(name))
            .cloned()
        else {
            continue;
        };
        for frame in &mut keyframes {
            frame.font_size_px = frame
                .font_size_css
                .as_deref()
                .and_then(|value| {
                    qicut_caption_style_css_font_size(
                        value,
                        base_style.font_size_px,
                        base_style.canvas_width_px,
                        base_style.canvas_height_px,
                    )
                })
                .map(f64::from);
            frame.letter_spacing_px = frame
                .letter_spacing_css
                .as_deref()
                .and_then(|value| {
                    qicut_caption_style_css_letter_spacing(value, base_style.font_size_px)
                })
                .map(|spacing| f64::from(spacing) / 100.0);
            frame.blur_px = frame
                .filter_css
                .as_deref()
                .and_then(|value| qicut_caption_filter_blur_px(value, base_style.font_size_px));
            if let Some(outline_width_css) = frame.outline_width_css.as_deref()
                && let Some(outline_width_px) = qicut_caption_animation_outline_width(
                    "outline-width",
                    outline_width_css,
                    base_style.font_size_px,
                )
                && let Some(outline) = frame.outline.as_mut()
            {
                outline.width_px = Some(outline_width_px);
            }
        }
        keyframes.sort_by(|left, right| left.progress.total_cmp(&right.progress));
        let text_shadow_layer_count =
            qicut_caption_normalize_text_shadow_keyframes(&mut keyframes, base_style);
        let animate_italic = keyframes.iter().any(|frame| frame.italic.is_some());
        let animate_text_decoration = keyframes
            .iter()
            .any(|frame| frame.text_decoration.is_some());
        let animate_text_transform = keyframes.iter().any(|frame| frame.text_transform.is_some());
        let animate_small_caps = keyframes.iter().any(|frame| frame.small_caps.is_some());
        let animate_font_family = keyframes.iter().any(|frame| frame.font_family.is_some());
        let animate_font_stretch = keyframes
            .iter()
            .any(|frame| frame.font_stretch_percent.is_some());
        let animate_font_weight = keyframes.iter().any(|frame| frame.font_weight.is_some());
        let animate_opacity = keyframes.iter().any(|frame| frame.opacity.is_some());
        let animate_font_size = keyframes.iter().any(|frame| frame.font_size_px.is_some());
        let animate_letter_spacing = keyframes
            .iter()
            .any(|frame| frame.letter_spacing_px.is_some());
        let animate_color = keyframes.iter().any(|frame| frame.color.is_some());
        let animate_background_color = keyframes
            .iter()
            .any(|frame| frame.background_color.is_some());
        let animate_outline_color = keyframes
            .iter()
            .any(|frame| frame.outline.and_then(|outline| outline.color).is_some());
        let animate_outline_width = keyframes
            .iter()
            .any(|frame| frame.outline.and_then(|outline| outline.width_px).is_some());
        let animate_text_shadow = text_shadow_layer_count > 0;
        let animate_blur = keyframes.iter().any(|frame| frame.blur_px.is_some());
        let animate_transform = keyframes.iter().any(|frame| frame.transform.is_some());
        if animate_italic {
            qicut_caption_ensure_italic_endpoint(&mut keyframes, 0.0, base_style.italic);
            qicut_caption_ensure_italic_endpoint(&mut keyframes, 1.0, base_style.italic);
        }
        if animate_text_decoration {
            let baseline = QiCutCaptionTextDecoration {
                underline: base_style.underline,
                strike: base_style.strike,
            };
            qicut_caption_ensure_text_decoration_endpoint(&mut keyframes, 0.0, baseline);
            qicut_caption_ensure_text_decoration_endpoint(&mut keyframes, 1.0, baseline);
        }
        if animate_text_transform {
            qicut_caption_ensure_text_transform_endpoint(
                &mut keyframes,
                0.0,
                base_style.text_transform,
            );
            qicut_caption_ensure_text_transform_endpoint(
                &mut keyframes,
                1.0,
                base_style.text_transform,
            );
        }
        if animate_small_caps {
            qicut_caption_ensure_small_caps_endpoint(&mut keyframes, 0.0, base_style.small_caps);
            qicut_caption_ensure_small_caps_endpoint(&mut keyframes, 1.0, base_style.small_caps);
        }
        if animate_font_family {
            qicut_caption_ensure_font_family_endpoint(
                &mut keyframes,
                0.0,
                base_style.font_family.clone(),
            );
            qicut_caption_ensure_font_family_endpoint(
                &mut keyframes,
                1.0,
                base_style.font_family.clone(),
            );
        }
        if animate_font_weight {
            let baseline = if base_style.bold { 700 } else { 400 };
            qicut_caption_ensure_font_weight_endpoint(&mut keyframes, 0.0, baseline);
            qicut_caption_ensure_font_weight_endpoint(&mut keyframes, 1.0, baseline);
        }
        if animate_opacity {
            qicut_caption_ensure_opacity_endpoint(
                &mut keyframes,
                0.0,
                f64::from(base_style.opacity) / 255.0,
            );
            qicut_caption_ensure_opacity_endpoint(
                &mut keyframes,
                1.0,
                f64::from(base_style.opacity) / 255.0,
            );
        }
        if animate_font_size {
            qicut_caption_ensure_font_size_endpoint(
                &mut keyframes,
                0.0,
                f64::from(base_style.font_size_px),
            );
            qicut_caption_ensure_font_size_endpoint(
                &mut keyframes,
                1.0,
                f64::from(base_style.font_size_px),
            );
        }
        if animate_letter_spacing {
            qicut_caption_ensure_letter_spacing_endpoint(
                &mut keyframes,
                0.0,
                f64::from(base_style.letter_spacing_hundredths_px) / 100.0,
            );
            qicut_caption_ensure_letter_spacing_endpoint(
                &mut keyframes,
                1.0,
                f64::from(base_style.letter_spacing_hundredths_px) / 100.0,
            );
        }
        if animate_color {
            qicut_caption_ensure_color_endpoint(&mut keyframes, 0.0, base_style.color);
            qicut_caption_ensure_color_endpoint(&mut keyframes, 1.0, base_style.color);
        }
        if animate_background_color {
            let baseline = base_style.background.unwrap_or_default();
            qicut_caption_ensure_background_color_endpoint(&mut keyframes, 0.0, baseline);
            qicut_caption_ensure_background_color_endpoint(&mut keyframes, 1.0, baseline);
        }
        if animate_text_shadow {
            let baseline = qicut_caption_animation_shadow_list_from_style(base_style)
                .padded_to(text_shadow_layer_count)
                .unwrap_or_default();
            qicut_caption_ensure_text_shadow_endpoint(&mut keyframes, 0.0, baseline);
            qicut_caption_ensure_text_shadow_endpoint(&mut keyframes, 1.0, baseline);
        }
        if animate_blur {
            let baseline = f64::from(base_style.blur_hundredths_px) / 100.0;
            qicut_caption_ensure_blur_endpoint(&mut keyframes, 0.0, baseline);
            qicut_caption_ensure_blur_endpoint(&mut keyframes, 1.0, baseline);
        }
        if animate_transform {
            qicut_caption_ensure_transform_endpoint(
                &mut keyframes,
                0.0,
                QiCutCaptionTransform::IDENTITY,
            );
            qicut_caption_ensure_transform_endpoint(
                &mut keyframes,
                1.0,
                QiCutCaptionTransform::IDENTITY,
            );
        }
        keyframes.sort_by(|left, right| left.progress.total_cmp(&right.progress));
        keyframes.retain(|frame| {
            frame.italic.is_some()
                || frame.text_decoration.is_some()
                || frame.text_transform.is_some()
                || frame.small_caps.is_some()
                || frame.font_weight.is_some()
                || frame.opacity.is_some()
                || frame.font_size_px.is_some()
                || frame.letter_spacing_px.is_some()
                || frame.color.is_some()
                || frame.background_color.is_some()
                || frame.outline.is_some()
                || frame.outline_width_css.is_some()
                || frame.font_family.is_some()
                || frame.font_stretch_percent.is_some()
                || frame.text_shadow.is_some()
                || frame.blur_px.is_some()
                || frame.transform.is_some()
        });
        if keyframes.len() < 2 {
            continue;
        }
        let active_duration_us = match spec.iteration_count {
            QiCutCaptionIterationCount::Finite(count_milli) => spec
                .duration_us
                .saturating_mul(u64::from(count_milli))
                .div_ceil(QICUT_CAPTION_ANIMATION_ITERATION_SCALE),
            QiCutCaptionIterationCount::Infinite => cue_duration_us
                .saturating_sub(spec.delay_us)
                .min(QICUT_CAPTION_MAX_ACTIVE_ANIMATION_US.saturating_sub(spec.delay_us)),
        };
        animations.push(QiCutCaptionAnimation {
            duration_us: spec.duration_us,
            delay_us: spec.delay_us,
            active_duration_us,
            has_iterations: spec.iteration_count != QiCutCaptionIterationCount::Finite(0),
            fill: spec.fill,
            timing_function: spec.timing_function,
            direction: spec.direction,
            play_state: spec.play_state,
            keyframes,
            animate_italic,
            animate_text_decoration,
            animate_text_transform,
            animate_small_caps,
            animate_font_family,
            animate_font_stretch,
            animate_font_weight,
            animate_opacity,
            animate_font_size,
            animate_letter_spacing,
            animate_color,
            animate_background_color,
            animate_outline_color,
            animate_outline_width,
            animate_text_shadow,
            text_shadow_layer_count,
            animate_blur,
            animate_transform,
        });
    }
    if (has_infinite_animation
        || animations.iter().any(|animation| {
            matches!(
                animation.timing_function,
                QiCutCaptionTimingFunction::Steps { .. }
            ) || animation.keyframes.iter().any(|frame| {
                matches!(
                    frame.timing_function,
                    Some(QiCutCaptionTimingFunction::Steps { .. })
                )
            })
        }))
        && !qicut_caption_animation_sample_budget_fits(&animations)
    {
        return Vec::new();
    }
    animations
}

fn qicut_caption_animation_transform_translation_varies(animation: &QiCutCaptionAnimation) -> bool {
    let mut first = None;
    for transform in animation
        .keyframes
        .iter()
        .filter_map(|frame| frame.transform)
    {
        let current = (transform.translate_x_px, transform.translate_y_px);
        if let Some((first_x, first_y)) = first
            && (first_x != current.0 || first_y != current.1)
        {
            return true;
        }
        first.get_or_insert(current);
    }
    false
}

pub(super) fn qicut_caption_root_transform_is_important(
    rules: &[QiCutCaptionRule],
    cue_id: &str,
    style: &QiCutCaptionStyle,
) -> bool {
    qicut_caption_important_animation_properties(rules, cue_id, &[], None, false, style).transform
}

pub(super) fn qicut_caption_animation_transform_translation_ranges(
    animations: &[QiCutCaptionAnimation],
) -> Vec<(u64, u64)> {
    animations
        .iter()
        .filter(|animation| {
            animation.animate_transform
                && animation.has_iterations
                && animation.play_state == QiCutCaptionAnimationPlayState::Running
                && animation.active_duration_us > 0
                && qicut_caption_animation_transform_translation_varies(animation)
        })
        .map(|animation| {
            (
                animation.delay_us,
                animation
                    .delay_us
                    .saturating_add(animation.active_duration_us),
            )
        })
        .collect()
}

pub(super) fn qicut_caption_animation_transform_translation_at(
    style: &QiCutCaptionStyle,
    base_style: &QiCutCaptionStyle,
    animations: &[QiCutCaptionAnimation],
    elapsed_us: u64,
    important_transform: bool,
) -> (f64, f64) {
    let static_translation = || {
        (
            f64::from(style.static_transform_translate_x_hundredths_px) / 100.0,
            f64::from(style.static_transform_translate_y_hundredths_px) / 100.0,
        )
    };
    if important_transform
        || !animations.iter().any(|animation| {
            animation.animate_transform
                && qicut_caption_animation_progress_at(animation, elapsed_us).is_some()
        })
    {
        return static_translation();
    }
    let (_, values) =
        qicut_caption_animation_group_values_at(animations, style, base_style, elapsed_us);
    (
        values.transform.translate_x_px,
        values.transform.translate_y_px,
    )
}

pub(super) fn qicut_caption_animation_discrete_boundaries(
    animations: &[QiCutCaptionAnimation],
) -> Vec<u64> {
    let mut boundaries = Vec::new();
    for animation in animations {
        if animation.play_state == QiCutCaptionAnimationPlayState::Paused
            || (!animation.animate_italic
                && !animation.animate_text_decoration
                && !animation.animate_text_transform
                && !animation.animate_small_caps
                && !animation.animate_font_family
                && !animation.animate_font_weight)
        {
            continue;
        }
        let cycle_count = qicut_caption_animation_cycle_count(animation);
        let active_end_us = animation
            .delay_us
            .saturating_add(animation.active_duration_us);
        for iteration in 0..cycle_count {
            let iteration_start_us = animation
                .delay_us
                .saturating_add(iteration.saturating_mul(animation.duration_us));
            if iteration_start_us >= active_end_us {
                break;
            }
            if iteration > 0 {
                boundaries.push(qicut_caption_quantize_ass_boundary(iteration_start_us));
            }
            let reversed = qicut_caption_animation_iteration_is_reversed(animation, iteration);
            if animation.animate_italic {
                qicut_caption_animation_discrete_property_boundaries(
                    animation,
                    iteration_start_us,
                    active_end_us,
                    reversed,
                    |frame| frame.italic,
                    &mut boundaries,
                );
            }
            if animation.animate_text_decoration {
                qicut_caption_animation_discrete_property_boundaries(
                    animation,
                    iteration_start_us,
                    active_end_us,
                    reversed,
                    |frame| frame.text_decoration,
                    &mut boundaries,
                );
            }
            if animation.animate_text_transform {
                qicut_caption_animation_discrete_property_boundaries(
                    animation,
                    iteration_start_us,
                    active_end_us,
                    reversed,
                    |frame| frame.text_transform,
                    &mut boundaries,
                );
            }
            if animation.animate_small_caps {
                qicut_caption_animation_discrete_property_boundaries(
                    animation,
                    iteration_start_us,
                    active_end_us,
                    reversed,
                    |frame| frame.small_caps,
                    &mut boundaries,
                );
            }
            if animation.animate_font_family {
                qicut_caption_animation_discrete_property_boundaries(
                    animation,
                    iteration_start_us,
                    active_end_us,
                    reversed,
                    |frame| frame.font_family.clone(),
                    &mut boundaries,
                );
            }
            if animation.animate_font_weight {
                qicut_caption_animation_font_weight_boundaries(
                    animation,
                    iteration_start_us,
                    active_end_us,
                    reversed,
                    &mut boundaries,
                );
            }
        }
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    boundaries
}

fn qicut_caption_animation_discrete_property_boundaries<T: Clone + PartialEq>(
    animation: &QiCutCaptionAnimation,
    iteration_start_us: u64,
    active_end_us: u64,
    reversed: bool,
    value: impl Fn(&QiCutCaptionAnimationKeyframe) -> Option<T> + Copy,
    boundaries: &mut Vec<u64>,
) {
    let frames = animation
        .keyframes
        .iter()
        .filter_map(|frame| value(frame).map(|value| (frame.progress, value)))
        .collect::<Vec<_>>();
    for pair in frames.windows(2) {
        let [(left_progress, left_value), (right_progress, right_value)] = pair else {
            continue;
        };
        if left_value == right_value {
            continue;
        }
        let timing_function = qicut_caption_animation_keyframe_timing_function(
            animation,
            if reversed {
                *right_progress
            } else {
                *left_progress
            },
        );
        let progress_span = right_progress - left_progress;
        for transition_progress in
            qicut_caption_animation_timing_thresholds(timing_function, reversed, 0.5, true)
        {
            let time_progress = if reversed {
                1.0 - right_progress + progress_span * transition_progress
            } else {
                left_progress + progress_span * transition_progress
            };
            let transition_us = iteration_start_us.saturating_add(
                (time_progress.clamp(0.0, 1.0) * animation.duration_us as f64).ceil() as u64,
            );
            if transition_us > iteration_start_us && transition_us < active_end_us {
                boundaries.push(qicut_caption_quantize_ass_boundary(transition_us));
            }
        }
    }
}

fn qicut_caption_animation_font_weight_boundaries(
    animation: &QiCutCaptionAnimation,
    iteration_start_us: u64,
    active_end_us: u64,
    reversed: bool,
    boundaries: &mut Vec<u64>,
) {
    let frames = animation
        .keyframes
        .iter()
        .filter_map(|frame| {
            frame
                .font_weight
                .map(|weight| (frame.progress, f64::from(weight)))
        })
        .collect::<Vec<_>>();
    for pair in frames.windows(2) {
        let [(left_progress, left_weight), (right_progress, right_weight)] = pair else {
            continue;
        };
        let left_bold = *left_weight >= 600.0;
        let right_bold = *right_weight >= 600.0;
        if left_bold == right_bold || (right_weight - left_weight).abs() < f64::EPSILON {
            continue;
        }
        let threshold = ((600.0 - left_weight) / (right_weight - left_weight)).clamp(0.0, 1.0);
        let timing_function = qicut_caption_animation_keyframe_timing_function(
            animation,
            if reversed {
                *right_progress
            } else {
                *left_progress
            },
        );
        let progress_span = right_progress - left_progress;
        for transition_progress in qicut_caption_animation_timing_thresholds(
            timing_function,
            reversed,
            threshold,
            right_weight > left_weight,
        ) {
            let time_progress = if reversed {
                1.0 - right_progress + progress_span * transition_progress
            } else {
                left_progress + progress_span * transition_progress
            };
            let transition_us = iteration_start_us.saturating_add(
                (time_progress.clamp(0.0, 1.0) * animation.duration_us as f64).ceil() as u64,
            );
            if transition_us > iteration_start_us && transition_us < active_end_us {
                boundaries.push(qicut_caption_quantize_ass_boundary(transition_us));
            }
        }
    }
}

fn qicut_caption_animation_timing_thresholds(
    timing_function: QiCutCaptionTimingFunction,
    reversed: bool,
    threshold: f64,
    increasing: bool,
) -> Vec<f64> {
    let sample_count = match timing_function {
        QiCutCaptionTimingFunction::CubicBezier(_) => 256,
        QiCutCaptionTimingFunction::Steps { count, .. } => {
            usize::from(count).saturating_mul(2).max(2)
        }
    };
    let switched = |progress| {
        let value = qicut_caption_timing_function_value(timing_function, progress, reversed, false);
        if increasing {
            value >= threshold
        } else {
            value <= threshold
        }
    };
    let mut thresholds = Vec::new();
    let mut left = 0.0;
    let mut left_state = switched(left);
    for index in 1..=sample_count {
        let right = index as f64 / sample_count as f64;
        let right_state = switched(right);
        if left_state != right_state {
            let (mut low, mut high) = (left, right);
            for _ in 0..32 {
                let middle = (low + high) * 0.5;
                if switched(middle) == left_state {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            thresholds.push(high);
        }
        left = right;
        left_state = right_state;
    }
    thresholds
}

fn qicut_caption_quantize_ass_boundary(time_us: u64) -> u64 {
    time_us.saturating_add(9_999) / 10_000 * 10_000
}

pub(super) fn qicut_caption_has_state_animation(
    rules: &[QiCutCaptionRule],
    cue_id: &str,
    state: QiCutCaptionPseudoState,
) -> bool {
    rules.iter().any(|rule| {
        rule.selector.is_root_selector()
            && rule.selector.matches_cue(cue_id)
            && rule.selector.state == Some(state)
            && rule
                .declarations
                .iter()
                .chain(&rule.important_declarations)
                .any(|(property, _)| property == "animation" || property.starts_with("animation-"))
    })
}

fn qicut_caption_ensure_italic_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: bool,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.italic.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: Some(value),
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_text_decoration_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: QiCutCaptionTextDecoration,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.text_decoration.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: Some(value),
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_text_transform_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: QiCutCaptionTextTransform,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.text_transform.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: Some(value),
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_small_caps_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: bool,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.small_caps.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: Some(value),
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_font_family_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: String,
) {
    if keyframes
        .iter()
        .any(|frame| frame.progress == progress && frame.font_family.is_some())
    {
        return;
    }
    keyframes.push(QiCutCaptionAnimationKeyframe {
        progress,
        timing_function: None,
        font_family: Some(value),
        font_stretch_percent: None,
        italic: None,
        text_decoration: None,
        text_transform: None,
        small_caps: None,
        font_weight: None,
        opacity: None,
        font_size_css: None,
        font_size_px: None,
        letter_spacing_css: None,
        letter_spacing_px: None,
        color: None,
        background_color: None,
        outline: None,
        outline_width_css: None,
        text_shadow: None,
        blur_px: None,
        filter_css: None,
        transform: None,
    });
}

fn qicut_caption_ensure_font_weight_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: u16,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.font_weight.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: Some(value),
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_opacity_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: f64,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.opacity.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: Some(value),
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_font_size_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: f64,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.font_size_px.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: Some(value),
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_color_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: QiCutCaptionColor,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.color.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: Some(value),
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_background_color_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: QiCutCaptionColor,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.background_color.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: Some(value),
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_text_shadow_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: QiCutCaptionTextShadowList,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.text_shadow.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: Some(value),
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_blur_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: f64,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.blur_px.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: Some(value),
            transform: None,
        });
    }
}

fn qicut_caption_ensure_letter_spacing_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: f64,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.letter_spacing_px.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: Some(value),
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: None,
        });
    }
}

fn qicut_caption_ensure_transform_endpoint(
    keyframes: &mut Vec<QiCutCaptionAnimationKeyframe>,
    progress: f64,
    value: QiCutCaptionTransform,
) {
    if let Some(frame) = keyframes
        .iter_mut()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
    {
        frame.transform.get_or_insert(value);
    } else {
        keyframes.push(QiCutCaptionAnimationKeyframe {
            progress,
            timing_function: None,
            font_family: None,
            font_stretch_percent: None,
            italic: None,
            text_decoration: None,
            text_transform: None,
            small_caps: None,
            font_weight: None,
            opacity: None,
            font_size_px: None,
            font_size_css: None,
            letter_spacing_px: None,
            letter_spacing_css: None,
            color: None,
            background_color: None,
            outline: None,
            outline_width_css: None,
            text_shadow: None,
            filter_css: None,
            blur_px: None,
            transform: Some(value),
        });
    }
}

fn qicut_caption_parse_animation_shorthand(value: &str) -> Option<QiCutCaptionAnimationSpec> {
    if qicut_caption_style_css_split_tokens(value, ',').len() != 1 {
        return None;
    }
    let tokens = qicut_caption_whitespace_tokens(value);
    let mut name = None;
    let mut duration_us = None;
    let mut delay_us = 0;
    let mut has_delay = false;
    let mut fill = QiCutCaptionAnimationFill::None;
    let mut timing_function = None;
    let mut iteration_count = QiCutCaptionIterationCount::Finite(1_000);
    let mut has_iteration_count = false;
    let mut direction = QiCutCaptionAnimationDirection::Normal;
    let mut has_direction = false;
    let mut play_state = QiCutCaptionAnimationPlayState::Running;
    let mut has_play_state = false;
    for token in tokens {
        if let Some(time) = qicut_caption_animation_time(token) {
            if duration_us.is_none() {
                duration_us = Some(time);
            } else if !has_delay {
                delay_us = time;
                has_delay = true;
            } else {
                return None;
            }
            continue;
        }
        if let Some(function) = qicut_caption_animation_timing_function(token) {
            if timing_function.replace(function).is_some() {
                return None;
            }
            continue;
        }
        match token.to_ascii_lowercase().as_str() {
            "forwards" => fill = QiCutCaptionAnimationFill::Forwards,
            "backwards" => fill = QiCutCaptionAnimationFill::Backwards,
            "both" => fill = QiCutCaptionAnimationFill::Both,
            "none" => fill = QiCutCaptionAnimationFill::None,
            "normal" => {}
            "reverse" | "alternate" | "alternate-reverse" => {
                if has_direction {
                    return None;
                }
                direction = match token.to_ascii_lowercase().as_str() {
                    "reverse" => QiCutCaptionAnimationDirection::Reverse,
                    "alternate" => QiCutCaptionAnimationDirection::Alternate,
                    _ => QiCutCaptionAnimationDirection::AlternateReverse,
                };
                has_direction = true;
            }
            "running" | "paused" => {
                if has_play_state {
                    return None;
                }
                play_state = if token.eq_ignore_ascii_case("paused") {
                    QiCutCaptionAnimationPlayState::Paused
                } else {
                    QiCutCaptionAnimationPlayState::Running
                };
                has_play_state = true;
            }
            token if !has_iteration_count => {
                let Some(count) = qicut_caption_parse_iteration_count(token) else {
                    if name.is_none() && qicut_caption_style_css_identifier(token) {
                        name = Some(token.to_owned());
                        continue;
                    }
                    return None;
                };
                iteration_count = count;
                has_iteration_count = true;
            }
            token if name.is_none() && qicut_caption_style_css_identifier(token) => {
                name = Some(token.to_owned());
            }
            _ => return None,
        }
    }
    Some(QiCutCaptionAnimationSpec {
        name,
        duration_us: duration_us.unwrap_or_default(),
        delay_us,
        fill,
        timing_function: timing_function.unwrap_or_else(qicut_caption_default_timing_function),
        iteration_count,
        direction,
        play_state,
    })
}

fn qicut_caption_parse_animation_values<T>(
    value: &str,
    mut parse: impl FnMut(&str) -> Option<T>,
) -> Option<Vec<T>> {
    let values = qicut_caption_style_css_split_tokens(value, ',');
    if values.is_empty() || values.len() > QICUT_CAPTION_MAX_ANIMATIONS {
        return None;
    }
    values.iter().map(|value| parse(value)).collect()
}

fn qicut_caption_parse_iteration_count(value: &str) -> Option<QiCutCaptionIterationCount> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("infinite") {
        return Some(QiCutCaptionIterationCount::Infinite);
    }
    if value.matches('.').count() > 1 {
        return None;
    }
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if (whole.is_empty() && fraction.is_empty())
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 3
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let whole = if whole.is_empty() {
        0
    } else {
        whole.parse::<u32>().ok()?
    };
    let fractional_milli = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<u32>().ok()?.saturating_mul(100),
        2 => fraction.parse::<u32>().ok()?.saturating_mul(10),
        3 => fraction.parse::<u32>().ok()?,
        _ => return None,
    };
    whole
        .checked_mul(QICUT_CAPTION_ANIMATION_ITERATION_SCALE as u32)?
        .checked_add(fractional_milli)
        .filter(|count| *count <= QICUT_CAPTION_MAX_ANIMATION_ITERATION_COUNT_MILLI)
        .map(QiCutCaptionIterationCount::Finite)
}

fn qicut_caption_validate_animation_values(
    value: &str,
    valid: impl Fn(&str) -> bool,
) -> Option<()> {
    qicut_caption_parse_animation_values(value, |token| valid(token).then_some(()))?;
    Some(())
}

fn qicut_caption_animation_timing_function(value: &str) -> Option<QiCutCaptionTimingFunction> {
    let normalized = value.trim().to_ascii_lowercase();
    let timing_function = match normalized.as_str() {
        "linear" => QiCutCaptionTimingFunction::CubicBezier(QiCutCaptionBezier {
            x1: 0.0,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
        }),
        "ease" => qicut_caption_default_timing_function(),
        "ease-in" => QiCutCaptionTimingFunction::CubicBezier(QiCutCaptionBezier {
            x1: 0.42,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
        }),
        "ease-out" => QiCutCaptionTimingFunction::CubicBezier(QiCutCaptionBezier {
            x1: 0.0,
            y1: 0.0,
            x2: 0.58,
            y2: 1.0,
        }),
        "ease-in-out" => QiCutCaptionTimingFunction::CubicBezier(QiCutCaptionBezier {
            x1: 0.42,
            y1: 0.0,
            x2: 0.58,
            y2: 1.0,
        }),
        "step-start" => QiCutCaptionTimingFunction::Steps {
            count: 1,
            position: QiCutCaptionStepPosition::Start,
        },
        "step-end" => QiCutCaptionTimingFunction::Steps {
            count: 1,
            position: QiCutCaptionStepPosition::End,
        },
        _ => {
            if let Some(inner) = normalized
                .strip_prefix("steps(")
                .and_then(|value| value.strip_suffix(')'))
            {
                return qicut_caption_parse_steps_timing_function(inner);
            }
            return qicut_caption_animation_bezier(value)
                .map(QiCutCaptionTimingFunction::CubicBezier);
        }
    };
    Some(timing_function)
}

fn qicut_caption_default_bezier() -> QiCutCaptionBezier {
    QiCutCaptionBezier {
        x1: 0.25,
        y1: 0.1,
        x2: 0.25,
        y2: 1.0,
    }
}

fn qicut_caption_default_timing_function() -> QiCutCaptionTimingFunction {
    QiCutCaptionTimingFunction::CubicBezier(qicut_caption_default_bezier())
}

fn qicut_caption_parse_steps_timing_function(
    arguments: &str,
) -> Option<QiCutCaptionTimingFunction> {
    let mut arguments = arguments.split(',').map(str::trim);
    let count = arguments.next()?.parse::<u8>().ok()?;
    if !(1..=QICUT_CAPTION_MAX_STEPS).contains(&count) {
        return None;
    }
    let position = match arguments
        .next()
        .unwrap_or("end")
        .to_ascii_lowercase()
        .as_str()
    {
        "jump-start" | "start" => QiCutCaptionStepPosition::Start,
        "jump-end" | "end" => QiCutCaptionStepPosition::End,
        "jump-none" => QiCutCaptionStepPosition::None,
        "jump-both" => QiCutCaptionStepPosition::Both,
        _ => return None,
    };
    if arguments.next().is_some() || (position == QiCutCaptionStepPosition::None && count < 2) {
        return None;
    }
    Some(QiCutCaptionTimingFunction::Steps { count, position })
}

fn qicut_caption_reverse_bezier(bezier: QiCutCaptionBezier) -> QiCutCaptionBezier {
    QiCutCaptionBezier {
        x1: 1.0 - bezier.x2,
        y1: 1.0 - bezier.y2,
        x2: 1.0 - bezier.x1,
        y2: 1.0 - bezier.y1,
    }
}

fn qicut_caption_animation_time(value: &str) -> Option<u64> {
    let normalized = value.trim().to_ascii_lowercase();
    let value = normalized.as_str();
    let (number, scale) = if let Some(number) = value.strip_suffix("ms") {
        (number.trim(), 1_000.0)
    } else {
        (value.strip_suffix('s')?.trim(), 1_000_000.0)
    };
    let microseconds = number.parse::<f64>().ok()? * scale;
    (microseconds.is_finite() && (0.0..=86_400_000_000.0).contains(&microseconds))
        .then_some(microseconds.round() as u64)
}

fn qicut_caption_whitespace_tokens(value: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut depth = 0_i32;
    for (index, character) in value.char_indices() {
        match character {
            '(' => {
                depth += 1;
                start.get_or_insert(index);
            }
            ')' => depth = depth.saturating_sub(1),
            character if character.is_ascii_whitespace() && depth == 0 => {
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

fn qicut_caption_animation_bezier(value: &str) -> Option<QiCutCaptionBezier> {
    let value = value.trim();
    let prefix = value.get(..13)?;
    if !prefix.eq_ignore_ascii_case("cubic-bezier(") {
        return None;
    }
    let inner = value.get(13..)?.strip_suffix(')')?;
    let values = inner
        .split(',')
        .map(|value| value.trim().parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;
    let [x1, y1, x2, y2] = values.as_slice() else {
        return None;
    };
    if ![x1, y1, x2, y2].into_iter().all(|value| value.is_finite())
        || !(0.0..=1.0).contains(x1)
        || !(0.0..=1.0).contains(x2)
        || !(-4.0..=4.0).contains(y1)
        || !(-4.0..=4.0).contains(y2)
    {
        return None;
    }
    Some(QiCutCaptionBezier {
        x1: *x1,
        y1: *y1,
        x2: *x2,
        y2: *y2,
    })
}

pub(super) fn qicut_caption_animation_tags(
    style: &QiCutCaptionStyle,
    base_style: &QiCutCaptionStyle,
    animations: &[QiCutCaptionAnimation],
    elapsed_us: u64,
    important_properties: QiCutCaptionAnimationProperties,
    shadow_target: QiCutCaptionAnimationShadowTarget,
    animated_text_transform: &mut Option<QiCutCaptionTextTransform>,
) -> String {
    let (shadow_layer_index, split_shadow_layers) = match shadow_target {
        QiCutCaptionAnimationShadowTarget::Main => (None, false),
        QiCutCaptionAnimationShadowTarget::SplitMain => (None, true),
        QiCutCaptionAnimationShadowTarget::Layer(index) => (Some(index), true),
    };
    let is_shadow_layer = matches!(shadow_target, QiCutCaptionAnimationShadowTarget::Layer(_));
    let animations = animations
        .iter()
        .cloned()
        .map(|mut animation| {
            animation.animate_italic &= !important_properties.italic;
            animation.animate_text_decoration &= !important_properties.text_decoration;
            animation.animate_text_transform &= !important_properties.text_transform;
            animation.animate_small_caps &= !important_properties.small_caps;
            animation.animate_font_family &= !important_properties.font_family;
            animation.animate_font_stretch &= !important_properties.font_stretch;
            animation.animate_font_weight &= !important_properties.font_weight;
            animation.animate_opacity &= !important_properties.opacity;
            animation.animate_font_size &= !important_properties.font_size;
            animation.animate_letter_spacing &= !important_properties.letter_spacing;
            animation.animate_color &= !important_properties.color;
            animation.animate_background_color &=
                !important_properties.background_color && !is_shadow_layer;
            animation.animate_outline_color &=
                !important_properties.outline_color && !is_shadow_layer;
            animation.animate_outline_width &=
                !important_properties.outline_width && !is_shadow_layer;
            animation.animate_text_shadow &= !important_properties.text_shadow
                && (!split_shadow_layers
                    || shadow_layer_index
                        .is_some_and(|index| index < animation.text_shadow_layer_count));
            animation.animate_blur &= !important_properties.blur;
            animation.animate_transform &= !important_properties.transform;
            animation
        })
        .filter(|animation| {
            animation.animate_italic
                || animation.animate_text_decoration
                || animation.animate_text_transform
                || animation.animate_small_caps
                || animation.animate_font_family
                || animation.animate_font_stretch
                || animation.animate_font_weight
                || animation.animate_opacity
                || animation.animate_font_size
                || animation.animate_letter_spacing
                || animation.animate_color
                || animation.animate_background_color
                || animation.animate_outline_color
                || animation.animate_outline_width
                || animation.animate_text_shadow
                || animation.animate_blur
                || animation.animate_transform
        })
        .collect::<Vec<_>>();
    let (properties, current) =
        qicut_caption_animation_group_values_at(&animations, style, base_style, elapsed_us);
    if properties.is_empty() {
        return String::new();
    }
    if properties.text_transform {
        *animated_text_transform = Some(current.text_transform);
    }
    let shadow_index = shadow_layer_index.unwrap_or(0);
    let mut tags = qicut_caption_animation_value_tags(style, properties, current, shadow_index);
    let transition_properties = QiCutCaptionAnimationProperties {
        italic: false,
        text_decoration: false,
        text_transform: false,
        small_caps: false,
        font_family: false,
        font_weight: false,
        ..properties
    };
    if transition_properties.is_empty() {
        return tags;
    }
    let mut sample_times = Vec::new();
    for animation in &animations {
        if animation.play_state == QiCutCaptionAnimationPlayState::Paused {
            continue;
        }
        let active_duration_us = qicut_caption_animation_active_duration_us(animation);
        let animation_end_us = animation.delay_us.saturating_add(active_duration_us);
        let cycle_count = qicut_caption_animation_cycle_count(animation);
        if cycle_count == 0 || elapsed_us < animation.delay_us || elapsed_us >= animation_end_us {
            continue;
        }
        let active_elapsed_us = elapsed_us.saturating_sub(animation.delay_us);
        let current_iteration =
            (active_elapsed_us / animation.duration_us.max(1)).min(cycle_count.saturating_sub(1));
        'iterations: for iteration in current_iteration..cycle_count {
            let iteration_start_us = animation
                .delay_us
                .saturating_add(iteration.saturating_mul(animation.duration_us));
            let iteration_end_us = iteration_start_us
                .saturating_add(animation.duration_us)
                .min(animation_end_us);
            if iteration > current_iteration && iteration_start_us > elapsed_us {
                qicut_caption_push_iteration_boundary_samples(
                    &mut sample_times,
                    iteration_start_us,
                    elapsed_us,
                );
            }
            let reversed = qicut_caption_animation_iteration_is_reversed(animation, iteration);
            let time_progress = active_elapsed_us
                .saturating_sub(iteration.saturating_mul(animation.duration_us))
                as f64
                / animation.duration_us.max(1) as f64;
            let current_keyframe_progress = if reversed {
                1.0 - time_progress
            } else {
                time_progress
            };
            for pair in animation.keyframes.windows(2) {
                let left = &pair[0];
                let right = &pair[1];
                let timing_function = if reversed {
                    right.timing_function.unwrap_or(animation.timing_function)
                } else {
                    left.timing_function.unwrap_or(animation.timing_function)
                };
                if (!reversed && right.progress <= current_keyframe_progress)
                    || (reversed && left.progress >= current_keyframe_progress)
                {
                    continue;
                }
                let interval_start = if reversed {
                    right.progress.min(current_keyframe_progress)
                } else {
                    left.progress.max(current_keyframe_progress)
                };
                if matches!(timing_function, QiCutCaptionTimingFunction::CubicBezier(_)) {
                    for sample_index in 1..=QICUT_CAPTION_ANIMATION_SAMPLES_PER_STOP {
                        let sample_progress = left.progress
                            + (right.progress - left.progress) * sample_index as f64
                                / QICUT_CAPTION_ANIMATION_SAMPLES_PER_STOP as f64;
                        let sample_time_progress = if reversed {
                            1.0 - sample_progress
                        } else {
                            sample_progress
                        };
                        let absolute_us = iteration_start_us.saturating_add(
                            (sample_time_progress * animation.duration_us as f64).round() as u64,
                        );
                        let after_current = if reversed {
                            sample_progress < interval_start
                        } else {
                            sample_progress > interval_start
                        };
                        if after_current
                            && absolute_us > elapsed_us
                            && absolute_us <= iteration_end_us
                        {
                            sample_times.push(absolute_us);
                        }
                        if sample_times.len() >= QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE {
                            break 'iterations;
                        }
                    }
                }
                if let QiCutCaptionTimingFunction::Steps { count, .. } = timing_function {
                    if left.progress > 0.0 {
                        let boundary_progress = if reversed {
                            1.0 - left.progress
                        } else {
                            left.progress
                        };
                        let boundary_us = iteration_start_us.saturating_add(
                            (boundary_progress * animation.duration_us as f64).round() as u64,
                        );
                        qicut_caption_push_step_boundary_samples(
                            &mut sample_times,
                            boundary_us,
                            elapsed_us,
                            iteration_start_us,
                            iteration_end_us,
                        );
                    }
                    for step in 1..count {
                        let step_progress =
                            (right.progress - left.progress) * f64::from(step) / f64::from(count);
                        let sample_progress = if reversed {
                            right.progress - step_progress
                        } else {
                            left.progress + step_progress
                        };
                        let after_current = if reversed {
                            sample_progress < interval_start
                        } else {
                            sample_progress > interval_start
                        };
                        if !after_current {
                            continue;
                        }
                        let sample_time_progress = if reversed {
                            1.0 - sample_progress
                        } else {
                            sample_progress
                        };
                        let boundary_us = iteration_start_us.saturating_add(
                            (sample_time_progress * animation.duration_us as f64).round() as u64,
                        );
                        qicut_caption_push_step_boundary_samples(
                            &mut sample_times,
                            boundary_us,
                            elapsed_us,
                            iteration_start_us,
                            iteration_end_us,
                        );
                        if sample_times.len() >= QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE {
                            break 'iterations;
                        }
                    }
                }
            }
            if sample_times.len() >= QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE {
                break;
            }
        }
        qicut_caption_push_iteration_boundary_samples(
            &mut sample_times,
            animation_end_us,
            elapsed_us,
        );
        if sample_times.len() >= QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE {
            break;
        }
    }
    sample_times.sort_unstable();
    sample_times.dedup();
    let mut previous_ms = 0_u64;
    for sample_time_us in sample_times {
        let end_ms = sample_time_us.saturating_sub(elapsed_us).div_ceil(1_000);
        if end_ms <= previous_ms {
            continue;
        }
        let (_, sample_values) =
            qicut_caption_animation_group_values_at(&animations, style, base_style, sample_time_us);
        let animated_tags = qicut_caption_animation_value_tags(
            style,
            transition_properties,
            sample_values,
            shadow_index,
        );
        if animated_tags.is_empty() {
            continue;
        }
        tags.push_str(&format!("\\t({previous_ms},{end_ms},1,{animated_tags})"));
        previous_ms = end_ms;
    }
    tags
}

fn qicut_caption_animation_progress_at(
    animation: &QiCutCaptionAnimation,
    elapsed_us: u64,
) -> Option<(f64, bool, bool)> {
    if !animation.has_iterations {
        return None;
    }
    let elapsed_us = if animation.play_state == QiCutCaptionAnimationPlayState::Paused {
        0
    } else {
        elapsed_us
    };
    let active_duration_us = qicut_caption_animation_active_duration_us(animation);
    let animation_end_us = animation.delay_us.saturating_add(active_duration_us);
    if elapsed_us < animation.delay_us {
        match animation.fill {
            QiCutCaptionAnimationFill::Backwards | QiCutCaptionAnimationFill::Both => {
                let (progress, reversed) =
                    qicut_caption_animation_directed_progress(animation, 0, 0.0);
                Some((progress, reversed, true))
            }
            QiCutCaptionAnimationFill::None | QiCutCaptionAnimationFill::Forwards => None,
        }
    } else if elapsed_us >= animation_end_us {
        match animation.fill {
            QiCutCaptionAnimationFill::Forwards | QiCutCaptionAnimationFill::Both => {
                let cycle_count = qicut_caption_animation_cycle_count(animation);
                let last_iteration = cycle_count.saturating_sub(1);
                let (progress, reversed) = qicut_caption_animation_directed_progress(
                    animation,
                    last_iteration,
                    qicut_caption_animation_final_iteration_progress(animation),
                );
                Some((progress, reversed, false))
            }
            QiCutCaptionAnimationFill::None | QiCutCaptionAnimationFill::Backwards => None,
        }
    } else {
        let active_elapsed_us = elapsed_us.saturating_sub(animation.delay_us);
        let iteration = active_elapsed_us / animation.duration_us.max(1);
        let iteration_progress = (active_elapsed_us % animation.duration_us.max(1)) as f64
            / animation.duration_us.max(1) as f64;
        let (progress, reversed) =
            qicut_caption_animation_directed_progress(animation, iteration, iteration_progress);
        Some((progress, reversed, false))
    }
}

fn qicut_caption_animation_final_iteration_progress(animation: &QiCutCaptionAnimation) -> f64 {
    if animation.duration_us == 0 {
        return 1.0;
    }
    let fractional_duration_us = animation.active_duration_us % animation.duration_us;
    if fractional_duration_us == 0 {
        1.0
    } else {
        fractional_duration_us as f64 / animation.duration_us as f64
    }
}

fn qicut_caption_animation_directed_progress(
    animation: &QiCutCaptionAnimation,
    iteration: u64,
    time_progress: f64,
) -> (f64, bool) {
    let reversed = qicut_caption_animation_iteration_is_reversed(animation, iteration);
    (
        if reversed {
            1.0 - time_progress
        } else {
            time_progress
        },
        reversed,
    )
}

fn qicut_caption_animation_iteration_is_reversed(
    animation: &QiCutCaptionAnimation,
    iteration: u64,
) -> bool {
    match animation.direction {
        QiCutCaptionAnimationDirection::Normal => false,
        QiCutCaptionAnimationDirection::Reverse => true,
        QiCutCaptionAnimationDirection::Alternate => iteration % 2 == 1,
        QiCutCaptionAnimationDirection::AlternateReverse => iteration.is_multiple_of(2),
    }
}

fn qicut_caption_animation_active_duration_us(animation: &QiCutCaptionAnimation) -> u64 {
    animation.active_duration_us
}

fn qicut_caption_animation_cycle_count(animation: &QiCutCaptionAnimation) -> u64 {
    animation
        .active_duration_us
        .div_ceil(animation.duration_us.max(1))
}

fn qicut_caption_animation_sample_budget_fits(animations: &[QiCutCaptionAnimation]) -> bool {
    let mut estimated_sample_count = 0_u64;
    for animation in animations {
        let cycles = qicut_caption_animation_cycle_count(animation);
        let keyframe_intervals = animation.keyframes.len().saturating_sub(1) as u64;
        let internal_keyframe_boundaries = keyframe_intervals.saturating_sub(1);
        let samples_per_cycle = animation
            .keyframes
            .windows(2)
            .map(
                |pair| match pair[0].timing_function.unwrap_or(animation.timing_function) {
                    QiCutCaptionTimingFunction::CubicBezier(_) => {
                        QICUT_CAPTION_ANIMATION_SAMPLES_PER_STOP as u64
                    }
                    QiCutCaptionTimingFunction::Steps { count, .. } => {
                        u64::from(count.saturating_sub(1)).saturating_mul(2)
                    }
                },
            )
            .fold(
                2_u64.saturating_add(internal_keyframe_boundaries.saturating_mul(2)),
                u64::saturating_add,
            );
        estimated_sample_count =
            estimated_sample_count.saturating_add(cycles.saturating_mul(samples_per_cycle));
        if estimated_sample_count > QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE as u64 {
            return false;
        }
    }
    true
}

fn qicut_caption_push_iteration_boundary_samples(
    sample_times: &mut Vec<u64>,
    boundary_us: u64,
    elapsed_us: u64,
) {
    let near_boundary_us = boundary_us.saturating_sub(1_000);
    if near_boundary_us > elapsed_us
        && sample_times.len() < QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE
    {
        sample_times.push(near_boundary_us);
    }
    if boundary_us > elapsed_us && sample_times.len() < QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE
    {
        sample_times.push(boundary_us);
    }
}

fn qicut_caption_push_step_boundary_samples(
    sample_times: &mut Vec<u64>,
    boundary_us: u64,
    elapsed_us: u64,
    iteration_start_us: u64,
    iteration_end_us: u64,
) {
    if boundary_us <= elapsed_us || boundary_us > iteration_end_us {
        return;
    }
    let before_boundary_us = boundary_us.saturating_sub(1_000).max(iteration_start_us);
    if before_boundary_us > elapsed_us
        && sample_times.len() < QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE
    {
        sample_times.push(before_boundary_us);
    }
    if sample_times.len() < QICUT_CAPTION_MAX_ANIMATION_SAMPLES_PER_CUE {
        sample_times.push(boundary_us);
    }
}

fn qicut_caption_animation_group_values_at(
    animations: &[QiCutCaptionAnimation],
    style: &QiCutCaptionStyle,
    base_style: &QiCutCaptionStyle,
    elapsed_us: u64,
) -> (QiCutCaptionAnimationProperties, QiCutCaptionAnimationValues) {
    let mut properties = QiCutCaptionAnimationProperties::default();
    let mut values = QiCutCaptionAnimationValues {
        font_family: style.font_family.clone(),
        italic: style.italic,
        text_decoration: QiCutCaptionTextDecoration {
            underline: style.underline,
            strike: style.strike,
        },
        text_transform: style.text_transform,
        small_caps: style.small_caps,
        bold: style.bold,
        opacity: f64::from(style.opacity) / 255.0,
        font_size_px: f64::from(style.font_size_px),
        font_stretch_percent: f64::from(style.font_stretch_percent),
        letter_spacing_px: f64::from(style.letter_spacing_hundredths_px) / 100.0,
        color: style.color,
        background_color: style.background.unwrap_or_default(),
        outline_color: style.outline_color,
        outline_width_px: f64::from(style.outline_px),
        text_shadow: qicut_caption_animation_shadow_list_from_style(style),
        blur_px: f64::from(style.blur_hundredths_px) / 100.0,
        transform: QiCutCaptionTransform::IDENTITY,
    };
    for animation in animations {
        properties.include(animation);
        let Some((progress, reversed, before_timing)) =
            qicut_caption_animation_progress_at(animation, elapsed_us)
        else {
            continue;
        };
        let animated = qicut_caption_animation_values_at(
            animation,
            progress,
            reversed,
            before_timing,
            style,
            base_style,
        );
        if animation.animate_italic {
            values.italic = animated.italic;
        }
        if animation.animate_text_decoration {
            values.text_decoration = animated.text_decoration;
        }
        if animation.animate_text_transform {
            values.text_transform = animated.text_transform;
        }
        if animation.animate_small_caps {
            values.small_caps = animated.small_caps;
        }
        if animation.animate_font_family {
            values.font_family = animated.font_family.clone();
        }
        if animation.animate_font_stretch {
            values.font_stretch_percent = animated.font_stretch_percent;
        }
        if animation.animate_font_weight {
            values.bold = animated.bold;
        }
        if animation.animate_opacity {
            values.opacity = animated.opacity;
        }
        if animation.animate_font_size {
            values.font_size_px = animated.font_size_px;
        }
        if animation.animate_letter_spacing {
            values.letter_spacing_px = animated.letter_spacing_px;
        }
        if animation.animate_color {
            values.color = animated.color;
        }
        if animation.animate_background_color {
            values.background_color = animated.background_color;
        }
        if animation.animate_outline_color {
            values.outline_color = animated.outline_color;
        }
        if animation.animate_outline_width {
            values.outline_width_px = animated.outline_width_px;
        }
        if animation.animate_text_shadow {
            values.text_shadow = animated.text_shadow;
        }
        if animation.animate_blur {
            values.blur_px = animated.blur_px;
        }
        if animation.animate_transform {
            values.transform = animated.transform;
        }
    }
    (properties, values)
}

fn qicut_caption_animation_values_at(
    animation: &QiCutCaptionAnimation,
    progress: f64,
    reverse_easing: bool,
    before_timing: bool,
    style: &QiCutCaptionStyle,
    base_style: &QiCutCaptionStyle,
) -> QiCutCaptionAnimationValues {
    let font_family = if animation.animate_font_family {
        qicut_caption_animation_discrete_at(
            animation,
            progress,
            base_style.font_family.clone(),
            reverse_easing,
            before_timing,
            |frame| frame.font_family.clone(),
        )
    } else {
        style.font_family.clone()
    };
    let italic = if animation.animate_italic {
        qicut_caption_animation_discrete_at(
            animation,
            progress,
            base_style.italic,
            reverse_easing,
            before_timing,
            |frame| frame.italic,
        )
    } else {
        style.italic
    };
    let text_decoration = if animation.animate_text_decoration {
        qicut_caption_animation_discrete_at(
            animation,
            progress,
            QiCutCaptionTextDecoration {
                underline: base_style.underline,
                strike: base_style.strike,
            },
            reverse_easing,
            before_timing,
            |frame| frame.text_decoration,
        )
    } else {
        QiCutCaptionTextDecoration {
            underline: style.underline,
            strike: style.strike,
        }
    };
    let text_transform = if animation.animate_text_transform {
        qicut_caption_animation_discrete_at(
            animation,
            progress,
            base_style.text_transform,
            reverse_easing,
            before_timing,
            |frame| frame.text_transform,
        )
    } else {
        style.text_transform
    };
    let small_caps = if animation.animate_small_caps {
        qicut_caption_animation_discrete_at(
            animation,
            progress,
            base_style.small_caps,
            reverse_easing,
            before_timing,
            |frame| frame.small_caps,
        )
    } else {
        style.small_caps
    };
    let bold = if animation.animate_font_weight {
        qicut_caption_animation_number_at(
            animation,
            progress,
            if base_style.bold { 700.0 } else { 400.0 },
            reverse_easing,
            before_timing,
            |frame| frame.font_weight.map(f64::from),
        ) >= 600.0
    } else {
        style.bold
    };
    let opacity = if animation.animate_opacity {
        qicut_caption_animation_number_at(
            animation,
            progress,
            f64::from(base_style.opacity) / 255.0,
            reverse_easing,
            before_timing,
            |frame| frame.opacity,
        )
    } else {
        f64::from(style.opacity) / 255.0
    };
    let font_size_px = if animation.animate_font_size {
        qicut_caption_animation_number_at(
            animation,
            progress,
            f64::from(base_style.font_size_px),
            reverse_easing,
            before_timing,
            |frame| frame.font_size_px,
        )
    } else {
        f64::from(style.font_size_px)
    };
    let font_stretch_percent = if animation.animate_font_stretch {
        qicut_caption_animation_number_at(
            animation,
            progress,
            f64::from(base_style.font_stretch_percent),
            reverse_easing,
            before_timing,
            |frame| frame.font_stretch_percent,
        )
    } else {
        f64::from(style.font_stretch_percent)
    };
    let letter_spacing_px = if animation.animate_letter_spacing {
        qicut_caption_animation_number_at(
            animation,
            progress,
            f64::from(base_style.letter_spacing_hundredths_px) / 100.0,
            reverse_easing,
            before_timing,
            |frame| frame.letter_spacing_px,
        )
    } else {
        f64::from(style.letter_spacing_hundredths_px) / 100.0
    };
    let color = if animation.animate_color {
        qicut_caption_animation_color_at(
            animation,
            progress,
            base_style.color,
            reverse_easing,
            before_timing,
            |frame| frame.color,
        )
    } else {
        style.color
    };
    let background_color = if animation.animate_background_color {
        qicut_caption_animation_color_at(
            animation,
            progress,
            base_style.background.unwrap_or_default(),
            reverse_easing,
            before_timing,
            |frame| frame.background_color,
        )
    } else {
        style.background.unwrap_or_default()
    };
    let outline_color = if animation.animate_outline_color {
        qicut_caption_animation_color_at(
            animation,
            progress,
            base_style.outline_color,
            reverse_easing,
            before_timing,
            |frame| frame.outline.and_then(|outline| outline.color),
        )
    } else {
        style.outline_color
    };
    let outline_width_px = if animation.animate_outline_width {
        qicut_caption_animation_number_at(
            animation,
            progress,
            f64::from(base_style.outline_px),
            reverse_easing,
            before_timing,
            |frame| frame.outline.and_then(|outline| outline.width_px),
        )
    } else {
        f64::from(style.outline_px)
    };
    let text_shadow = if animation.animate_text_shadow {
        qicut_caption_animation_text_shadow_at(
            animation,
            progress,
            qicut_caption_animation_shadow_list_from_style(base_style)
                .padded_to(animation.text_shadow_layer_count)
                .unwrap_or_default(),
            reverse_easing,
            before_timing,
        )
    } else {
        qicut_caption_animation_shadow_list_from_style(style)
    };
    let blur_px = if animation.animate_blur {
        qicut_caption_animation_number_at(
            animation,
            progress,
            f64::from(base_style.blur_hundredths_px) / 100.0,
            reverse_easing,
            before_timing,
            |frame| frame.blur_px,
        )
    } else {
        f64::from(style.blur_hundredths_px) / 100.0
    };
    let transform = if animation.animate_transform {
        let component = |baseline, read: fn(QiCutCaptionTransform) -> f64| {
            qicut_caption_animation_number_at(
                animation,
                progress,
                baseline,
                reverse_easing,
                before_timing,
                |frame| frame.transform.map(read),
            )
        };
        QiCutCaptionTransform {
            scale_x_percent: component(100.0, |transform| transform.scale_x_percent),
            scale_y_percent: component(100.0, |transform| transform.scale_y_percent),
            rotation_deg: component(0.0, |transform| transform.rotation_deg),
            translate_x_px: component(0.0, |transform| transform.translate_x_px),
            translate_y_px: component(0.0, |transform| transform.translate_y_px),
        }
    } else {
        QiCutCaptionTransform::IDENTITY
    };
    QiCutCaptionAnimationValues {
        font_family,
        italic,
        text_decoration,
        text_transform,
        small_caps,
        bold,
        opacity,
        font_size_px,
        font_stretch_percent,
        letter_spacing_px,
        color,
        background_color,
        outline_color,
        outline_width_px,
        text_shadow,
        blur_px,
        transform,
    }
}

fn qicut_caption_animation_text_shadow_at(
    animation: &QiCutCaptionAnimation,
    progress: f64,
    baseline: QiCutCaptionTextShadowList,
    reverse_easing: bool,
    before_timing: bool,
) -> QiCutCaptionTextShadowList {
    let mut shadows = QiCutCaptionTextShadowList {
        len: animation.text_shadow_layer_count,
        ..QiCutCaptionTextShadowList::default()
    };
    for (index, shadow) in shadows
        .layers
        .iter_mut()
        .enumerate()
        .take(animation.text_shadow_layer_count)
    {
        let baseline = baseline.get(index).unwrap_or_default();
        let number = |baseline, value: fn(QiCutCaptionTextShadow) -> f64| {
            qicut_caption_animation_number_at(
                animation,
                progress,
                value(baseline),
                reverse_easing,
                before_timing,
                |frame| {
                    frame
                        .text_shadow
                        .and_then(|list| list.get(index))
                        .map(value)
                },
            )
        };
        let color = qicut_caption_animation_color_at(
            animation,
            progress,
            baseline.color,
            reverse_easing,
            before_timing,
            |frame| {
                frame
                    .text_shadow
                    .and_then(|list| list.get(index))
                    .map(|shadow| shadow.color)
            },
        );
        *shadow = QiCutCaptionTextShadow {
            blur_px: number(baseline, |shadow| shadow.blur_px).clamp(0.0, 8.0),
            shadow_x_px: number(baseline, |shadow| shadow.shadow_x_px).clamp(-8.0, 8.0),
            shadow_y_px: number(baseline, |shadow| shadow.shadow_y_px).clamp(-8.0, 8.0),
            color,
        };
    }
    shadows
}

fn qicut_caption_animation_shadow_list_from_style(
    style: &QiCutCaptionStyle,
) -> QiCutCaptionTextShadowList {
    let mut shadows = QiCutCaptionTextShadowList {
        len: style
            .shadows
            .len()
            .min(QICUT_CAPTION_MAX_ANIMATED_TEXT_SHADOW_LAYERS),
        ..QiCutCaptionTextShadowList::default()
    };
    for (index, shadow) in style
        .shadows
        .iter()
        .take(QICUT_CAPTION_MAX_ANIMATED_TEXT_SHADOW_LAYERS)
        .enumerate()
    {
        shadows.layers[index] = QiCutCaptionTextShadow {
            blur_px: f64::from(shadow.blur_px),
            shadow_x_px: f64::from(shadow.offset_x_px),
            shadow_y_px: f64::from(shadow.offset_y_px),
            color: shadow.color,
        };
    }
    shadows
}

fn qicut_caption_animation_number_at(
    animation: &QiCutCaptionAnimation,
    progress: f64,
    baseline: f64,
    reverse_easing: bool,
    before_timing: bool,
    value: impl Fn(&QiCutCaptionAnimationKeyframe) -> Option<f64>,
) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    let (previous, next, amount) = if reverse_easing {
        if progress >= 1.0 {
            let mut frames =
                animation.keyframes.iter().rev().filter_map(|frame| {
                    value(frame).map(|frame_value| (frame.progress, frame_value))
                });
            let previous = frames.next().unwrap_or((1.0, baseline));
            let next = frames.next().unwrap_or((0.0, baseline));
            let easing = qicut_caption_animation_keyframe_timing_function(animation, previous.0);
            let eased = qicut_caption_timing_function_value(easing, 0.0, true, before_timing);
            return previous.1 + (next.1 - previous.1) * eased;
        }
        if progress <= 0.0 {
            return animation
                .keyframes
                .iter()
                .find_map(&value)
                .unwrap_or(baseline);
        }
        let mut previous = None;
        let mut next = None;
        for frame in animation.keyframes.iter().rev() {
            if let Some(frame_value) = value(frame) {
                if frame.progress >= progress {
                    previous = Some((frame.progress, frame_value));
                } else {
                    next = Some((frame.progress, frame_value));
                    break;
                }
            }
        }
        let previous = previous.unwrap_or((1.0, baseline));
        let next = next.unwrap_or((0.0, baseline));
        let amount =
            ((previous.0 - progress) / (previous.0 - next.0).max(f64::EPSILON)).clamp(0.0, 1.0);
        (previous, next, amount)
    } else {
        let mut previous = (0.0, baseline);
        let mut next = (1.0, baseline);
        for frame in &animation.keyframes {
            if let Some(frame_value) = value(frame) {
                if frame.progress <= progress {
                    previous = (frame.progress, frame_value);
                } else {
                    next = (frame.progress, frame_value);
                    break;
                }
            }
        }
        if progress >= 1.0 {
            return animation
                .keyframes
                .iter()
                .rev()
                .find_map(&value)
                .unwrap_or(baseline);
        }
        let amount =
            ((progress - previous.0) / (next.0 - previous.0).max(f64::EPSILON)).clamp(0.0, 1.0);
        (previous, next, amount)
    };
    let easing = qicut_caption_animation_keyframe_timing_function(animation, previous.0);
    let eased = qicut_caption_timing_function_value(easing, amount, reverse_easing, before_timing);
    previous.1 + (next.1 - previous.1) * eased
}

fn qicut_caption_animation_discrete_at<T: Clone>(
    animation: &QiCutCaptionAnimation,
    progress: f64,
    baseline: T,
    reverse_easing: bool,
    before_timing: bool,
    value: impl Fn(&QiCutCaptionAnimationKeyframe) -> Option<T> + Copy,
) -> T {
    let progress = progress.clamp(0.0, 1.0);
    let (previous, next, amount) = if reverse_easing {
        if progress >= 1.0 {
            let mut frames =
                animation.keyframes.iter().rev().filter_map(|frame| {
                    value(frame).map(|frame_value| (frame.progress, frame_value))
                });
            let previous = frames.next().unwrap_or((1.0, baseline.clone()));
            let next = frames.next().unwrap_or((0.0, baseline.clone()));
            let easing = qicut_caption_animation_keyframe_timing_function(animation, previous.0);
            return if qicut_caption_timing_function_value(easing, 0.0, true, before_timing) < 0.5 {
                previous.1
            } else {
                next.1
            };
        }
        if progress <= 0.0 {
            return animation
                .keyframes
                .iter()
                .find_map(&value)
                .unwrap_or_else(|| baseline.clone());
        }
        let mut previous = None;
        let mut next = None;
        for frame in animation.keyframes.iter().rev() {
            if let Some(frame_value) = value(frame) {
                if frame.progress >= progress {
                    previous = Some((frame.progress, frame_value));
                } else {
                    next = Some((frame.progress, frame_value));
                    break;
                }
            }
        }
        let previous = previous.unwrap_or((1.0, baseline.clone()));
        let next = next.unwrap_or((0.0, baseline.clone()));
        let amount =
            ((previous.0 - progress) / (previous.0 - next.0).max(f64::EPSILON)).clamp(0.0, 1.0);
        (previous, next, amount)
    } else {
        let mut previous = (0.0, baseline.clone());
        let mut next = (1.0, baseline.clone());
        for frame in &animation.keyframes {
            if let Some(frame_value) = value(frame) {
                if frame.progress <= progress {
                    previous = (frame.progress, frame_value);
                } else {
                    next = (frame.progress, frame_value);
                    break;
                }
            }
        }
        if progress >= 1.0 {
            return animation
                .keyframes
                .iter()
                .rev()
                .find_map(&value)
                .unwrap_or_else(|| baseline.clone());
        }
        let amount =
            ((progress - previous.0) / (next.0 - previous.0).max(f64::EPSILON)).clamp(0.0, 1.0);
        (previous, next, amount)
    };
    let easing = qicut_caption_animation_keyframe_timing_function(animation, previous.0);
    if qicut_caption_timing_function_value(easing, amount, reverse_easing, before_timing) < 0.5 {
        previous.1
    } else {
        next.1
    }
}

fn qicut_caption_animation_keyframe_timing_function(
    animation: &QiCutCaptionAnimation,
    progress: f64,
) -> QiCutCaptionTimingFunction {
    animation
        .keyframes
        .iter()
        .find(|frame| (frame.progress - progress).abs() < f64::EPSILON)
        .and_then(|frame| frame.timing_function)
        .unwrap_or(animation.timing_function)
}

fn qicut_caption_animation_color_at(
    animation: &QiCutCaptionAnimation,
    progress: f64,
    baseline: QiCutCaptionColor,
    reverse_easing: bool,
    before_timing: bool,
    read: impl Fn(&QiCutCaptionAnimationKeyframe) -> Option<QiCutCaptionColor> + Copy,
) -> QiCutCaptionColor {
    let channel = |read_channel: fn(QiCutCaptionColor) -> u8| {
        qicut_caption_animation_number_at(
            animation,
            progress,
            f64::from(read_channel(baseline)),
            reverse_easing,
            before_timing,
            |frame| read(frame).map(|color| f64::from(read_channel(color))),
        )
        .round()
        .clamp(0.0, 255.0) as u8
    };
    QiCutCaptionColor {
        red: channel(|color| color.red),
        green: channel(|color| color.green),
        blue: channel(|color| color.blue),
        alpha: channel(|color| color.alpha),
    }
}

fn qicut_caption_animation_value_tags(
    style: &QiCutCaptionStyle,
    properties: QiCutCaptionAnimationProperties,
    values: QiCutCaptionAnimationValues,
    shadow_layer_index: usize,
) -> String {
    let mut tags = String::new();
    if properties.font_family {
        tags.push_str(&format!(
            "\\fn{}",
            qicut_caption_style_ass_field(&values.font_family)
        ));
    }
    if properties.italic {
        tags.push_str(&format!("\\i{}", i32::from(values.italic)));
    }
    if properties.text_decoration {
        tags.push_str(&format!(
            "\\u{}\\s{}",
            i32::from(values.text_decoration.underline),
            i32::from(values.text_decoration.strike),
        ));
    }
    if properties.font_weight {
        tags.push_str(&format!("\\b{}", i32::from(values.bold)));
    }
    if properties.small_caps {
        tags.push_str(&format!("\\scaps{}", i32::from(values.small_caps)));
    }
    if properties.font_size {
        tags.push_str(&format!("\\fs{:.2}", values.font_size_px.clamp(1.0, 512.0)));
    }
    if properties.font_stretch && !properties.transform {
        let scale_x_percent = f64::from(style.static_transform_scale_x_hundredths_percent) / 100.0
            * values.font_stretch_percent.clamp(50.0, 200.0)
            / 100.0;
        tags.push_str(&format!("\\fscx{:.2}", scale_x_percent.clamp(0.0, 2_000.0)));
    }
    if properties.letter_spacing {
        tags.push_str(&format!(
            "\\fsp{:.2}",
            values.letter_spacing_px.clamp(-64.0, 64.0)
        ));
    }
    if properties.color {
        tags.push_str(&format!("\\1c{}", values.color.ass_bgr()));
    }
    if properties.background_color {
        tags.push_str(&format!("\\4c{}", values.background_color.ass_bgr()));
    }
    if properties.opacity || properties.color || properties.background_color {
        tags.push_str(&qicut_caption_opacity_tags(
            style,
            values.opacity,
            values.color,
            values.background_color,
            style.background.is_some() || properties.background_color,
        ));
    }
    if properties.outline_width {
        tags.push_str(&format!(
            "\\bord{:.2}",
            values.outline_width_px.clamp(0.0, 16.0)
        ));
    }
    if properties.outline_color {
        let opacity = (values.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        let alpha = 255_u8.saturating_sub(qicut_caption_style_multiply_alpha(
            values.outline_color.alpha,
            opacity,
        ));
        tags.push_str(&format!(
            "\\3c{}\\3a&H{alpha:02X}&",
            values.outline_color.ass_bgr()
        ));
    }
    if properties.text_shadow
        && let Some(shadow) = values.text_shadow.get(shadow_layer_index)
    {
        let opacity = (values.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        let shadow_alpha = 255_u8.saturating_sub(qicut_caption_style_multiply_alpha(
            shadow.color.alpha,
            opacity,
        ));
        tags.push_str(&format!(
            "\\blur{:.2}\\xshad{:.2}\\yshad{:.2}",
            shadow.blur_px.clamp(0.0, 8.0),
            shadow.shadow_x_px.clamp(-8.0, 8.0),
            shadow.shadow_y_px.clamp(-8.0, 8.0),
        ));
        tags.push_str(&format!(
            "\\be{}",
            shadow.blur_px.round().clamp(0.0, 8.0) as u8
        ));
        if style.background.is_none()
            && !style.background_box_may_be_used
            && !properties.background_color
        {
            tags.push_str(&format!(
                "\\4c{}\\4a&H{:02X}&",
                shadow.color.ass_bgr(),
                shadow_alpha,
            ));
        }
    }
    if properties.blur {
        tags.push_str(&format!("\\blur{:.2}", values.blur_px.clamp(0.0, 64.0)));
    }
    if properties.transform {
        let scale_x_percent = values.transform.scale_x_percent
            * values.font_stretch_percent.clamp(50.0, 200.0)
            / 100.0;
        tags.push_str(&format!(
            "\\fscx{:.2}\\fscy{:.2}\\frz{:.2}",
            scale_x_percent.clamp(0.0, 2_000.0),
            values.transform.scale_y_percent.clamp(0.0, 1_000.0),
            values.transform.rotation_deg.clamp(-36_000.0, 36_000.0),
        ));
    }
    tags
}

fn qicut_caption_opacity_tags(
    style: &QiCutCaptionStyle,
    opacity: f64,
    primary_color: QiCutCaptionColor,
    background_color: QiCutCaptionColor,
    back_color_is_background: bool,
) -> String {
    let opacity = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let alpha_tag =
        |alpha: u8| 255_u8.saturating_sub(qicut_caption_style_multiply_alpha(alpha, opacity));
    let back_color_alpha = if back_color_is_background {
        background_color.alpha
    } else {
        style
            .shadows
            .first()
            .map_or(background_color.alpha, |shadow| shadow.color.alpha)
    };
    format!(
        "\\1a&H{:02X}&\\3a&H{:02X}&\\4a&H{:02X}&",
        alpha_tag(primary_color.alpha),
        alpha_tag(style.outline_color.alpha),
        alpha_tag(back_color_alpha),
    )
}

fn qicut_caption_timing_function_value(
    timing_function: QiCutCaptionTimingFunction,
    progress: f64,
    reversed: bool,
    before: bool,
) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    match timing_function {
        QiCutCaptionTimingFunction::CubicBezier(bezier) => {
            let bezier = if reversed {
                qicut_caption_reverse_bezier(bezier)
            } else {
                bezier
            };
            qicut_caption_bezier_value(bezier, progress)
        }
        QiCutCaptionTimingFunction::Steps { count, position } => {
            let input_progress = if reversed { 1.0 - progress } else { progress };
            let output_progress =
                qicut_caption_steps_value(count, position, input_progress, before);
            if reversed {
                1.0 - output_progress
            } else {
                output_progress
            }
        }
    }
}

fn qicut_caption_steps_value(
    count: u8,
    position: QiCutCaptionStepPosition,
    progress: f64,
    before: bool,
) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    let scaled_progress = progress * f64::from(count);
    let mut current_step = scaled_progress.floor() as i64;
    if matches!(
        position,
        QiCutCaptionStepPosition::Start | QiCutCaptionStepPosition::Both
    ) {
        current_step += 1;
    }
    if before && scaled_progress.fract() == 0.0 {
        current_step -= 1;
    }
    if current_step < 0 {
        current_step = 0;
    }
    let jumps = match position {
        QiCutCaptionStepPosition::Start | QiCutCaptionStepPosition::End => i64::from(count),
        QiCutCaptionStepPosition::None => i64::from(count) - 1,
        QiCutCaptionStepPosition::Both => i64::from(count) + 1,
    };
    if current_step > jumps {
        current_step = jumps;
    }
    current_step as f64 / jumps as f64
}

fn qicut_caption_bezier_value(bezier: QiCutCaptionBezier, progress: f64) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..24 {
        let parameter = (low + high) / 2.0;
        if qicut_caption_cubic_bezier_component(parameter, bezier.x1, bezier.x2) < progress {
            low = parameter;
        } else {
            high = parameter;
        }
    }
    qicut_caption_cubic_bezier_component((low + high) / 2.0, bezier.y1, bezier.y2).clamp(0.0, 1.0)
}

fn qicut_caption_cubic_bezier_component(parameter: f64, first: f64, second: f64) -> f64 {
    let inverse = 1.0 - parameter;
    3.0 * inverse * inverse * parameter * first
        + 3.0 * inverse * parameter * parameter * second
        + parameter.powi(3)
}

fn qicut_css_matching_brace(input: &str, open: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut depth = 1_u32;
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in bytes.iter().copied().enumerate().skip(open + 1) {
        if let Some(active_quote) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == active_quote {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'{' => depth = depth.checked_add(1)?,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}
