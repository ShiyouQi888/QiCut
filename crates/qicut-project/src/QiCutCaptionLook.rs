//! OpenFilm-compatible caption look presets for QiCut's native ASS renderer.
//!
//! The preset IDs and visual values follow `FILM_SUBTITLE_LOOKS` in OpenFilm's
//! `studio/server/film-subtitle.mjs`. CSS is generated at the active frame's
//! short-edge size because WebVTT's `cqmin` unit is not available in libass.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const QICUT_CAPTION_LOOK_MARKER: &str = "/* QiCut caption look:";

#[derive(Clone, Copy, Debug, Deserialize, Eq, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QiCutCaptionLook {
    Outline,
    Bar,
    Bold,
    Yellow,
    Clean,
    #[serde(rename = "soft-box")]
    SoftBox,
    #[serde(rename = "white-box")]
    WhiteBox,
    #[serde(rename = "yellow-box")]
    YellowBox,
    News,
    Variety,
    Pink,
    #[serde(rename = "blue-edge")]
    BlueEdge,
    Gold,
    Block,
    Neon,
    Cinema,
    Type,
    Thin,
    None,
}

impl QiCutCaptionLook {
    /// OpenFilm's 18 built-in looks, followed by the default/reset action.
    pub const ALL: [Self; 19] = [
        Self::Outline,
        Self::Bar,
        Self::Bold,
        Self::Yellow,
        Self::Clean,
        Self::SoftBox,
        Self::WhiteBox,
        Self::YellowBox,
        Self::News,
        Self::Variety,
        Self::Pink,
        Self::BlueEdge,
        Self::Gold,
        Self::Block,
        Self::Neon,
        Self::Cinema,
        Self::Type,
        Self::Thin,
        Self::None,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Bar => "bar",
            Self::Bold => "bold",
            Self::Yellow => "yellow",
            Self::Clean => "clean",
            Self::SoftBox => "soft-box",
            Self::WhiteBox => "white-box",
            Self::YellowBox => "yellow-box",
            Self::News => "news",
            Self::Variety => "variety",
            Self::Pink => "pink",
            Self::BlueEdge => "blue-edge",
            Self::Gold => "gold",
            Self::Block => "block",
            Self::Neon => "neon",
            Self::Cinema => "cinema",
            Self::Type => "type",
            Self::Thin => "thin",
            Self::None => "none",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Outline => "Outline",
            Self::Bar => "Bar",
            Self::Bold => "Bold",
            Self::Yellow => "Yellow",
            Self::Clean => "Clean",
            Self::SoftBox => "Soft Box",
            Self::WhiteBox => "White Box",
            Self::YellowBox => "Yellow Box",
            Self::News => "News",
            Self::Variety => "Variety",
            Self::Pink => "Pink",
            Self::BlueEdge => "Blue Edge",
            Self::Gold => "Gold",
            Self::Block => "Block",
            Self::Neon => "Neon",
            Self::Cinema => "Cinema",
            Self::Type => "Typewriter",
            Self::Thin => "Thin",
            Self::None => "Renderer Default",
        }
    }
}

#[derive(Clone, Debug, JsonSchema, Serialize)]
pub struct QiCutCaptionLookDescriptor {
    pub id: QiCutCaptionLook,
    pub label: String,
    pub source: String,
    pub fidelity_notes: String,
}

pub fn qicut_caption_look_catalog() -> Vec<QiCutCaptionLookDescriptor> {
    QiCutCaptionLook::ALL
        .into_iter()
        .map(|id| QiCutCaptionLookDescriptor {
            id,
            label: id.label().to_owned(),
            source: if id == QiCutCaptionLook::None {
                "QiCut renderer default".to_owned()
            } else {
                "OpenFilm FILM_SUBTITLE_LOOKS".to_owned()
            },
            fidelity_notes: match id {
                QiCutCaptionLook::None => "Removes QiCut-generated look and visual overrides; keeps authored WebVTT styles.".to_owned(),
                QiCutCaptionLook::Bar | QiCutCaptionLook::SoftBox | QiCutCaptionLook::WhiteBox | QiCutCaptionLook::YellowBox | QiCutCaptionLook::News | QiCutCaptionLook::Type => "Text, weight, color, and cue background are mapped. CSS box padding and corner radius are not represented by the ASS renderer.".to_owned(),
                _ => "Text color, weight, spacing, outline, and shadow are mapped to the native ASS subset. When a look uses different outline and shadow colors, the renderer uses one shared edge/shadow color; CSS font stacks are reduced to a platform font.".to_owned(),
            },
        })
        .collect()
}

/// Replace only QiCut-generated look/style blocks and preserve authored WebVTT styles.
pub fn qicut_update_caption_look_styles(
    styles: &[String],
    look: QiCutCaptionLook,
    frame_width_px: u32,
    frame_height_px: u32,
) -> Result<Vec<String>, String> {
    if !(1..=16_384).contains(&frame_width_px) || !(1..=16_384).contains(&frame_height_px) {
        return Err(
            "caption look needs a frame width and height from 1 to 16384 pixels".to_owned(),
        );
    }

    let mut updated = styles
        .iter()
        .filter(|style| {
            !style.trim_start().starts_with(QICUT_CAPTION_LOOK_MARKER)
                && !style
                    .trim_start()
                    .starts_with("/* QiCut visual caption style */")
        })
        .cloned()
        .collect::<Vec<_>>();
    if look == QiCutCaptionLook::None {
        return Ok(updated);
    }

    let short_edge = frame_width_px.min(frame_height_px) as f64;
    let font_size = (short_edge * 0.04).round().clamp(6.0, 400.0);
    let px = |em: f64| (em * font_size).round().clamp(-64.0, 64.0);

    let (family, weight, spacing_em, fill, box_color, stroke, shadow) = match look {
        QiCutCaptionLook::Outline => (
            "Arial",
            500,
            0.04,
            "#ffffff",
            None,
            Some((0.055, "rgba(0,0,0,0.84)")),
            Some((0.0, 0.05, 0.22, "rgba(0,0,0,0.72)")),
        ),
        QiCutCaptionLook::Bar => (
            "Arial",
            500,
            0.04,
            "#ffffff",
            Some("rgba(0,0,0,0.62)"),
            None,
            None,
        ),
        QiCutCaptionLook::Bold => (
            "Arial",
            800,
            0.01,
            "#ffffff",
            None,
            Some((0.08, "#000000")),
            Some((0.0, 0.03, 0.08, "rgba(0,0,0,0.6)")),
        ),
        QiCutCaptionLook::Yellow => (
            "Arial",
            700,
            0.04,
            "#ffe14d",
            None,
            Some((0.075, "#000000")),
            Some((0.0, 0.03, 0.08, "rgba(0,0,0,0.6)")),
        ),
        QiCutCaptionLook::Clean => (
            "Arial",
            500,
            0.04,
            "#ffffff",
            None,
            None,
            Some((0.0, 0.04, 0.2, "rgba(0,0,0,0.62)")),
        ),
        QiCutCaptionLook::SoftBox => (
            "Arial",
            600,
            0.04,
            "#ffffff",
            Some("rgba(0,0,0,0.38)"),
            None,
            None,
        ),
        QiCutCaptionLook::WhiteBox => (
            "Arial",
            700,
            0.04,
            "#111111",
            Some("rgba(255,255,255,0.95)"),
            None,
            None,
        ),
        QiCutCaptionLook::YellowBox => ("Arial", 800, 0.04, "#111111", Some("#ffd400"), None, None),
        QiCutCaptionLook::News => ("Arial", 700, 0.02, "#ffffff", Some("#d81f2a"), None, None),
        QiCutCaptionLook::Variety => (
            "Arial",
            900,
            0.02,
            "#ffe14d",
            None,
            Some((0.1, "#e8263f")),
            Some((0.04, 0.07, 0.0, "rgba(60,0,10,0.85)")),
        ),
        QiCutCaptionLook::Pink => (
            "Arial",
            900,
            0.02,
            "#ff5fa2",
            None,
            Some((0.09, "#ffffff")),
            Some((0.0, 0.06, 0.12, "rgba(120,0,60,0.55)")),
        ),
        QiCutCaptionLook::BlueEdge => (
            "Arial",
            800,
            0.02,
            "#ffffff",
            None,
            Some((0.09, "#1f6bff")),
            Some((0.0, 0.05, 0.1, "rgba(0,20,80,0.6)")),
        ),
        QiCutCaptionLook::Gold => (
            "Arial",
            800,
            0.03,
            "#ffd77a",
            None,
            Some((0.07, "#4a2c00")),
            Some((0.0, 0.05, 0.14, "rgba(0,0,0,0.6)")),
        ),
        QiCutCaptionLook::Block => (
            "Arial",
            900,
            0.01,
            "#ffffff",
            None,
            Some((0.06, "#111111")),
            Some((0.05, 0.08, 0.0, "#111111")),
        ),
        QiCutCaptionLook::Neon => (
            "Arial",
            600,
            0.06,
            "#f2feff",
            None,
            None,
            Some((0.0, 0.0, 0.35, "#00e1ff")),
        ),
        QiCutCaptionLook::Cinema => (
            "Georgia",
            400,
            0.08,
            "#f3efe4",
            None,
            None,
            Some((0.0, 0.04, 0.25, "rgba(0,0,0,0.75)")),
        ),
        QiCutCaptionLook::Type => (
            "Consolas",
            500,
            0.02,
            "#ffffff",
            Some("rgba(0,0,0,0.8)"),
            None,
            None,
        ),
        QiCutCaptionLook::Thin => (
            "Arial",
            300,
            0.12,
            "#ffffff",
            None,
            None,
            Some((0.0, 0.03, 0.18, "rgba(0,0,0,0.55)")),
        ),
        QiCutCaptionLook::None => unreachable!(),
    };

    let mut declarations = vec![
        format!("  font-family: {family};"),
        format!("  font-size: {font_size:.0}px;"),
        format!("  font-weight: {weight};"),
        format!("  letter-spacing: {:.2}px;", px(spacing_em)),
        format!("  color: {fill};"),
    ];
    if let Some(color) = box_color {
        declarations.push(format!("  background-color: {color};"));
    } else {
        declarations.push("  background-color: transparent;".to_owned());
    }
    if let Some((dx_em, dy_em, blur_em, color)) = shadow {
        declarations.push(format!(
            "  text-shadow: {:.0}px {:.0}px {:.0}px {color};",
            px(dx_em),
            px(dy_em),
            px(blur_em)
        ));
    }
    if let Some((width_em, color)) = stroke {
        declarations.push(format!(
            "  outline: {:.0}px {color};",
            (width_em * font_size).round().clamp(0.0, 16.0)
        ));
    }
    updated.push(format!(
        "{QICUT_CAPTION_LOOK_MARKER} {} */\n::cue {{\n{}\n}}",
        look.id(),
        declarations.join("\n")
    ));
    Ok(updated)
}
