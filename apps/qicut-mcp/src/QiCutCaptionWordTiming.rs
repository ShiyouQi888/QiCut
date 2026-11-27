//! Timed WebVTT word runs used by the caption MCP adapter.

use super::QiCutCaptionWordTiming;
use qicut_project::QiCutCaptionCue;

const QICUT_CAPTION_WORD_LIMIT: usize = 2_048;
const QICUT_CAPTION_TEXT_CHAR_LIMIT: usize = 16_384;

pub(super) fn qicut_apply_caption_word_timing(
    cue: &QiCutCaptionCue,
    words: &[QiCutCaptionWordTiming],
) -> Result<QiCutCaptionCue, String> {
    if words.len() > QICUT_CAPTION_WORD_LIMIT {
        return Err(format!(
            "word timing accepts at most {QICUT_CAPTION_WORD_LIMIT} words"
        ));
    }

    let plain_text = qicut_strip_inline_timestamps(&cue.text)?;
    let mut updated = cue.clone();
    if words.is_empty() {
        updated.text = plain_text;
        return Ok(updated);
    }

    let mut output = String::with_capacity(plain_text.len().saturating_add(words.len() * 16));
    let mut cursor = 0;
    let mut previous_start_us = None;
    for (word_index, word) in words.iter().enumerate() {
        if word.text.is_empty()
            || word.text.chars().count() > 256
            || word.text.chars().any(char::is_control)
            || word.text.contains('<')
            || word.text.contains('>')
        {
            return Err(format!(
                "word {} contains unsupported token text",
                word_index + 1
            ));
        }
        if word.start_us % 1_000 != 0 {
            return Err("word timestamps must align to whole milliseconds".to_owned());
        }
        if word.start_us < cue.start_us || word.start_us >= cue.end_us {
            return Err(format!(
                "word timestamp {} is outside cue range [{}, {})",
                word.start_us, cue.start_us, cue.end_us
            ));
        }
        if previous_start_us.is_some_and(|previous| word.start_us <= previous) {
            return Err("word start times must be strictly increasing".to_owned());
        }
        let relative_start = plain_text[cursor..]
            .find(&word.text)
            .ok_or_else(|| format!("word {} was not found in cue text in order", word_index + 1))?;
        let word_start = cursor + relative_start;
        let word_end = word_start + word.text.len();

        output.push_str(&plain_text[cursor..word_start]);
        output.push('<');
        output.push_str(&qicut_format_webvtt_timestamp(word.start_us / 1_000));
        output.push('>');
        output.push_str(&plain_text[word_start..word_end]);
        cursor = word_end;
        previous_start_us = Some(word.start_us);
    }
    output.push_str(&plain_text[cursor..]);
    if output.chars().count() > QICUT_CAPTION_TEXT_CHAR_LIMIT {
        return Err(format!(
            "timed caption text exceeds {QICUT_CAPTION_TEXT_CHAR_LIMIT} characters"
        ));
    }
    updated.text = output;
    Ok(updated)
}

fn qicut_strip_inline_timestamps(text: &str) -> Result<String, String> {
    let mut plain_text = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(relative_open) = text[cursor..].find('<') {
        let open = cursor + relative_open;
        plain_text.push_str(&text[cursor..open]);
        let close = text[open..]
            .find('>')
            .map(|relative_close| open + relative_close)
            .ok_or_else(|| "caption contains an unterminated WebVTT tag".to_owned())?;
        let tag = &text[open + 1..close];
        if qicut_parse_webvtt_timestamp(tag).is_none() {
            return Err(
                "word timing can edit plain text cues with inline timestamps; remove other markup first"
                    .to_owned(),
            );
        }
        cursor = close + 1;
    }
    plain_text.push_str(&text[cursor..]);
    Ok(plain_text)
}

fn qicut_parse_webvtt_timestamp(value: &str) -> Option<u64> {
    let (whole, milliseconds) = value.split_once('.')?;
    if !(1..=3).contains(&milliseconds.len())
        || !milliseconds.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let components = whole.split(':').collect::<Vec<_>>();
    if components
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let (hours, minutes, seconds) = match components.as_slice() {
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
        .checked_add(
            match milliseconds.len() {
                1 => milliseconds.parse::<u64>().ok()?.checked_mul(100)?,
                2 => milliseconds.parse::<u64>().ok()?.checked_mul(10)?,
                3 => milliseconds.parse::<u64>().ok()?,
                _ => return None,
            } * 1_000,
        )
}

fn qicut_format_webvtt_timestamp(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}
