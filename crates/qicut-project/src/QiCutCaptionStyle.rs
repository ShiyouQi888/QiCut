//! Shared typed edits for QiCut's native WebVTT caption-style overrides.
//!
//! This module keeps visual-style mutations independent of the desktop and MCP adapters. It
//! updates one QiCut-owned `::cue` rule while retaining every user-authored WebVTT STYLE block.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const QICUT_CAPTION_VISUAL_STYLE_MARKER: &str = "/* QiCut visual caption style */";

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
    /// Text color as a supported CSS color name or hexadecimal value.
    #[schemars(length(max = 16))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// Cue background color as a supported CSS color name or hexadecimal value.
    #[schemars(length(max = 16))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    /// Caption opacity as a percentage from 0 through 100.
    #[schemars(range(min = 0, max = 100))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity_percent: Option<u8>,
    /// Caption letter spacing in pixels, from -64 through 64.
    #[schemars(range(min = -64, max = 64))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing_px: Option<f64>,
    /// Horizontal caption text-shadow offset in pixels, from -8 through 8.
    #[schemars(range(min = -8, max = 8))]
    #[serde(
        default,
        rename = "shadow_offset_x_px",
        alias = "shadow_offset_px",
        skip_serializing_if = "Option::is_none"
    )]
    pub shadow_offset_x_px: Option<i8>,
    /// Vertical caption text-shadow offset in pixels, from -8 through 8.
    #[schemars(range(min = -8, max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_offset_y_px: Option<i8>,
    /// Caption text-shadow blur in pixels, from 0 through 8.
    #[schemars(range(min = 0, max = 8))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_blur_px: Option<u8>,
    /// Caption text-shadow color as a supported CSS color name or hexadecimal value.
    #[schemars(length(max = 16))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<String>,
    /// CSS font weight in 100-point increments from 100 through 900.
    #[schemars(range(min = 100, max = 900))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    /// Whether caption text is italic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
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
    /// Caption outline color as a supported CSS color name or hexadecimal value.
    #[schemars(length(max = 16))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<String>,
}

/// Read the QiCut-owned visual override without interpreting arbitrary CSS rules.
pub fn qicut_caption_visual_style_from_styles(styles: &[String]) -> QiCutCaptionVisualStyle {
    let mut visual = QiCutCaptionVisualStyle::default();
    for style in styles
        .iter()
        .filter(|style| style.starts_with(QICUT_CAPTION_VISUAL_STYLE_MARKER))
    {
        let Some(body) = style
            .split_once('{')
            .and_then(|(_, body)| body.rsplit_once('}').map(|(body, _)| body))
        else {
            continue;
        };
        for declaration in body.split(';') {
            let Some((property, value)) = declaration.split_once(':') else {
                continue;
            };
            let value = value.trim().trim_matches(['\'', '"']);
            match property.trim() {
                "font-family" => visual.font_family = Some(value.to_owned()),
                "font-size" => {
                    visual.font_size_px = value
                        .strip_suffix("px")
                        .and_then(|number| number.trim().parse::<f64>().ok())
                        .filter(|number| number.is_finite() && (6.0..=400.0).contains(number))
                        .map(|number| number.round() as u32);
                }
                "color" => visual.text_color = Some(value.to_owned()),
                "background-color" => visual.background_color = Some(value.to_owned()),
                "opacity" => {
                    visual.opacity_percent = value
                        .parse::<f64>()
                        .ok()
                        .filter(|opacity| opacity.is_finite() && (0.0..=1.0).contains(opacity))
                        .map(|opacity| (opacity * 100.0).round() as u8);
                }
                "letter-spacing" => {
                    visual.letter_spacing_px = if value == "normal" {
                        Some(0.0)
                    } else {
                        value
                            .strip_suffix("px")
                            .and_then(|number| number.trim().parse::<f64>().ok())
                            .filter(|spacing| {
                                spacing.is_finite() && (-64.0..=64.0).contains(spacing)
                            })
                    };
                }
                "text-shadow" => {
                    if let Some((offset_x_px, offset_y_px, blur_px, color)) =
                        qicut_caption_visual_shadow_from_css(value)
                    {
                        visual.shadow_offset_x_px = Some(offset_x_px);
                        visual.shadow_offset_y_px = Some(offset_y_px);
                        visual.shadow_blur_px = Some(blur_px);
                        visual.shadow_color = Some(color);
                    }
                }
                "font-weight" => {
                    visual.font_weight = value
                        .parse::<u16>()
                        .ok()
                        .filter(|weight| (100..=900).contains(weight) && weight % 100 == 0);
                }
                "font-style" => match value {
                    "italic" | "oblique" => visual.italic = Some(true),
                    "normal" => visual.italic = Some(false),
                    _ => {}
                },
                "text-decoration" => {
                    let decorations = value.split_ascii_whitespace().collect::<Vec<_>>();
                    visual.underline = Some(decorations.contains(&"underline"));
                    visual.strike = Some(decorations.contains(&"line-through"));
                }
                "outline" => {
                    for part in value.split_ascii_whitespace() {
                        if let Some(color) = qicut_caption_visual_color(Some(part), "Outline color")
                            .ok()
                            .flatten()
                        {
                            visual.outline_color = Some(color);
                        }
                        if let Some(width) = part
                            .strip_suffix("px")
                            .and_then(|number| number.parse::<f64>().ok())
                            .filter(|number| number.is_finite() && (0.0..=16.0).contains(number))
                        {
                            visual.outline_width_px = Some(width.round() as u8);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    visual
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
    let text_color = qicut_caption_visual_color(visual.text_color.as_deref(), "Text color")?;
    let background_color =
        qicut_caption_visual_color(visual.background_color.as_deref(), "Background")?;
    let outline_color =
        qicut_caption_visual_color(visual.outline_color.as_deref(), "Outline color")?;
    let shadow_color = qicut_caption_visual_color(visual.shadow_color.as_deref(), "Shadow color")?;
    if visual
        .font_weight
        .is_some_and(|weight| !(100..=900).contains(&weight) || weight % 100 != 0)
    {
        return Err("Font weight must be a 100-step value from 100 to 900".to_owned());
    }
    if visual.outline_width_px.is_some_and(|width| width > 16) {
        return Err("Outline width must be from 0 to 16 pixels".to_owned());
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
    if visual.opacity_percent.is_some_and(|opacity| opacity > 100) {
        return Err("Caption opacity must be from 0 to 100 percent".to_owned());
    }
    if visual
        .letter_spacing_px
        .is_some_and(|spacing| !spacing.is_finite() || !(-64.0..=64.0).contains(&spacing))
    {
        return Err("Letter spacing must be from -64 to 64 pixels".to_owned());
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
        && text_color.is_none()
        && background_color.is_none()
        && visual.opacity_percent.is_none()
        && visual.letter_spacing_px.is_none()
        && visual.font_weight.is_none()
        && visual.italic.is_none()
        && visual.underline.is_none()
        && visual.strike.is_none()
        && visual.outline_width_px.is_none()
        && outline_color.is_none()
        && visual.shadow_offset_x_px.is_none()
        && visual.shadow_offset_y_px.is_none()
        && visual.shadow_blur_px.is_none()
        && shadow_color.is_none()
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
    if let Some(text_color) = text_color {
        declarations.push(format!("  color: {text_color};"));
    }
    if let Some(background_color) = background_color {
        declarations.push(format!("  background-color: {background_color};"));
    }
    if let Some(opacity_percent) = visual.opacity_percent {
        declarations.push(format!(
            "  opacity: {:.2};",
            f64::from(opacity_percent) / 100.0
        ));
    }
    if let Some(letter_spacing_px) = visual.letter_spacing_px {
        declarations.push(format!("  letter-spacing: {letter_spacing_px:.2}px;"));
    }
    if let Some(font_weight) = visual.font_weight {
        declarations.push(format!("  font-weight: {font_weight};"));
    }
    if let Some(italic) = visual.italic {
        declarations.push(format!(
            "  font-style: {};",
            if italic { "italic" } else { "normal" }
        ));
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
    if visual.outline_width_px.is_some() || outline_color.is_some() {
        let mut outline_parts = Vec::new();
        if let Some(width) = visual.outline_width_px {
            outline_parts.push(format!("{width}px"));
        }
        if let Some(color) = outline_color {
            outline_parts.push(color);
        }
        declarations.push(format!("  outline: {};", outline_parts.join(" ")));
    }
    if visual.shadow_offset_x_px.is_some()
        || visual.shadow_offset_y_px.is_some()
        || visual.shadow_blur_px.is_some()
        || shadow_color.is_some()
    {
        declarations.push(format!(
            "  text-shadow: {}px {}px {}px {};",
            visual.shadow_offset_x_px.unwrap_or_default(),
            visual.shadow_offset_y_px.unwrap_or_default(),
            visual.shadow_blur_px.unwrap_or_default(),
            shadow_color.unwrap_or_else(|| "#000000".to_owned())
        ));
    }
    if !declarations.is_empty() {
        updated.push(format!(
            "{QICUT_CAPTION_VISUAL_STYLE_MARKER}\n::cue {{\n{}\n}}",
            declarations.join("\n")
        ));
    }
    let total_bytes = updated
        .iter()
        .fold(0_usize, |total, style| total.saturating_add(style.len()));
    if updated.len() > 256
        || total_bytes > 1_048_576
        || updated.iter().any(|style| {
            style.len() > 65_536
                || style.chars().any(|character| {
                    character == '\0'
                        || (character.is_control() && character != '\n' && character != '\t')
                })
        })
    {
        return Err("Caption styles exceed the WebVTT style limits".to_owned());
    }
    Ok(updated)
}

fn qicut_caption_visual_shadow_from_css(value: &str) -> Option<(i8, i8, u8, String)> {
    let parts = value.split_ascii_whitespace().collect::<Vec<_>>();
    if parts.len() != 4 {
        return None;
    }
    let parse_length = |value: &str| {
        value
            .strip_suffix("px")
            .or_else(|| (value == "0").then_some(value))?
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    };
    let offset_x_px = parse_length(parts[0])?.clamp(-8.0, 8.0).round() as i8;
    let offset_y_px = parse_length(parts[1])?.clamp(-8.0, 8.0).round() as i8;
    let blur_px = parse_length(parts[2])?.clamp(0.0, 8.0).round() as u8;
    let color = qicut_caption_visual_color(Some(parts[3]), "Shadow color")
        .ok()
        .flatten()?;
    Some((offset_x_px, offset_y_px, blur_px, color))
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
    if !named && !hexadecimal {
        return Err(format!(
            "{label} must be a supported name or #RGB, #RGBA, #RRGGBB, or #RRGGBBAA color"
        ));
    }
    Ok(Some(value.to_owned()))
}
