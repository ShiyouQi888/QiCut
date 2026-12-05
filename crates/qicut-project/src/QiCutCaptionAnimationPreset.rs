use super::{QiCutCaptionCue, QiCutTrack};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const QICUT_CAPTION_ANIMATION_MAX_STYLE_BLOCKS: usize = 256;
const QICUT_CAPTION_ANIMATION_MAX_STYLE_BYTES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCaptionAnimationPreset {
    FadeIn,
    FadeOut,
    Pop,
    Pulse,
    None,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCaptionAnimationEasing {
    Linear,
    Ease,
    EaseIn,
    #[default]
    EaseOut,
    EaseInOut,
}

impl QiCutCaptionAnimationEasing {
    fn css_value(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Ease => "ease",
            Self::EaseIn => "ease-in",
            Self::EaseOut => "ease-out",
            Self::EaseInOut => "ease-in-out",
        }
    }
}

/// Generate one cue-scoped WebVTT animation override while preserving authored STYLE blocks.
pub fn qicut_update_caption_animation_preset(
    track: &QiCutTrack,
    caption_id: &str,
    preset: QiCutCaptionAnimationPreset,
    duration_ms: u32,
    delay_ms: u32,
    easing: QiCutCaptionAnimationEasing,
) -> Result<(QiCutCaptionCue, Vec<String>), String> {
    let cue = track
        .captions
        .iter()
        .find(|cue| cue.id == caption_id)
        .cloned()
        .ok_or_else(|| format!("caption cue not found: {caption_id}"))?;
    let marker_id = cue
        .id
        .as_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    let marker = format!(
        "/* QICUT_CAPTION_ANIMATION:{} */",
        qicut_caption_id_hex(&cue.id)
    );
    let mut styles = track
        .caption_styles
        .iter()
        .filter(|style| !style.trim_start().starts_with(&marker))
        .cloned()
        .collect::<Vec<_>>();

    if matches!(preset, QiCutCaptionAnimationPreset::None) {
        return Ok((cue, styles));
    }
    if !(50..=60_000).contains(&duration_ms) {
        return Err("duration_ms must be in the range 50..=60000".to_owned());
    }
    if delay_ms > 60_000 {
        return Err("delay_ms must not exceed 60000".to_owned());
    }

    let mut updated_cue = cue;
    let selector_id = match updated_cue.webvtt_id.as_deref() {
        Some(id) if qicut_is_css_identifier(id) => {
            let is_duplicated = track
                .captions
                .iter()
                .any(|other| other.id != caption_id && other.webvtt_id.as_deref() == Some(id));
            if is_duplicated {
                return Err(format!(
                    "caption cue ID `{id}` is shared by another cue; assign unique WebVTT IDs before animating one cue"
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
            let mut id = format!("qicutcap_{marker_id:016x}");
            let mut suffix = 0_u32;
            while track
                .captions
                .iter()
                .any(|other| other.id != caption_id && other.webvtt_id.as_deref() == Some(&id))
            {
                suffix = suffix.saturating_add(1);
                id = format!("qicutcap_{marker_id:016x}_{suffix}");
            }
            updated_cue.webvtt_id = Some(id.clone());
            id
        }
    };

    let animation_name = qicut_caption_animation_name(track, &styles, caption_id, marker_id);
    let keyframe_count = styles
        .iter()
        .map(|style| {
            style
                .to_ascii_lowercase()
                .match_indices("@keyframes")
                .count()
        })
        .sum::<usize>();
    if keyframe_count >= 64 {
        return Err(
            "caption styles already reach QiCut's 64-keyframe-rule parser limit".to_owned(),
        );
    }
    let animation = match preset {
        QiCutCaptionAnimationPreset::FadeIn => "from { opacity: 0; } to { opacity: 1; }",
        QiCutCaptionAnimationPreset::FadeOut => "from { opacity: 1; } to { opacity: 0; }",
        QiCutCaptionAnimationPreset::Pop => {
            "0% { opacity: 0; transform: scale(0.75); } 70% { opacity: 1; transform: scale(1.08); } 100% { opacity: 1; transform: scale(1); }"
        }
        QiCutCaptionAnimationPreset::Pulse => {
            "0% { transform: scale(1); } 50% { transform: scale(1.12); } 100% { transform: scale(1); }"
        }
        QiCutCaptionAnimationPreset::None => unreachable!(),
    };
    styles.push(format!(
        "{marker}\n@keyframes {animation_name} {{ {animation} }}\n::cue(#{selector_id}) {{ animation: {animation_name} {duration_ms}ms {} {delay_ms}ms 1 normal both; }}",
        easing.css_value()
    ));
    let total_bytes = styles
        .iter()
        .fold(0_usize, |total, style| total.saturating_add(style.len()));
    if styles.len() > QICUT_CAPTION_ANIMATION_MAX_STYLE_BLOCKS
        || total_bytes > QICUT_CAPTION_ANIMATION_MAX_STYLE_BYTES
    {
        return Err("updated caption styles exceed QiCut's 256-block or 1 MiB limit".to_owned());
    }
    Ok((updated_cue, styles))
}

fn qicut_caption_animation_name(
    track: &QiCutTrack,
    styles: &[String],
    caption_id: &str,
    marker_id: u64,
) -> String {
    let collision_count = track
        .captions
        .iter()
        .filter(|cue| cue.id != caption_id)
        .filter(|cue| {
            cue.id
                .as_bytes()
                .iter()
                .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                    (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
                })
                == marker_id
        })
        .count();
    let base_name = if collision_count == 0 {
        format!("qicutanim_{marker_id:016x}")
    } else {
        let cue_index = track
            .captions
            .iter()
            .position(|cue| cue.id == caption_id)
            .unwrap_or_default();
        format!("qicutanim_{marker_id:016x}_{cue_index}")
    };
    let mut name = base_name.clone();
    let mut suffix = 0_u32;
    while styles.iter().any(|style| {
        style
            .to_ascii_lowercase()
            .contains(&format!("@keyframes {name}"))
    }) {
        suffix = suffix.saturating_add(1);
        name = format!("{base_name}_{suffix}");
    }
    name
}

fn qicut_caption_id_hex(caption_id: &str) -> String {
    let mut marker = String::with_capacity(caption_id.len().saturating_mul(2));
    for byte in caption_id.bytes() {
        use std::fmt::Write as _;
        let _ = write!(marker, "{byte:02x}");
    }
    marker
}

fn qicut_is_css_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}
