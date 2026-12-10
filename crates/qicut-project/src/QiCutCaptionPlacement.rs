//! Typed WebVTT placement edits shared by the QiCut desktop and MCP interfaces.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{QiCutCaptionCue, qicut_validate_webvtt_cue_settings};

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCaptionAlignment {
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, Default, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutCaptionPlacementEdit {
    /// Place the cue on the video frame at this percentage from the top (0–100).
    #[schemars(range(min = 0, max = 100))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_percent: Option<f64>,
    /// Set WebVTT text alignment to start/left, center, or end/right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<QiCutCaptionAlignment>,
    /// Remove line, position, and region placement before applying line_percent, if supplied.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reset_vertical: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// Apply alignment and/or vertical placement while retaining unrelated cue settings.
pub fn qicut_update_caption_cue_placement(
    cue: &QiCutCaptionCue,
    edit: &QiCutCaptionPlacementEdit,
) -> Result<QiCutCaptionCue, String> {
    if edit.line_percent.is_none() && edit.alignment.is_none() && !edit.reset_vertical {
        return Err("Set a caption alignment, line position, or reset_vertical".to_owned());
    }
    if edit
        .line_percent
        .is_some_and(|value| !value.is_finite() || !(0.0..=100.0).contains(&value))
    {
        return Err("Caption line_percent must be from 0 to 100".to_owned());
    }

    let replace_vertical = edit.line_percent.is_some() || edit.reset_vertical;
    let mut settings = cue
        .settings
        .split_ascii_whitespace()
        .filter(|token| {
            let Some((name, _)) = token.split_once(':') else {
                return true;
            };
            !(replace_vertical && matches!(name, "line" | "position" | "region")
                || edit.alignment.is_some() && name == "align")
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if let Some(line_percent) = edit.line_percent {
        settings.push(format!("line:{line_percent}%"));
    }
    if let Some(alignment) = edit.alignment {
        let value = match alignment {
            QiCutCaptionAlignment::Start => "start",
            QiCutCaptionAlignment::Center => "center",
            QiCutCaptionAlignment::End => "end",
        };
        settings.push(format!("align:{value}"));
    }
    let settings = settings.join(" ");
    qicut_validate_webvtt_cue_settings(&settings)?;

    let mut updated = cue.clone();
    updated.settings = settings;
    Ok(updated)
}
