//! Track-wide word-by-word WebVTT looks and deterministic word-time estimates.

use super::QiCutCaptionCue;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const QICUT_CAPTION_WORD_EFFECT_MARKER: &str = "/* QiCut caption word effect */";
pub const QICUT_CAPTION_WORD_EFFECT_DEFAULT_COLOR: &str = "#ffd400";
const QICUT_CAPTION_WORD_COUNT_LIMIT: usize = 2_048;
const QICUT_CAPTION_TRACK_WORD_COUNT_LIMIT: usize = 100_000;
const QICUT_CAPTION_TRACK_CUE_COUNT_LIMIT: usize = 4_096;
const QICUT_CAPTION_TEXT_CHARACTER_LIMIT: usize = 16_384;
const QICUT_CAPTION_STYLE_BLOCK_LIMIT: usize = 256;
const QICUT_CAPTION_STYLE_BYTES_LIMIT: usize = 1_048_576;
const QICUT_CAPTION_STYLE_BLOCK_BYTES_LIMIT: usize = 65_536;

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCaptionWordEffect {
    None,
    Color,
    Reveal,
    Fade,
    Rise,
    Pop,
    Blur,
    Grow,
    Bump,
    Mark,
    Box,
    Underline,
    KaraokeColor,
    KaraokeBox,
    KaraokePop,
}

impl QiCutCaptionWordEffect {
    pub const fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Color => "color",
            Self::Reveal => "reveal",
            Self::Fade => "fade",
            Self::Rise => "rise",
            Self::Pop => "pop",
            Self::Blur => "blur",
            Self::Grow => "grow",
            Self::Bump => "bump",
            Self::Mark => "mark",
            Self::Box => "box",
            Self::Underline => "underline",
            Self::KaraokeColor => "karaoke_color",
            Self::KaraokeBox => "karaoke_box",
            Self::KaraokePop => "karaoke_pop",
        }
    }

    pub const ALL: [Self; 15] = [
        Self::None,
        Self::Color,
        Self::Reveal,
        Self::Fade,
        Self::Rise,
        Self::Pop,
        Self::Blur,
        Self::Grow,
        Self::Bump,
        Self::Mark,
        Self::Box,
        Self::Underline,
        Self::KaraokeColor,
        Self::KaraokeBox,
        Self::KaraokePop,
    ];

    fn uses_color(self) -> bool {
        matches!(
            self,
            Self::Color
                | Self::Grow
                | Self::Bump
                | Self::Mark
                | Self::Box
                | Self::Underline
                | Self::KaraokeColor
                | Self::KaraokeBox
                | Self::KaraokePop
        )
    }
}

/// Replace only QiCut's track-wide word-effect stylesheet, keeping authored CSS intact.
pub fn qicut_update_caption_word_effect_styles(
    styles: &[String],
    effect: QiCutCaptionWordEffect,
    color: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut updated = styles
        .iter()
        .filter(|style| {
            !style
                .trim_start()
                .starts_with(QICUT_CAPTION_WORD_EFFECT_MARKER)
        })
        .cloned()
        .collect::<Vec<_>>();
    if effect == QiCutCaptionWordEffect::None {
        return qicut_validate_caption_word_styles(updated);
    }

    let color = color.map(str::trim).filter(|value| !value.is_empty());
    let color = if effect.uses_color() {
        let color = color.unwrap_or(QICUT_CAPTION_WORD_EFFECT_DEFAULT_COLOR);
        if !qicut_caption_word_color_is_valid(color) {
            return Err("word effect color must be a six-digit hexadecimal RGB color".to_owned());
        }
        color
    } else {
        QICUT_CAPTION_WORD_EFFECT_DEFAULT_COLOR
    };
    let css = match effect {
        QiCutCaptionWordEffect::None => unreachable!(),
        QiCutCaptionWordEffect::Color => format!("::cue(:past) {{ color: {color}; }}"),
        QiCutCaptionWordEffect::Reveal => "::cue(:future) { opacity: 0; }".to_owned(),
        QiCutCaptionWordEffect::Fade => "::cue(:future) { opacity: 0; }\n::cue(:past) { animation: wfx-fade 0.35s ease-out both; }\n@keyframes wfx-fade { from { opacity: 0; } to { opacity: 1; } }".to_owned(),
        QiCutCaptionWordEffect::Rise => "::cue(:future) { opacity: 0; }\n::cue(:past) { display: inline-block; white-space: pre; animation: wfx-rise 0.4s cubic-bezier(.2, .8, .2, 1) both; }\n@keyframes wfx-rise { from { opacity: 0; transform: translateY(0.5em); } to { opacity: 1; transform: none; } }".to_owned(),
        QiCutCaptionWordEffect::Pop => "::cue(:future) { opacity: 0; }\n::cue(:past) { display: inline-block; white-space: pre; animation: wfx-pop 0.35s cubic-bezier(.3, 1.7, .5, 1) both; }\n@keyframes wfx-pop { from { opacity: 0; transform: scale(0.3); } to { opacity: 1; transform: none; } }".to_owned(),
        QiCutCaptionWordEffect::Blur => "::cue(:future) { opacity: 0; }\n::cue(:past) { animation: wfx-blur 0.45s ease-out both; }\n@keyframes wfx-blur { from { opacity: 0; filter: blur(0.25em); } to { opacity: 1; filter: none; } }".to_owned(),
        QiCutCaptionWordEffect::Grow => format!(
            "::cue(:past) {{ display: inline-block; white-space: pre; animation: wfx-grow 0.5s ease-out both; }}\n@keyframes wfx-grow {{ 0% {{ transform: scale(1.2); color: {color}; }} 100% {{ transform: none; }} }}"
        ),
        QiCutCaptionWordEffect::Bump => format!(
            "::cue(:past) {{ display: inline-block; white-space: pre; animation: wfx-bump 0.45s ease-out both; }}\n@keyframes wfx-bump {{ 0% {{ transform: none; }} 35% {{ transform: translateY(-0.25em) scale(1.12); color: {color}; }} 100% {{ transform: none; }} }}"
        ),
        QiCutCaptionWordEffect::Mark => format!(
            "::cue(:past) {{ animation: wfx-mark 0.6s ease-out both; }}\n@keyframes wfx-mark {{ from {{ background-color: {color}; color: #000000; }} to {{ background-color: transparent; }} }}"
        ),
        QiCutCaptionWordEffect::Box => {
            format!("::cue(:past) {{ background-color: {color}; color: #000000; }}")
        }
        QiCutCaptionWordEffect::Underline => format!(
            "::cue(:past) {{ text-decoration: underline {color}; text-decoration-thickness: 0.1em; text-underline-offset: 0.15em; }}"
        ),
        QiCutCaptionWordEffect::KaraokeColor => {
            format!("::cue(:current) {{ color: {color}; }}")
        }
        QiCutCaptionWordEffect::KaraokeBox => format!(
            "::cue(:current) {{ background-color: {color}; color: {}; }}",
            qicut_caption_word_contrast_text_color(color)
        ),
        QiCutCaptionWordEffect::KaraokePop => format!(
            "::cue(:current) {{ color: {color}; transform: scale(1.08); transform-origin: 50% 60%; }}"
        ),
    };
    updated.push(format!("{QICUT_CAPTION_WORD_EFFECT_MARKER}\n{css}"));
    qicut_validate_caption_word_styles(updated)
}

/// Add length-weighted inline timestamps to untimed plain-text cues for word-level styling.
pub fn qicut_auto_time_caption_words(
    cues: &[QiCutCaptionCue],
) -> Result<(Vec<QiCutCaptionCue>, usize), String> {
    if cues.len() > QICUT_CAPTION_TRACK_CUE_COUNT_LIMIT {
        return Err(format!(
            "automatic word timing supports at most {QICUT_CAPTION_TRACK_CUE_COUNT_LIMIT} cues per track"
        ));
    }
    let mut timed_count = 0;
    let mut updated = Vec::with_capacity(cues.len());
    for cue in cues {
        if qicut_caption_contains_timestamp(&cue.text) {
            updated.push(cue.clone());
            continue;
        }
        if cue.text.contains(['<', '>']) {
            return Err(format!(
                "caption {} has untimed inline markup; simplify its text before estimating word times",
                cue.id
            ));
        }
        if cue.text.chars().count() > QICUT_CAPTION_TEXT_CHARACTER_LIMIT {
            return Err(format!(
                "caption {} exceeds {QICUT_CAPTION_TEXT_CHARACTER_LIMIT} characters",
                cue.id
            ));
        }
        let units = qicut_caption_word_units(&cue.text);
        if units.is_empty() {
            updated.push(cue.clone());
            continue;
        }
        if units.len() > QICUT_CAPTION_WORD_COUNT_LIMIT {
            return Err(format!(
                "caption {} exceeds {QICUT_CAPTION_WORD_COUNT_LIMIT} word-time entries",
                cue.id
            ));
        }
        if cue.end_us <= cue.start_us {
            return Err(format!("caption {} has an empty time range", cue.id));
        }
        let first_ms = cue.start_us.div_ceil(1_000);
        let last_ms = cue.end_us.saturating_sub(1) / 1_000;
        let timestamp_slots = last_ms.saturating_sub(first_ms).saturating_add(1) as usize;
        if units.len() > timestamp_slots {
            return Err(format!(
                "caption {} is too short to assign unique millisecond word times",
                cue.id
            ));
        }
        let duration_us = cue.end_us - cue.start_us;
        let word_span_ms = duration_us
            .saturating_div(100_000)
            .saturating_mul(95)
            .saturating_add((duration_us % 100_000).saturating_mul(95) / 100_000);
        let latest_word_ms = first_ms.saturating_add(word_span_ms).min(last_ms);
        let total_weight = units.iter().map(|unit| unit.1).sum::<f64>();
        let mut output = String::with_capacity(
            cue.text
                .len()
                .saturating_add(units.len().saturating_mul(20)),
        );
        let mut cumulative_weight = 0.0;
        let mut previous_ms = first_ms.saturating_sub(1);
        for (index, (unit, weight)) in units.iter().enumerate() {
            let remaining = units.len().saturating_sub(index + 1) as u64;
            let minimum_ms = previous_ms.saturating_add(1).max(first_ms);
            let maximum_ms = last_ms.saturating_sub(remaining);
            let desired = first_ms.saturating_add(
                (word_span_ms as f64 * cumulative_weight / total_weight).round() as u64,
            );
            let timestamp_ms = desired
                .clamp(minimum_ms, maximum_ms)
                .min(latest_word_ms.max(minimum_ms));
            output.push('<');
            output.push_str(&qicut_format_caption_timestamp(timestamp_ms));
            output.push('>');
            output.push_str(unit);
            previous_ms = timestamp_ms;
            cumulative_weight += weight;
        }
        if output.chars().count() > QICUT_CAPTION_TEXT_CHARACTER_LIMIT {
            return Err(format!(
                "timed caption {} exceeds {QICUT_CAPTION_TEXT_CHARACTER_LIMIT} characters",
                cue.id
            ));
        }
        let mut timed_cue = cue.clone();
        timed_cue.text = output;
        updated.push(timed_cue);
        timed_count += units.len();
        if timed_count > QICUT_CAPTION_TRACK_WORD_COUNT_LIMIT {
            return Err(format!(
                "automatic word timing supports at most {QICUT_CAPTION_TRACK_WORD_COUNT_LIMIT} words per track"
            ));
        }
    }
    Ok((updated, timed_count))
}

fn qicut_caption_word_contrast_text_color(background_color: &str) -> &'static str {
    let Some(hex) = background_color.strip_prefix('#') else {
        return "#000000";
    };
    let Ok(rgb) = u32::from_str_radix(hex, 16) else {
        return "#000000";
    };
    let red = f64::from((rgb >> 16) & 0xff);
    let green = f64::from((rgb >> 8) & 0xff);
    let blue = f64::from(rgb & 0xff);
    if 0.299 * red + 0.587 * green + 0.114 * blue > 150.0 {
        "#000000"
    } else {
        "#ffffff"
    }
}

fn qicut_caption_word_color_is_valid(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn qicut_validate_caption_word_styles(styles: Vec<String>) -> Result<Vec<String>, String> {
    let total_bytes = styles
        .iter()
        .fold(0_usize, |total, style| total.saturating_add(style.len()));
    if styles.len() > QICUT_CAPTION_STYLE_BLOCK_LIMIT
        || total_bytes > QICUT_CAPTION_STYLE_BYTES_LIMIT
        || styles.iter().any(|style| {
            style.len() > QICUT_CAPTION_STYLE_BLOCK_BYTES_LIMIT
                || style.chars().any(|character| {
                    character == '\0'
                        || (character.is_control() && character != '\n' && character != '\t')
                })
        })
    {
        return Err("caption styles exceed QiCut's WebVTT style limits".to_owned());
    }
    Ok(styles)
}

fn qicut_caption_contains_timestamp(text: &str) -> bool {
    let mut cursor = 0;
    while let Some(open_relative) = text[cursor..].find('<') {
        let open = cursor + open_relative;
        let Some(close_relative) = text[open..].find('>') else {
            return false;
        };
        let close = open + close_relative;
        if qicut_parse_caption_timestamp(&text[open + 1..close]).is_some() {
            return true;
        }
        cursor = close + 1;
        if cursor >= text.len() {
            break;
        }
    }
    false
}

fn qicut_parse_caption_timestamp(value: &str) -> Option<u64> {
    let (whole, milliseconds) = value.split_once('.')?;
    if milliseconds.len() != 3 || !milliseconds.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let parts = whole.split(':').collect::<Vec<_>>();
    if parts
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (
            0,
            minutes.parse::<u64>().ok()?,
            seconds.parse::<u64>().ok()?,
        ),
        [hours, minutes, seconds] => (
            hours.parse::<u64>().ok()?,
            minutes.parse::<u64>().ok()?,
            seconds.parse::<u64>().ok()?,
        ),
        _ => return None,
    };
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    hours
        .checked_mul(3_600_000_000)?
        .checked_add(minutes.checked_mul(60_000_000)?)?
        .checked_add(seconds.checked_mul(1_000_000)?)?
        .checked_add(milliseconds.parse::<u64>().ok()?.checked_mul(1_000)?)
}

fn qicut_format_caption_timestamp(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn qicut_caption_word_units(text: &str) -> Vec<(String, f64)> {
    let characters = text.trim().chars().collect::<Vec<_>>();
    let mut units = Vec::<(String, f64)>::new();
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character.is_whitespace() {
            if let Some((unit, _)) = units.last_mut() {
                unit.push(character);
            }
            index += 1;
            continue;
        }
        if qicut_caption_character_is_cjk(character) {
            let mut unit = String::from(character);
            index += 1;
            while index < characters.len()
                && !characters[index].is_whitespace()
                && !qicut_caption_character_is_cjk(characters[index])
                && !characters[index].is_alphanumeric()
            {
                unit.push(characters[index]);
                index += 1;
            }
            units.push((unit, 1.0));
            continue;
        }
        let start = index;
        while index < characters.len()
            && !characters[index].is_whitespace()
            && !qicut_caption_character_is_cjk(characters[index])
        {
            index += 1;
        }
        let unit = characters[start..index].iter().collect::<String>();
        let weight = (unit.chars().count() as f64 * 0.35).max(1.0);
        units.push((unit, weight));
    }
    units
}

fn qicut_caption_character_is_cjk(character: char) -> bool {
    matches!(
        character as u32,
        0x3040..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff
    )
}
