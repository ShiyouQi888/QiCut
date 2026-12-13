//! Bounded SRT/WebVTT subtitle normalization for the QiCut caption model.

use super::{
    QICUT_CAPTION_MAX_TEXT_CHARS, QICUT_WEBVTT_MAX_BYTES, QICUT_WEBVTT_MAX_CUES, QiCutCaptionCue,
    QiCutWebVttDocument, qicut_parse_webvtt_document,
};

/// Parse WebVTT without changing its metadata, or normalize SRT cues into QiCut's WebVTT model.
/// SRT numeric identifiers become OpenFilm-compatible `c1`, `c2`, … WebVTT IDs; ASS override blocks
/// such as `{an8}` are removed as they are by OpenFilm's subtitle importer.
pub fn qicut_parse_subtitle_document(input: &str) -> Result<QiCutWebVttDocument, String> {
    if input.len() > QICUT_WEBVTT_MAX_BYTES {
        return Err(format!(
            "subtitle input exceeds the {} byte limit",
            QICUT_WEBVTT_MAX_BYTES
        ));
    }
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    if input.starts_with("WEBVTT") {
        return qicut_parse_webvtt_document(input);
    }

    qicut_parse_srt_document(input)
}

fn qicut_parse_srt_document(input: &str) -> Result<QiCutWebVttDocument, String> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut document = QiCutWebVttDocument {
        header: Some("WEBVTT".to_owned()),
        ..QiCutWebVttDocument::default()
    };

    let mut blocks = Vec::<Vec<&str>>::new();
    let mut current_block = Vec::new();
    for line in normalized.lines() {
        if line.trim().is_empty() {
            if !current_block.is_empty() {
                blocks.push(std::mem::take(&mut current_block));
            }
        } else {
            current_block.push(line);
        }
    }
    if !current_block.is_empty() {
        blocks.push(current_block);
    }

    for lines in blocks {
        let Some(timing_index) = lines.iter().position(|line| line.contains("-->")) else {
            continue;
        };
        if timing_index > 1 {
            continue;
        }
        let timing_line = lines[timing_index].trim();
        let (start, end_and_settings) = timing_line
            .split_once("-->")
            .ok_or_else(|| "invalid SRT cue timing line".to_owned())?;
        let start_us = qicut_parse_srt_timestamp(start.trim())?;
        let end_token = end_and_settings
            .split_ascii_whitespace()
            .next()
            .ok_or_else(|| "missing SRT cue end time".to_owned())?;
        let end_us = qicut_parse_srt_timestamp(end_token)?;
        if end_us <= start_us {
            return Err("SRT cue end time must be after its start".to_owned());
        }

        let text = qicut_strip_srt_override_blocks(&lines[timing_index + 1..].join("\n"));
        let text = text.trim();
        if text.is_empty() {
            return Err("SRT caption text is empty".to_owned());
        }
        if text.chars().count() > QICUT_CAPTION_MAX_TEXT_CHARS
            || text.chars().any(|character| {
                character == '\0'
                    || (character.is_control() && character != '\n' && character != '\t')
            })
        {
            return Err("SRT caption text is invalid or too long".to_owned());
        }

        let cue_index = document.cues.len() + 1;
        document.cues.push(QiCutCaptionCue {
            id: format!("caption_{cue_index:06}"),
            webvtt_id: Some(format!("c{cue_index}")),
            start_us,
            end_us,
            text: text.to_owned(),
            settings: String::new(),
        });
        if document.cues.len() > QICUT_WEBVTT_MAX_CUES {
            return Err(format!(
                "SRT contains more than {QICUT_WEBVTT_MAX_CUES} cues"
            ));
        }
    }

    if document.cues.is_empty() {
        return Err("SRT contains no caption cues".to_owned());
    }
    Ok(document)
}

fn qicut_parse_srt_timestamp(value: &str) -> Result<u64, String> {
    let (whole, fraction) = value
        .split_once(',')
        .or_else(|| value.split_once('.'))
        .map_or((value, None), |(whole, fraction)| (whole, Some(fraction)));
    let milliseconds = match fraction {
        Some(fraction)
            if (1..=3).contains(&fraction.len())
                && fraction.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            let parsed = fraction
                .parse::<u64>()
                .map_err(|_| format!("invalid SRT timestamp: {value}"))?;
            parsed * 10_u64.pow((3 - fraction.len()) as u32)
        }
        None => 0,
        Some(_) => return Err(format!("invalid SRT milliseconds: {value}")),
    };
    let components = whole
        .split(':')
        .map(|component| {
            if component.is_empty() || !component.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("invalid SRT timestamp: {value}"));
            }
            component
                .parse::<u64>()
                .map_err(|_| format!("invalid SRT timestamp: {value}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (hours, minutes, seconds) = match components.as_slice() {
        [minutes, seconds] if *seconds < 60 => (0, *minutes, *seconds),
        [hours, minutes, seconds] if *minutes < 60 && *seconds < 60 => (*hours, *minutes, *seconds),
        _ => return Err(format!("invalid SRT timestamp: {value}")),
    };
    hours
        .checked_mul(3_600_000_000)
        .and_then(|time| time.checked_add(minutes.checked_mul(60_000_000)?))
        .and_then(|time| time.checked_add(seconds.checked_mul(1_000_000)?))
        .and_then(|time| time.checked_add(milliseconds.checked_mul(1_000)?))
        .ok_or_else(|| format!("SRT timestamp exceeds the supported range: {value}"))
}

fn qicut_strip_srt_override_blocks(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut remaining = input;
    while let Some(start) = remaining.find("{\\") {
        result.push_str(&remaining[..start]);
        let after_open = &remaining[start + 2..];
        let Some(end) = after_open.find('}') else {
            result.push_str(&remaining[start..]);
            return result;
        };
        remaining = &after_open[end + 1..];
    }
    result.push_str(remaining);
    result
}
