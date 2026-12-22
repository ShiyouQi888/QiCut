//! Shared typed edits for QiCut's native WebVTT caption-style overrides.
//!
//! This module keeps visual-style mutations independent of the desktop and MCP adapters. It
//! updates one QiCut-owned `::cue` rule while retaining every user-authored WebVTT STYLE block.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{
    QICUT_CAPTION_LOOK_MARKER, QiCutCaptionCue, QiCutFontStyle, QiCutTextAlign, QiCutTextTransform,
    QiCutTrack, qicut_caption_scope_key, qicut_caption_selector_id, qicut_is_project_id,
};

pub const QICUT_CAPTION_VISUAL_STYLE_MARKER: &str = "/* QiCut visual caption style */";
pub const QICUT_CAPTION_CUE_VISUAL_STYLE_MARKER: &str = "/* QiCut visual caption cue style:";

/// One typed layer in a caption's ordered CSS `text-shadow` list.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutCaptionVisualShadowLayer {
    /// Horizontal shadow offset in pixels, from -8 through 8.
    #[schemars(range(min = -8, max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_x_px: Option<f64>,
    /// Horizontal shadow offset relative to computed font size, from -2 through 2 em.
    #[schemars(range(min = -2, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_x_em: Option<f64>,
    /// Vertical shadow offset in pixels, from -8 through 8.
    #[schemars(range(min = -8, max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_y_px: Option<f64>,
    /// Vertical shadow offset relative to computed font size, from -2 through 2 em.
    #[schemars(range(min = -2, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_y_em: Option<f64>,
    /// Blur radius in pixels, from 0 through 8.
    #[schemars(range(min = 0, max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur_px: Option<f64>,
    /// Blur radius relative to computed font size, from 0 through 2 em.
    #[schemars(range(min = 0, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur_em: Option<f64>,
    /// Shadow color as a supported CSS name, hexadecimal, rgb(), or rgba() value.
    #[schemars(length(max = 32))]
    pub color: String,
}

#[derive(Clone, Debug, Default, Deserialize, JsonSchema, PartialEq, Serialize)]
pub struct QiCutCaptionVisualStyle {
    /// Font family accepted by QiCut's native subtitle renderer.
    #[schemars(length(max = 80))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Font size in pixels, from 6 through 400.
    #[schemars(range(min = 6, max = 400))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size_px: Option<u32>,
    /// Horizontal glyph scaling percentage for static font-stretch, from 50 through 200.
    #[schemars(range(min = 50, max = 200))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_stretch_percent: Option<u8>,
    /// Cue line height as a unitless multiple of the computed font size, from 0.5 through 5.
    #[schemars(range(min = 0.5, max = 5))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height_multiplier: Option<f64>,
    /// Align cue text inside its resolved WebVTT cue box without changing cue placement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<QiCutTextAlign>,
    /// Text color as a supported CSS name, hexadecimal, rgb(), or rgba() value.
    #[schemars(length(max = 32))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// Cue background color as a supported CSS name, hexadecimal, rgb(), or rgba() value.
    #[schemars(length(max = 32))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    /// Horizontal caption background padding relative to the computed font size, from 0 through 2 em.
    #[schemars(range(min = 0, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_padding_x_em: Option<f64>,
    /// Vertical caption background padding relative to the computed font size, from 0 through 2 em.
    #[schemars(range(min = 0, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_padding_y_em: Option<f64>,
    /// Equal caption background corner radius relative to the computed font size, from 0 through 1.5 em.
    #[schemars(range(min = 0, max = 1.5))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_radius_em: Option<f64>,
    /// Caption opacity as a percentage from 0 through 100.
    #[schemars(range(min = 0, max = 100))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity_percent: Option<u8>,
    /// Caption letter spacing in pixels, from -64 through 64.
    #[schemars(range(min = -64, max = 64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing_px: Option<f64>,
    /// Caption letter spacing relative to the computed font size, from -1 through 1 em.
    #[schemars(range(min = -1, max = 1))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing_em: Option<f64>,
    /// Ordered caption text-shadow layers; an empty list explicitly clears `text-shadow`.
    #[schemars(length(max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_layers: Option<Vec<QiCutCaptionVisualShadowLayer>>,
    /// Horizontal caption text-shadow offset in pixels, from -8 through 8.
    #[schemars(range(min = -8, max = 8))]
    #[serde(
        default,
        rename = "shadow_offset_x_px",
        alias = "shadow_offset_px",
        skip_serializing_if = "Option::is_none"
    )]
    pub shadow_offset_x_px: Option<i8>,
    /// Horizontal caption text-shadow offset relative to the computed font size, from -2 through 2 em.
    #[schemars(range(min = -2, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_offset_x_em: Option<f64>,
    /// Vertical caption text-shadow offset in pixels, from -8 through 8.
    #[schemars(range(min = -8, max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_offset_y_px: Option<i8>,
    /// Vertical caption text-shadow offset relative to the computed font size, from -2 through 2 em.
    #[schemars(range(min = -2, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_offset_y_em: Option<f64>,
    /// Caption text-shadow blur in pixels, from 0 through 8.
    #[schemars(range(min = 0, max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_blur_px: Option<u8>,
    /// Caption text-shadow blur relative to the computed font size, from 0 through 2 em.
    #[schemars(range(min = 0, max = 2))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_blur_em: Option<f64>,
    /// Caption text-shadow color as a supported CSS name, hexadecimal, rgb(), or rgba() value.
    #[schemars(length(max = 32))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<String>,
    /// Integer CSS font weight from 1 through 1000.
    #[schemars(range(min = 1, max = 1000))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    /// CSS font style; preferred over the legacy `italic` compatibility field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_style: Option<QiCutFontStyle>,
    /// Whether caption text is italic; retained for existing MCP clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    /// Whether supported small caps are applied to caption text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_caps: Option<bool>,
    /// CSS casing transform applied to caption text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_transform: Option<QiCutTextTransform>,
    /// Whether caption text is underlined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    /// Whether caption text has a line through it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike: Option<bool>,
    /// Outline width in pixels, from 0 through 16.
    #[schemars(range(min = 0, max = 16))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_width_px: Option<u8>,
    /// Outline width relative to the computed font size, from 0 through 0.4 em.
    #[schemars(range(min = 0, max = 0.4))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_width_em: Option<f64>,
    /// Caption outline color as a supported CSS name, hexadecimal, rgb(), or rgba() value.
    #[schemars(length(max = 32))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<String>,
}

/// Read the QiCut-owned visual override without interpreting arbitrary CSS rules.
pub fn qicut_caption_visual_style_from_styles(styles: &[String]) -> QiCutCaptionVisualStyle {
    qicut_caption_visual_style_from_scoped_styles(styles, None)
}

/// Read the track-level visual override followed by the QiCut override for one native cue.
pub fn qicut_caption_visual_style_for_cue(
    styles: &[String],
    caption_id: &str,
) -> QiCutCaptionVisualStyle {
    qicut_caption_visual_style_from_scoped_styles(styles, Some(caption_id))
}

fn qicut_caption_visual_style_from_scoped_styles(
    styles: &[String],
    caption_id: Option<&str>,
) -> QiCutCaptionVisualStyle {
    let mut visual = QiCutCaptionVisualStyle::default();
    let cue_look_prefix = format!("{QICUT_CAPTION_LOOK_MARKER} cue=");
    for style in styles.iter().filter(|style| {
        let style = style.trim_start();
        style.starts_with(QICUT_CAPTION_VISUAL_STYLE_MARKER)
            || (style.starts_with(QICUT_CAPTION_LOOK_MARKER)
                && !style.starts_with(&cue_look_prefix))
    }) {
        qicut_caption_visual_style_parse_block(style, &mut visual);
    }
    if let Some(caption_id) = caption_id {
        let cue_marker = qicut_caption_cue_visual_style_marker(caption_id);
        let cue_look_marker = format!(
            "{QICUT_CAPTION_LOOK_MARKER} cue={} ",
            qicut_caption_scope_key(caption_id)
        );
        for style in styles.iter().filter(|style| {
            let style = style.trim_start();
            style.starts_with(&cue_marker) || style.starts_with(&cue_look_marker)
        }) {
            qicut_caption_visual_style_parse_block(style, &mut visual);
        }
    }
    visual
}

fn qicut_caption_visual_style_parse_block(style: &str, visual: &mut QiCutCaptionVisualStyle) {
    let Some(body) = style
        .split_once('{')
        .and_then(|(_, body)| body.rsplit_once('}').map(|(body, _)| body))
    else {
        return;
    };
    for declaration in body.split(';') {
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['\'', '"']);
        let property = property.trim().to_ascii_lowercase();
        let normalized_value = value.to_ascii_lowercase();
        match property.as_str() {
            "font-family" if !value.trim().is_empty() => {
                visual.font_family = Some(value.to_owned());
            }
            "font-size" => {
                if let Some(font_size_px) = normalized_value
                    .strip_suffix("px")
                    .and_then(|number| number.trim().parse::<f64>().ok())
                    .filter(|number| number.is_finite() && (6.0..=400.0).contains(number))
                    .map(|number| number.round() as u32)
                {
                    visual.font_size_px = Some(font_size_px);
                }
            }
            "font-stretch" => {
                if let Some(percent) = qicut_caption_font_stretch_percent(value) {
                    visual.font_stretch_percent = Some(percent);
                }
            }
            "line-height" => {
                if let Some(multiplier) = qicut_caption_visual_line_height_multiplier(value) {
                    visual.line_height_multiplier = multiplier;
                }
            }
            "text-align" => {
                let text_align = match normalized_value.as_str() {
                    "left" | "start" => Some(QiCutTextAlign::Left),
                    "center" => Some(QiCutTextAlign::Center),
                    "right" | "end" => Some(QiCutTextAlign::Right),
                    _ => None,
                };
                if let Some(text_align) = text_align {
                    visual.text_align = Some(text_align);
                }
            }
            "color" => {
                if let Ok(Some(color)) = qicut_caption_visual_color(Some(value), "Text color") {
                    visual.text_color = Some(color);
                }
            }
            "background-color" => {
                if let Ok(Some(color)) = qicut_caption_visual_color(Some(value), "Background color")
                {
                    visual.background_color = Some(color);
                }
            }
            "padding" => {
                let lengths = normalized_value
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>();
                if lengths.len() == 2
                    && let Some((vertical, true)) = qicut_caption_css_visual_length(lengths[0])
                    && let Some((horizontal, true)) = qicut_caption_css_visual_length(lengths[1])
                {
                    if (0.0..=2.0).contains(&vertical) {
                        visual.background_padding_y_em = Some(vertical);
                    }
                    if (0.0..=2.0).contains(&horizontal) {
                        visual.background_padding_x_em = Some(horizontal);
                    }
                }
            }
            "border-radius" => {
                let lengths = normalized_value
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>();
                if lengths.len() == 1
                    && let Some((radius, true)) = qicut_caption_css_visual_length(lengths[0])
                    && radius.is_finite()
                    && (0.0..=1.5).contains(&radius)
                {
                    visual.background_radius_em = Some(radius);
                }
            }
            "opacity" => {
                if let Some(opacity_percent) = normalized_value
                    .parse::<f64>()
                    .ok()
                    .filter(|opacity| opacity.is_finite() && (0.0..=1.0).contains(opacity))
                    .map(|opacity| (opacity * 100.0).round() as u8)
                {
                    visual.opacity_percent = Some(opacity_percent);
                }
            }
            "letter-spacing" => {
                if normalized_value == "normal" {
                    visual.letter_spacing_px = Some(0.0);
                    visual.letter_spacing_em = None;
                } else if let Some(spacing) = normalized_value
                    .strip_suffix("px")
                    .and_then(|number| number.trim().parse::<f64>().ok())
                    .filter(|spacing| spacing.is_finite() && (-64.0..=64.0).contains(spacing))
                {
                    visual.letter_spacing_px = Some(spacing);
                    visual.letter_spacing_em = None;
                } else if let Some(spacing) = normalized_value
                    .strip_suffix("em")
                    .and_then(|number| number.trim().parse::<f64>().ok())
                    .filter(|spacing| spacing.is_finite() && (-1.0..=1.0).contains(spacing))
                {
                    visual.letter_spacing_em = Some(spacing);
                    visual.letter_spacing_px = None;
                }
            }
            "text-shadow" => {
                if normalized_value == "none" {
                    visual.shadow_layers = Some(Vec::new());
                    visual.shadow_offset_x_px = None;
                    visual.shadow_offset_x_em = None;
                    visual.shadow_offset_y_px = None;
                    visual.shadow_offset_y_em = None;
                    visual.shadow_blur_px = None;
                    visual.shadow_blur_em = None;
                    visual.shadow_color = None;
                } else if let Some(shadows) = qicut_caption_visual_shadow_layers_from_css(value) {
                    visual.shadow_layers = Some(shadows);
                    visual.shadow_offset_x_px = None;
                    visual.shadow_offset_x_em = None;
                    visual.shadow_offset_y_px = None;
                    visual.shadow_offset_y_em = None;
                    visual.shadow_blur_px = None;
                    visual.shadow_blur_em = None;
                    visual.shadow_color = None;
                }
            }
            "font-weight" => {
                let parsed_weight = match value.trim().to_ascii_lowercase().as_str() {
                    "normal" | "lighter" => Some(400),
                    "bold" | "bolder" => Some(700),
                    numeric => numeric
                        .parse::<u16>()
                        .ok()
                        .filter(|weight| (1..=1000).contains(weight)),
                };
                if let Some(weight) = parsed_weight {
                    visual.font_weight = Some(weight);
                }
            }
            "font-style" => match normalized_value.as_str() {
                "italic" => visual.font_style = Some(QiCutFontStyle::Italic),
                "oblique" => visual.font_style = Some(QiCutFontStyle::Oblique),
                "normal" => visual.font_style = Some(QiCutFontStyle::Normal),
                _ => {}
            },
            "font-variant" | "font-variant-caps" => match normalized_value.as_str() {
                "small-caps" => visual.small_caps = Some(true),
                "normal" => visual.small_caps = Some(false),
                _ => {}
            },
            "text-transform" => {
                if let Some(transform) = match normalized_value.as_str() {
                    "none" => Some(QiCutTextTransform::None),
                    "capitalize" => Some(QiCutTextTransform::Capitalize),
                    "uppercase" => Some(QiCutTextTransform::Uppercase),
                    "lowercase" => Some(QiCutTextTransform::Lowercase),
                    _ => None,
                } {
                    visual.text_transform = Some(transform);
                }
            }
            "text-decoration" => {
                let decorations = normalized_value
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>();
                let supported_decorations = decorations == ["none"]
                    || (!decorations.is_empty()
                        && decorations
                            .iter()
                            .all(|decoration| matches!(*decoration, "underline" | "line-through")));
                if supported_decorations {
                    visual.underline = Some(decorations.contains(&"underline"));
                    visual.strike = Some(decorations.contains(&"line-through"));
                }
            }
            "outline" => {
                if normalized_value == "none" {
                    visual.outline_width_px = None;
                    visual.outline_width_em = None;
                    visual.outline_color = None;
                } else {
                    let value = value.trim();
                    let functional_color = normalized_value.starts_with("rgb(")
                        || normalized_value.starts_with("rgba(");
                    let (width, color) = if functional_color {
                        (None, value)
                    } else {
                        qicut_split_css_token(value).map_or((None, value), |(first, remainder)| {
                            let parsed = first
                                .strip_suffix("px")
                                .and_then(|number| number.parse::<f64>().ok())
                                .filter(|width| width.is_finite() && (0.0..=16.0).contains(width))
                                .map(|width| (width, false))
                                .or_else(|| {
                                    first
                                        .strip_suffix("em")
                                        .and_then(|number| number.parse::<f64>().ok())
                                        .filter(|width| {
                                            width.is_finite() && (0.0..=0.4).contains(width)
                                        })
                                        .map(|width| (width, true))
                                });
                            (parsed, remainder.trim())
                        })
                    };
                    if let Some((width, true)) = width {
                        visual.outline_width_em = Some(width);
                        visual.outline_width_px = None;
                    } else if let Some((width, false)) = width {
                        visual.outline_width_px = Some(width.round() as u8);
                        visual.outline_width_em = None;
                    }
                    if let Some(color) = qicut_caption_visual_color(Some(color), "Outline color")
                        .ok()
                        .flatten()
                    {
                        visual.outline_color = Some(color);
                    }
                }
            }
            _ => {}
        }
    }
}

fn qicut_caption_visual_line_height_multiplier(value: &str) -> Option<Option<f64>> {
    let value = value.trim().to_ascii_lowercase();
    if value == "normal" {
        return Some(None);
    }
    let multiplier = if let Some(number) = value.strip_suffix('%') {
        number.trim().parse::<f64>().ok()? / 100.0
    } else if let Some(number) = value.strip_suffix("em") {
        number.trim().parse::<f64>().ok()?
    } else if value.ends_with("px") {
        return None;
    } else {
        value.parse::<f64>().ok()?
    };
    (multiplier.is_finite() && (0.5..=5.0).contains(&multiplier)).then_some(Some(multiplier))
}

/// Parse CSS font-stretch into a bounded whole-percent horizontal glyph scale.
///
/// ASS scales glyph geometry rather than selecting a matching font face or variable-font axis.
pub fn qicut_caption_font_stretch_percent(value: &str) -> Option<u8> {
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
    (percent.is_finite() && (50.0..=200.0).contains(&percent)).then(|| percent.round() as u8)
}

fn qicut_caption_cue_visual_style_marker(caption_id: &str) -> String {
    format!(
        "{QICUT_CAPTION_CUE_VISUAL_STYLE_MARKER} cue={} */",
        qicut_caption_scope_key(caption_id)
    )
}

/// Replace QiCut's visual override and preserve all imported or manually-authored CSS blocks.
pub fn qicut_update_caption_visual_styles(
    styles: &[String],
    visual: &QiCutCaptionVisualStyle,
) -> Result<Vec<String>, String> {
    let font_family = visual
        .font_family
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if font_family.is_some_and(|value| {
        value.len() > 80
            || value.chars().any(|character| {
                !(character.is_alphanumeric() || matches!(character, ' ' | '-' | '_'))
            })
    }) {
        return Err(
            "Font family may contain only letters, numbers, spaces, hyphens, and underscores"
                .to_owned(),
        );
    }
    if visual
        .font_size_px
        .is_some_and(|size| !(6..=400).contains(&size))
    {
        return Err("Font size must be from 6 to 400 pixels".to_owned());
    }
    if visual
        .font_stretch_percent
        .is_some_and(|percent| !(50..=200).contains(&percent))
    {
        return Err("Font stretch must be from 50 to 200 percent".to_owned());
    }
    if visual
        .line_height_multiplier
        .is_some_and(|multiplier| !multiplier.is_finite() || !(0.5..=5.0).contains(&multiplier))
    {
        return Err("Line height multiplier must be from 0.5 to 5 times font size".to_owned());
    }
    let text_color = qicut_caption_visual_color(visual.text_color.as_deref(), "Text color")?;
    let background_color =
        qicut_caption_visual_color(visual.background_color.as_deref(), "Background")?;
    if visual
        .background_padding_x_em
        .is_some_and(|padding| !padding.is_finite() || !(0.0..=2.0).contains(&padding))
        || visual
            .background_padding_y_em
            .is_some_and(|padding| !padding.is_finite() || !(0.0..=2.0).contains(&padding))
    {
        return Err("Caption background padding must be from 0 to 2 em per axis".to_owned());
    }
    if visual
        .background_radius_em
        .is_some_and(|radius| !radius.is_finite() || !(0.0..=1.5).contains(&radius))
    {
        return Err("Caption background radius must be from 0 to 1.5 em".to_owned());
    }
    let outline_color =
        qicut_caption_visual_color(visual.outline_color.as_deref(), "Outline color")?;
    let shadow_color = qicut_caption_visual_color(visual.shadow_color.as_deref(), "Shadow color")?;
    if visual
        .font_weight
        .is_some_and(|weight| !(1..=1000).contains(&weight))
    {
        return Err("Font weight must be an integer from 1 to 1000".to_owned());
    }
    if visual.outline_width_px.is_some_and(|width| width > 16) {
        return Err("Outline width must be from 0 to 16 pixels".to_owned());
    }
    if visual
        .outline_width_em
        .is_some_and(|width| !width.is_finite() || !(0.0..=0.4).contains(&width))
        || (visual.outline_width_px.is_some() && visual.outline_width_em.is_some())
    {
        return Err("Outline width must be 0..=16 px or 0..=0.4 em".to_owned());
    }
    if visual
        .shadow_offset_x_px
        .is_some_and(|offset| !(-8..=8).contains(&offset))
        || visual
            .shadow_offset_y_px
            .is_some_and(|offset| !(-8..=8).contains(&offset))
        || visual.shadow_blur_px.is_some_and(|blur| blur > 8)
    {
        return Err(
            "Caption text-shadow X/Y offsets must be from -8 to 8 px and blur from 0 to 8 px"
                .to_owned(),
        );
    }
    if visual
        .shadow_offset_x_em
        .is_some_and(|offset| !offset.is_finite() || !(-2.0..=2.0).contains(&offset))
        || visual
            .shadow_offset_y_em
            .is_some_and(|offset| !offset.is_finite() || !(-2.0..=2.0).contains(&offset))
        || visual
            .shadow_blur_em
            .is_some_and(|blur| !blur.is_finite() || !(0.0..=2.0).contains(&blur))
        || (visual.shadow_offset_x_px.is_some() && visual.shadow_offset_x_em.is_some())
        || (visual.shadow_offset_y_px.is_some() && visual.shadow_offset_y_em.is_some())
        || (visual.shadow_blur_px.is_some() && visual.shadow_blur_em.is_some())
    {
        return Err("Caption text-shadow em offsets must be from -2 to 2 em and blur from 0 to 2 em, with px or em set per axis".to_owned());
    }
    let legacy_shadow_is_set = visual.shadow_offset_x_px.is_some()
        || visual.shadow_offset_x_em.is_some()
        || visual.shadow_offset_y_px.is_some()
        || visual.shadow_offset_y_em.is_some()
        || visual.shadow_blur_px.is_some()
        || visual.shadow_blur_em.is_some()
        || visual.shadow_color.is_some();
    if let Some(layers) = visual.shadow_layers.as_deref() {
        if layers.len() > 8 {
            return Err("Caption text-shadow supports at most eight layers".to_owned());
        }
        if legacy_shadow_is_set {
            return Err(
                "Use shadow_layers or the legacy single-shadow fields, not both".to_owned(),
            );
        }
        for layer in layers {
            if layer.color.len() > 32 {
                return Err("Shadow color must contain at most 32 characters".to_owned());
            }
            qicut_validate_caption_visual_shadow_layer(layer)?;
        }
    }
    if visual.opacity_percent.is_some_and(|opacity| opacity > 100) {
        return Err("Caption opacity must be from 0 to 100 percent".to_owned());
    }
    if visual
        .letter_spacing_px
        .is_some_and(|spacing| !spacing.is_finite() || !(-64.0..=64.0).contains(&spacing))
    {
        return Err("Letter spacing must be from -64 to 64 pixels".to_owned());
    }
    if visual
        .letter_spacing_em
        .is_some_and(|spacing| !spacing.is_finite() || !(-1.0..=1.0).contains(&spacing))
        || (visual.letter_spacing_px.is_some() && visual.letter_spacing_em.is_some())
    {
        return Err("Letter spacing must be -64..=64 px or -1..=1 em".to_owned());
    }

    let had_visual_override = styles
        .iter()
        .any(|style| style.starts_with(QICUT_CAPTION_VISUAL_STYLE_MARKER));
    let mut updated = styles
        .iter()
        .filter(|style| !style.starts_with(QICUT_CAPTION_VISUAL_STYLE_MARKER))
        .cloned()
        .collect::<Vec<_>>();
    if font_family.is_none()
        && visual.font_size_px.is_none()
        && visual.font_stretch_percent.is_none()
        && visual.line_height_multiplier.is_none()
        && visual.text_align.is_none()
        && text_color.is_none()
        && background_color.is_none()
        && visual.background_padding_x_em.is_none()
        && visual.background_padding_y_em.is_none()
        && visual.background_radius_em.is_none()
        && visual.opacity_percent.is_none()
        && visual.letter_spacing_px.is_none()
        && visual.letter_spacing_em.is_none()
        && visual.font_weight.is_none()
        && visual.font_style.is_none()
        && visual.italic.is_none()
        && visual.small_caps.is_none()
        && visual.text_transform.is_none()
        && visual.underline.is_none()
        && visual.strike.is_none()
        && visual.outline_width_px.is_none()
        && visual.outline_width_em.is_none()
        && outline_color.is_none()
        && visual.shadow_offset_x_px.is_none()
        && visual.shadow_offset_x_em.is_none()
        && visual.shadow_offset_y_px.is_none()
        && visual.shadow_offset_y_em.is_none()
        && visual.shadow_blur_px.is_none()
        && visual.shadow_blur_em.is_none()
        && shadow_color.is_none()
        && visual.shadow_layers.is_none()
        && !had_visual_override
    {
        return Err("Set at least one visual caption property".to_owned());
    }

    let mut declarations = Vec::new();
    if let Some(font_family) = font_family {
        declarations.push(format!("  font-family: {font_family};"));
    }
    if let Some(font_size_px) = visual.font_size_px {
        declarations.push(format!("  font-size: {font_size_px}px;"));
    }
    if let Some(font_stretch_percent) = visual.font_stretch_percent {
        declarations.push(format!("  font-stretch: {font_stretch_percent}%;"));
    }
    if let Some(line_height_multiplier) = visual.line_height_multiplier {
        declarations.push(format!("  line-height: {line_height_multiplier:.3};"));
    }
    if let Some(text_align) = visual.text_align {
        let value = match text_align {
            QiCutTextAlign::Left => "left",
            QiCutTextAlign::Center => "center",
            QiCutTextAlign::Right => "right",
        };
        declarations.push(format!("  text-align: {value};"));
    }
    if let Some(text_color) = text_color {
        declarations.push(format!("  color: {text_color};"));
    }
    if let Some(background_color) = background_color {
        declarations.push(format!("  background-color: {background_color};"));
    }
    if visual.background_padding_x_em.is_some() || visual.background_padding_y_em.is_some() {
        let horizontal = visual.background_padding_x_em.unwrap_or_default();
        let vertical = visual.background_padding_y_em.unwrap_or_default();
        declarations.push(format!("  padding: {vertical:.3}em {horizontal:.3}em;"));
    }
    if let Some(background_radius_em) = visual.background_radius_em {
        declarations.push(format!("  border-radius: {background_radius_em:.3}em;"));
    }
    if let Some(opacity_percent) = visual.opacity_percent {
        declarations.push(format!(
            "  opacity: {:.2};",
            f64::from(opacity_percent) / 100.0
        ));
    }
    if let Some(letter_spacing_px) = visual.letter_spacing_px {
        declarations.push(format!("  letter-spacing: {letter_spacing_px:.2}px;"));
    } else if let Some(letter_spacing_em) = visual.letter_spacing_em {
        declarations.push(format!("  letter-spacing: {letter_spacing_em:.3}em;"));
    }
    if let Some(font_weight) = visual.font_weight {
        declarations.push(format!("  font-weight: {font_weight};"));
    }
    if let Some(font_style) = visual.font_style.or_else(|| {
        visual.italic.map(|italic| {
            if italic {
                QiCutFontStyle::Italic
            } else {
                QiCutFontStyle::Normal
            }
        })
    }) {
        let value = match font_style {
            QiCutFontStyle::Normal => "normal",
            QiCutFontStyle::Italic => "italic",
            QiCutFontStyle::Oblique => "oblique",
        };
        declarations.push(format!("  font-style: {value};"));
    }
    if let Some(small_caps) = visual.small_caps {
        declarations.push(format!(
            "  font-variant-caps: {};",
            if small_caps { "small-caps" } else { "normal" }
        ));
    }
    if let Some(text_transform) = visual.text_transform {
        let value = match text_transform {
            QiCutTextTransform::None => "none",
            QiCutTextTransform::Capitalize => "capitalize",
            QiCutTextTransform::Uppercase => "uppercase",
            QiCutTextTransform::Lowercase => "lowercase",
        };
        declarations.push(format!("  text-transform: {value};"));
    }
    if visual.underline.is_some() || visual.strike.is_some() {
        let mut decorations = Vec::new();
        if visual.underline == Some(true) {
            decorations.push("underline");
        }
        if visual.strike == Some(true) {
            decorations.push("line-through");
        }
        declarations.push(format!(
            "  text-decoration: {};",
            if decorations.is_empty() {
                "none".to_owned()
            } else {
                decorations.join(" ")
            }
        ));
    }
    if visual.outline_width_px.is_some()
        || visual.outline_width_em.is_some()
        || outline_color.is_some()
    {
        let mut outline_parts = Vec::new();
        if let Some(width) = visual.outline_width_px {
            outline_parts.push(format!("{width}px"));
        } else if let Some(width) = visual.outline_width_em {
            outline_parts.push(format!("{width:.3}em"));
        }
        if let Some(color) = outline_color {
            outline_parts.push(color);
        }
        declarations.push(format!("  outline: {};", outline_parts.join(" ")));
    }
    if let Some(shadow_layers) = visual.shadow_layers.as_deref() {
        if shadow_layers.is_empty() {
            declarations.push("  text-shadow: none;".to_owned());
        } else {
            let shadows = shadow_layers
                .iter()
                .map(|layer| {
                    let offset_x =
                        qicut_caption_shadow_length(layer.offset_x_px, layer.offset_x_em);
                    let offset_y =
                        qicut_caption_shadow_length(layer.offset_y_px, layer.offset_y_em);
                    let blur = qicut_caption_shadow_length(layer.blur_px, layer.blur_em);
                    format!("{offset_x} {offset_y} {blur} {}", layer.color.trim())
                })
                .collect::<Vec<_>>()
                .join(", ");
            declarations.push(format!("  text-shadow: {shadows};"));
        }
    } else if visual.shadow_offset_x_px.is_some()
        || visual.shadow_offset_x_em.is_some()
        || visual.shadow_offset_y_px.is_some()
        || visual.shadow_offset_y_em.is_some()
        || visual.shadow_blur_px.is_some()
        || visual.shadow_blur_em.is_some()
        || shadow_color.is_some()
    {
        let offset_x = visual
            .shadow_offset_x_px
            .map(|value| format!("{value}px"))
            .or_else(|| {
                visual
                    .shadow_offset_x_em
                    .map(|value| format!("{value:.3}em"))
            })
            .unwrap_or_else(|| "0px".to_owned());
        let offset_y = visual
            .shadow_offset_y_px
            .map(|value| format!("{value}px"))
            .or_else(|| {
                visual
                    .shadow_offset_y_em
                    .map(|value| format!("{value:.3}em"))
            })
            .unwrap_or_else(|| "0px".to_owned());
        let blur = visual
            .shadow_blur_px
            .map(|value| format!("{value}px"))
            .or_else(|| visual.shadow_blur_em.map(|value| format!("{value:.3}em")))
            .unwrap_or_else(|| "0px".to_owned());
        declarations.push(format!(
            "  text-shadow: {offset_x} {offset_y} {blur} {};",
            shadow_color.unwrap_or_else(|| "#000000".to_owned())
        ));
    }
    if !declarations.is_empty() {
        updated.push(format!(
            "{QICUT_CAPTION_VISUAL_STYLE_MARKER}\n::cue {{\n{}\n}}",
            declarations.join("\n")
        ));
    }
    qicut_validate_caption_style_list(&updated)?;
    Ok(updated)
}

fn qicut_caption_shadow_length(px: Option<f64>, em: Option<f64>) -> String {
    px.map(|value| format!("{value}px"))
        .or_else(|| em.map(|value| format!("{value}em")))
        .unwrap_or_else(|| "0px".to_owned())
}

/// Replace the generated visual look for an entire captions track.
///
/// Per-cue QiCut looks and visual overrides are removed so they cannot shadow the new track look;
/// authored WebVTT styles and independent animation/word-effect blocks remain untouched.
pub fn qicut_update_caption_visual_styles_for_track(
    track: &QiCutTrack,
    visual: &QiCutCaptionVisualStyle,
) -> Result<Vec<String>, String> {
    let styles = track
        .caption_styles
        .iter()
        .filter(|style| {
            let style = style.trim_start();
            !style.starts_with(QICUT_CAPTION_LOOK_MARKER)
                && !style.starts_with(QICUT_CAPTION_CUE_VISUAL_STYLE_MARKER)
        })
        .cloned()
        .collect::<Vec<_>>();
    qicut_update_caption_visual_styles(&styles, visual)
}

/// Replace only the selected cue's generated look while preserving track and author CSS.
pub fn qicut_update_caption_visual_styles_for_cue(
    track: &QiCutTrack,
    caption_id: &str,
    visual: &QiCutCaptionVisualStyle,
) -> Result<(QiCutCaptionCue, Vec<String>), String> {
    let (mut cues, styles) =
        qicut_update_caption_visual_styles_for_cues(track, &[caption_id.to_owned()], visual)?;
    let cue = cues
        .pop()
        .ok_or_else(|| "caption cue not found".to_owned())?;
    Ok((cue, styles))
}

/// Replace the generated visual look for a distinct set of selected cues.
///
/// The generated overrides and cue selector IDs are calculated before returning one complete track
/// state, which the caller can commit as a single undoable project mutation.
pub fn qicut_update_caption_visual_styles_for_cues(
    track: &QiCutTrack,
    caption_ids: &[String],
    visual: &QiCutCaptionVisualStyle,
) -> Result<(Vec<QiCutCaptionCue>, Vec<String>), String> {
    if caption_ids.is_empty() || caption_ids.len() > 256 {
        return Err("caption_ids must contain 1–256 cue IDs".to_owned());
    }

    let mut unique_caption_ids = BTreeSet::new();
    let mut updated_track = track.clone();
    let mut updated_cues = Vec::with_capacity(caption_ids.len());
    let mut cue_visual_markers = Vec::with_capacity(caption_ids.len());
    let mut cue_look_markers = Vec::with_capacity(caption_ids.len());
    let mut generated_rules = Vec::with_capacity(caption_ids.len());
    let mut generated = qicut_update_caption_visual_styles(&[], visual)?;
    let rule_template = generated
        .pop()
        .ok_or_else(|| "caption style has no supported visual properties".to_owned())?;
    for caption_id in caption_ids {
        if !qicut_is_project_id(caption_id) {
            return Err("caption cue ID must be a valid QiCut project ID".to_owned());
        }
        if !unique_caption_ids.insert(caption_id.as_str()) {
            return Err(format!(
                "caption_ids contains a duplicate cue ID: {caption_id}"
            ));
        }
        let cue_index = updated_track
            .captions
            .iter()
            .position(|cue| cue.id == *caption_id)
            .ok_or_else(|| "caption cue not found".to_owned())?;
        let mut cue = updated_track.captions[cue_index].clone();
        let selector_id = qicut_caption_selector_id(&updated_track, &mut cue)?;
        updated_track.captions[cue_index] = cue.clone();
        let cue_visual_marker = qicut_caption_cue_visual_style_marker(caption_id);
        cue_visual_markers.push(cue_visual_marker.clone());
        cue_look_markers.push(format!(
            "{QICUT_CAPTION_LOOK_MARKER} cue={} ",
            qicut_caption_scope_key(caption_id)
        ));
        let rule = rule_template
            .replacen(QICUT_CAPTION_VISUAL_STYLE_MARKER, &cue_visual_marker, 1)
            .replacen("::cue {", &format!("::cue(#{selector_id}) {{"), 1);
        updated_cues.push(cue);
        generated_rules.push(rule);
    }

    let mut styles = track
        .caption_styles
        .iter()
        .filter(|style| {
            let style = style.trim_start();
            !cue_visual_markers
                .iter()
                .any(|marker| style.starts_with(marker))
                && !cue_look_markers
                    .iter()
                    .any(|marker| style.starts_with(marker))
        })
        .cloned()
        .collect::<Vec<_>>();
    styles.extend(generated_rules);
    qicut_validate_caption_style_list(&styles)?;

    Ok((updated_cues, styles))
}

fn qicut_validate_caption_style_list(styles: &[String]) -> Result<(), String> {
    let total_bytes = styles
        .iter()
        .fold(0_usize, |total, style| total.saturating_add(style.len()));
    if styles.len() > 256
        || total_bytes > 1_048_576
        || styles.iter().any(|style| {
            style.len() > 65_536
                || style.chars().any(|character| {
                    character == '\0'
                        || (character.is_control() && character != '\n' && character != '\t')
                })
        })
    {
        return Err("Caption styles exceed the WebVTT style limits".to_owned());
    }
    Ok(())
}

fn qicut_caption_visual_shadow_layers_from_css(
    value: &str,
) -> Option<Vec<QiCutCaptionVisualShadowLayer>> {
    let layers = qicut_split_css_top_level(value, ',')?;
    if layers.is_empty() || layers.len() > 8 {
        return None;
    }
    layers
        .into_iter()
        .map(|layer| {
            let tokens = qicut_split_css_whitespace_top_level(layer)?;
            if !(3..=4).contains(&tokens.len()) {
                return None;
            }
            let color_index = tokens.iter().position(|token| {
                qicut_caption_visual_color(Some(token), "Shadow color")
                    .ok()
                    .flatten()
                    .is_some()
            })?;
            let color =
                qicut_caption_visual_color(Some(tokens[color_index]), "Shadow color").ok()??;
            let lengths = tokens
                .iter()
                .enumerate()
                .filter_map(|(index, token)| (index != color_index).then_some(*token))
                .collect::<Vec<_>>();
            if !(2..=3).contains(&lengths.len()) {
                return None;
            }
            let (offset_x, offset_x_em) = qicut_caption_css_visual_length(lengths[0])?;
            let (offset_y, offset_y_em) = qicut_caption_css_visual_length(lengths[1])?;
            let (blur, blur_em) = if let Some(length) = lengths.get(2) {
                qicut_caption_css_visual_length(length)?
            } else {
                (0.0, false)
            };
            let shadow = QiCutCaptionVisualShadowLayer {
                offset_x_px: (!offset_x_em).then_some(offset_x),
                offset_x_em: offset_x_em.then_some(offset_x),
                offset_y_px: (!offset_y_em).then_some(offset_y),
                offset_y_em: offset_y_em.then_some(offset_y),
                blur_px: (!blur_em).then_some(blur),
                blur_em: blur_em.then_some(blur),
                color,
            };
            qicut_validate_caption_visual_shadow_layer(&shadow).ok()?;
            Some(shadow)
        })
        .collect()
}

fn qicut_split_css_top_level(value: &str, delimiter: char) -> Option<Vec<&str>> {
    let mut segments = Vec::new();
    let mut start = 0;
    let mut depth = 0_u32;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        if matches!(character, '\'' | '"') {
            quote = Some(character);
        } else if character == '(' {
            depth = depth.checked_add(1)?;
        } else if character == ')' {
            depth = depth.checked_sub(1)?;
        } else if character == delimiter && depth == 0 {
            segments.push(value[start..index].trim());
            start = index + character.len_utf8();
        }
    }
    if escaped || quote.is_some() || depth != 0 {
        return None;
    }
    segments.push(value[start..].trim());
    segments
        .iter()
        .all(|segment| !segment.is_empty())
        .then_some(segments)
}

fn qicut_split_css_whitespace_top_level(value: &str) -> Option<Vec<&str>> {
    let mut tokens = Vec::new();
    let mut token_start = None;
    let mut depth = 0_u32;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        if matches!(character, '\'' | '"') {
            quote = Some(character);
        } else if character == '(' {
            depth = depth.checked_add(1)?;
        } else if character == ')' {
            depth = depth.checked_sub(1)?;
        } else if character.is_whitespace() && depth == 0 {
            if let Some(start) = token_start.take() {
                tokens.push(&value[start..index]);
            }
        } else if token_start.is_none() {
            token_start = Some(index);
        }
    }
    if escaped || quote.is_some() || depth != 0 {
        return None;
    }
    if let Some(start) = token_start {
        tokens.push(&value[start..]);
    }
    Some(tokens)
}

fn qicut_validate_caption_visual_shadow_layer(
    layer: &QiCutCaptionVisualShadowLayer,
) -> Result<(), String> {
    if layer
        .offset_x_px
        .is_some_and(|value| !value.is_finite() || !(-8.0..=8.0).contains(&value))
        || layer
            .offset_x_em
            .is_some_and(|value| !value.is_finite() || !(-2.0..=2.0).contains(&value))
        || layer
            .offset_y_px
            .is_some_and(|value| !value.is_finite() || !(-8.0..=8.0).contains(&value))
        || layer
            .offset_y_em
            .is_some_and(|value| !value.is_finite() || !(-2.0..=2.0).contains(&value))
        || layer
            .blur_px
            .is_some_and(|value| !value.is_finite() || !(0.0..=8.0).contains(&value))
        || layer
            .blur_em
            .is_some_and(|value| !value.is_finite() || !(0.0..=2.0).contains(&value))
        || (layer.offset_x_px.is_some() && layer.offset_x_em.is_some())
        || (layer.offset_y_px.is_some() && layer.offset_y_em.is_some())
        || (layer.blur_px.is_some() && layer.blur_em.is_some())
    {
        return Err("Each text-shadow layer must use one px or em value per axis and stay within supported ranges".to_owned());
    }
    qicut_caption_visual_color(Some(&layer.color), "Shadow color")?;
    Ok(())
}

fn qicut_split_css_token(value: &str) -> Option<(&str, &str)> {
    let index = value.find(char::is_whitespace)?;
    let (token, remaining) = value.split_at(index);
    Some((token, remaining.trim_start()))
}

fn qicut_caption_css_visual_length(value: &str) -> Option<(f64, bool)> {
    let (number, is_em) = if let Some(number) = value.strip_suffix("px") {
        (number, false)
    } else if let Some(number) = value.strip_suffix("em") {
        (number, true)
    } else if value
        .parse::<f64>()
        .ok()
        .is_some_and(|number| number.is_finite() && number == 0.0)
    {
        (value, false)
    } else {
        return None;
    };
    let number = number.parse::<f64>().ok()?;
    number.is_finite().then_some((number, is_em))
}

fn qicut_caption_visual_color(value: Option<&str>, label: &str) -> Result<Option<String>, String> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let lower = value.to_ascii_lowercase();
    let named = matches!(
        lower.as_str(),
        "white"
            | "black"
            | "red"
            | "green"
            | "blue"
            | "yellow"
            | "cyan"
            | "aqua"
            | "magenta"
            | "fuchsia"
            | "lime"
            | "gray"
            | "grey"
            | "silver"
            | "navy"
            | "orange"
            | "purple"
            | "transparent"
    );
    let hexadecimal = lower.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    let functional = qicut_caption_visual_functional_color_is_valid(&lower);
    if !named && !hexadecimal && !functional {
        return Err(format!(
            "{label} must be a supported name, hexadecimal, rgb(), or rgba() color"
        ));
    }
    Ok(Some(value.to_owned()))
}

fn qicut_caption_visual_functional_color_is_valid(value: &str) -> bool {
    let (function, components) = if let Some(components) = value
        .strip_prefix("rgba(")
        .and_then(|components| components.strip_suffix(')'))
    {
        ("rgba", components)
    } else if let Some(components) = value
        .strip_prefix("rgb(")
        .and_then(|components| components.strip_suffix(')'))
    {
        ("rgb", components)
    } else {
        return false;
    };
    let components = components.split(',').map(str::trim).collect::<Vec<_>>();
    if components.len() != if function == "rgba" { 4 } else { 3 } {
        return false;
    }
    let valid_channel = |component: &str| {
        if let Some(percent) = component.strip_suffix('%') {
            percent
                .parse::<f64>()
                .is_ok_and(|value| value.is_finite() && (0.0..=100.0).contains(&value))
        } else {
            component
                .parse::<u8>()
                .is_ok_and(|value| (0..=255).contains(&value))
        }
    };
    components[..3]
        .iter()
        .all(|component| valid_channel(component))
        && components.get(3).is_none_or(|alpha| {
            alpha
                .parse::<f64>()
                .is_ok_and(|value| value.is_finite() && (0.0..=1.0).contains(&value))
        })
}
