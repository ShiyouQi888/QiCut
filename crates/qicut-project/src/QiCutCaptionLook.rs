//! OpenFilm-compatible caption look presets for QiCut's native ASS renderer.
//!
//! The preset IDs and visual values follow `FILM_SUBTITLE_LOOKS` in OpenFilm's
//! `studio/server/film-subtitle.mjs`. Short-edge-relative `cqmin` and `em` values
//! are kept in the WebVTT STYLE block and resolved against the active render frame.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{QiCutCaptionCue, QiCutTrack, qicut_is_css_identifier};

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
                _ => "Text color, weight, spacing, outline, and shadow use separate native ASS colors. ASS edge blur approximates CSS shadow blur; CSS font stacks are reduced to a platform font. A track with nontransparent cue-background rules reserves ASS BackColour for those boxes, so separate shadow tags are suppressed to preserve them.".to_owned(),
            },
        })
        .collect()
}

/// Replace only QiCut-generated look/style blocks and preserve authored WebVTT styles.
pub fn qicut_update_caption_look_styles(
    styles: &[String],
    look: QiCutCaptionLook,
) -> Result<Vec<String>, String> {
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

    let declarations = qicut_caption_look_declarations(look);
    updated.push(format!(
        "{QICUT_CAPTION_LOOK_MARKER} {} */\n::cue {{\n{}\n}}",
        look.id(),
        declarations.join("\n")
    ));
    qicut_validate_caption_style_blocks(&updated)?;
    Ok(updated)
}

/// Apply a generated look to one cue while keeping track-level and other cue styles intact.
///
/// Cues without a source WebVTT ID receive a stable QiCut ID so the renderer can target the cue
/// through the same `::cue(#id)` cascade used by imported OpenFilm styles and cue animations.
pub fn qicut_update_caption_look_for_cue(
    track: &QiCutTrack,
    caption_id: &str,
    look: QiCutCaptionLook,
) -> Result<(QiCutCaptionCue, Vec<String>), String> {
    if caption_id.is_empty()
        || caption_id.len() > 128
        || !caption_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err("caption cue ID must be a valid QiCut project ID".to_owned());
    }
    let cue = track
        .captions
        .iter()
        .find(|cue| cue.id == caption_id)
        .cloned()
        .ok_or_else(|| "caption cue not found".to_owned())?;
    let cue_marker = qicut_caption_cue_look_marker(&cue.id);
    let mut styles = track
        .caption_styles
        .iter()
        .filter(|style| !style.trim_start().starts_with(&cue_marker))
        .cloned()
        .collect::<Vec<_>>();
    if look == QiCutCaptionLook::None {
        return Ok((cue, styles));
    }

    let mut updated_cue = cue;
    let selector_id = match updated_cue.webvtt_id.as_deref() {
        Some(id) if qicut_is_css_identifier(id) => {
            if track
                .captions
                .iter()
                .any(|other| other.id != caption_id && other.webvtt_id.as_deref() == Some(id))
            {
                return Err(format!(
                    "caption cue ID `{id}` is shared by another cue; assign unique WebVTT IDs before applying a look to one cue"
                ));
            }
            id.to_owned()
        }
        Some(_) => {
            return Err(
                "caption cue has a WebVTT ID that cannot be targeted by QiCut's supported CSS selector syntax"
                    .to_owned(),
            );
        }
        None => {
            let hash = qicut_caption_id_hash(&updated_cue.id);
            let base_id = format!("qicutlook_{hash:016x}");
            let mut id = base_id.clone();
            let mut suffix = 0_u32;
            while track
                .captions
                .iter()
                .any(|other| other.id != caption_id && other.webvtt_id.as_deref() == Some(&id))
            {
                suffix = suffix.saturating_add(1);
                id = format!("{base_id}_{suffix}");
            }
            updated_cue.webvtt_id = Some(id.clone());
            id
        }
    };

    let declarations = qicut_caption_look_declarations(look);
    styles.push(format!(
        "{cue_marker}{} */\n::cue(#{selector_id}) {{\n{}\n}}",
        look.id(),
        declarations.join("\n")
    ));
    qicut_validate_caption_style_blocks(&styles)?;
    Ok((updated_cue, styles))
}

fn qicut_caption_cue_look_marker(caption_id: &str) -> String {
    let mut encoded_id = String::with_capacity(caption_id.len().saturating_mul(2));
    for byte in caption_id.bytes() {
        use std::fmt::Write as _;
        let _ = write!(encoded_id, "{byte:02x}");
    }
    format!("{QICUT_CAPTION_LOOK_MARKER} cue={encoded_id} ")
}

fn qicut_caption_id_hash(caption_id: &str) -> u64 {
    caption_id
        .as_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
}

fn qicut_validate_caption_style_blocks(styles: &[String]) -> Result<(), String> {
    let total_bytes = styles
        .iter()
        .fold(0_usize, |total, style| total.saturating_add(style.len()));
    if styles.len() > super::QICUT_WEBVTT_MAX_METADATA_BLOCKS
        || styles
            .iter()
            .any(|style| style.len() > super::QICUT_WEBVTT_MAX_STYLE_BYTES)
        || total_bytes
            > super::QICUT_WEBVTT_MAX_METADATA_BLOCKS * super::QICUT_WEBVTT_MAX_STYLE_BYTES
    {
        return Err("updated caption styles exceed QiCut's WebVTT metadata limits".to_owned());
    }
    Ok(())
}

fn qicut_caption_look_declarations(look: QiCutCaptionLook) -> Vec<String> {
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
        "  font-size: 4cqmin;".to_owned(),
        format!("  font-weight: {weight};"),
        format!("  letter-spacing: {spacing_em:.3}em;"),
        format!("  color: {fill};"),
    ];
    if let Some(color) = box_color {
        declarations.push(format!("  background-color: {color};"));
    } else {
        declarations.push("  background-color: transparent;".to_owned());
    }
    if let Some((dx_em, dy_em, blur_em, color)) = shadow {
        declarations.push(format!(
            "  text-shadow: {dx_em:.3}em {dy_em:.3}em {blur_em:.3}em {color};"
        ));
    }
    if let Some((width_em, color)) = stroke {
        declarations.push(format!("  outline: {width_em:.3}em {color};"));
    } else {
        declarations.push("  outline: 0px transparent;".to_owned());
    }
    declarations
}
