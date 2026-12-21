//! OpenFilm-compatible caption look presets for QiCut's native ASS renderer.
//!
//! The preset IDs and visual values follow `FILM_SUBTITLE_LOOKS` in OpenFilm's
//! `studio/server/film-subtitle.mjs`. Short-edge-relative `cqmin` and `em` values
//! are kept in the WebVTT STYLE block and resolved against the active render frame.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{
    QICUT_CAPTION_CUE_VISUAL_STYLE_MARKER, QiCutCaptionCue, QiCutTrack, qicut_caption_scope_key,
    qicut_caption_selector_id, qicut_is_project_id,
};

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
                QiCutCaptionLook::Bar | QiCutCaptionLook::SoftBox | QiCutCaptionLook::WhiteBox | QiCutCaptionLook::YellowBox | QiCutCaptionLook::News | QiCutCaptionLook::Type => "Text, weight, color, cue background, and static rectangular horizontal/vertical padding are mapped. Rounded corners are not represented; ASS shares its border channel between cue-box padding and glyph outlines.".to_owned(),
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
                && !style
                    .trim_start()
                    .starts_with(QICUT_CAPTION_CUE_VISUAL_STYLE_MARKER)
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
    if !qicut_is_project_id(caption_id) {
        return Err("caption cue ID must be a valid QiCut project ID".to_owned());
    }
    let cue = track
        .captions
        .iter()
        .find(|cue| cue.id == caption_id)
        .cloned()
        .ok_or_else(|| "caption cue not found".to_owned())?;
    let cue_marker = qicut_caption_cue_look_marker(&cue.id);
    let cue_visual_marker = qicut_caption_cue_visual_marker(&cue.id);
    let mut styles = track
        .caption_styles
        .iter()
        .filter(|style| {
            let style = style.trim_start();
            !style.starts_with(&cue_marker) && !style.starts_with(&cue_visual_marker)
        })
        .cloned()
        .collect::<Vec<_>>();
    if look == QiCutCaptionLook::None {
        return Ok((cue, styles));
    }

    let mut updated_cue = cue;
    let selector_id = qicut_caption_selector_id(track, &mut updated_cue)?;

    let declarations = qicut_caption_look_declarations(look);
    styles.push(format!(
        "{cue_marker}{} */\n::cue(#{selector_id}) {{\n{}\n}}",
        look.id(),
        declarations.join("\n")
    ));
    qicut_validate_caption_style_blocks(&styles)?;
    Ok((updated_cue, styles))
}

/// Apply one generated look to a distinct group of cues in a single track-style result.
pub fn qicut_update_caption_look_for_cues(
    track: &QiCutTrack,
    caption_ids: &[String],
    look: QiCutCaptionLook,
) -> Result<(Vec<QiCutCaptionCue>, Vec<String>), String> {
    if caption_ids.is_empty() || caption_ids.len() > 256 {
        return Err("caption_ids must contain 1–256 cue IDs".to_owned());
    }

    let mut unique_caption_ids = BTreeSet::new();
    let mut updated_track = track.clone();
    let mut updated_cues = Vec::with_capacity(caption_ids.len());
    for caption_id in caption_ids {
        if !unique_caption_ids.insert(caption_id.as_str()) {
            return Err(format!(
                "caption_ids contains a duplicate cue ID: {caption_id}"
            ));
        }
        let (cue, styles) = qicut_update_caption_look_for_cue(&updated_track, caption_id, look)?;
        let existing = updated_track
            .captions
            .iter_mut()
            .find(|existing| existing.id == cue.id)
            .ok_or_else(|| "caption cue not found".to_owned())?;
        *existing = cue.clone();
        updated_track.caption_styles = styles;
        updated_cues.push(cue);
    }

    Ok((updated_cues, updated_track.caption_styles))
}

fn qicut_caption_cue_look_marker(caption_id: &str) -> String {
    format!(
        "{QICUT_CAPTION_LOOK_MARKER} cue={} ",
        qicut_caption_scope_key(caption_id)
    )
}

fn qicut_caption_cue_visual_marker(caption_id: &str) -> String {
    format!(
        "{QICUT_CAPTION_CUE_VISUAL_STYLE_MARKER} cue={} ",
        qicut_caption_scope_key(caption_id)
    )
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
    let (family, weight, spacing_em, fill, box_color, box_padding, stroke, shadow) = match look {
        QiCutCaptionLook::Outline => (
            "Arial",
            500,
            0.04,
            "#ffffff",
            None,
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
            Some((0.4, 0.12)),
            None,
            None,
        ),
        QiCutCaptionLook::Bold => (
            "Arial",
            800,
            0.01,
            "#ffffff",
            None,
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
            None,
            Some((0.0, 0.04, 0.2, "rgba(0,0,0,0.62)")),
        ),
        QiCutCaptionLook::SoftBox => (
            "Arial",
            600,
            0.04,
            "#ffffff",
            Some("rgba(0,0,0,0.38)"),
            Some((0.6, 0.14)),
            None,
            None,
        ),
        QiCutCaptionLook::WhiteBox => (
            "Arial",
            700,
            0.04,
            "#111111",
            Some("rgba(255,255,255,0.95)"),
            Some((0.45, 0.1)),
            None,
            None,
        ),
        QiCutCaptionLook::YellowBox => (
            "Arial",
            800,
            0.04,
            "#111111",
            Some("#ffd400"),
            Some((0.45, 0.1)),
            None,
            None,
        ),
        QiCutCaptionLook::News => (
            "Arial",
            700,
            0.02,
            "#ffffff",
            Some("#d81f2a"),
            Some((0.5, 0.12)),
            None,
            None,
        ),
        QiCutCaptionLook::Variety => (
            "Arial",
            900,
            0.02,
            "#ffe14d",
            None,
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
            None,
            Some((0.0, 0.04, 0.25, "rgba(0,0,0,0.75)")),
        ),
        QiCutCaptionLook::Type => (
            "Consolas",
            500,
            0.02,
            "#ffffff",
            Some("rgba(0,0,0,0.8)"),
            Some((0.35, 0.08)),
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
    if let Some((horizontal, vertical)) = box_padding {
        declarations.push(format!("  padding: {vertical:.3}em {horizontal:.3}em;"));
    }
    let background_radius = match look {
        QiCutCaptionLook::Bar => Some(0.08),
        QiCutCaptionLook::SoftBox => Some(0.45),
        QiCutCaptionLook::WhiteBox => Some(0.14),
        QiCutCaptionLook::YellowBox => Some(0.10),
        QiCutCaptionLook::News => Some(0.0),
        QiCutCaptionLook::Type => Some(0.04),
        _ => None,
    };
    if let Some(radius) = background_radius {
        declarations.push(format!("  border-radius: {radius:.3}em;"));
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
